package com.sanbiao.lite;

import android.Manifest;
import android.app.Activity;
import android.app.NativeActivity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Looper;
import android.text.Editable;
import android.text.InputType;
import android.text.Spanned;
import android.text.TextWatcher;
import android.util.Log;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputConnectionWrapper;
import android.view.inputmethod.InputMethodManager;
import android.widget.EditText;

/**
 * NativeActivity subclass that also bridges the Android soft keyboard to Rust.
 *
 * <p>Being a real Java subclass matters: Rust reaches this class through
 * {@code GetObjectClass(activity)}, which works from any thread regardless of
 * class-loader context, whereas {@code FindClass("com/sanbiao/lite/...")} on a
 * native thread silently fails.
 *
 * <p>winit's NativeActivity backend never provides an {@link android.view.inputmethod.InputConnection},
 * so the IME has no target view and drops every keystroke. A 1x1 invisible
 * {@link EditText} is added to the content view to act as the IME host. It has to
 * be a real text widget: pinyin / predictive IMEs compose against
 * {@code getEditable()} and refuse to commit anything when it returns null.
 * Every text change is mirrored to Rust, which renders the field itself.
 */
public class MainActivity extends NativeActivity {
    private static final String TAG = "SanbiaoIme";

    private static native void onText(String text, int cursor);

    private static native void onEnter();

    /**
     * Rust 发起的隐藏 EditText 文本替换已在 UI 线程落地：回执对应代次，
     * Rust 据此放行替换完成之后的新输入法快照。
     */
    private static native void onHostSynced(long generation);

    private static native void onImeHeight(float height);

    /** The IME went down without Rust asking (back key / keyboard hide button). */
    private static native void onImeHidden();

    /** ZXing payload decoded by ScannerActivity, forwarded to Rust. */
    private static native void onScanResult(String text);

    /** System clipboard text read by {@link #requestClipboard()}, forwarded to Rust. */
    private static native void onClipboard(String text);

    /** Bluetooth printer bridge events (device list / connected / printed / error). */
    private static native void onPrinterEvent(String event);

    private static final int REQ_CAMERA = 1001;

    /** 最近一次点扫码时的语言码，供权限授予后的延迟启动读取。 */
    private static String sPendingLang = "";
    /** 扫码来源：redeem（兑奖页）或 restore（落单页恢复订单，橙红取景框）。 */
    private static String sPendingMode = "";

    private static EditText sField;

    private static Activity sActivity;

    /** Guard so seeding the host from Rust does not bounce straight back. */
    private static boolean sSyncing;

    /** Input type currently applied to the hidden host; -1 means "not set yet". */
    private static int sInputType = -1;

    /** True while the hidden host is serving the multi-line paste box. */
    private static boolean sMultiline;

    /** Last IME inset height in logical pixels, used to detect a dismissal. */
    private static float sLastImeHeight;

    /** True only while Rust is the one lowering the keyboard. */
    private static boolean sHiding;

    /** One physical Enter press can arrive on several channels; collapse echoes. */
    private static long sLastEnterAt;

    static {
        try {
            System.loadLibrary("sanbiao_lite");
        } catch (Throwable t) {
            Log.e(TAG, "loadLibrary failed", t);
        }
    }

    private static void ui(Runnable runnable) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            runnable.run();
        } else if (sActivity != null) {
            sActivity.runOnUiThread(runnable);
        }
    }

    /** Report the enter key at most once per physical press (several IME paths fire). */
    private static void reportEnter() {
        long now = android.os.SystemClock.uptimeMillis();
        if (now - sLastEnterAt < 80L) {
            return;
        }
        sLastEnterAt = now;
        onEnter();
    }

    private static void emit() {
        if (sSyncing || sField == null) {
            return;
        }
        Editable editable = sField.getText();
        String value = editable == null ? "" : editable.toString();
        // The single-line fields treat an IME "enter" as "submit": strip the
        // newline and tell Rust. In multi-line mode (paste box) a newline is a
        // real line break and must survive.
        if (!sMultiline) {
            boolean enter = value.indexOf('\n') >= 0 || value.indexOf('\r') >= 0;
            if (enter) {
                value = value.replace("\n", "").replace("\r", "");
                sSyncing = true;
                sField.setText(value);
                sField.setSelection(value.length());
                sSyncing = false;
            }
            int cursor = sField.getSelectionEnd();
            if (cursor < 0 || cursor > value.length()) {
                cursor = value.length();
            }
            onText(value, cursor);
            if (enter) {
                reportEnter();
            }
            return;
        }
        int cursor = sField.getSelectionEnd();
        if (cursor < 0 || cursor > value.length()) {
            cursor = value.length();
        }
        onText(value, cursor);
    }

    /** Reports the soft keyboard's height in dp so Rust can reserve room for it. */
    private static void reportImeHeight(WindowInsets insets) {
        int bottom = 0;
        if (insets != null) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                bottom = insets.getInsets(WindowInsets.Type.ime()).bottom;
            } else {
                bottom = insets.getSystemWindowInsetBottom();
            }
        }
        float density = sActivity == null
                ? 1f
                : sActivity.getResources().getDisplayMetrics().density;
        float logical = density > 0f ? bottom / density : 0f;
        boolean wasUp = sLastImeHeight > 4f;
        sLastImeHeight = logical;
        onImeHeight(logical);
        if (wasUp && logical <= 4f) {
            if (sHiding) {
                // Rust asked for this; no state reset needed.
                sHiding = false;
            } else {
                onImeHidden();
            }
        }
    }

    private static void ensureField() {
        if (sField != null || sActivity == null) {
            return;
        }
        // A plain EditText loses the Enter key on many IMEs: with
        // IME_ACTION_NONE + singleLine the key neither inserts a newline nor
        // fires IME_ACTION_DONE, and most IMEs never send a real KeyEvent to
        // OnKeyListener. Wrap the InputConnection so every possible channel
        // (commitText with "\n", sendKeyEvent, performEditorAction) reports it.
        EditText field = new EditText(sActivity) {
            @Override
            public InputConnection onCreateInputConnection(EditorInfo outAttrs) {
                InputConnection base = super.onCreateInputConnection(outAttrs);
                if (base == null) {
                    return null;
                }
                return new InputConnectionWrapper(base, false) {
                    @Override
                    public boolean commitText(CharSequence text, int newCursorPosition) {
                        if (sMultiline) {
                            return super.commitText(text, newCursorPosition);
                        }
                        String raw = text == null ? "" : text.toString();
                        boolean enter = raw.indexOf('\n') >= 0 || raw.indexOf('\r') >= 0;
                        if (enter) {
                            raw = raw.replace("\n", "").replace("\r", "");
                        }
                        boolean handled = super.commitText(raw, newCursorPosition);
                        if (enter) {
                            reportEnter();
                        }
                        return handled;
                    }

                    @Override
                    public boolean sendKeyEvent(KeyEvent event) {
                        if (!sMultiline
                                && event != null
                                && event.getKeyCode() == KeyEvent.KEYCODE_ENTER
                                && event.getAction() == KeyEvent.ACTION_DOWN) {
                            reportEnter();
                            return true;
                        }
                        return super.sendKeyEvent(event);
                    }

                    @Override
                    public boolean performEditorAction(int editorAction) {
                        if (sMultiline) {
                            return super.performEditorAction(editorAction);
                        }
                        // Deliberately do NOT forward to super: with an action
                        // button the IME would also close the keyboard, which
                        // breaks rapid entry of successive numbers.
                        reportEnter();
                        return true;
                    }
                };
            }
        };
        field.setSingleLine(true);
        field.setBackground(null);
        field.setAlpha(0f);
        field.setInputType(InputType.TYPE_CLASS_TEXT
                | InputType.TYPE_TEXT_VARIATION_NORMAL
                | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        field.setImeOptions(EditorInfo.IME_ACTION_NONE
                | EditorInfo.IME_FLAG_NO_FULLSCREEN
                | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        field.setFocusable(true);
        field.setFocusableInTouchMode(true);
        field.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {}

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {}

            @Override
            public void afterTextChanged(Editable s) {
                emit();
            }
        });
        field.setOnKeyListener((view, keyCode, event) -> {
            if (!sMultiline
                    && keyCode == KeyEvent.KEYCODE_ENTER
                    && event.getAction() == KeyEvent.ACTION_DOWN) {
                reportEnter();
                return true;
            }
            return false;
        });
        // With IME_ACTION_NONE the action id of the enter key is neither DONE
        // nor GO, so accept every action here as well. reportEnter() collapses
        // the several channels reporting one physical key press.
        field.setOnEditorActionListener((view, actionId, event) -> {
            if (sMultiline) {
                return false;
            }
            reportEnter();
            return true;
        });
        ViewGroup root = sActivity.findViewById(android.R.id.content);
        if (root != null) {
            root.addView(field, new ViewGroup.LayoutParams(1, 1));
        } else {
            sActivity.addContentView(field, new ViewGroup.LayoutParams(1, 1));
        }
        sField = field;
    }

    /** Called from Rust right after android_main starts. Must not touch views inline. */
    public static void install(final Activity activity) {
        sActivity = activity;
        Printer.install(activity);
        ui(() -> {
            try {
                ensureField();
                activity.getWindow().getDecorView()
                        .setOnApplyWindowInsetsListener((view, insets) -> {
                            reportImeHeight(insets);
                            return insets;
                        });
                activity.getWindow().getDecorView().requestApplyInsets();
            } catch (Throwable t) {
                Log.e(TAG, "install failed", t);
            }
        });
    }

    /**
     * 程序化替换了聚焦中的隐藏 EditText 文本后，通知输入法丢弃旧的
     * composing 状态。否则部分输入法会在下一次按键时把旧组合串重新提交，
     * 让被清掉/删掉的内容又出现。只在程序化替换（提交清空、登录失败清空、
     * 校验回退等）时调用，普通逐字输入不走这里，不影响打字流畅度。
     */
    private static void restartIme() {
        try {
            if (sField == null || sActivity == null || !sField.isFocused()) {
                return;
            }
            InputMethodManager manager =
                    (InputMethodManager) sActivity.getSystemService(Activity.INPUT_METHOD_SERVICE);
            if (manager != null) {
                manager.restartInput(sField);
            }
        } catch (Throwable t) {
            Log.e(TAG, "restartIme failed", t);
        }
    }

    /**
     * Seed the host with what Rust currently shows, then raise the keyboard.
     *
     * <p>{@code numeric} switches the hidden EditText to a plain number field:
     * with TYPE_CLASS_TEXT a Chinese IME keeps a composing/candidate session even
     * for digits, so every keystroke arrives as a composing snapshot that Rust
     * mirrors back into the host and tears down the session - the visible "typing
     * digits stutters" lag. A number input type makes the IME commit each digit
     * directly.
     */
    public static void show(
            final String text, final int cursor, final boolean numeric, final long generation) {
        ui(() -> {
            boolean restart = false;
            try {
                ensureField();
                if (sField == null) {
                    return;
                }
                sHiding = false;
                if (sMultiline) {
                    // Switched from the multi-line paste box back to a single-line field.
                    sMultiline = false;
                    sField.setSingleLine(true);
                }
                final String seed = text == null ? "" : text;
                final int type = numeric
                        ? InputType.TYPE_CLASS_NUMBER
                        : (InputType.TYPE_CLASS_TEXT
                                | InputType.TYPE_TEXT_VARIATION_NORMAL
                                | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
                final boolean typeChanged = sInputType != type;

                // Never setText() when the host already holds this value: doing
                // so on every tap tears down the IME's composing session and is
                // the main reason typing digits used to stutter.
                String current = sField.getText() == null ? "" : sField.getText().toString();
                final boolean replaced = typeChanged || !current.equals(seed);
                if (replaced) {
                    sSyncing = true;
                    try {
                        if (typeChanged) {
                            sField.setInputType(type);
                            sInputType = type;
                        }
                        sField.setText(seed);
                    } finally {
                        sSyncing = false;
                    }
                }
                int length = sField.getText() == null ? 0 : sField.getText().length();
                int at = cursor < 0 || cursor > length ? length : cursor;
                sField.setSelection(at);
                if (!sField.isFocused()) {
                    sField.requestFocus();
                }
                // requestFocus() takes effect after this callback returns. Asking
                // the IME immediately can silently return false and leave the
                // keyboard down ("sometimes tapping a field does nothing").
                restart = typeChanged || replaced;
                final boolean needRestart = restart;
                sField.post(() -> raiseIme(needRestart, 0));
            } catch (Throwable t) {
                Log.e(TAG, "show failed", t);
            } finally {
                // 无论是否成功替换，都要回执，避免 Rust 侧的同步闸门卡住。
                onHostSynced(generation);
            }
        });
    }

    /** Retry a few times because showSoftInput() is best-effort on some ROMs. */
    private static void raiseIme(boolean restart, int attempt) {
        try {
            if (sField == null || sActivity == null) {
                return;
            }
            // requestFocus() is asynchronous; showSoftInput silently returns
            // false when the view is not the focused one yet. Wait for real
            // focus instead of asking the IME and hoping.
            if (!sField.isFocused()) {
                if (attempt < 4) {
                    sField.postDelayed(() -> raiseIme(restart, attempt + 1), 80L);
                }
                return;
            }
            InputMethodManager manager =
                    (InputMethodManager) sActivity.getSystemService(Activity.INPUT_METHOD_SERVICE);
            if (manager == null) {
                return;
            }
            // restartInput must happen BEFORE showing, and only when the input
            // type actually changed: doing it on every focus switch destroys the
            // IME's composing state and makes typing feel janky.
            if (restart && attempt == 0) {
                manager.restartInput(sField);
            }
            boolean shown = manager.showSoftInput(sField, 0);
            if (!shown && attempt < 4) {
                sField.postDelayed(() -> raiseIme(false, attempt + 1), 80L);
            }
        } catch (Throwable t) {
            Log.e(TAG, "raiseIme failed", t);
        }
    }

    /**
     * Mirror a programmatic Rust-side buffer change into the IME host.
     *
     * <p>Unlike {@link #show}, this does not request focus or show the
     * keyboard: it replaces the host text with sSyncing held so the TextWatcher
     * does not bounce the value back. If the field is focused and the text
     * actually changed, the IME is restarted so any composing session built on
     * the old text is discarded instead of being re-committed on the next key.
     * Rust also blocks stale snapshots until {@code generation} is acknowledged.
     */
    public static void syncText(final String text, final int cursor, final long generation) {
        ui(() -> {
            try {
                ensureField();
                if (sField != null) {
                    String value = text == null ? "" : text;
                    String current =
                            sField.getText() == null ? "" : sField.getText().toString();
                    boolean changed = !current.equals(value);
                    sSyncing = true;
                    try {
                        if (changed) {
                            sField.setText(value);
                        }
                        int length = sField.getText() == null ? 0 : sField.getText().length();
                        int at = cursor < 0 || cursor > length ? length : cursor;
                        sField.setSelection(at);
                    } finally {
                        sSyncing = false;
                    }
                    if (changed) {
                        restartIme();
                    }
                }
            } catch (Throwable t) {
                Log.e(TAG, "syncText failed", t);
            } finally {
                onHostSynced(generation);
            }
        });
    }

    /** No Rust text field is focused any more: lower the keyboard. */
    public static void hide(final long generation) {
        ui(() -> {
            try {
                if (sField == null) {
                    return;
                }
                InputMethodManager manager =
                        (InputMethodManager) sActivity.getSystemService(Activity.INPUT_METHOD_SERVICE);
                // The inset listener will see the keyboard go down. Mark this as
                // Rust-initiated so it is not mistaken for a user dismissal.
                sHiding = true;
                sField.postDelayed(() -> sHiding = false, 600L);
                if (manager != null) {
                    manager.hideSoftInputFromWindow(sField.getWindowToken(), 0);
                }
                sField.clearFocus();
                View view = sField;
                sSyncing = true;
                try {
                    ((EditText) view).setText("");
                } finally {
                    sSyncing = false;
                }
            } catch (Throwable t) {
                Log.e(TAG, "hide failed", t);
            } finally {
                onHostSynced(generation);
            }
        });
    }


    /**
     * Multi-line variant of {@link #show} for the paste-numbers box: newlines
     * are kept as real line breaks (no enter-reporting, no stripping) and the
     * hidden host is switched to a multi-line text type.
     */
    public static void showMultiline(
            final String text, final int cursor, final long generation) {
        ui(() -> {
            try {
                ensureField();
                if (sField == null) {
                    return;
                }
                sHiding = false;
                final String seed = text == null ? "" : text;
                final int type = InputType.TYPE_CLASS_TEXT
                        | InputType.TYPE_TEXT_VARIATION_NORMAL
                        | InputType.TYPE_TEXT_FLAG_MULTI_LINE
                        | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
                final boolean typeChanged = sInputType != type || !sMultiline;
                sMultiline = true;
                String current = sField.getText() == null ? "" : sField.getText().toString();
                final boolean replaced = typeChanged || !current.equals(seed);
                if (replaced) {
                    sSyncing = true;
                    try {
                        if (typeChanged) {
                            sField.setSingleLine(false);
                            sField.setInputType(type);
                            sInputType = type;
                        }
                        sField.setText(seed);
                    } finally {
                        sSyncing = false;
                    }
                }
                int length = sField.getText() == null ? 0 : sField.getText().length();
                int at = cursor < 0 || cursor > length ? length : cursor;
                sField.setSelection(at);
                if (!sField.isFocused()) {
                    sField.requestFocus();
                }
                final boolean needRestart = typeChanged || replaced;
                sField.post(() -> raiseIme(needRestart, 0));
            } catch (Throwable t) {
                Log.e(TAG, "showMultiline failed", t);
            } finally {
                onHostSynced(generation);
            }
        });
    }

    /** Read the system clipboard on the UI thread and hand the text to Rust. */
    public static void requestClipboard() {
        ui(() -> {
            String value = "";
            try {
                if (sActivity != null) {
                    android.content.ClipboardManager manager =
                            (android.content.ClipboardManager) sActivity.getSystemService(
                                    Activity.CLIPBOARD_SERVICE);
                    if (manager != null && manager.hasPrimaryClip()) {
                        android.content.ClipData clip = manager.getPrimaryClip();
                        if (clip != null && clip.getItemCount() > 0) {
                            CharSequence text = clip.getItemAt(0).coerceToText(sActivity);
                            value = text == null ? "" : text.toString();
                        }
                    }
                }
            } catch (Throwable t) {
                Log.e(TAG, "requestClipboard failed", t);
            }
            onClipboard(value);
        });
    }

    /**
     * 把应用内生成的电子单 PNG 通过系统分享面板发给其他应用。
     * 文件位于应用私有 files 目录，经 {@link ShareProvider} 以 content://
     * 授权临时读取，避免 targetSdk 36 下 file:// 触发 FileUriExposedException。
     */
    public static void shareImage(String path) {
        ui(() -> {
            if (sActivity == null || path == null || path.isEmpty()) {
                return;
            }
            try {
                java.io.File base = sActivity.getFilesDir();
                java.io.File file = new java.io.File(path);
                String basePath = base.getCanonicalPath();
                String full = file.getCanonicalPath();
                if (!full.startsWith(basePath) || !file.isFile()) {
                    Log.e(TAG, "shareImage: file outside app files dir: " + path);
                    return;
                }
                String rel = full.substring(basePath.length());
                android.net.Uri uri = android.net.Uri.parse(
                        "content://com.sanbiao.lite.share" + rel);
                Intent send = new Intent(Intent.ACTION_SEND);
                send.setType("image/png");
                send.putExtra(Intent.EXTRA_STREAM, uri);
                send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                Intent chooser = Intent.createChooser(send, null);
                chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                chooser.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                sActivity.startActivity(chooser);
            } catch (Throwable t) {
                Log.e(TAG, "shareImage failed", t);
            }
        });
    }

    /** Called from the redeem page / new-order page: open the camera scanner. */
    public static void startScanner(String lang, String mode) {
        sPendingLang = lang == null ? "" : lang;
        sPendingMode = mode == null ? "" : mode;
        ui(() -> {
            if (sActivity == null) {
                return;
            }
            if (sActivity.checkSelfPermission(android.Manifest.permission.CAMERA)
                    != android.content.pm.PackageManager.PERMISSION_GRANTED) {
                sActivity.requestPermissions(
                        new String[]{android.Manifest.permission.CAMERA}, REQ_CAMERA);
            } else {
                launchScanner(sPendingLang, sPendingMode);
            }
        });
    }

    private static void launchScanner(String lang, String mode) {
        ui(() -> {
            if (sActivity == null) {
                return;
            }
            try {
                Intent intent = new Intent(sActivity, ScannerActivity.class);
                intent.putExtra("lang", lang == null ? "" : lang);
                intent.putExtra("mode", mode == null ? "" : mode);
                sActivity.startActivity(intent);
            } catch (Throwable t) {
                Log.e(TAG, "startScanner failed", t);
                android.widget.Toast.makeText(sActivity, "无法打开摄像头", android.widget.Toast.LENGTH_SHORT).show();
            }
        });
    }

    @Override
    public void onRequestPermissionsResult(int requestCode, String[] permissions, int[] grantResults) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults);
        Printer.onPermissionResult(requestCode, grantResults);
        if (requestCode == REQ_CAMERA) {
            if (grantResults.length > 0 && grantResults[0] == android.content.pm.PackageManager.PERMISSION_GRANTED) {
                launchScanner(sPendingLang, sPendingMode);
            } else {
                android.widget.Toast.makeText(this, "需要相机权限才能扫码", android.widget.Toast.LENGTH_SHORT).show();
            }
        }
    }

    /** ScannerActivity hands the decoded QR text back to Rust. */
    public static void scanResult(String text) {
        onScanResult(text == null ? "" : text);
    }

    // ── 蓝牙打印机桥（Rust JNI 入口，统一转发给 Printer） ──────────────

    public static void listPrinters() {
        Printer.listDevices();
    }

    public static void connectPrinter(String address) {
        Printer.connect(address);
    }

    public static void disconnectPrinter() {
        Printer.disconnect();
    }

    public static void printBytes(byte[] data) {
        Printer.printBytes(data);
    }

    public static void openBluetoothSettings() {
        Printer.openSettings();
    }

    /** 用系统浏览器打开链接（App 内更新弹窗跳转 APK 下载地址）。 */
    public static void openUrl(String url) {
        if (url == null || url.isEmpty()) return;
        final Activity activity = sActivity;
        if (activity == null) return;
        activity.runOnUiThread(() -> {
            try {
                Intent intent = new Intent(Intent.ACTION_VIEW, android.net.Uri.parse(url));
                intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                activity.startActivity(intent);
            } catch (Throwable t) {
                Log.e("SanbiaoIme", "openUrl failed", t);
                android.widget.Toast.makeText(activity, "无法打开浏览器", android.widget.Toast.LENGTH_SHORT).show();
            }
        });
    }

    /**
     * 安装应用内下载并通过 SHA-256 校验的更新包。文件位于应用私有 files 目录，
     * 经 {@link ShareProvider} 以 content:// 授权临时读取（Android 7+ 禁止 file://）。
     * 没有「安装未知应用」权限时先跳到系统设置页，用户允许后再点一次更新即可。
     */
    public static void installApk(String path) {
        ui(() -> {
            if (sActivity == null || path == null || path.isEmpty()) {
                return;
            }
            try {
                java.io.File base = sActivity.getFilesDir();
                java.io.File file = new java.io.File(path);
                String basePath = base.getCanonicalPath();
                String full = file.getCanonicalPath();
                if (!full.startsWith(basePath + java.io.File.separator) || !file.isFile()) {
                    Log.e(TAG, "installApk: file outside app files dir: " + path);
                    return;
                }
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O
                        && !sActivity.getPackageManager().canRequestPackageInstalls()) {
                    android.widget.Toast.makeText(
                            sActivity,
                            "请在系统设置里允许「三标捞多D」安装未知应用",
                            android.widget.Toast.LENGTH_LONG).show();
                    Intent settings = new Intent(
                            android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                            android.net.Uri.parse("package:" + sActivity.getPackageName()));
                    settings.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                    sActivity.startActivity(settings);
                    return;
                }
                String rel = full.substring(basePath.length());
                android.net.Uri uri = android.net.Uri.parse(
                        "content://com.sanbiao.lite.share" + rel);
                Intent install = new Intent(Intent.ACTION_VIEW);
                install.setDataAndType(uri, "application/vnd.android.package-archive");
                install.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                install.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                sActivity.startActivity(install);
            } catch (Throwable t) {
                Log.e(TAG, "installApk failed", t);
                android.widget.Toast.makeText(
                        sActivity, "无法打开安装器", android.widget.Toast.LENGTH_SHORT).show();
            }
        });
    }

    /**
     * 把应用私有 files 目录里的文件（数据备份 JSON 等）经系统分享面板发出去，
     * 用户可以保存到网盘、发给自己或存到文件管理器。同样走 {@link ShareProvider}。
     */
    public static void shareFile(String path) {
        ui(() -> {
            if (sActivity == null || path == null || path.isEmpty()) {
                return;
            }
            try {
                java.io.File base = sActivity.getFilesDir();
                java.io.File file = new java.io.File(path);
                String basePath = base.getCanonicalPath();
                String full = file.getCanonicalPath();
                if (!full.startsWith(basePath + java.io.File.separator) || !file.isFile()) {
                    Log.e(TAG, "shareFile: file outside app files dir: " + path);
                    return;
                }
                String rel = full.substring(basePath.length());
                android.net.Uri uri = android.net.Uri.parse(
                        "content://com.sanbiao.lite.share" + rel);
                String type = full.endsWith(".json") ? "application/json" : "application/octet-stream";
                Intent send = new Intent(Intent.ACTION_SEND);
                send.setType(type);
                send.putExtra(Intent.EXTRA_STREAM, uri);
                send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                Intent chooser = Intent.createChooser(send, null);
                chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                chooser.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                sActivity.startActivity(chooser);
            } catch (Throwable t) {
                Log.e(TAG, "shareFile failed", t);
            }
        });
    }

    /** Printer hands bridge events back to Rust. */
    public static void printerEvent(String event) {
        onPrinterEvent(event == null ? "" : event);
    }
}
