package com.sanbiao.lite;

import android.app.Activity;
import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Path;
import android.hardware.Camera;
import android.os.Bundle;
import android.util.Log;
import android.view.Gravity;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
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

/** Full-screen camera scanner for the redeem page. Renders a blue cornered
 * viewfinder frame in the centre with a hint line below it (matching the
 * reference screenshot), decoding QR codes from the preview stream using pure
 * ZXing core — no extra Android GUI library is needed. */
public class ScannerActivity extends Activity implements SurfaceHolder.Callback, Camera.PreviewCallback {
    private static final String TAG = "SanbiaoScan";

    private Camera camera;
    private MultiFormatReader reader;
    private final AtomicBoolean found = new AtomicBoolean(false);
    private PreviewSurfaceView previewView;
    private int previewWidth;
    private int previewHeight;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        requestWindowFeature(Window.FEATURE_NO_TITLE);
        getWindow().setFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN,
                WindowManager.LayoutParams.FLAG_FULLSCREEN);

        String lang = getIntent().getStringExtra("lang");
        if (lang == null) lang = "";
        String mode = getIntent().getStringExtra("mode");
        final boolean restoreMode = "restore".equals(mode);
        final String hint = hintText(lang);

        // 先打开相机并确定预览分辨率，再按预览宽高比创建 SurfaceView：
        // 预览画面以「等比铺满 + 居中裁剪」的方式填满屏幕，不再被强行拉伸变形。
        try {
            openCamera();
        } catch (Throwable t) {
            Log.e(TAG, "camera open failed", t);
            releaseCamera();
            Toast.makeText(this, "无法打开摄像头", Toast.LENGTH_SHORT).show();
            finish();
            return;
        }

        previewView = new PreviewSurfaceView(this, previewWidth, previewHeight);
        previewView.getHolder().addCallback(this);
        FrameLayout root = new FrameLayout(this);
        root.addView(previewView, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT,
                Gravity.CENTER));

        // 中央取景框的自定义叠加层，盖在相机预览之上：兑奖页是蓝色直角四角，
        // 落单页恢复订单是参考图的橙红圆角四角。
        ScannerFrameView frame = new ScannerFrameView(this, restoreMode);
        root.addView(frame, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));

        if (!restoreMode) {
            // 引导文字：取景框下方居中，白字 + 半透明黑底（参考图一没有这行）。
            TextView hintView = new TextView(this);
            hintView.setText(hint);
            hintView.setTextColor(Color.WHITE);
            hintView.setBackgroundColor(Color.parseColor("#99000000"));
            hintView.setTextSize(15f);
            hintView.setPadding(24, 12, 24, 12);
            hintView.setGravity(Gravity.CENTER);
            FrameLayout.LayoutParams hintLp = new FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.WRAP_CONTENT, FrameLayout.LayoutParams.WRAP_CONTENT,
                    Gravity.BOTTOM | Gravity.CENTER_HORIZONTAL);
            hintLp.bottomMargin = dp(160);
            root.addView(hintView, hintLp);
        }
        setContentView(root);

        Map<DecodeHintType, Object> hints = new EnumMap<>(DecodeHintType.class);
        hints.put(DecodeHintType.POSSIBLE_FORMATS, Collections.singletonList(BarcodeFormat.QR_CODE));
        hints.put(DecodeHintType.TRY_HARDER, Boolean.TRUE);
        reader = new MultiFormatReader();
        reader.setHints(hints);
    }

    private static String hintText(String lang) {
        if ("es".equals(lang)) {
            return "Coloque el código QR dentro del marco";
        }
        if ("en".equals(lang)) {
            return "Place the QR code inside the frame";
        }
        return "将二维码放入框内，即可自动扫描";
    }

    private int dp(float value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    /** Blue cornered viewfinder overlay drawn on top of the camera preview. */
    private static class ScannerFrameView extends View {
        private final Paint cornerPaint;
        private final Paint maskPaint;
        private final boolean restoreMode;

        ScannerFrameView(Context context, boolean restoreMode) {
            super(context);
            this.restoreMode = restoreMode;
            cornerPaint = new Paint(Paint.ANTI_ALIAS_FLAG);
            cornerPaint.setStyle(Paint.Style.STROKE);
            cornerPaint.setStrokeCap(Paint.Cap.ROUND);
            cornerPaint.setStrokeJoin(Paint.Join.ROUND);
            if (restoreMode) {
                // 参考图一：珊瑚橙红圆角四角、线宽更粗。
                cornerPaint.setColor(Color.rgb(210, 86, 72));
                cornerPaint.setStrokeWidth(dp(context, 4.2f));
            } else {
                cornerPaint.setColor(Color.rgb(64, 150, 228)); // 蓝色四角
                cornerPaint.setStrokeWidth(dp(context, 4));
            }
            maskPaint = new Paint();
            maskPaint.setColor(Color.argb(40, 0, 0, 0)); // 取景框外围压暗
        }

        private static int dp(Context c, float v) {
            return Math.round(v * c.getResources().getDisplayMetrics().density);
        }

        @Override
        protected void onDraw(Canvas canvas) {
            super.onDraw(canvas);
            float w = getWidth();
            float h = getHeight();
            float size = Math.min(w, h) * (restoreMode ? 0.74f : 0.62f);
            float left = (w - size) / 2f;
            float top = restoreMode ? (h - size) / 2f : h * 0.22f;
            float right = left + size;
            float bottom = top + size;

            // 取景框四周压暗，突出中央扫描区域。
            canvas.drawRect(0, 0, w, top, maskPaint);
            canvas.drawRect(0, bottom, w, h, maskPaint);
            canvas.drawRect(0, top, left, bottom, maskPaint);
            canvas.drawRect(right, top, w, bottom, maskPaint);

            if (restoreMode) {
                // 参考图一：四个圆角 L 形角标（拐角用圆弧过渡）。
                float corner = size * 0.13f;
                float r = dp(getContext(), 7f);
                drawRoundedCorner(canvas, left, top, 1f, 1f, corner, r);
                drawRoundedCorner(canvas, right, top, -1f, 1f, corner, r);
                drawRoundedCorner(canvas, left, bottom, 1f, -1f, corner, r);
                drawRoundedCorner(canvas, right, bottom, -1f, -1f, corner, r);
                return;
            }
            float corner = size * 0.16f;
            float t = cornerPaint.getStrokeWidth();
            // 左上
            canvas.drawLine(left, top + corner, left, top + t, cornerPaint);
            canvas.drawLine(left, top, left + corner, top, cornerPaint);
            // 右上
            canvas.drawLine(right - corner, top, right - t, top, cornerPaint);
            canvas.drawLine(right, top, right, top + corner, cornerPaint);
            // 左下
            canvas.drawLine(left, bottom - corner, left, bottom - t, cornerPaint);
            canvas.drawLine(left, bottom, left + corner, bottom, cornerPaint);
            // 右下
            canvas.drawLine(right - corner, bottom, right - t, bottom, cornerPaint);
            canvas.drawLine(right, bottom - corner, right, bottom - t, cornerPaint);
        }

        /** 从角点 (x,y) 沿 dx/dy 方向画一条 L 形圆角角标。 */
        private void drawRoundedCorner(Canvas canvas, float x, float y,
                                       float dx, float dy, float len, float r) {
            Path path = new Path();
            path.moveTo(x + dx * len, y);
            path.lineTo(x + dx * r, y);
            path.quadTo(x, y, x, y + dy * r);
            path.lineTo(x, y + dy * len);
            canvas.drawPath(path, cornerPaint);
        }
    }

    /**
     * 预览用的 SurfaceView：按相机预览宽高比（竖屏下宽高互换）等比缩放，
     * 让预览以居中裁剪的方式铺满屏幕。旧实现把 SurfaceView 直接撑满全屏，
     * 相机把 4:3 / 16:9 的预览帧非等比拉伸到 20:9 的屏幕上，画面就被拉扁了。
     */
    private static class PreviewSurfaceView extends SurfaceView {
        private int previewWidth;
        private int previewHeight;

        PreviewSurfaceView(Context context, int previewWidth, int previewHeight) {
            super(context);
            this.previewWidth = previewWidth;
            this.previewHeight = previewHeight;
        }

        void setPreviewSize(int width, int height) {
            if (width <= 0 || height <= 0) return;
            if (width == previewWidth && height == previewHeight) return;
            previewWidth = width;
            previewHeight = height;
            requestLayout();
        }

        @Override
        protected void onMeasure(int widthMeasureSpec, int heightMeasureSpec) {
            int availW = MeasureSpec.getSize(widthMeasureSpec);
            int availH = MeasureSpec.getSize(heightMeasureSpec);
            if (previewWidth <= 0 || previewHeight <= 0 || availW <= 0 || availH <= 0) {
                super.onMeasure(widthMeasureSpec, heightMeasureSpec);
                return;
            }
            // 预览帧是横屏采集的，旋转到竖屏显示后宽高互换。
            float displayAspect = (float) previewHeight / previewWidth;
            float screenAspect = (float) availW / availH;
            int w;
            int h;
            if (screenAspect > displayAspect) {
                // 屏幕比预览更宽：宽度对齐，高度溢出后上下裁掉。
                w = availW;
                h = Math.round(availW / displayAspect);
            } else {
                // 屏幕比预览更高：高度对齐，宽度溢出后左右裁掉。
                h = availH;
                w = Math.round(availH * displayAspect);
            }
            setMeasuredDimension(w, h);
        }
    }

    /** 打开后置相机并应用预览分辨率与显示方向（不会重复打开）。 */
    private void openCamera() {
        if (camera != null) return;
        Camera opened = Camera.open();
        camera = opened;
        Camera.Parameters params = opened.getParameters();
        params.setPreviewFormat(android.graphics.ImageFormat.NV21);
        Camera.Size best = choosePreviewSize(params.getSupportedPreviewSizes());
        if (best != null) {
            previewWidth = best.width;
            previewHeight = best.height;
            params.setPreviewSize(best.width, best.height);
        }
        opened.setParameters(params);
        opened.setDisplayOrientation(previewDisplayOrientation());
    }

    /** 选最接近屏幕宽高比的预览尺寸，避免全面屏上被大幅拉伸或裁切。 */
    private Camera.Size choosePreviewSize(java.util.List<Camera.Size> sizes) {
        if (sizes == null || sizes.isEmpty()) return null;
        android.graphics.Point real = new android.graphics.Point();
        getWindowManager().getDefaultDisplay().getRealSize(real);
        double screenAspect = (double) Math.max(real.x, real.y) / Math.max(1, Math.min(real.x, real.y));
        Camera.Size best = null;
        double bestDiff = Double.MAX_VALUE;
        long bestArea = 0;
        for (Camera.Size size : sizes) {
            int longSide = Math.max(size.width, size.height);
            int shortSide = Math.min(size.width, size.height);
            // 1080p 左右已足够扫码，更大的尺寸只会拖慢预览与 ZXing 解码。
            if (longSide > 1920 || shortSide > 1080) continue;
            if (longSide < 640) continue;
            double diff = Math.abs((double) longSide / shortSide - screenAspect);
            long area = (long) size.width * size.height;
            if (best == null || diff < bestDiff - 0.02
                    || (Math.abs(diff - bestDiff) <= 0.02 && area > bestArea)) {
                best = size;
                bestDiff = diff;
                bestArea = area;
            }
        }
        if (best == null) {
            // 极端机型：没有满足分辨率限制的尺寸时退回面积最大的可用尺寸。
            for (Camera.Size size : sizes) {
                if (size.width > 2000 || size.height > 2000) continue;
                if (best == null || (long) size.width * size.height > (long) best.width * best.height) {
                    best = size;
                }
            }
        }
        return best != null ? best : sizes.get(0);
    }

    /** 相机预览相对屏幕的旋转角；竖屏锁定下后置相机通常为 90°。 */
    private int previewDisplayOrientation() {
        Camera.CameraInfo info = new Camera.CameraInfo();
        try {
            Camera.getCameraInfo(0, info);
        } catch (Throwable t) {
            return 90;
        }
        int rotation = 0;
        switch (getWindowManager().getDefaultDisplay().getRotation()) {
            case android.view.Surface.ROTATION_90:
                rotation = 90;
                break;
            case android.view.Surface.ROTATION_180:
                rotation = 180;
                break;
            case android.view.Surface.ROTATION_270:
                rotation = 270;
                break;
            default:
                rotation = 0;
                break;
        }
        if (info.facing == Camera.CameraInfo.CAMERA_FACING_FRONT) {
            return (360 - ((info.orientation + rotation) % 360)) % 360;
        }
        return (info.orientation - rotation + 360) % 360;
    }

    @Override
    public void surfaceCreated(SurfaceHolder holder) {
        try {
            openCamera();
            if (previewView != null) {
                previewView.setPreviewSize(previewWidth, previewHeight);
            }
            camera.setPreviewDisplay(holder);
            camera.setPreviewCallback(this);
            camera.startPreview();
        } catch (Throwable t) {
            Log.e(TAG, "camera open failed", t);
            releaseCamera();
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
