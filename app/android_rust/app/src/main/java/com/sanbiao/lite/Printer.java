package com.sanbiao.lite;

import android.Manifest;
import android.app.Activity;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothSocket;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.provider.Settings;
import android.util.Log;

import java.io.OutputStream;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * 经典蓝牙 SPP（ESC/POS）热敏打印机桥接。
 *
 * <p>所有蓝牙 I/O 都在单线程后台执行器里完成，避免主线程
 * NetworkOnMainThreadException；结果通过 {@link MainActivity#printerEvent(String)}
 * 回传 Rust。事件字段用 U+001F 分隔、设备名称与地址用 U+001E 分隔。
 */
public final class Printer {
    private static final String TAG = "SanbiaoPrinter";
    private static final UUID SPP_UUID =
            UUID.fromString("00001101-0000-1000-8000-00805F9B34FB");
    public static final int REQ_BLUETOOTH = 1002;
    private static final char FS = '\u001f';
    private static final char RS = '\u001e';

    private static Activity sActivity;
    private static final ExecutorService IO = Executors.newSingleThreadExecutor();
    private static BluetoothSocket sSocket;
    private static OutputStream sOut;
    private static volatile boolean sConnected;
    private static Runnable sPendingPermission;

    private Printer() {
    }

    public static void install(Activity activity) {
        sActivity = activity;
    }

    private static boolean hasConnectPermission() {
        if (Build.VERSION.SDK_INT < 31) {
            return true;
        }
        Activity activity = sActivity;
        return activity != null
                && activity.checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT)
                == PackageManager.PERMISSION_GRANTED;
    }

    /** Android 12+ 连接蓝牙需要运行时权限：未授权时先请求，授予后再执行动作。 */
    private static void runWithPermission(final Runnable action) {
        final Activity activity = sActivity;
        if (activity == null) {
            return;
        }
        if (hasConnectPermission()) {
            action.run();
            return;
        }
        sPendingPermission = action;
        activity.runOnUiThread(() -> {
            try {
                activity.requestPermissions(
                        new String[]{Manifest.permission.BLUETOOTH_CONNECT}, REQ_BLUETOOTH);
            } catch (Throwable t) {
                Log.e(TAG, "requestPermissions failed", t);
                sPendingPermission = null;
                event("error" + FS + "无法请求蓝牙权限");
            }
        });
    }

    public static void onPermissionResult(int requestCode, int[] grantResults) {
        if (requestCode != REQ_BLUETOOTH) {
            return;
        }
        Runnable action = sPendingPermission;
        sPendingPermission = null;
        if (grantResults.length > 0
                && grantResults[0] == PackageManager.PERMISSION_GRANTED) {
            if (action != null) {
                action.run();
            }
        } else {
            event("error" + FS + "需要蓝牙权限才能连接打印机");
        }
    }

    private static void event(String text) {
        MainActivity.printerEvent(text);
    }

    private static void closeQuietly(BluetoothSocket socket) {
        if (socket != null) {
            try {
                socket.close();
            } catch (Throwable ignored) {
            }
        }
    }

    private static void resetConnection() {
        sConnected = false;
        sOut = null;
        BluetoothSocket socket = sSocket;
        sSocket = null;
        closeQuietly(socket);
    }

    /** 列出系统里已配对的蓝牙设备。 */
    public static void listDevices() {
        runWithPermission(() -> {
            try {
                BluetoothAdapter adapter = BluetoothAdapter.getDefaultAdapter();
                if (adapter == null) {
                    event("error" + FS + "本机不支持蓝牙");
                    return;
                }
                if (!adapter.isEnabled()) {
                    event("disabled");
                    return;
                }
                Set<BluetoothDevice> bonded = adapter.getBondedDevices();
                StringBuilder sb = new StringBuilder("printers");
                if (bonded != null) {
                    for (BluetoothDevice device : bonded) {
                        String name = device.getName();
                        if (name == null) {
                            name = "";
                        }
                        sb.append(FS).append(name).append(RS).append(device.getAddress());
                    }
                }
                event(sb.toString());
            } catch (Throwable t) {
                Log.e(TAG, "listDevices failed", t);
                event("error" + FS + "读取蓝牙设备失败");
            }
        });
    }

    /** 连接已配对打印机：先试标准 SPP，失败再用 insecure socket 兜底。 */
    public static void connect(final String address) {
        runWithPermission(() -> IO.execute(() -> {
            resetConnection();
            BluetoothAdapter adapter = BluetoothAdapter.getDefaultAdapter();
            if (adapter == null) {
                event("error" + FS + "本机不支持蓝牙");
                return;
            }
            if (!adapter.isEnabled()) {
                event("disabled");
                return;
            }
            if (address == null || address.isEmpty()) {
                event("error" + FS + "打印机地址为空");
                return;
            }
            BluetoothDevice device;
            try {
                device = adapter.getRemoteDevice(address);
            } catch (Throwable t) {
                event("error" + FS + "打印机地址无效");
                return;
            }
            BluetoothSocket socket = null;
            try {
                try {
                    adapter.cancelDiscovery();
                } catch (Throwable ignored) {
                }
                socket = device.createRfcommSocketToServiceRecord(SPP_UUID);
                socket.connect();
            } catch (Throwable first) {
                closeQuietly(socket);
                socket = null;
                try {
                    socket = device.createInsecureRfcommSocketToServiceRecord(SPP_UUID);
                    socket.connect();
                } catch (Throwable second) {
                    closeQuietly(socket);
                    Log.e(TAG, "connect failed", second);
                    event("error" + FS + "连接打印机失败，请确认打印机已开机且在附近");
                    return;
                }
            }
            try {
                OutputStream out = socket.getOutputStream();
                sSocket = socket;
                sOut = out;
                sConnected = true;
                String name = device.getName();
                if (name == null || name.isEmpty()) {
                    name = address;
                }
                event("connected" + FS + name + RS + address);
            } catch (Throwable t) {
                closeQuietly(socket);
                Log.e(TAG, "open stream failed", t);
                event("error" + FS + "连接打印机失败");
            }
        }));
    }

    public static void disconnect() {
        runWithPermission(() -> IO.execute(() -> {
            resetConnection();
            event("disconnected");
        }));
    }

    /** 发送 ESC/POS 字节流：分块写入并稍作间隔，避免热敏机缓冲区溢出。 */
    public static void printBytes(final byte[] data) {
        runWithPermission(() -> IO.execute(() -> {
            OutputStream out = sOut;
            if (out == null || !sConnected) {
                event("error" + FS + "打印机未连接");
                return;
            }
            if (data == null || data.length == 0) {
                event("printed");
                return;
            }
            try {
                int chunk = 512;
                for (int i = 0; i < data.length; i += chunk) {
                    int len = Math.min(chunk, data.length - i);
                    out.write(data, i, len);
                    out.flush();
                    try {
                        Thread.sleep(15);
                    } catch (InterruptedException ignored) {
                    }
                }
                event("printed");
            } catch (Throwable t) {
                Log.e(TAG, "print failed", t);
                resetConnection();
                event("error" + FS + "打印失败，请检查打印机连接");
            }
        }));
    }

    public static boolean isConnected() {
        return sConnected;
    }

    /** 跳到系统蓝牙设置，让用户配对打印机。 */
    public static void openSettings() {
        final Activity activity = sActivity;
        if (activity == null) {
            return;
        }
        activity.runOnUiThread(() -> {
            try {
                activity.startActivity(new Intent(Settings.ACTION_BLUETOOTH_SETTINGS));
            } catch (Throwable t) {
                Log.e(TAG, "openSettings failed", t);
            }
        });
    }
}
