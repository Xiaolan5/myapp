package com.sanbiao.lite;

import android.app.Activity;
import android.graphics.Color;
import android.hardware.Camera;
import android.os.Bundle;
import android.util.Log;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.Window;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.widget.TextView;
import android.widget.Toast;

import com.google.zxing.BarcodeFormat;
import com.google.zxing.BinaryBitmap;
import com.google.zxing.DecodeHintType;
import com.google.zxing.MultiFormatReader;
import com.google.zxing.NotFoundException;
import com.google.zxing.Result;
import com.google.zxing.PlanarYUVLuminanceSource;
import com.google.zxing.common.HybridBinarizer;

import java.util.Collections;
import java.util.EnumMap;
import java.util.Map;
import java.util.concurrent.atomic.AtomicBoolean;

/** Full-screen camera scanner for the redeem page. Pure ZXing core + the
 * platform camera API, so no extra Android library/GUI dependency is needed. */
public class ScannerActivity extends Activity implements SurfaceHolder.Callback, Camera.PreviewCallback {
    private static final String TAG = "SanbiaoScan";

    private Camera camera;
    private MultiFormatReader reader;
    private final AtomicBoolean found = new AtomicBoolean(false);

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        requestWindowFeature(Window.FEATURE_NO_TITLE);
        getWindow().setFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN,
                WindowManager.LayoutParams.FLAG_FULLSCREEN);

        SurfaceView surface = new SurfaceView(this);
        surface.getHolder().addCallback(this);
        FrameLayout root = new FrameLayout(this);
        root.addView(surface, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));

        TextView hint = new TextView(this);
        hint.setText("Scan order QR code");
        hint.setTextColor(Color.WHITE);
        hint.setBackgroundColor(Color.parseColor("#99000000"));
        hint.setTextSize(15f);
        hint.setPadding(24, 14, 24, 14);
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT);
        lp.topMargin = 90;
        lp.leftMargin = 40;
        root.addView(hint, lp);
        setContentView(root);

        Map<DecodeHintType, Object> hints = new EnumMap<>(DecodeHintType.class);
        hints.put(DecodeHintType.POSSIBLE_FORMATS, Collections.singletonList(BarcodeFormat.QR_CODE));
        hints.put(DecodeHintType.TRY_HARDER, Boolean.TRUE);
        reader = new MultiFormatReader();
        reader.setHints(hints);
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        try {
            camera = Camera.open();
            Camera.Parameters params = camera.getParameters();
            params.setPreviewFormat(android.graphics.ImageFormat.NV21);
            Camera.Size best = null;
            for (Camera.Size size : params.getSupportedPreviewSizes()) {
                if (size.width > 2000 || size.height > 2000) continue;
                if (best == null || size.width * size.height > best.width * best.height) {
                    best = size;
                }
            }
            if (best != null) {
                params.setPreviewSize(best.width, best.height);
            }
            camera.setParameters(params);
            camera.setDisplayOrientation(90);
            camera.setPreviewDisplay(holder);
            camera.setPreviewCallback(this);
            camera.startPreview();
        } catch (Throwable t) {
            Log.e(TAG, "camera open failed", t);
            Toast.makeText(this, "无法打开摄像头", Toast.LENGTH_SHORT).show();
            finish();
        }
    }

    @Override
    public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
        if (camera == null) return;
        camera.stopPreview();
        try {
            camera.setPreviewDisplay(holder);
            camera.startPreview();
        } catch (Throwable ignored) {
        }
    }

    @Override
    public void surfaceDestroyed(SurfaceHolder holder) {
        releaseCamera();
    }

    @Override
    public void onPreviewFrame(byte[] data, Camera cam) {
        if (found.get() || data == null || reader == null) return;
        try {
            Camera.Size size = cam.getParameters().getPreviewSize();
            com.google.zxing.Result result = reader.decodeWithState(
                    new BinaryBitmap(new HybridBinarizer(
                            new PlanarYUVLuminanceSource(data, size.width, size.height,
                                    0, 0, size.width, size.height, false))));
            if (found.compareAndSet(false, true)) {
                MainActivity.scanResult(result.getText());
                runOnUiThread(new Runnable() {
                    @Override public void run() { finish(); }
                });
            }
        } catch (NotFoundException e) {
            reader.reset();
        } catch (Throwable t) {
            Log.w(TAG, "decode failed", t);
            reader.reset();
        }
    }

    private void releaseCamera() {
        if (camera == null) return;
        try {
            camera.setPreviewCallback(null);
            camera.stopPreview();
            camera.release();
        } catch (Throwable ignored) {
        } finally {
            camera = null;
        }
    }

    @Override
    protected void onDestroy() {
        releaseCamera();
        super.onDestroy();
    }

    @Override
    public void onBackPressed() {
        finish();
    }
}
