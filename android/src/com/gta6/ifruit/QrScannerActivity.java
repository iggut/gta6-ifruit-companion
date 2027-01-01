// SPDX-License-Identifier: GPL-3.0-or-later
package com.gta6.ifruit;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.ImageFormat;
import android.graphics.Matrix;
import android.graphics.Paint;
import android.graphics.PorterDuff;
import android.graphics.PorterDuffXfermode;
import android.graphics.RectF;
import android.graphics.SurfaceTexture;
import android.hardware.camera2.CameraAccessException;
import android.hardware.camera2.CameraCaptureSession;
import android.hardware.camera2.CameraCharacteristics;
import android.hardware.camera2.CameraDevice;
import android.hardware.camera2.CameraManager;
import android.hardware.camera2.CaptureRequest;
import android.hardware.camera2.params.OutputConfiguration;
import android.hardware.camera2.params.SessionConfiguration;
import android.hardware.camera2.params.StreamConfigurationMap;
import android.media.Image;
import android.media.ImageReader;
import android.os.Bundle;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.os.VibrationEffect;
import android.os.Vibrator;
import android.util.Size;
import android.view.Surface;
import android.view.TextureView;
import android.view.View;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.TextView;
import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.concurrent.Executor;
import java.util.concurrent.atomic.AtomicBoolean;

/** Built-in Camera2 QR scanner so pairing works without an external scanner app. */
public final class QrScannerActivity extends Activity {
    public static final String EXTRA_QR_LINK = "qr_link";

    private TextureView preview;
    private TextView hint;
    private Button torchBtn;

    private HandlerThread bgThread;
    private Handler bgHandler;
    private CameraDevice cameraDevice;
    private CameraCaptureSession captureSession;
    private ImageReader imageReader;
    private CaptureRequest.Builder previewRequest;
    private Surface previewSurface;

    private String cameraId;
    private Size previewSize = new Size(1280, 720);
    private int sensorOrientation = 90;
    private boolean flashAvailable;
    private boolean torchOn;
    private boolean opening;
    private boolean finishedScan;
    private long lastDecodeMs;
    private long lastHintResetMs;
    private byte[] lumaScratch;
    private final AtomicBoolean decoding = new AtomicBoolean(false);

    @Override protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        setContentView(R.layout.qr_scanner);

        preview = findViewById(R.id.qrPreview);
        hint = findViewById(R.id.qrHint);
        torchBtn = findViewById(R.id.qrTorch);
        FrameLayout overlay = findViewById(R.id.qrOverlay);
        overlay.addView(new ReticleView(this), new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));

        findViewById(R.id.qrClose).setOnClickListener(v -> finish());
        torchBtn.setOnClickListener(v -> toggleTorch());
        preview.setSurfaceTextureListener(surfaceListener);
    }

    private final TextureView.SurfaceTextureListener surfaceListener = new TextureView.SurfaceTextureListener() {
        @Override public void onSurfaceTextureAvailable(SurfaceTexture surface, int width, int height) {
            openCameraIfReady();
        }
        @Override public void onSurfaceTextureSizeChanged(SurfaceTexture surface, int width, int height) {
            configureTransform(width, height);
        }
        @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture surface) {
            return true;
        }
        @Override public void onSurfaceTextureUpdated(SurfaceTexture surface) {}
    };

    @Override protected void onResume() {
        super.onResume();
        finishedScan = false;
        startBackground();
        if (preview.isAvailable()) openCameraIfReady();
    }

    @Override protected void onPause() {
        closeCamera();
        stopBackground();
        super.onPause();
    }

    private void startBackground() {
        if (bgThread != null) return;
        bgThread = new HandlerThread("iFruitQrScan");
        bgThread.start();
        bgHandler = new Handler(bgThread.getLooper());
    }

    private void stopBackground() {
        if (bgThread == null) return;
        bgThread.quitSafely();
        try {
            bgThread.join(500);
        } catch (InterruptedException ignored) {
            Thread.currentThread().interrupt();
        }
        bgThread = null;
        bgHandler = null;
    }

    private void openCameraIfReady() {
        if (opening || cameraDevice != null || finishedScan || !preview.isAvailable() || bgHandler == null) return;
        if (checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            hint.setText("Camera permission is required to scan QR codes.");
            return;
        }
        CameraManager mgr = getSystemService(CameraManager.class);
        if (mgr == null) {
            hint.setText("Camera unavailable on this device.");
            return;
        }
        try {
            cameraId = pickCamera(mgr);
            if (cameraId == null) {
                hint.setText("No usable camera found.");
                return;
            }
            CameraCharacteristics cc = mgr.getCameraCharacteristics(cameraId);
            Integer orient = cc.get(CameraCharacteristics.SENSOR_ORIENTATION);
            sensorOrientation = orient == null ? 90 : orient;
            Boolean hasFlash = cc.get(CameraCharacteristics.FLASH_INFO_AVAILABLE);
            flashAvailable = Boolean.TRUE.equals(hasFlash);
            torchBtn.setVisibility(flashAvailable ? View.VISIBLE : View.GONE);

            StreamConfigurationMap map = cc.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP);
            Size[] yuvSizes = map == null ? null : map.getOutputSizes(ImageFormat.YUV_420_888);
            previewSize = chooseSize(yuvSizes);
            configureTransform(preview.getWidth(), preview.getHeight());

            imageReader = ImageReader.newInstance(previewSize.getWidth(), previewSize.getHeight(),
                    ImageFormat.YUV_420_888, 2);
            imageReader.setOnImageAvailableListener(this::onFrame, bgHandler);

            opening = true;
            mgr.openCamera(cameraId, stateCallback, bgHandler);
        } catch (CameraAccessException | SecurityException | IllegalArgumentException e) {
            opening = false;
            hint.setText("Could not open camera. You can still paste the pairing link.");
        }
    }

    private static String pickCamera(CameraManager mgr) throws CameraAccessException {
        String fallback = null;
        for (String id : mgr.getCameraIdList()) {
            CameraCharacteristics cc = mgr.getCameraCharacteristics(id);
            Integer facing = cc.get(CameraCharacteristics.LENS_FACING);
            if (facing != null && facing == CameraCharacteristics.LENS_FACING_BACK) return id;
            if (fallback == null) fallback = id;
        }
        return fallback;
    }

    private static Size chooseSize(Size[] sizes) {
        if (sizes == null || sizes.length == 0) return new Size(1280, 720);
        Size best = sizes[0];
        int bestDiff = Integer.MAX_VALUE;
        for (Size s : sizes) {
            int w = s.getWidth(), h = s.getHeight();
            if (w < 640 || h < 480 || w > 1920 || h > 1080) continue;
            int diff = Math.abs(w - 1280) + Math.abs(h - 720);
            if (diff < bestDiff) {
                bestDiff = diff;
                best = s;
            }
        }
        return best;
    }

    private final CameraDevice.StateCallback stateCallback = new CameraDevice.StateCallback() {
        @Override public void onOpened(CameraDevice camera) {
            opening = false;
            cameraDevice = camera;
            createSession();
        }
        @Override public void onDisconnected(CameraDevice camera) {
            opening = false;
            camera.close();
            if (cameraDevice == camera) cameraDevice = null;
        }
        @Override public void onError(CameraDevice camera, int error) {
            opening = false;
            camera.close();
            if (cameraDevice == camera) cameraDevice = null;
            runOnUiThread(() -> hint.setText("Camera error (" + error + "). Try reopening the scanner."));
        }
    };

    private void createSession() {
        CameraDevice device = cameraDevice;
        SurfaceTexture st = preview.getSurfaceTexture();
        if (device == null || st == null || imageReader == null || bgHandler == null) return;
        st.setDefaultBufferSize(previewSize.getWidth(), previewSize.getHeight());
        previewSurface = new Surface(st);
        Surface readerSurface = imageReader.getSurface();
        try {
            previewRequest = device.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW);
            previewRequest.addTarget(previewSurface);
            previewRequest.addTarget(readerSurface);
            previewRequest.set(CaptureRequest.CONTROL_AF_MODE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE);
            previewRequest.set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON);
            if (torchOn && flashAvailable) {
                previewRequest.set(CaptureRequest.FLASH_MODE, CaptureRequest.FLASH_MODE_TORCH);
            }
            Executor exec = r -> {
                Handler h = bgHandler;
                if (h != null) h.post(r);
            };
            SessionConfiguration cfg = new SessionConfiguration(
                    SessionConfiguration.SESSION_REGULAR,
                    Arrays.asList(new OutputConfiguration(previewSurface), new OutputConfiguration(readerSurface)),
                    exec,
                    new CameraCaptureSession.StateCallback() {
                        @Override public void onConfigured(CameraCaptureSession session) {
                            if (cameraDevice == null || finishedScan) return;
                            captureSession = session;
                            try {
                                session.setRepeatingRequest(previewRequest.build(), null, bgHandler);
                            } catch (CameraAccessException | IllegalStateException e) {
                                runOnUiThread(() -> hint.setText("Could not start camera preview."));
                            }
                        }
                        @Override public void onConfigureFailed(CameraCaptureSession session) {
                            runOnUiThread(() -> hint.setText("Camera preview configuration failed."));
                        }
                    });
            device.createCaptureSession(cfg);
        } catch (CameraAccessException | IllegalStateException e) {
            runOnUiThread(() -> hint.setText("Could not start camera session."));
        }
    }

    private void toggleTorch() {
        if (!flashAvailable || captureSession == null || previewRequest == null || bgHandler == null) return;
        torchOn = !torchOn;
        torchBtn.setText(torchOn ? "Light on" : "Light");
        try {
            previewRequest.set(CaptureRequest.FLASH_MODE,
                    torchOn ? CaptureRequest.FLASH_MODE_TORCH : CaptureRequest.FLASH_MODE_OFF);
            captureSession.setRepeatingRequest(previewRequest.build(), null, bgHandler);
        } catch (CameraAccessException | IllegalStateException ignored) {
            torchOn = false;
            torchBtn.setText("Light");
        }
    }

    private void configureTransform(int viewW, int viewH) {
        if (viewW <= 0 || viewH <= 0 || !preview.isAvailable()) return;
        int rotation = getWindowManager().getDefaultDisplay().getRotation();
        int displayDeg = rotation == Surface.ROTATION_90 ? 90
                : rotation == Surface.ROTATION_180 ? 180
                : rotation == Surface.ROTATION_270 ? 270 : 0;
        int rel = (sensorOrientation - displayDeg + 360) % 360;
        boolean swap = rel == 90 || rel == 270;
        float bufW = swap ? previewSize.getHeight() : previewSize.getWidth();
        float bufH = swap ? previewSize.getWidth() : previewSize.getHeight();
        float scale = Math.max(viewW / bufW, viewH / bufH);

        Matrix m = new Matrix();
        float cx = viewW * 0.5f;
        float cy = viewH * 0.5f;
        if (displayDeg == 90 || displayDeg == 270) {
            float sx = (previewSize.getHeight() * scale) / viewW;
            float sy = (previewSize.getWidth() * scale) / viewH;
            m.postScale(sy, sx, cx, cy);
            m.postRotate(360 - displayDeg, cx, cy);
        } else {
            float sx = (bufW * scale) / viewW;
            float sy = (bufH * scale) / viewH;
            m.postScale(sx, sy, cx, cy);
            if (displayDeg == 180) m.postRotate(180, cx, cy);
        }
        preview.setTransform(m);
    }

    private void onFrame(ImageReader reader) {
        Image img = reader.acquireLatestImage();
        if (img == null) return;
        try {
            if (finishedScan) return;
            long now = SystemClock.elapsedRealtime();
            if (now - lastDecodeMs < 120 || !decoding.compareAndSet(false, true)) return;
            lastDecodeMs = now;

            Image.Plane yPlane = img.getPlanes()[0];
            ByteBuffer buf = yPlane.getBuffer();
            int w = img.getWidth();
            int h = img.getHeight();
            int stride = yPlane.getRowStride();
            int needed = (h - 1) * stride + w;
            if (lumaScratch == null || lumaScratch.length < needed) {
                lumaScratch = new byte[needed];
            }
            int avail = buf.remaining();
            int copyLen = Math.min(avail, needed);
            buf.get(lumaScratch, 0, copyLen);
            if (copyLen < needed) return;

            String decoded = QrDecoder.decodeLuma(lumaScratch, w, h, stride);
            if (decoded == null) {
                if (lastHintResetMs != 0 && now - lastHintResetMs > 2500) {
                    lastHintResetMs = 0;
                    runOnUiThread(() -> {
                        if (!finishedScan) hint.setText("Point at the QR code on your PC setup page");
                    });
                }
                return;
            }
            QrDecoder.ScanResult res = QrDecoder.classifyPairingQr(decoded);
            if (res.kind == QrDecoder.ScanResult.Kind.PAIRING_LINK) {
                finishedScan = true;
                runOnUiThread(() -> completeWithLink(res.link));
            } else if (res.kind == QrDecoder.ScanResult.Kind.INSTALL_QR) {
                lastHintResetMs = now;
                runOnUiThread(() -> {
                    if (!finishedScan) hint.setText("That's the install QR — click 'Pair Android securely' on your PC.");
                });
            } else {
                lastHintResetMs = now;
                runOnUiThread(() -> {
                    if (!finishedScan) hint.setText("Not an iFruit pairing QR — point at the PC setup code.");
                });
            }
        } catch (RuntimeException ignored) {
            // Skip malformed frame and continue scanning.
        } finally {
            decoding.set(false);
            img.close();
        }
    }

    private void completeWithLink(String link) {
        if (Config.hapticsEnabled(this)) {
            Vibrator v = getSystemService(Vibrator.class);
            if (v != null && v.hasVibrator()) {
                v.vibrate(VibrationEffect.createOneShot(45, VibrationEffect.DEFAULT_AMPLITUDE));
            }
        }
        Intent data = new Intent().putExtra(EXTRA_QR_LINK, link);
        setResult(RESULT_OK, data);
        finish();
    }

    private void closeCamera() {
        opening = false;
        torchOn = false;
        if (captureSession != null) {
            try { captureSession.close(); } catch (Exception ignored) {}
            captureSession = null;
        }
        if (cameraDevice != null) {
            try { cameraDevice.close(); } catch (Exception ignored) {}
            cameraDevice = null;
        }
        if (imageReader != null) {
            try { imageReader.close(); } catch (Exception ignored) {}
            imageReader = null;
        }
        if (previewSurface != null) {
            previewSurface.release();
            previewSurface = null;
        }
    }

    /** Dark scrim with a crisp rounded viewfinder cutout. */
    static final class ReticleView extends View {
        private final Paint scrim = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint clear = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint stroke = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final Paint corner = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final RectF box = new RectF();

        ReticleView(Activity ctx) {
            super(ctx);
            setLayerType(LAYER_TYPE_SOFTWARE, null);
            scrim.setColor(0x99070711);
            clear.setXfermode(new PorterDuffXfermode(PorterDuff.Mode.CLEAR));
            stroke.setStyle(Paint.Style.STROKE);
            stroke.setStrokeWidth(2f);
            stroke.setColor(0x88FFFFFF);
            corner.setStyle(Paint.Style.STROKE);
            corner.setStrokeWidth(8f);
            corner.setStrokeCap(Paint.Cap.ROUND);
            corner.setColor(Color.parseColor("#77E9DB"));
        }

        @Override protected void onDraw(Canvas c) {
            int w = getWidth(), h = getHeight();
            float side = Math.min(w, h) * 0.68f;
            float left = (w - side) * 0.5f;
            float top = (h - side) * 0.46f;
            box.set(left, top, left + side, top + side);
            float rad = 28f;
            c.drawRect(0, 0, w, h, scrim);
            c.drawRoundRect(box, rad, rad, clear);
            c.drawRoundRect(box, rad, rad, stroke);

            float len = Math.min(56f, side * 0.16f);
            float d = rad * 2f;
            android.graphics.Path corners = new android.graphics.Path();
            // Top-left
            corners.moveTo(left, top + len);
            corners.lineTo(left, top + rad);
            corners.arcTo(left, top, left + d, top + d, 180f, 90f, false);
            corners.lineTo(left + len, top);
            // Top-right
            corners.moveTo(box.right - len, top);
            corners.lineTo(box.right - rad, top);
            corners.arcTo(box.right - d, top, box.right, top + d, 270f, 90f, false);
            corners.lineTo(box.right, top + len);
            // Bottom-left
            corners.moveTo(left, box.bottom - len);
            corners.lineTo(left, box.bottom - rad);
            corners.arcTo(left, box.bottom - d, left + d, box.bottom, 180f, -90f, false);
            corners.lineTo(left + len, box.bottom);
            // Bottom-right
            corners.moveTo(box.right - len, box.bottom);
            corners.lineTo(box.right - rad, box.bottom);
            corners.arcTo(box.right - d, box.bottom - d, box.right, box.bottom, 90f, -90f, false);
            corners.lineTo(box.right, box.bottom - len);
            c.drawPath(corners, corner);
        }
    }
}
