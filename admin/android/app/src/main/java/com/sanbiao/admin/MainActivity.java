package com.sanbiao.admin;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.net.http.SslError;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.text.InputType;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.inputmethod.EditorInfo;
import android.webkit.CookieManager;
import android.webkit.JsPromptResult;
import android.webkit.JsResult;
import android.webkit.SslErrorHandler;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.NetworkInterface;
import java.net.Socket;
import java.net.URL;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * 后台管理系统的安卓外壳。
 *
 * 后台是跑在电脑 / 服务器上的 Node 服务，这里只负责用 WebView 打开它，
 * 另外提供「自动发现局域网后台」和「连不上时换地址」两件事。
 */
public class MainActivity extends Activity {

    private static final String PREFS = "sb_admin";
    private static final String KEY_BASE = "base_url";
    private static final String DEFAULT_BASE = "https://admin.sanbiaolaoduo.com";
    private static final int DEFAULT_PORT = 8788;

    private static final int C_BG = 0xFFF3F4F6;
    private static final int C_CARD = 0xFFFFFFFF;
    private static final int C_INK = 0xFF111827;
    private static final int C_MUTED = 0xFF6B7280;
    private static final int C_LINE = 0xFFE5E7EB;
    private static final int C_DARK = 0xFF1F2937;
    private static final int C_ACCENT = 0xFF2563EB;
    private static final int C_DANGER = 0xFFDC2626;
    private static final int C_OK = 0xFF059669;

    private SharedPreferences prefs;
    private final Handler ui = new Handler(Looper.getMainLooper());

    private FrameLayout root;
    private WebView web;
    private ProgressBar bar;
    private View setupHolder;
    private EditText input;
    private TextView status;
    private TextView scanBtn;
    private LinearLayout errorBar;
    private TextView errorText;

    private ExecutorService pool;
    private long lastBackAt = 0L;

    /* ───────────────────────────── 生命周期 ───────────────────────────── */

    @Override
    protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        prefs = getSharedPreferences(PREFS, MODE_PRIVATE);

        Window w = getWindow();
        w.setStatusBarColor(C_DARK);
        w.setNavigationBarColor(C_DARK);

        buildUi();

        String base = prefs.getString(KEY_BASE, "");
        if (base == null || base.length() == 0) base = DEFAULT_BASE;
        open(base);
    }

    @Override
    protected void onDestroy() {
        if (pool != null) {
            pool.shutdownNow();
            pool = null;
        }
        if (web != null) {
            web.destroy();
        }
        super.onDestroy();
    }

    /* ───────────────────────────── 界面骨架 ───────────────────────────── */

    private void buildUi() {
        root = new FrameLayout(this);
        root.setBackgroundColor(C_BG);

        root.addView(buildWeb());
        root.addView(buildProgress());
        root.addView(buildErrorBar());
        root.addView(buildSetup());

        setContentView(root);
    }

    private View buildWeb() {
        web = new WebView(this);
        web.setLayoutParams(fill());
        web.setBackgroundColor(C_BG);
        web.setVisibility(View.GONE);

        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setDatabaseEnabled(true);
        s.setUseWideViewPort(true);
        s.setLoadWithOverviewMode(false);
        s.setBuiltInZoomControls(true);
        s.setDisplayZoomControls(false);
        s.setSupportZoom(true);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_ALWAYS_ALLOW);
        s.setCacheMode(WebSettings.LOAD_DEFAULT);
        s.setUserAgentString(s.getUserAgentString() + " SanbiaoAdmin/0.2.0");

        CookieManager cm = CookieManager.getInstance();
        cm.setAcceptCookie(true);
        cm.setAcceptThirdPartyCookies(web, true);

        WebView.setWebContentsDebuggingEnabled(true);

        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest req) {
                Uri u = req.getUrl();
                if (u == null) return false;
                String host = baseHost();
                if (host != null && host.equalsIgnoreCase(u.getHost())) return false;
                // 站外链接交给系统浏览器，别把后台的壳导航走。
                try {
                    startActivity(new Intent(Intent.ACTION_VIEW, u));
                } catch (Exception ignored) {
                }
                return true;
            }

            @Override
            public void onPageFinished(WebView v, String url) {
                hideError();
            }

            @Override
            public void onReceivedError(WebView v, WebResourceRequest req, WebResourceError err) {
                if (req != null && req.isForMainFrame()) {
                    showError("连不上 " + baseHost() + "，请检查手机网络后重试。");
                }
            }

            @Override
            public void onReceivedSslError(WebView v, final SslErrorHandler handler, SslError error) {
                new AlertDialog.Builder(MainActivity.this)
                        .setTitle("证书不受信任")
                        .setMessage("服务器证书校验失败，继续访问可能有被截获的风险。\n\n确认这是你自己的服务器？")
                        .setPositiveButton("继续", (d, i) -> handler.proceed())
                        .setNegativeButton("取消", (d, i) -> handler.cancel())
                        .setOnCancelListener(d -> handler.cancel())
                        .show();
            }
        });

        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public void onProgressChanged(WebView v, int p) {
                if (bar == null) return;
                bar.setProgress(p);
                bar.setVisibility(p >= 100 ? View.GONE : View.VISIBLE);
            }

            @Override
            public boolean onJsAlert(WebView v, String url, String msg, final JsResult r) {
                new AlertDialog.Builder(MainActivity.this)
                        .setMessage(msg)
                        .setPositiveButton("好", (d, i) -> r.confirm())
                        .setOnCancelListener(d -> r.cancel())
                        .show();
                return true;
            }

            @Override
            public boolean onJsConfirm(WebView v, String url, String msg, final JsResult r) {
                new AlertDialog.Builder(MainActivity.this)
                        .setMessage(msg)
                        .setPositiveButton("确定", (d, i) -> r.confirm())
                        .setNegativeButton("取消", (d, i) -> r.cancel())
                        .setOnCancelListener(d -> r.cancel())
                        .show();
                return true;
            }

            @Override
            public boolean onJsPrompt(WebView v, String url, String msg, String def,
                                      final JsPromptResult r) {
                final EditText et = new EditText(MainActivity.this);
                et.setText(def == null ? "" : def);
                et.setPadding(dp(20), dp(10), dp(20), dp(10));
                new AlertDialog.Builder(MainActivity.this)
                        .setMessage(msg)
                        .setView(et)
                        .setPositiveButton("确定", (d, i) -> r.confirm(et.getText().toString()))
                        .setNegativeButton("取消", (d, i) -> r.cancel())
                        .setOnCancelListener(d -> r.cancel())
                        .show();
                return true;
            }
        });

        return web;
    }

    private View buildProgress() {
        bar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        bar.setMax(100);
        bar.setProgress(0);
        bar.setVisibility(View.GONE);
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(3));
        lp.gravity = Gravity.TOP;
        bar.setLayoutParams(lp);
        return bar;
    }

    private View buildErrorBar() {
        errorBar = new LinearLayout(this);
        errorBar.setOrientation(LinearLayout.HORIZONTAL);
        errorBar.setGravity(Gravity.CENTER_VERTICAL);
        errorBar.setBackgroundColor(C_DANGER);
        errorBar.setPadding(dp(14), dp(10), dp(10), dp(10));
        errorBar.setVisibility(View.GONE);

        errorText = new TextView(this);
        errorText.setTextColor(Color.WHITE);
        errorText.setTextSize(12.5f);
        errorText.setLineSpacing(0f, 1.2f);
        errorText.setLayoutParams(new LinearLayout.LayoutParams(0,
                ViewGroup.LayoutParams.WRAP_CONTENT, 1f));
        errorBar.addView(errorText);

        errorBar.addView(chip("重试", () -> {
            hideError();
            String base = prefs.getString(KEY_BASE, "");
            if (base != null && base.length() > 0) web.loadUrl(base);
        }));
        errorBar.addView(chip("换地址", this::showSetup));

        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.gravity = Gravity.BOTTOM;
        errorBar.setLayoutParams(lp);
        return errorBar;
    }

    /* ───────────────────────────── 配置页 ───────────────────────────── */

    private View buildSetup() {
        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(C_BG);
        scroll.setLayoutParams(fill());
        scroll.setFillViewport(true);
        scroll.setVisibility(View.GONE);

        LinearLayout col = new LinearLayout(this);
        col.setOrientation(LinearLayout.VERTICAL);
        col.setGravity(Gravity.CENTER_HORIZONTAL);
        col.setPadding(dp(24), dp(40), dp(24), dp(32));
        scroll.addView(col, new ScrollView.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));

        ImageView logo = new ImageView(this);
        logo.setImageResource(R.drawable.ic_launcher);
        LinearLayout.LayoutParams llp = new LinearLayout.LayoutParams(dp(64), dp(64));
        llp.topMargin = dp(16);
        logo.setLayoutParams(llp);
        col.addView(logo);

        TextView title = new TextView(this);
        title.setText("三标捞多D · 后台");
        title.setTextColor(C_INK);
        title.setTextSize(19f);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams tlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        tlp.topMargin = dp(14);
        title.setLayoutParams(tlp);
        col.addView(title);

        TextView sub = new TextView(this);
        sub.setText("管理会员账号、有效期与权限");
        sub.setTextColor(C_MUTED);
        sub.setTextSize(13f);
        sub.setGravity(Gravity.CENTER);
        LinearLayout.LayoutParams slp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        slp.topMargin = dp(6);
        sub.setLayoutParams(slp);
        col.addView(sub);

        // 卡片
        LinearLayout card = new LinearLayout(this);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(roundRect(C_CARD, 14, C_LINE, 1));
        card.setPadding(dp(18), dp(18), dp(18), dp(18));
        LinearLayout.LayoutParams clp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        clp.topMargin = dp(26);
        card.setLayoutParams(clp);
        col.addView(card);

        TextView label = new TextView(this);
        label.setText("后台地址");
        label.setTextColor(C_INK);
        label.setTextSize(12.5f);
        label.setTypeface(Typeface.DEFAULT_BOLD);
        card.addView(label);

        input = new EditText(this);
        input.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        input.setSingleLine(true);
        input.setHint(DEFAULT_BASE);
        input.setTextSize(15f);
        input.setTextColor(C_INK);
        input.setHintTextColor(0xFF9CA3AF);
        input.setBackground(roundRect(0xFFF9FAFB, 10, C_LINE, 1));
        input.setPadding(dp(14), dp(12), dp(14), dp(12));
        LinearLayout.LayoutParams ilp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        ilp.topMargin = dp(8);
        input.setLayoutParams(ilp);
        input.setImeOptions(EditorInfo.IME_ACTION_GO);
        input.setOnEditorActionListener((v, actionId, ev) -> {
            if (actionId == EditorInfo.IME_ACTION_GO) {
                connect();
                return true;
            }
            return false;
        });
        card.addView(input);

        String saved = prefs.getString(KEY_BASE, "");
        if (saved != null && saved.length() > 0) input.setText(saved);

        TextView go = button("连接后台", C_ACCENT, Color.WHITE);
        LinearLayout.LayoutParams glp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(46));
        glp.topMargin = dp(14);
        go.setLayoutParams(glp);
        go.setOnClickListener(v -> connect());
        card.addView(go);

        scanBtn = button("自动查找局域网后台", 0xFFF3F4F6, C_INK);
        LinearLayout.LayoutParams blp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, dp(44));
        blp.topMargin = dp(10);
        scanBtn.setLayoutParams(blp);
        scanBtn.setOnClickListener(v -> startScan());
        card.addView(scanBtn);

        status = new TextView(this);
        status.setTextColor(C_MUTED);
        status.setTextSize(12f);
        status.setLineSpacing(0f, 1.35f);
        LinearLayout.LayoutParams stlp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        stlp.topMargin = dp(12);
        status.setLayoutParams(stlp);
        status.setText("默认连接线上后台 " + DEFAULT_BASE + "，也可改成局域网地址。");
        card.addView(status);

        TextView clear = new TextView(this);
        clear.setText("清除登录状态");
        clear.setTextColor(C_MUTED);
        clear.setTextSize(12.5f);
        clear.setGravity(Gravity.CENTER);
        clear.setPadding(dp(12), dp(14), dp(12), dp(4));
        LinearLayout.LayoutParams cclp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        cclp.topMargin = dp(6);
        clear.setLayoutParams(cclp);
        clear.setOnClickListener(v -> {
            CookieManager.getInstance().removeAllCookies(null);
            CookieManager.getInstance().flush();
            toast("已清除登录状态");
        });
        col.addView(clear);

        FrameLayout wrapper = new FrameLayout(this);
        wrapper.setLayoutParams(fill());
        wrapper.addView(scroll);
        setupHolder = wrapper;
        return wrapper;
    }

    private void showSetup() {
        if (setupHolder != null) setupHolder.setVisibility(View.VISIBLE);
        web.setVisibility(View.GONE);
        hideError();
        String saved = prefs.getString(KEY_BASE, "");
        if (saved != null && input != null && input.getText().length() == 0) input.setText(saved);
    }

    private void connect() {
        String raw = input.getText().toString();
        String base = normalize(raw);
        if (base.isEmpty()) {
            setStatus("请先填写后台地址", C_DANGER);
            return;
        }
        setStatus("正在连接 " + base + " …", C_MUTED);
        open(base);
    }

    private void open(String base) {
        if (setupHolder != null) setupHolder.setVisibility(View.GONE);
        web.setVisibility(View.VISIBLE);
        prefs.edit().putString(KEY_BASE, base).apply();
        if (input != null && input.getText().length() == 0) input.setText(base);
        web.loadUrl(base);
    }

    /* ───────────────────────────── 局域网发现 ───────────────────────────── */

    private void startScan() {
        final String local = localIpv4();
        if (local == null) {
            setStatus("没检测到 WiFi 地址。请先把手机连上和电脑相同的 WiFi。", C_DANGER);
            return;
        }
        final String prefix = local.substring(0, local.lastIndexOf('.') + 1);
        scanBtn.setEnabled(false);
        setStatus("正在扫描 " + prefix + "1-254 的 " + DEFAULT_PORT + " 端口 …", C_MUTED);

        final List<String> hits = Collections.synchronizedList(new ArrayList<String>());
        final AtomicInteger left = new AtomicInteger(254);
        pool = Executors.newFixedThreadPool(32);

        for (int i = 1; i <= 254; i++) {
            final String host = prefix + i;
            pool.execute(() -> {
                try {
                    if (probe(host) && looksLikeAdmin(host)) hits.add(host);
                } catch (Throwable ignored) {
                } finally {
                    if (left.decrementAndGet() == 0) {
                        ui.post(() -> finishScan(hits));
                    }
                }
            });
        }
    }

    private boolean probe(String host) {
        Socket s = new Socket();
        try {
            s.connect(new InetSocketAddress(host, DEFAULT_PORT), 200);
            return true;
        } catch (Exception e) {
            return false;
        } finally {
            try {
                s.close();
            } catch (Exception ignored) {
            }
        }
    }

    private boolean looksLikeAdmin(String host) {
        HttpURLConnection c = null;
        try {
            URL u = new URL("http://" + host + ":" + DEFAULT_PORT + "/api/session");
            c = (HttpURLConnection) u.openConnection();
            c.setConnectTimeout(1500);
            c.setReadTimeout(1500);
            c.setRequestMethod("GET");
            if (c.getResponseCode() != 200) return false;
            InputStream in = c.getInputStream();
            byte[] buf = new byte[1024];
            int n = in.read(buf);
            in.close();
            String body = n > 0 ? new String(buf, 0, n, "UTF-8") : "";
            return body.contains("\"ok\"");
        } catch (Exception e) {
            return false;
        } finally {
            if (c != null) c.disconnect();
        }
    }

    private void finishScan(List<String> hits) {
        scanBtn.setEnabled(true);
        if (pool != null) {
            pool.shutdownNow();
            pool = null;
        }
        if (hits.isEmpty()) {
            setStatus("没找到后台。确认电脑上已运行 admin\\start.cmd，并且手机和电脑在同一个 WiFi，"
                    + "也可以直接把电脑 IP 手填上去。", C_DANGER);
            return;
        }
        if (hits.size() == 1) {
            String url = "http://" + hits.get(0) + ":" + DEFAULT_PORT;
            input.setText(url);
            setStatus("已找到 " + url, C_OK);
            open(url);
            return;
        }
        final String[] items = new String[hits.size()];
        for (int i = 0; i < hits.size(); i++) {
            items[i] = "http://" + hits.get(i) + ":" + DEFAULT_PORT;
        }
        new AlertDialog.Builder(this)
                .setTitle("找到 " + items.length + " 个，选一个")
                .setItems(items, (d, which) -> {
                    input.setText(items[which]);
                    open(items[which]);
                })
                .setNegativeButton("取消", null)
                .show();
    }

    private String localIpv4() {
        String fallback = null;
        try {
            Enumeration<NetworkInterface> ifs = NetworkInterface.getNetworkInterfaces();
            if (ifs == null) return null;
            while (ifs.hasMoreElements()) {
                NetworkInterface ni = ifs.nextElement();
                if (!ni.isUp() || ni.isLoopback()) continue;
                String name = ni.getName() == null ? "" : ni.getName().toLowerCase();
                boolean wifi = name.startsWith("wlan") || name.startsWith("ap")
                        || name.startsWith("eth") || name.startsWith("swlan");
                Enumeration<InetAddress> addrs = ni.getInetAddresses();
                while (addrs.hasMoreElements()) {
                    InetAddress a = addrs.nextElement();
                    if (!(a instanceof Inet4Address) || !a.isSiteLocalAddress()) continue;
                    String ip = a.getHostAddress();
                    if (ip == null || ip.startsWith("127.")) continue;
                    if (wifi) return ip;
                    if (fallback == null) fallback = ip;
                }
            }
        } catch (Exception ignored) {
        }
        return fallback;
    }

    /* ───────────────────────────── 小工具 ───────────────────────────── */

    private String normalize(String raw) {
        String s = raw == null ? "" : raw.trim();
        if (s.isEmpty()) return "";
        if (!s.startsWith("http://") && !s.startsWith("https://")) s = "http://" + s;
        while (s.endsWith("/")) s = s.substring(0, s.length() - 1);
        Uri u = Uri.parse(s);
        if (u.getHost() == null) return "";
        if (u.getPort() == -1 && s.startsWith("http://")) s = s + ":" + DEFAULT_PORT;
        return s;
    }

    private String baseHost() {
        String base = prefs.getString(KEY_BASE, "");
        if (base == null || base.isEmpty()) return null;
        Uri u = Uri.parse(base);
        String h = u.getHost();
        if (h == null) return base;
        return u.getPort() > 0 ? h + ":" + u.getPort() : h;
    }

    private void showError(String msg) {
        errorText.setText(msg);
        errorBar.setVisibility(View.VISIBLE);
    }

    private void hideError() {
        errorBar.setVisibility(View.GONE);
    }

    private void setStatus(String text, int color) {
        status.setTextColor(color);
        status.setText(text);
    }

    private void toast(String text) {
        Toast.makeText(this, text, Toast.LENGTH_SHORT).show();
    }

    private FrameLayout.LayoutParams fill() {
        return new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
    }

    private int dp(int v) {
        return Math.round(getResources().getDisplayMetrics().density * v);
    }

    private GradientDrawable roundRect(int color, int radiusDp, int strokeColor, int strokeDp) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(dp(radiusDp));
        if (strokeDp > 0) d.setStroke(dp(strokeDp), strokeColor);
        return d;
    }

    private TextView button(String text, int bg, int fg) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(14.5f);
        t.setTextColor(fg);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setGravity(Gravity.CENTER);
        t.setBackground(roundRect(bg, 10, 0, 0));
        t.setClickable(true);
        t.setFocusable(true);
        return t;
    }

    private TextView chip(String text, Runnable action) {
        TextView t = new TextView(this);
        t.setText(text);
        t.setTextSize(12.5f);
        t.setTextColor(Color.WHITE);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setGravity(Gravity.CENTER);
        GradientDrawable d = new GradientDrawable();
        d.setColor(0x33FFFFFF);
        d.setCornerRadius(dp(8));
        t.setBackground(d);
        t.setPadding(dp(10), dp(6), dp(10), dp(6));
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT);
        lp.leftMargin = dp(8);
        t.setLayoutParams(lp);
        t.setClickable(true);
        t.setOnClickListener(v -> action.run());
        return t;
    }

    /* ───────────────────────────── 返回键 ───────────────────────────── */

    @Override
    public boolean onKeyDown(int code, KeyEvent e) {
        if (code == KeyEvent.KEYCODE_BACK) {
            if (setupHolder != null && setupHolder.getVisibility() == View.VISIBLE) {
                finish();
                return true;
            }
            if (web != null && web.canGoBack()) {
                web.goBack();
                return true;
            }
            long now = System.currentTimeMillis();
            if (now - lastBackAt < 2000) {
                finish();
                return true;
            }
            lastBackAt = now;
            toast("再按一次退出");
            return true;
        }
        return super.onKeyDown(code, e);
    }
}
