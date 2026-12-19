package local.dol.launcher;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.pm.Signature;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Build;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import org.json.JSONObject;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.security.MessageDigest;
import java.util.UUID;

/** Non-exported; Android grants the selected system activity temporary read access to one URI. */
public final class ApkProvider extends ContentProvider {
    private static final String AUTHORITY = "local.dol.launcher.apk";
    private static final String MIME = "application/vnd.android.package-archive";

    private static File download(Context context, String name) throws IOException {
        if (name == null || !name.matches("[0-9a-f]{32}\\.apk")) throw new IOException("APK 文件名无效");
        File dir = new File(context.getFilesDir().getCanonicalFile(), "apk-downloads");
        File file = new File(dir, name);
        if (!file.equals(file.getCanonicalFile()) || !file.isFile() || file.length() == 0)
            throw new IOException("APK 文件不存在或路径无效，请重新下载");
        return file;
    }

    private static String hex(byte[] bytes) {
        StringBuilder result = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) result.append(Character.forDigit((b & 255) >>> 4, 16)).append(Character.forDigit(b & 15, 16));
        return result.toString();
    }

    // Runs on CORE, not the UI thread. Never accept a path or URI from the WebView.
    @SuppressWarnings("deprecation")
    static Intent prepareInstaller(Context context, String task, JSONObject data) throws Exception {
        String packageName, pin;
        switch (data.getString("source")) {
            case "chs":
                packageName = "com.vrelnir.dol";
                pin = "ecb2985d662e4f72320e914526208a97b619e95cf0610ee3349199554c07d1cc";
                break;
            case "lyra":
                packageName = "com.vrelnir.dol.lyra";
                pin = "a00492d923d5b3b314b0ffe3e8ef29c333586cf7d52c063c6a7b84976f41d9d8";
                break;
            default: throw new IOException("仅支持独立安装 CHS 和 Lyra 的官方 APK");
        }
        File file = download(context, task + ".apk");
        if (!file.getAbsolutePath().equals(data.getString("path"))) throw new IOException("APK 路径与下载任务不符");
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        try (FileInputStream input = new FileInputStream(file)) {
            byte[] buffer = new byte[131072];
            int n;
            while ((n = input.read(buffer)) != -1) digest.update(buffer, 0, n);
        }
        if (!hex(digest.digest()).equalsIgnoreCase(data.getString("sha256")))
            throw new IOException("APK 文件摘要不匹配，请重新下载");

        PackageManager pm = context.getPackageManager();
        PackageInfo info = pm.getPackageArchiveInfo(file.getPath(), Build.VERSION.SDK_INT >= 28
                ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES);
        if (info == null) throw new IOException("无法解析 APK 或验证其签名");
        if (!packageName.equals(info.packageName)) throw new IOException("APK 包名与所选来源不符");
        Signature[] signers = Build.VERSION.SDK_INT >= 28
                ? (info.signingInfo == null ? null : info.signingInfo.getApkContentsSigners()) : info.signatures;
        if (signers == null || signers.length != 1 || !pin.equals(hex(digest.digest(signers[0].toByteArray()))))
            throw new IOException("APK 签名与所选来源的官方证书不符，已阻止安装");
        if (Build.VERSION.SDK_INT >= 26 && !pm.canRequestPackageInstalls())
            throw new IOException("请在系统设置 → 安装未知应用 → DoL Launcher 中手动允许此来源，再回到下载管理重新打开安装器");

        // Fresh URI per launch. The installer may query and open it several times while staging.
        Uri uri = new Uri.Builder().scheme("content").authority(AUTHORITY)
                .appendPath(UUID.randomUUID().toString().replace("-", "")).appendPath(file.getName()).build();
        Intent intent = new Intent(Intent.ACTION_VIEW).setDataAndType(uri, MIME)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        for (ResolveInfo handler : pm.queryIntentActivities(intent, PackageManager.MATCH_DEFAULT_ONLY | PackageManager.MATCH_SYSTEM_ONLY)) {
            if (handler.activityInfo != null && handler.activityInfo.exported)
                return intent.setClassName(handler.activityInfo.packageName, handler.activityInfo.name);
        }
        throw new IOException("未找到可用的系统 APK 安装器");
    }

    private static void checkUri(Uri uri) {
        if (!"content".equals(uri.getScheme()) || !AUTHORITY.equals(uri.getEncodedAuthority()) ||
                uri.getEncodedPath() == null || !uri.getEncodedPath().matches("/[0-9a-f]{32}/[0-9a-f]{32}\\.apk") ||
                uri.getEncodedQuery() != null || uri.getEncodedFragment() != null)
            throw new SecurityException("无效的 APK 授权地址");
    }

    @Override public boolean onCreate() { return true; }
    @Override public String getType(Uri uri) { checkUri(uri); return MIME; }

    private File grantedDownload(Uri uri) throws IOException {
        checkUri(uri);
        if (getContext().checkCallingUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                != PackageManager.PERMISSION_GRANTED) throw new SecurityException("未获此 APK 的临时读取授权");
        return download(getContext(), uri.getLastPathSegment());
    }

    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!"r".equals(mode)) throw new SecurityException("APK 仅允许只读访问");
        try {
            return ParcelFileDescriptor.open(grantedDownload(uri), ParcelFileDescriptor.MODE_READ_ONLY);
        } catch (IOException e) { throw new FileNotFoundException("无法读取下载的 APK"); }
    }

    @Override public Cursor query(Uri uri, String[] projection, String selection, String[] args, String sortOrder) {
        File file;
        try { file = grantedDownload(uri); }
        catch (IOException e) { return null; }
        if (projection == null) projection = new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        MatrixCursor cursor = new MatrixCursor(projection, 1);
        MatrixCursor.RowBuilder row = cursor.newRow();
        for (String column : projection) {
            if (OpenableColumns.DISPLAY_NAME.equals(column)) row.add(file.getName());
            else if (OpenableColumns.SIZE.equals(column)) row.add(file.length());
            else row.add(null);
        }
        return cursor;
    }

    @Override public Uri insert(Uri uri, ContentValues values) { throw new UnsupportedOperationException(); }
    @Override public int update(Uri uri, ContentValues values, String where, String[] args) { throw new UnsupportedOperationException(); }
    @Override public int delete(Uri uri, String where, String[] args) { throw new UnsupportedOperationException(); }
}
