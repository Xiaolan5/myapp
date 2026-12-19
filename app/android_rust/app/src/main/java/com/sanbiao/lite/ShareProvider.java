package com.sanbiao.lite;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;

/**
 * 最小化的文件共享 ContentProvider：只读暴露应用 files 目录下的文件，
 * 供系统分享面板（ACTION_SEND + EXTRA_STREAM）读取电子单 PNG。
 *
 * <p>项目没有引入 AndroidX，因此自己实现而不是用 FileProvider；权限上
 * 只允许读 files 目录内的文件，并拒绝路径穿越。
 */
public class ShareProvider extends ContentProvider {
    private static final String AUTHORITY = "com.sanbiao.lite.share";

    @Override
    public boolean onCreate() {
        return true;
    }

    private File resolve(Uri uri) throws FileNotFoundException {
        if (getContext() == null) {
            throw new FileNotFoundException("no context");
        }
        String rel = uri.getPath();
        if (rel == null) {
            throw new FileNotFoundException("empty path");
        }
        while (rel.startsWith("/")) {
            rel = rel.substring(1);
        }
        try {
            File base = getContext().getFilesDir();
            File file = new File(base, rel);
            String basePath = base.getCanonicalPath();
            String full = file.getCanonicalPath();
            if (!full.startsWith(basePath + File.separator)) {
                throw new FileNotFoundException("outside app files dir");
            }
            return file;
        } catch (java.io.IOException error) {
            throw new FileNotFoundException(error.toString());
        }
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        File file = resolve(uri);
        if (!file.isFile()) {
            throw new FileNotFoundException(uri.toString());
        }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public String getType(Uri uri) {
        String path = uri == null ? "" : uri.toString();
        if (path.endsWith(".png")) {
            return "image/png";
        }
        if (path.endsWith(".apk")) {
            return "application/vnd.android.package-archive";
        }
        if (path.endsWith(".json")) {
            return "application/json";
        }
        return "application/octet-stream";
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection,
                        String[] selectionArgs, String sortOrder) {
        try {
            File file = resolve(uri);
            String[] cols = projection == null
                    ? new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}
                    : projection;
            MatrixCursor cursor = new MatrixCursor(cols, 1);
            Object[] row = new Object[cols.length];
            for (int i = 0; i < cols.length; i++) {
                if (OpenableColumns.DISPLAY_NAME.equals(cols[i])) {
                    row[i] = file.getName();
                } else if (OpenableColumns.SIZE.equals(cols[i])) {
                    row[i] = file.length();
                } else {
                    row[i] = null;
                }
            }
            cursor.addRow(row);
            return cursor;
        } catch (FileNotFoundException error) {
            return null;
        }
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        return null;
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        return 0;
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        return 0;
    }
}
