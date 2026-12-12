package com.sanbiao.lite;

import android.app.Activity;
import android.app.NativeActivity;
import android.os.Build;
import android.os.Looper;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.util.Log;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.inputmethod.EditorInfo;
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

    private static native void onImeHeight(float height);

    private static EditText sField;

    private static Activity sActivity;

    /** Guard so seeding the host from Rust does not bounce straight back. */
    private static boolean sSyncing;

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

    private static void emit() {
        if (sSyncing || sField == null) {
            return;
        }
        Editable editable = sField.getText();
        String value = editable == null ? "" : editable.toString();
        // The fields are single line: an IME "enter" arrives as a newline, which
        // means "submit", not "insert". Strip it and tell Rust.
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
            onEnter();
        }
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
        onImeHeight(logical);
    }

    private static void ensureField() {
        if (sField != null || sActivity == null) {
            return;
        }
        EditText field = new EditText(sActivity);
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
            if (keyCode == KeyEvent.KEYCODE_ENTER && event.getAction() == KeyEvent.ACTION_DOWN) {
                        onEnter();
                return true;
            }
            return false;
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

    /** Seed the host with what Rust currently shows, then raise the keyboard. */
    public static void show(final String text, final int cursor) {
        ui(() -> {
            try {
                ensureField();
                sSyncing = true;
                sField.setText(text == null ? "" : text);
                int length = sField.getText() == null ? 0 : sField.getText().length();
                int at = cursor < 0 || cursor > length ? length : cursor;
                sField.setSelection(at);
                sSyncing = false;
                sField.requestFocus();
                InputMethodManager manager =
                        (InputMethodManager) sActivity.getSystemService(Activity.INPUT_METHOD_SERVICE);
                if (manager != null) {
                    manager.showSoftInput(sField, 0);
                    manager.restartInput(sField);
                }
            } catch (Throwable t) {
                Log.e(TAG, "show failed", t);
            }
        });
    }

    /** No Rust text field is focused any more: lower the keyboard. */
    public static void hide() {
        ui(() -> {
            try {
                if (sField == null) {
                    return;
                }
                InputMethodManager manager =
                        (InputMethodManager) sActivity.getSystemService(Activity.INPUT_METHOD_SERVICE);
                if (manager != null) {
                    manager.hideSoftInputFromWindow(sField.getWindowToken(), 0);
                }
                sField.clearFocus();
                View view = sField;
                sSyncing = true;
                ((EditText) view).setText("");
                sSyncing = false;
                    } catch (Throwable t) {
                Log.e(TAG, "hide failed", t);
            }
        });
    }
}
