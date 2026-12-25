package local.dol.launcher;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.database.Cursor;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.OpenableColumns;
import android.util.Base64;
import android.view.View;
import android.view.WindowInsets;
import android.webkit.*;
import android.widget.FrameLayout;
import android.widget.TextView;
import android.widget.Toast;
import org.json.JSONException;
import org.json.JSONObject;
import java.io.*;
import java.net.URI;
import java.net.URLConnection;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public final class MainActivity extends Activity {
    static { System.loadLibrary("dol_android"); }
    private native String initCore(String root);
    private native String requestCore(String op, String body);

    private static final String UI = "https://launcher.invalid/", INDEX = UI + "index.html";
    private static final long MAX_SAVE = 64L << 20, MAX_ZIP = 2L << 30;
    private static final int PICK = 11, EXPORT = 12, GAME_PICK = 13, GAME_SAVE = 14;
    // Snapshot callbacks always use the main queue, never the waiting native executor.
    private static final ExecutorService CORE = Executors.newSingleThreadExecutor();
    private final Handler main = new Handler(Looper.getMainLooper());
    private FrameLayout root;
    private WebView manager, game, snapshot;
    private Pending pending;
    private AlertDialog exitDialog;
    private boolean destroyed;
    private boolean coreReady;
    private static final String EVENTS = "health-v1";
    private static final ExecutorService HEALTH = Executors.newSingleThreadExecutor();

    // Serialized, bounded, application-private. No exception messages, URLs or player data.
    private void event(String code) {
        long time = System.currentTimeMillis();
        HEALTH.execute(() -> {
            android.content.SharedPreferences prefs = getSharedPreferences(EVENTS, MODE_PRIVATE);
            String[] lines = prefs.getString("events", "").split("\n");
            StringBuilder next = new StringBuilder();
            for (int i = Math.max(0, lines.length - 19); i < lines.length; ++i) {
                if (lines[i].matches("[0-9]{10,16} [a-z-]{1,40}")) next.append(lines[i]).append('\n');
            }
            prefs.edit().putString("events", next.append(time).append(' ').append(code).toString()).apply();
        });
    }

    private void diagnostics(long id) {
        android.content.pm.PackageInfo pkg = Build.VERSION.SDK_INT >= 26 ? WebView.getCurrentWebViewPackage() : null;
        String engine = pkg == null ? "unknown" : pkg.versionName;
        HEALTH.execute(() -> {
            StringBuilder report = new StringBuilder("Android API ").append(Build.VERSION.SDK_INT)
                    .append(" / WebView ").append(engine).append('\n');
            if (Build.VERSION.SDK_INT >= 30) {
                try {
                    android.app.ActivityManager am = getSystemService(android.app.ActivityManager.class);
                    for (android.app.ApplicationExitInfo exit : am.getHistoricalProcessExitReasons(null, 0, 5)) {
                        if (!getPackageName().equals(exit.getProcessName())) continue;
                        report.append(exit.getTimestamp()).append(" system-exit-").append(exit.getReason()).append('\n');
                        break;
                    }
                } catch (RuntimeException ignored) { /* Some vendors restrict history. */ }
            }
            report.append(getSharedPreferences(EVENTS, MODE_PRIVATE).getString("events", ""));
            main.post(() -> reply(id, "{\"ok\":true,\"data\":" + quote(report.toString()) + "}"));
        });
    }

    private void recovery(String text) {
        if (destroyed || isFinishing()) return;
        android.widget.Button retry = new android.widget.Button(this);
        retry.setText(text + "\n请更新系统 WebView。点此重新打开启动器。");
        retry.setOnClickListener(v -> {
            if (game == null && snapshot == null && pending == null) recreate();
            else toast("请等待文件操作完成");
        });
        root.addView(retry, 0);
    }


    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        root = new FrameLayout(this);
        if (Build.VERSION.SDK_INT >= 30) configureInsets();
        if (Build.VERSION.SDK_INT >= 33) registerBack();
        setContentView(root);
        TextView status = new TextView(this);
        status.setGravity(android.view.Gravity.CENTER);
        status.setText("正在启动…");
        root.addView(status);
        event("startup");
        main.postDelayed(() -> {
            if (!destroyed && !coreReady) {
                event("startup-slow");
                status.setText("初始化时间较长。若持续无响应，请重启设备。请勿卸载或清除数据。");
            }
        }, 15000);
        CORE.execute(() -> {
            String error;
            try { error = initCore(getFilesDir().getCanonicalPath()); }
            catch (Exception e) { error = message(e); }
            final String result = error;
            main.post(() -> {
                if (destroyed) return;
                coreReady = true;
                root.removeView(status);
                if (!"".equals(result)) { event("startup-error"); recovery("本地游戏库初始化失败，请检查可用空间。"); return; }
                try { openManager(); }
                catch (RuntimeException e) {
                    event("webview-error");
                    dispose(manager); manager = null;
                    recovery("无法打开系统 WebView。");
                }
            });
        });
    }

    private void openManager() {
        WebView.setWebContentsDebuggingEnabled(false);
        ServiceWorkerController.getInstance().getServiceWorkerWebSettings().setBlockNetworkLoads(true);
        manager = webView();
        manager.setWebViewClient(new AssetClient());
        manager.setWebChromeClient(new WebChromeClient(){
            @Override public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> cb, FileChooserParams params){
                if(v!=manager || !trusted() || game!=null || pending!=null || params.getMode()!=FileChooserParams.MODE_OPEN)return false;
                Pending p=new Pending(15,-1);p.upload=cb;startDocument(p,"png");return true;
            }
        });
        manager.addJavascriptInterface(new LauncherBridge(), "AndroidLauncher");
        root.addView(manager);
        manager.loadUrl(INDEX);
    }

    private void configureInsets() {
        getWindow().setDecorFitsSystemWindows(false);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            Insets safe = insets.getInsets(WindowInsets.Type.systemBars() |
                    WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            view.setPadding(safe.left, safe.top, safe.right, safe.bottom);
            return WindowInsets.CONSUMED;
        });
    }

    private void registerBack() {
        getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::handleBack);
    }

    private WebView webView() {
        WebView view = new WebView(this);
        view.setSaveEnabled(false);
        WebSettings s = view.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setAllowFileAccessFromFileURLs(false);
        s.setAllowUniversalAccessFromFileURLs(false);
        s.setGeolocationEnabled(false);
        s.setJavaScriptCanOpenWindowsAutomatically(false);
        s.setSupportMultipleWindows(true); // WebChromeClient denies new windows by default.
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        s.setCacheMode(WebSettings.LOAD_NO_CACHE);
        CookieManager.getInstance().setAcceptThirdPartyCookies(view, false);
        return view;
    }

    private static WebResourceResponse denied() {
        return new WebResourceResponse("text/plain", "UTF-8", 403, "Forbidden", null,
                new ByteArrayInputStream(new byte[0]));
    }

    // No HTTP fallback, even on missing assets. Android exposes the bridge to all
    // frames, so disallow frames, remote scripts, inline JS, forms and workers.
    // A renderer may host several views. Android calls us separately for each one.
    private class RecoveringClient extends WebViewClient {
        @Override public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            boolean wasGame = view == game;
            boolean wasManager = view == manager;
            boolean wasSnapshot = view == snapshot;
            if (!wasGame && !wasManager && !wasSnapshot) return true;
            String role = wasGame ? "game" : wasManager ? "manager" : "snapshot";
            event(role + (detail.didCrash() ? "-renderer-crash" : "-renderer-killed"));
            if (wasGame) {
                game = null;
                if (exitDialog != null) { exitDialog.dismiss(); exitDialog = null; }
            }
            if (wasManager) manager = null;
            if (wasSnapshot) snapshot = null;
            if (pending != null && ((wasGame && (pending.code == GAME_PICK || pending.code == GAME_SAVE))
                    || (wasManager && pending.code == 15))) {
                // Never call a file chooser callback on a dead renderer.
                Pending lost = pending;
                pending = null;
                if (lost.download != null) lost.download.close();
            }
            root.removeView(view);
            view.destroy();
            if (wasManager) recovery("启动器页面意外退出，存档未被清除。");
            if (wasSnapshot) toast("存档页面意外退出，请等待操作结束并核对存档。");
            if (wasGame) main.post(() -> {
                showManager();
                toast("游戏页面意外退出，未保存的进度可能丢失。请在设置中查看闪退排查。");
            });
            return true;
        }
    }

    private void showManager() {
        if (destroyed || manager == null || game != null) return;
        manager.setVisibility(View.VISIBLE);
        manager.requestFocus();
    }

    private final class AssetClient extends RecoveringClient {
        @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) { return true; }
        @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
            String url = r.getUrl().toString();
            if (!"GET".equals(r.getMethod()) || !url.startsWith(UI)) return denied();
            String path = url.substring(UI.length());
            if (r.isForMainFrame() ? !INDEX.equals(url) :
                    !path.matches("(?:[a-zA-Z0-9_-]+/)*[a-zA-Z0-9_.-]+\\.(js|css|png|jpg|jpeg|svg|webp|ico|woff2?|ttf)")) return denied();
            String mime = path.endsWith(".js") ? "text/javascript" :
                    path.endsWith(".css") ? "text/css" : path.endsWith(".html") ? "text/html" :
                    path.endsWith(".svg") ? "image/svg+xml" : URLConnection.guessContentTypeFromName(path);
            Map<String,String> headers = new HashMap<>();
            headers.put("Content-Security-Policy", "default-src 'none'; script-src 'self'; " +
                    "style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; " +
                    "base-uri 'none'; form-action 'none'; frame-ancestors 'none'; frame-src 'none'; worker-src 'none'");
            headers.put("X-Content-Type-Options", "nosniff");
            headers.put("Cache-Control", "no-store");
            try {
                return new WebResourceResponse(mime == null ? "application/octet-stream" : mime,
                        mime != null && mime.startsWith("text/") ? "UTF-8" : null,
                        200, "OK", headers, getAssets().open("ui/" + path));
            } catch (IOException e) { return denied(); }
        }
    }

    private static String origin(String url) {
        int port = URI.create(url).getPort();
        String base = "http://127.0.0.1:" + port + "/";
        if (port < 1024 || port > 65535 || !url.startsWith(base)) throw new IllegalArgumentException("无效的本地地址");
        return base;
    }

    private WebView localView(String url, boolean hidden) {
        String base = origin(url);
        WebView view = webView();
        view.setWebViewClient(new RecoveringClient() {
            @Override public void onReceivedError(WebView v, WebResourceRequest r, WebResourceError error) {
                if (v == game && r.isForMainFrame()) gameFailed(v);
            }
            @Override public void onReceivedHttpError(WebView v, WebResourceRequest r, WebResourceResponse response) {
                if (v == game && r.isForMainFrame()) gameFailed(v);
            }
            @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                String dest = r.getUrl().toString();
                return hidden ? !url.equals(dest) : !dest.startsWith(base);
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView v, WebResourceRequest r) {
                String dest = r.getUrl().toString();
                if (hidden) return dest.equals(url) || dest.equals(url + "/data") ? null : denied();
                return dest.startsWith(base) ? null : denied();
            }
        });
        return view;
    }

    public void showSnapshot(String url) {
        main.post(() -> {
            if (destroyed || game != null || url == null ||
                    !url.matches("http://127\\.0\\.0\\.1:[0-9]{4,5}/_snapshot/[a-zA-Z0-9_-]+")) return;
            try {
                dispose(snapshot); snapshot = null;
                snapshot = localView(url, true);
                snapshot.setAlpha(0);
                snapshot.setFocusable(false);
                snapshot.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
                root.addView(snapshot, 0, new FrameLayout.LayoutParams(1, 1));
                snapshot.loadUrl(url);
            } catch (RuntimeException e) {
                event("snapshot-error");
                dispose(snapshot); snapshot = null; // Rust reports timeout.
            }
        });
    }

    public void closeSnapshot() {
        main.post(() -> { dispose(snapshot); snapshot = null; });
    }

    private void gameFailed(WebView owner) {
        main.post(() -> {
            if (destroyed || game != owner || pending != null) return;
            event("game-load-error");
            if (exitDialog != null) exitDialog.dismiss();
            game = null;
            dispose(owner);
            showManager();
            toast("游戏入口加载失败，请检查游戏包是否完整。");
        });
    }

    private void launch(String url) {
        if (game != null || snapshot != null || pending != null || !origin(url).equals(url))
            throw new IllegalStateException("暂时无法打开游戏");
        game = localView(url, false);
        WebView owner = game;
        game.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback,
                                                        FileChooserParams params) {
                if (view != game || pending != null || params.getMode() != FileChooserParams.MODE_OPEN) return false;
                Pending p = new Pending(GAME_PICK, -1);
                p.upload = callback;
                startDocument(p, "save");
                return true;
            }
        });
        game.setDownloadListener((src, userAgent, disposition, mime, size) -> {
            if (game != owner || pending != null) return;
            if (size > MAX_SAVE || src == null || !(src.startsWith("blob:" + url)
                    || src.startsWith("data:") && src.length() < 2 * MAX_SAVE)) {
                toast("仅支持游戏生成的 .save 文件（最大 64 MiB）"); return;
            }
            Pending p = new Pending(GAME_SAVE, -1);
            p.download = new GameDownload(owner, src);
            startDocument(p, "save");
        });
        try {
            manager.setVisibility(View.GONE);
            root.addView(game);
            game.requestFocus();
            game.loadUrl(url);
            event("game-open");
        } catch (RuntimeException e) {
            game = null;
            dispose(owner);
            showManager();
            event("game-open-error");
            throw e;
        }
    }

    private boolean trusted() { return !destroyed && manager != null && INDEX.equals(manager.getUrl()); }

    private final class LauncherBridge {
        @JavascriptInterface public void postMessage(String json) {
            if (json == null || json.length() > 1024 * 1024) return;
            try {
                JSONObject request = new JSONObject(json);
                Object id = request.get("id");
                if (!(id instanceof Integer || id instanceof Long)) return;
                long number = ((Number) id).longValue();
                if (number < 0 || number > 9007199254740991L) return;
                main.post(() -> dispatch(number, request));
            } catch (JSONException ignored) { /* No safe correlation ID. */ }
        }
    }

    private static String quote(String value) {
        return JSONObject.quote(value).replace("\u2028", "\\u2028").replace("\u2029", "\\u2029");
    }
    private void reply(long id, String envelope) {
        if (trusted()) manager.evaluateJavascript("window.__androidReply(" + id + ",JSON.parse(" + quote(envelope) + "))", null);
    }
    private void fail(long id, String error) {
        if (id < 0) toast(error);
        else reply(id, "{\"ok\":false,\"error\":" + quote(error) + "}");
    }
    private void done(long id, String path) {
        reply(id, "{\"ok\":true,\"data\":" + (path == null ? "null" : "{\"path\":" + quote(path) + "}") + "}");
    }
    private static String message(Exception e) { return e.getMessage() == null ? "操作失败" : e.getMessage(); }
    private void toast(String message) {
        if (!destroyed) Toast.makeText(this, message, Toast.LENGTH_LONG).show();
    }

    private void dispatch(long id, JSONObject request) {
        if (!trusted()) return;
        try {
            String op = request.getString("op");
            JSONObject body = request.getJSONObject("body");
            // Only lightweight status queries should continue behind the game.
            if (game != null && !op.equals("task") && !op.equals("state")) throw new IOException("请先关闭游戏");
            switch (op) {
                case "diagnostics": diagnostics(id); return;
                case "scan": case "register": throw new IOException("不支持扫描或注册目录");
                case "network_test": throw new IOException("外部测速已暂停");
                case "policyCheck":
                    // A full probe must not block the serial task/installer queue.
                    if (!probing.compareAndSet(false, true)) throw new IOException("正在检查更新");
                    new Thread(() -> {
                        try { nativeRequest(id, op, "{}"); }
                        finally { probing.set(false); }
                    }, "dol-policy-check").start();
                    return;
                case "pick":
                    String kind = body.getString("kind");
                    if (!kind.equals("mod") && !kind.equals("zip") && !kind.equals("save") && !kind.equals("game"))
                        throw new IOException("不支持的文件选择类型");
                    startDocument(new Pending(PICK, id), kind);
                    return;
                case "openInstaller":
                    if (body.length() != 1 || !(body.opt("task") instanceof String) ||
                            !body.getString("task").matches("[0-9a-f]{32}")) throw new IOException("无效的 APK 下载任务");
                    CORE.execute(() -> nativeRequest(id, op, body.toString()));
                    return;
                case "openLink": throw new IOException("外部跳转已暂停");
                default: CORE.execute(() -> nativeRequest(id, op, body.toString()));
            }
        } catch (Exception e) { fail(id, message(e)); }
    }

    private static final java.util.concurrent.atomic.AtomicBoolean probing = new java.util.concurrent.atomic.AtomicBoolean();

    private void nativeRequest(long id, String op, String body) {
        try {
            String raw = requestCore(op, body);
            JSONObject result = new JSONObject(raw);
            if (result.getBoolean("ok") && op.equals("openInstaller")) {
                Intent installer = ApkProvider.prepareInstaller(this, new JSONObject(body).getString("task"),
                        result.getJSONObject("data"));
                main.post(() -> {
                    if (!trusted()) return;
                    if (game != null || pending != null || snapshot != null || !hasWindowFocus()) {
                        fail(id, "请回到启动器，在下载管理中重新打开安装器"); return;
                    }
                    try {
                        startActivity(installer);
                        done(id, null);
                    } catch (RuntimeException e) { fail(id, "无法打开系统安装器，请检查系统安装权限"); }
                });
                return;
            }
            if (result.getBoolean("ok") && op.equals("exportSave")) {
                File file = new File(result.getJSONObject("data").getString("path")).getCanonicalFile();
                if (!file.getPath().startsWith(getFilesDir().getCanonicalPath() + File.separator) ||
                        !file.isFile() || file.length() > MAX_SAVE || !file.getName().toLowerCase(Locale.ROOT).endsWith(".save"))
                    throw new IOException("存档路径或大小无效");
                Pending p = new Pending(EXPORT, id);
                p.file = file;
                main.post(() -> { if (trusted()) startDocument(p, "save"); });
                return;
            }
            main.post(() -> {
                if (!trusted()) return;
                try {
                    if (result.getBoolean("ok") && op.equals("launch")) launch(result.getJSONObject("data").getString("url"));
                    reply(id, raw);
                } catch (Exception e) { fail(id, message(e)); }
            });
        } catch (Exception e) { main.post(() -> fail(id, message(e))); }
    }

    private static final class Pending {
        final int code;
        final long id;
        String kind;
        File file;
        ValueCallback<Uri[]> upload;
        GameDownload download;
        Pending(int code, long id) { this.code = code; this.id = id; }
    }

    private void startDocument(Pending p, String kind) {
        if (pending != null) { fail(p.id, "请先完成当前文件选择"); return; }
        p.kind = kind;
        pending = p;
        boolean output = p.code == EXPORT || p.code == GAME_SAVE;
        Intent intent = new Intent(output ? Intent.ACTION_CREATE_DOCUMENT : Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE).setType(kind.equals("png")?"image/png":output ? "application/octet-stream" : "*/*");
        if (output) intent.putExtra(Intent.EXTRA_TITLE, "DoL.save");
        try { startActivityForResult(intent, p.code); }
        catch (RuntimeException e) { finishDocument(p, null, null, "无法打开系统文件选择器"); }
    }

    @Override protected void onActivityResult(int code, int result, Intent data) {
        super.onActivityResult(code, result, data);
        Pending p = pending;
        if (p == null || code != p.code) return;
        Uri uri = data == null ? null : data.getData();
        if (result != RESULT_OK || uri == null || !"content".equals(uri.getScheme())) {
            finishDocument(p, null, "", code == EXPORT ? "取消导出" : null);
            return;
        }
        if (code == GAME_SAVE) { p.download.write(p, uri); return; }
        CORE.execute(() -> {
            try {
                String path = transfer(p, uri);
                main.post(() -> finishDocument(p, uri, path, null));
            } catch (Exception e) { main.post(() -> finishDocument(p, null, null, message(e))); }
        });
    }

    private void finishDocument(Pending p, Uri uri, String path, String error) {
        if (pending != p) return;
        pending = null;
        if (p.download != null) p.download.close();
        if (p.upload != null) p.upload.onReceiveValue(uri == null ? null : new Uri[]{uri});
        if (error != null) fail(p.id, error);
        else if (p.id >= 0) done(p.id, path);
        else if (p.download != null && uri != null) toast("已导出 .save 存档");
    }

    private String transfer(Pending p, Uri uri) throws IOException {
        if (p.code == EXPORT) {
            try (InputStream in = new FileInputStream(p.file); OutputStream out = output(uri)) {
                copy(in, out, MAX_SAVE);
            }
            return null;
        }
        long limit = p.kind.equals("mod") ? (256L<<20) : p.kind.equals("png") ? (4L<<20) : p.kind.equals("save") ? MAX_SAVE : MAX_ZIP;
        String name;
        try (Cursor c = getContentResolver().query(uri, new String[]{OpenableColumns.DISPLAY_NAME,
                OpenableColumns.SIZE}, null, null, null)) {
            if (c == null || !c.moveToFirst()) throw new IOException("无法读取文件信息");
            name = c.getString(c.getColumnIndexOrThrow(OpenableColumns.DISPLAY_NAME));
            int column = c.getColumnIndex(OpenableColumns.SIZE);
            if (column >= 0 && !c.isNull(column) && c.getLong(column) > limit) throw tooLarge(limit);
        }
        String lower = name == null ? "" : name.toLowerCase(Locale.ROOT);
        if (p.kind.equals("game")) {
            if (!lower.endsWith(".zip") && !lower.endsWith(".apk")) throw new IOException("请选择 .apk 或 .zip 文件");
        } else if (p.kind.equals("mod")) {
             if (!lower.endsWith(".zip") && !lower.endsWith(".modpack")) throw new IOException("请选择 ZIP 或 MODPACK 文件");
         } else if (!lower.endsWith("." + p.kind)) throw new IOException("请选择 ." + p.kind + " 文件");
        if (p.code == GAME_PICK || p.code == 15) return null;
        name = name.replaceAll("[\\p{Cc}\\p{Cf}/\\\\:*?\"<>|]", "_").replaceFirst("^[. ]+", "_");
        if (name.getBytes("UTF-8").length > 240) throw new IOException("文件名过长");
        File parent = new File(getFilesDir().getCanonicalFile(), "imports");
        File folder = new File(parent, UUID.randomUUID().toString());
        if (!folder.getCanonicalFile().equals(folder) || !folder.mkdirs()) throw new IOException("无法创建导入目录");
        File target = new File(folder, name);
        try (InputStream in = getContentResolver().openInputStream(uri); OutputStream out = new FileOutputStream(target)) {
            if (in == null) throw new IOException("无法打开文件");
            copy(in, out, limit);
        } catch (Exception e) {
            target.delete(); folder.delete(); // Only our own incomplete UUID staging area.
            throw e;
        }
        return target.getAbsolutePath();
    }

    private OutputStream output(Uri uri) throws IOException {
        OutputStream out = getContentResolver().openOutputStream(uri, "wt");
        if (out == null) throw new IOException("无法创建存档");
        return out;
    }
    private static IOException tooLarge(long limit) { return new IOException("文件不能超过 " + (limit >> 20) + " MiB"); }
    private static void copy(InputStream in, OutputStream out, long limit) throws IOException {
        byte[] buf = new byte[65536];
        long total = 0;
        int n;
        while ((n = in.read(buf)) != -1) {
            if ((total += n) > limit) throw tooLarge(limit);
            out.write(buf, 0, n);
        }
        if (total == 0) throw new IOException("文件为空");
    }

    // Capture a transient blob before revocation. No Java interface in the game:
    // pull one bounded chunk at a time after SAF consent.
    private final class GameDownload {
        final WebView owner;
        final String key = "window.dol_" + UUID.randomUUID().toString().replace("-", "");
        OutputStream stream; // accessed only on CORE
        long total;
        int waits;
        GameDownload(WebView view, String url) {
            owner = view;
            owner.evaluateJavascript("(()=>{const s=" + key + "={v:null};let i=0;fetch(" + quote(url) + ")" +
                    ".then(r=>r.blob()).then(b=>{if(!b.size||b.size>67108864)throw Error();" +
                    "s.next=()=>{if(i>=b.size){s.v='end';return}const f=new FileReader();" +
                    "f.onload=()=>s.v=f.result.split(',')[1];f.onerror=()=>s.v='error';" +
                    "f.readAsDataURL(b.slice(i,i+49152));i+=49152};s.next()}).catch(()=>s.v='error')})()", null);
        }
        void write(Pending p, Uri uri) {
            if (pending != p || owner != game) return;
            owner.evaluateJavascript("(()=>{const s=" + key + ";if(!s)return 'error';const v=s.v;" +
                    "if(v&&v!=='end'&&v!=='error'){s.v=null;s.next()}return v})()", value -> {
                if (pending != p) return;
                if ("null".equals(value) && ++waits < 200) { main.postDelayed(() -> write(p, uri), 50); return; }
                waits = 0;
                CORE.execute(() -> {
                    try {
                        if ("\"end\"".equals(value) && total > 0) {
                            stream.close(); stream = null;
                            main.post(() -> finishDocument(p, uri, null, null));
                            return;
                        }
                        if (value == null || value.length() > 65538 || !value.matches("\"[A-Za-z0-9+/]+={0,2}\"")
                                || "\"error\"".equals(value) || "\"end\"".equals(value)) throw new IOException("读取游戏存档失败");
                        byte[] bytes = Base64.decode(value.substring(1, value.length() - 1), Base64.NO_WRAP);
                        if ((total += bytes.length) > MAX_SAVE) throw tooLarge(MAX_SAVE);
                        if (stream == null) stream = output(uri);
                        stream.write(bytes);
                        main.post(() -> write(p, uri));
                    } catch (Exception e) { main.post(() -> finishDocument(p, null, null, message(e))); }
                });
            });
        }
        void close() {
            if (game == owner) owner.evaluateJavascript("delete " + key, null);
            CORE.execute(() -> { if (stream != null) try { stream.close(); } catch (IOException ignored) {} });
        }
    }

    @Override public void onBackPressed() { handleBack(); }
    private void handleBack() {
        if (pending != null || snapshot != null) { toast("请等待存档或文件操作完成"); return; }
        if (game == null) { moveTaskToBack(true); return; }
        if (exitDialog != null && exitDialog.isShowing()) return;
        exitDialog = new AlertDialog.Builder(this).setTitle("关闭游戏？")
                .setMessage("未保存的进度会丢失。请先在游戏内存档。")
                .setNegativeButton("返回游戏", null).setPositiveButton("已存档，关闭", (d, which) -> {
                    if (pending != null) return;
                    dispose(game); game = null;
                    event("game-close");
                    showManager();
                }).show();
    }
    @Override public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (level == TRIM_MEMORY_RUNNING_CRITICAL || level >= TRIM_MEMORY_BACKGROUND)
            event(game == null ? "manager-memory-pressure" : "game-memory-pressure");
    }
    @Override protected void onPause() {
        if (game != null) game.onPause();
        if (manager != null) manager.onPause();
        super.onPause();
    }
    @Override protected void onResume() {
        super.onResume();
        if (manager != null) manager.onResume();
        if (game != null) game.onResume();
    }
    private void dispose(WebView view) {
        if (view == null) return;
        root.removeView(view);
        view.stopLoading();
        view.destroy();
    }
    @Override protected void onDestroy() {
        destroyed = true;
        if (exitDialog != null) exitDialog.dismiss();
        if (pending != null) finishDocument(pending, null, null, null);
        dispose(snapshot); snapshot = null;
        dispose(game); game = null;
        dispose(manager); manager = null;
        super.onDestroy();
    }
}
