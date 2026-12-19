// Library root of the app. The desktop binary (src/main.rs) and the Android
// cdylib (NativeActivity) both enter through this module.
//
// 说明：工程同时面向桌面与 Android 两套目标，不少界面辅助函数/常量只在
// 另一平台或测试里使用（dead_code 在单平台构建时必然出现）；这里统一关闭
// dead_code 提示，其余警告保持开启。
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::OnceLock;
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, Grid,
    Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use qrcode::{EcLevel, QrCode};
use rusqlite::{params, Connection};

mod backup;
mod pages;
mod i18n;
mod ime_sync;
mod password;
mod sync;

use i18n::{td, t, Language};

// Palette lifted from the reference screenshots: a warm near-white page, pure
// white chrome, flat grey tables with a wide sand-yellow band as the section
// header, and only four accent fills (green = gain, salmon = loss block, light
// blue = seller card, blue/red = number chips).
const NAV: Color32 = Color32::WHITE;
const NAV_ACTIVE: Color32 = Color32::from_rgb(253, 246, 168);
const NAV_TEXT: Color32 = Color32::from_rgb(26, 26, 26);
const NAV_MUTED: Color32 = Color32::from_rgb(120, 120, 120);
const BG: Color32 = Color32::from_rgb(246, 249, 252);
const SURFACE: Color32 = Color32::WHITE;
const INK: Color32 = Color32::from_rgb(28, 32, 38);
const MUTED: Color32 = Color32::from_rgb(124, 132, 142);
const BORDER: Color32 = Color32::from_rgb(222, 227, 233);
const TEAL: Color32 = Color32::from_rgb(47, 123, 196);
const TEAL_SOFT: Color32 = Color32::from_rgb(232, 240, 250);
const GOLD: Color32 = Color32::from_rgb(214, 164, 46);
const GOLD_SOFT: Color32 = Color32::from_rgb(253, 246, 168);
const CORAL: Color32 = Color32::from_rgb(194, 63, 55);
const CORAL_SOFT: Color32 = Color32::from_rgb(251, 234, 232);
const BLUE: Color32 = Color32::from_rgb(56, 116, 204);
const BLUE_SOFT: Color32 = Color32::from_rgb(230, 238, 250);

/// 落单记录行内按钮与文字配色（对照参考截图）。
const ORDER_BTN_BLUE: Color32 = Color32::from_rgb(74, 144, 226);
const ORDER_BTN_ORANGE: Color32 = Color32::from_rgb(240, 160, 48);
const ORDER_BTN_GREEN: Color32 = Color32::from_rgb(92, 184, 92);
const ORDER_BTN_RED: Color32 = Color32::from_rgb(224, 80, 74);
const ORDER_SELLER_GREEN: Color32 = Color32::from_rgb(76, 160, 80);
const ORDER_AMOUNT_ORANGE: Color32 = Color32::from_rgb(230, 162, 60);
const ORDER_DELETED_RED: Color32 = Color32::from_rgb(224, 80, 74);
const ORDER_ROW_LINE: Color32 = Color32::from_rgb(226, 229, 233);

/// 中奖单子页配色（对照参考截图取色）。
const WIN_BLUE: Color32 = Color32::from_rgb(30, 150, 246);
const WIN_CARD_BG: Color32 = Color32::from_rgb(253, 246, 246);
const WIN_BAND: Color32 = Color32::from_rgb(234, 234, 234);
const WIN_BORDER: Color32 = Color32::from_rgb(186, 186, 186);
const WIN_MUTED: Color32 = Color32::from_rgb(150, 150, 150);
const WIN_RED: Color32 = Color32::from_rgb(217, 80, 72);
const WIN_ROW_LINE: Color32 = Color32::from_rgb(226, 226, 226);

/// 中奖单子详情弹窗配色（对照参考截图取色）。
const WD_BORDER: Color32 = Color32::from_rgb(158, 158, 158);
const WD_PEACH: Color32 = Color32::from_rgb(255, 224, 178);
const WD_GREEN: Color32 = Color32::from_rgb(165, 214, 167);
const WD_RED: Color32 = Color32::from_rgb(194, 48, 48);
const WD_PURPLE: Color32 = Color32::from_rgb(151, 39, 168);
const WD_PINK: Color32 = Color32::from_rgb(248, 200, 208);
const WD_DIVIDER: Color32 = Color32::from_rgb(224, 224, 224);

/// 可选的蓝牙打印设备（界面演示列表；真实配对在系统蓝牙里完成）。
const BLUETOOTH_PRINTERS: &[&str] = &[
    "POS-58 蓝牙打印机",
    "Xprinter XP-P322",
    "佳博 GP-58 小票机",
    "蓝牙打印机 58mm",
];

/// 本机 App 版本号：与 `build.gradle.kts` 的 versionCode 保持一致，
/// 版本检查时与线上清单的 versionCode 比较。
const APP_VERSION_CODE: u32 = 107;
/// 版本名取自 Cargo.toml，随构建自动更新。
const APP_VERSION_NAME: &str = env!("CARGO_PKG_VERSION");
/// 用户点过「稍后」的版本号（本机设置；sync_ 前缀避免被 persist 清理）。
const UPDATE_SKIPPED_KEY: &str = "sync_update_skipped_version";

/// Flat table container of the summary page.
const CARD_GREY: Color32 = Color32::from_rgb(238, 238, 238);
/// Hairline between table cells.
const TBL_LINE: Color32 = Color32::from_rgb(212, 219, 227);
/// Section band above every mini table.
const BAR_SAND: Color32 = Color32::from_rgb(250, 225, 184);
/// Positive result cell.
const CELL_GREEN: Color32 = Color32::from_rgb(175, 214, 170);
/// The block that carries the period P/L.
const CELL_SALMON: Color32 = Color32::from_rgb(227, 157, 155);
/// Seller card under the tables.
const CARD_BLUE: Color32 = Color32::from_rgb(200, 221, 238);
const CHIP_BLUE: Color32 = Color32::from_rgb(56, 116, 204);
const CHIP_RED: Color32 = Color32::from_rgb(194, 63, 55);
/// Quantity suffix inside a number chip.
const CHIP_QTY: Color32 = Color32::from_rgb(255, 216, 77);
/// Red figure: log-out link, drawn number, the "null" placeholder.
const RED_FIG: Color32 = Color32::from_rgb(226, 80, 74);
/// Blue inline link ("点击查看中奖信息").
const LINK_BLUE: Color32 = Color32::from_rgb(47, 123, 196);
/// 落单页：灰色票面、西语标题、票种/确定按钮的配色（取自参考截图）。
const ENTRY_CARD: Color32 = Color32::from_rgb(224, 224, 224);
const ENTRY_RED: Color32 = Color32::from_rgb(222, 84, 73);
const ENTRY_GREEN: Color32 = Color32::from_rgb(106, 173, 96);
const ENTRY_BLUE: Color32 = Color32::from_rgb(73, 149, 237);
const ENTRY_BLUE_DARK: Color32 = Color32::from_rgb(67, 134, 221);
const ENTRY_ORDER_RED: Color32 = Color32::from_rgb(225, 82, 65);
const ENTRY_GREY: Color32 = Color32::from_rgb(224, 224, 224);
const ENTRY_PURPLE: Color32 = Color32::from_rgb(140, 50, 165);
const ENTRY_AMOUNT_RED: Color32 = Color32::from_rgb(195, 63, 58);
/// 「粘贴号码」弹窗配色（青绿主色 + 淡红输入框，参考设计稿）。
const PASTE_GREEN: Color32 = Color32::from_rgb(47, 140, 122);
const PASTE_GREEN_SOFT: Color32 = Color32::from_rgb(226, 241, 237);
const PASTE_RED: Color32 = Color32::from_rgb(201, 74, 63);
const PASTE_RED_BORDER: Color32 = Color32::from_rgb(226, 150, 143);
const PASTE_STRIPE: Color32 = Color32::from_rgb(240, 246, 244);
/// Green used by the 月度总结 bars and positive figures.
const MONTH_GREEN: Color32 = Color32::from_rgb(86, 178, 96);
/// 用户管理：按钮蓝、下划线灰、状态点配色。
const USER_BLUE: Color32 = Color32::from_rgb(73, 145, 232);
const USER_UNDERLINE: Color32 = Color32::from_rgb(186, 186, 186);
const USER_GREEN: Color32 = Color32::from_rgb(94, 175, 88);
/// 全站位数限制上限，页面顶部显示「已分配 / 上限」。
const USER_LIMIT_CAP_TWO: u32 = 20_000;
const USER_LIMIT_CAP_FOUR: u32 = 100;
/// 落单查询票据弹窗：西语提示文字的蓝色与金色印章配色。
const RECEIPT_BLUE: Color32 = Color32::from_rgb(52, 150, 224);
const RECEIPT_BLUE_DEEP: Color32 = Color32::from_rgb(41, 132, 214);
/// 电子单整页顶部栏的蓝色（取参考图顶栏）。
const SLIP_BAR_BLUE: Color32 = Color32::from_rgb(74, 144, 216);
const SEAL_GOLD: Color32 = Color32::from_rgb(234, 195, 91);
const SEAL_GOLD_EDGE: Color32 = Color32::from_rgb(186, 142, 38);
const SEAL_RED: Color32 = Color32::from_rgb(174, 46, 40);

/// Directory that holds writable app data. On desktop this stays empty and the
/// db lives next to the executable; on Android it is the app's internal dir.
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

#[cfg(target_os = "android")]
type PlatformApp = winit::platform::android::activity::AndroidApp;
#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
struct PlatformApp;

pub fn run_desktop() -> eframe::Result<()> {
    run_app(None)
}

/// Soft-keyboard bridge for Android.
///
/// winit's NativeActivity backend never yields an `InputConnection`, so the IME
/// has no target view and drops every character. `ImeBridge.java` supplies one
/// and calls these natives; we queue the text and re-inject it as egui events.
#[cfg(target_os = "android")]
mod ime {
    use std::ffi::CStr;
    use std::os::raw::c_void;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::{Mutex, OnceLock};

    use jni_sys::*;

    pub enum Msg {
        /// Whole host text plus caret index, mirrored from the Java EditText.
        /// The third value is the host epoch at enqueue time: snapshots queued
        /// before Rust cleared the buffer are stale echoes and must be dropped.
        Text(String, usize, u64),
        Enter,
    }

    fn queue() -> &'static Mutex<Vec<Msg>> {
        static QUEUE: OnceLock<Mutex<Vec<Msg>>> = OnceLock::new();
        QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    /// egui renders on demand, so a queued character would otherwise wait for
    /// the next timer-driven frame (up to 400 ms with the caret blink). Keep a
    /// context handle here so JNI callbacks can wake the render loop at once.
    static REPAINT_CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

    pub fn set_ctx(ctx: eframe::egui::Context) {
        let _ = REPAINT_CTX.set(ctx);
    }

    fn wake() {
        if let Some(ctx) = REPAINT_CTX.get() {
            ctx.request_repaint();
        }
    }

    fn push(msg: Msg) {
        if let Ok(mut q) = queue().lock() {
            q.push(msg);
        }
        wake();
    }

    pub fn take() -> Vec<Msg> {
        let mut messages = queue()
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        let now = now_ms();
        let Ok(mut gate) = gate().lock() else {
            return messages;
        };
        // 程序化替换代理文本的请求还没在 UI 线程落地时，队列里的一切文本
        // 快照都是基于旧代理文本产生的，必须整批丢弃——否则用户下一次按键
        // 时，输入法会把「已删除的旧文本 + 新字符」重新送回来。
        if gate.snapshots_blocked(now, SYNC_TIMEOUT_MS) {
            messages.retain(|msg| matches!(msg, Msg::Enter));
            return messages;
        }
        // Snapshots carry a strictly increasing sequence assigned when they
        // enter the queue. Only apply ones newer than the last applied (or than
        // a programmatic clear): a composing echo delivered a frame late keeps
        // an older number and can no longer resurrect deleted text.
        let base = HOST_SEQ.load(Ordering::SeqCst);
        let mut applied = base;
        messages.retain(|msg| match msg {
            Msg::Text(_, _, seq) => {
                let keep = *seq > base;
                if keep {
                    applied = applied.max(*seq);
                }
                keep
            }
            Msg::Enter => true,
        });
        HOST_SEQ.store(applied, Ordering::SeqCst);
        if let Some(Msg::Text(text, _, _)) = messages
            .iter()
            .rev()
            .find(|msg| matches!(msg, Msg::Text(..)))
        {
            gate.note_snapshot(text);
        }
        messages
    }

    /// Highest snapshot sequence already applied, or invalidated by a
    /// programmatic buffer change. Text snapshots at or below it are stale.
    static HOST_SEQ: AtomicU64 = AtomicU64::new(0);

    /// Monotonic sequence assigned to each snapshot when it enters the queue.
    /// Unlike the old epoch (only bumped on programmatic clears), this advances
    /// on every keystroke, so a late echo can be told apart from a fresh edit.
    static SEND_SEQ: AtomicU64 = AtomicU64::new(0);

    fn next_seq() -> u64 {
        SEND_SEQ.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// 隐藏 EditText（代理）与 Rust 缓冲区之间的同步闸门：记录代理当前
    /// 文本、每次程序化替换的代次，以及是否仍在等待 UI 线程回执。
    fn gate() -> &'static Mutex<crate::ime_sync::HostSyncGate> {
        static GATE: OnceLock<Mutex<crate::ime_sync::HostSyncGate>> = OnceLock::new();
        GATE.get_or_init(|| Mutex::new(crate::ime_sync::HostSyncGate::new()))
    }

    /// 单调毫秒时钟，用于给同步闸门做超时兜底。
    fn now_ms() -> u64 {
        static START: OnceLock<std::time::Instant> = OnceLock::new();
        START
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_millis() as u64
    }

    /// 替换请求超过这么久仍无回执就自动放行（Activity 可能已销毁）。
    const SYNC_TIMEOUT_MS: u64 = 600;

    /// Rust 即将把代理文本替换成 `text`：作废已入队的旧快照，并在 Java
    /// 于 UI 线程真正执行完 setText 之前屏蔽新到的快照。返回传给 Java 的
    /// 代次，Java 完成后通过 `onHostSynced` 回执。
    fn begin_host_replace(text: &str) -> u64 {
        // HOST_SEQ 与闸门状态在同一把锁下更新，`take()` 不会看到半截状态。
        let mut gate = gate().lock().expect("ime gate poisoned");
        HOST_SEQ.store(SEND_SEQ.load(Ordering::SeqCst), Ordering::SeqCst);
        gate.request_replace(text, now_ms())
    }

    static WANT: AtomicBool = AtomicBool::new(false);
    static SHOWN: AtomicBool = AtomicBool::new(false);
    static FOCUS_ID: AtomicU64 = AtomicU64::new(0);
    /// Consecutive frames without a focused field, so a one-frame blur while the
    /// user taps around does not slam the keyboard shut.
    static MISSES: AtomicU32 = AtomicU32::new(0);
    const HIDE_AFTER_FRAMES: u32 = 12;

    /// Set when the IME was dismissed by the user (back key / hide button), as
    /// opposed to Rust calling hide(). Rust must not immediately reopen it:
    /// only a fresh tap on a field does that.
    static USER_HIDDEN: AtomicBool = AtomicBool::new(false);

    // Raw global refs; the JVM keeps them alive for the process lifetime.
    static VM: OnceLock<usize> = OnceLock::new();
    static CLASS: OnceLock<usize> = OnceLock::new();
    static ACTIVITY: OnceLock<usize> = OnceLock::new();

    fn env() -> Option<*mut JNIEnv> {
        let vm = *VM.get()? as *mut JavaVM;
        let mut env: *mut c_void = std::ptr::null_mut();
        let get_env = unsafe { (**vm).GetEnv? };
        let rc = unsafe { get_env(vm, &mut env, JNI_VERSION_1_6) };
        if rc != JNI_OK || env.is_null() {
            None
        } else {
            Some(env as *mut JNIEnv)
        }
    }

    fn class_and_env() -> Option<(*mut JNIEnv, jclass)> {
        let class = *CLASS.get()?;
        let env = env()?;
        Some((env, class as jclass))
    }

    /// Calls a static no-argument method such as `hide()`.
    pub(crate) fn call_void(method: &str) {
        let Some((env, class)) = class_and_env() else {
            crate::input_log("ime: call before install");
            return;
        };
        let Ok(name) = std::ffi::CString::new(method) else {
            return;
        };
        let signature = c"()V";
        unsafe {
            let (Some(get_id), Some(call_a)) =
                ((**env).GetStaticMethodID, (**env).CallStaticVoidMethodA)
            else {
                return;
            };
            let mid = get_id(env, class, name.as_ptr(), signature.as_ptr());
            if mid.is_null() {
                crate::input_log("ime: method missing");
                describe_exception(env, method);
                return;
            }
            call_a(env, class, mid, std::ptr::null());
            describe_exception(env, method);
        }
    }

    /// `MainActivity.show(String text, int cursor, boolean numeric, long gen)` —
    /// seed the IME host with the matching input type and raise it. `gen` is
    /// acknowledged by Java after setText() ran on the UI thread.
    fn call_show(text: &str, caret: usize, numeric: bool, gen: u64) {
        let Some((env, class)) = class_and_env() else {
            crate::input_log("ime: show before install");
            return;
        };
        let Ok(name) = std::ffi::CString::new("show") else {
            return;
        };
        let Ok(value) = std::ffi::CString::new(text) else {
            return;
        };
        let signature = c"(Ljava/lang/String;IZJ)V";
        unsafe {
            let (Some(get_id), Some(call_a), Some(new_string)) = (
                (**env).GetStaticMethodID,
                (**env).CallStaticVoidMethodA,
                (**env).NewStringUTF,
            ) else {
                return;
            };
            let mid = get_id(env, class, name.as_ptr(), signature.as_ptr());
            if mid.is_null() {
                crate::input_log("ime: show missing");
                describe_exception(env, "show");
                return;
            }
            let arg = new_string(env, value.as_ptr());
            if arg.is_null() {
                return;
            }
            let args = [
                jvalue { l: arg },
                jvalue { i: caret as jint },
                jvalue { z: numeric as u8 },
                jvalue { j: gen as jlong },
            ];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, "show");
        }
    }

    /// `MainActivity.showMultiline(String text, int cursor, long gen)` —
    /// 多行粘贴框：保留换行，不把回车当提交。
    fn call_show_multi(text: &str, caret: usize, gen: u64) {
        let Some((env, class)) = class_and_env() else {
            crate::input_log("ime: showMultiline before install");
            return;
        };
        let Ok(name) = std::ffi::CString::new("showMultiline") else {
            return;
        };
        let Ok(value) = std::ffi::CString::new(text) else {
            return;
        };
        let signature = c"(Ljava/lang/String;IJ)V";
        unsafe {
            let (Some(get_id), Some(call_a), Some(new_string)) = (
                (**env).GetStaticMethodID,
                (**env).CallStaticVoidMethodA,
                (**env).NewStringUTF,
            ) else {
                return;
            };
            let mid = get_id(env, class, name.as_ptr(), signature.as_ptr());
            if mid.is_null() {
                crate::input_log("ime: showMultiline missing");
                describe_exception(env, "showMultiline");
                return;
            }
            let arg = new_string(env, value.as_ptr());
            if arg.is_null() {
                return;
            }
            let args = [
                jvalue { l: arg },
                jvalue { i: caret as jint },
                jvalue { j: gen as jlong },
            ];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, "showMultiline");
        }
    }

    /// `MainActivity.syncText(String text, int cursor, long gen)` — mirror
    /// Rust's buffer into the IME host without moving focus or restarting the
    /// keyboard. Java acknowledges `gen` after setText() ran.
    fn call_sync_text(text: &str, caret: usize, gen: u64) {
        let Some((env, class)) = class_and_env() else {
            return;
        };
        let Ok(name) = std::ffi::CString::new("syncText") else {
            return;
        };
        let Ok(value) = std::ffi::CString::new(text) else {
            return;
        };
        let signature = c"(Ljava/lang/String;IJ)V";
        unsafe {
            let (Some(get_id), Some(call_a), Some(new_string)) = (
                (**env).GetStaticMethodID,
                (**env).CallStaticVoidMethodA,
                (**env).NewStringUTF,
            ) else {
                return;
            };
            let mid = get_id(env, class, name.as_ptr(), signature.as_ptr());
            if mid.is_null() {
                crate::input_log("ime: syncText missing");
                describe_exception(env, "syncText");
                return;
            }
            let arg = new_string(env, value.as_ptr());
            if arg.is_null() {
                return;
            }
            let args = [
                jvalue { l: arg },
                jvalue { i: caret as jint },
                jvalue { j: gen as jlong },
            ];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, "syncText");
        }
    }

    /// `MainActivity.hide(long gen)` — lower the keyboard and clear the host.
    fn call_hide(gen: u64) {
        let Some((env, class)) = class_and_env() else {
            return;
        };
        let Ok(name) = std::ffi::CString::new("hide") else {
            return;
        };
        let signature = c"(J)V";
        unsafe {
            let (Some(get_id), Some(call_a)) = ((**env).GetStaticMethodID, (**env).CallStaticVoidMethodA)
            else {
                return;
            };
            let mid = get_id(env, class, name.as_ptr(), signature.as_ptr());
            if mid.is_null() {
                crate::input_log("ime: hide missing");
                describe_exception(env, "hide");
                return;
            }
            let args = [jvalue { j: gen as jlong }];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, "hide");
        }
    }

    /// `MainActivity.startScanner(String lang, String mode)` — 打开扫码页并
    /// 把当前语言码与来源（`redeem` 兑奖 / `restore` 落单页恢复）传过去。
    fn call_start_scan(lang: &str, mode: &str) {
        let Some((env, class)) = class_and_env() else {
            return;
        };
        let Ok(name) = std::ffi::CString::new("startScanner") else {
            return;
        };
        let Ok(value) = std::ffi::CString::new(lang) else {
            return;
        };
        let Ok(mode_value) = std::ffi::CString::new(mode) else {
            return;
        };
        let signature = c"(Ljava/lang/String;Ljava/lang/String;)V";
        unsafe {
            let (Some(get_id), Some(call_a), Some(new_string)) = (
                (**env).GetStaticMethodID,
                (**env).CallStaticVoidMethodA,
                (**env).NewStringUTF,
            ) else {
                return;
            };
            let mid = get_id(env, class, name.as_ptr(), signature.as_ptr());
            if mid.is_null() {
                crate::input_log("ime: startScanner missing");
                describe_exception(env, "startScanner");
                return;
            }
            let arg = new_string(env, value.as_ptr());
            if arg.is_null() {
                return;
            }
            let mode_arg = new_string(env, mode_value.as_ptr());
            if mode_arg.is_null() {
                return;
            }
            let args = [jvalue { l: arg }, jvalue { l: mode_arg }];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, "startScanner");
        }
    }

    /// `MainActivity.<method>(String)` — 蓝牙打印桥的字符串参数调用
    /// （`connectPrinter(String address)`）。
    pub(crate) fn call_with_string(method: &str, value: &str) {
        let Some((env, class)) = class_and_env() else {
            return;
        };
        let Ok(name) = std::ffi::CString::new(method) else {
            return;
        };
        let Ok(text) = std::ffi::CString::new(value) else {
            return;
        };
        let signature = c"(Ljava/lang/String;)V";
        unsafe {
            let (Some(get_id), Some(call_a), Some(new_string)) = (
                (**env).GetStaticMethodID,
                (**env).CallStaticVoidMethodA,
                (**env).NewStringUTF,
            ) else {
                return;
            };
            let mid = get_id(env, class, name.as_ptr(), signature.as_ptr());
            if mid.is_null() {
                crate::input_log("ime: string method missing");
                describe_exception(env, method);
                return;
            }
            let arg = new_string(env, text.as_ptr());
            if arg.is_null() {
                return;
            }
            let args = [jvalue { l: arg }];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, method);
        }
    }

    /// `MainActivity.<method>(byte[])` — 蓝牙打印桥的字节流调用
    /// （`printBytes(byte[] data)` 发送 ESC/POS 指令）。
    pub(crate) fn call_with_bytes(method: &str, data: &[u8]) {
        let Some((env, class)) = class_and_env() else {
            return;
        };
        let Ok(name) = std::ffi::CString::new(method) else {
            return;
        };
        let signature = c"([B)V";
        unsafe {
            let (Some(get_id), Some(call_a), Some(new_array), Some(set_region)) = (
                (**env).GetStaticMethodID,
                (**env).CallStaticVoidMethodA,
                (**env).NewByteArray,
                (**env).SetByteArrayRegion,
            ) else {
                return;
            };
            let mid = get_id(env, class, name.as_ptr(), signature.as_ptr());
            if mid.is_null() {
                crate::input_log("ime: bytes method missing");
                describe_exception(env, method);
                return;
            }
            let array = new_array(env, data.len() as jsize);
            if array.is_null() {
                return;
            }
            if !data.is_empty() {
                set_region(
                    env,
                    array,
                    0,
                    data.len() as jsize,
                    data.as_ptr() as *const jbyte,
                );
            }
            let args = [jvalue { l: array }];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, method);
        }
    }

    /// Rust changed the focused buffer programmatically (submit clears it,
    /// ticket-kind switch, prefilled value...). Mirror the new value into the
    /// hidden EditText and invalidate snapshots queued for the old one.
    pub fn set_host_text(text: &str) {
        let gen = begin_host_replace(text);
        call_sync_text(text, text.chars().count(), gen);
    }

    /// Logs (and clears) any pending Java exception so one failure cannot poison
    /// every later JNI call on this thread.
    unsafe fn describe_exception(env: *mut JNIEnv, where_: &str) {
        let (Some(check), Some(describe), Some(clear)) = (
            (**env).ExceptionCheck,
            (**env).ExceptionDescribe,
            (**env).ExceptionClear,
        ) else {
            return;
        };
        if check(env) != 0 {
            crate::input_log(&format!("ime: java exception in {where_}"));
            describe(env);
            clear(env);
        }
    }

    /// Must run on the thread that already owns a JNI env (the android_main one).
    ///
    /// The activity is our own `com.sanbiao.lite.MainActivity` subclass, so the
    /// class comes from `GetObjectClass` — `FindClass` cannot see app classes
    /// from a native thread (wrong class-loader context).
    pub fn install(app: &crate::PlatformApp) {
        let vm = app.vm_as_ptr() as *mut JavaVM;
        let mut raw_env: *mut c_void = std::ptr::null_mut();
        unsafe {
            let Some(get_env) = (**vm).GetEnv else {
                crate::input_log("ime: no GetEnv");
                return;
            };
            if get_env(vm, &mut raw_env, JNI_VERSION_1_6) != JNI_OK || raw_env.is_null() {
                crate::input_log("ime: GetEnv failed");
                return;
            }
        }
        let env = raw_env as *mut JNIEnv;
        unsafe {
            let (Some(get_class), Some(get_id), Some(call_a), Some(new_global)) = (
                (**env).GetObjectClass,
                (**env).GetStaticMethodID,
                (**env).CallStaticVoidMethodA,
                (**env).NewGlobalRef,
            ) else {
                crate::input_log("ime: jni table missing");
                return;
            };

            let activity = app.activity_as_ptr() as jobject;
            let class = get_class(env, activity);
            if class.is_null() {
                crate::input_log("ime: GetObjectClass null");
                return;
            }
            let mid = get_id(
                env,
                class,
                c"install".as_ptr(),
                c"(Landroid/app/Activity;)V".as_ptr(),
            );
            if mid.is_null() {
                crate::input_log("ime: install() method not found");
                return;
            }
            let args = [jvalue { l: activity }];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, "install");

            let class_ref = new_global(env, class);
            let activity_ref = new_global(env, activity);
            if !class_ref.is_null() && !activity_ref.is_null() {
                let _ = CLASS.set(class_ref as usize);
                let _ = ACTIVITY.set(activity_ref as usize);
                let _ = VM.set(vm as usize);
            } else {
                crate::input_log("ime: NewGlobalRef failed");
            }
        }
    }

    /// Explicit user tap on a field. This is the ONLY action that may raise the
    /// keyboard again after the user dismissed it, and it always re-seeds the
    /// hidden EditText with the buffer Rust currently draws.
    pub fn focus(id: u64, text: &str, caret: usize, numeric: bool) {
        USER_HIDDEN.store(false, Ordering::Relaxed);
        MISSES.store(0, Ordering::Relaxed);
        FOCUS_ID.store(id, Ordering::Relaxed);
        SHOWN.store(true, Ordering::Relaxed);
        let gen = begin_host_replace(text);
        call_show(text, caret, numeric, gen);
    }

    /// 多行粘贴框的显式点击聚焦：与 [`focus`] 相同，只是走多行宿主。
    pub fn focus_multiline(id: u64, text: &str, caret: usize) {
        USER_HIDDEN.store(false, Ordering::Relaxed);
        MISSES.store(0, Ordering::Relaxed);
        FOCUS_ID.store(id, Ordering::Relaxed);
        SHOWN.store(true, Ordering::Relaxed);
        let gen = begin_host_replace(text);
        call_show_multi(text, caret, gen);
    }

    /// 多行粘贴框聚焦期间每帧调用；焦点切换、键盘被收起，或 Rust 缓冲区
    /// 与代理不一致时，把当前缓冲区重新推回代理。
    pub fn want_multiline(id: u64, text: &str, caret: usize) {
        WANT.store(true, Ordering::Relaxed);
        if USER_HIDDEN.load(Ordering::Relaxed) {
            return;
        }
        if FOCUS_ID.load(Ordering::Relaxed) != id || !SHOWN.load(Ordering::Relaxed) {
            FOCUS_ID.store(id, Ordering::Relaxed);
            SHOWN.store(true, Ordering::Relaxed);
            let gen = begin_host_replace(text);
            call_show_multi(text, caret, gen);
            return;
        }
        push_if_drifted(text, caret);
    }

    /// 输入框缓冲区与隐藏 EditText 不一致时（程序化清空/截断/回填等），
    /// 立即把缓冲区写回代理，保证下一次按键基于当前文本而不是旧文本。
    fn push_if_drifted(text: &str, caret: usize) {
        let drifted = gate()
            .lock()
            .map(|g| g.differs(text))
            .unwrap_or(false);
        if drifted {
            let gen = begin_host_replace(text);
            call_sync_text(text, caret, gen);
        }
    }

    /// 读取系统剪贴板：Java 侧在 UI 线程读完后回调 onClipboard。
    pub fn request_clipboard() {
        call_void("requestClipboard");
    }

    /// 调系统分享面板把 PNG 分享到其他应用；`path` 是应用私有目录里的绝对路径。
    pub fn share_image(path: &str) {
        call_share_image(path);
    }

    /// `MainActivity.shareImage(String path)` — 通过 FileProvider 风格的
    /// content:// URI 分享应用内生成的电子单图片。
    fn call_share_image(path: &str) {
        let Some((env, class)) = class_and_env() else {
            crate::input_log("ime: shareImage before install");
            return;
        };
        let Ok(name) = std::ffi::CString::new("shareImage") else {
            return;
        };
        let Ok(value) = std::ffi::CString::new(path) else {
            return;
        };
        let signature = c"(Ljava/lang/String;)V";
        unsafe {
            let (Some(get_id), Some(call_a), Some(new_string)) = (
                (**env).GetStaticMethodID,
                (**env).CallStaticVoidMethodA,
                (**env).NewStringUTF,
            ) else {
                return;
            };
            let mid = get_id(env, class, name.as_ptr(), signature.as_ptr());
            if mid.is_null() {
                crate::input_log("ime: shareImage missing");
                describe_exception(env, "shareImage");
                return;
            }
            let arg = new_string(env, value.as_ptr());
            if arg.is_null() {
                return;
            }
            let args = [jvalue { l: arg }];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, "shareImage");
        }
    }

    /// A text field is focused this frame. While the keyboard is up the hidden
    /// EditText is the text authority; Rust only writes back when the field
    /// id changes, the keyboard was down, or the buffer no longer matches the
    /// proxy (programmatic clear / truncation / prefill) — the per-keystroke
    /// path never calls setText(), so IME composition stays intact.
    pub fn want(id: u64, text: &str, caret: usize, numeric: bool) {
        WANT.store(true, Ordering::Relaxed);
        if USER_HIDDEN.load(Ordering::Relaxed) {
            return;
        }
        if FOCUS_ID.load(Ordering::Relaxed) != id || !SHOWN.load(Ordering::Relaxed) {
            FOCUS_ID.store(id, Ordering::Relaxed);
            SHOWN.store(true, Ordering::Relaxed);
            let gen = begin_host_replace(text);
            call_show(text, caret, numeric, gen);
            return;
        }
        push_if_drifted(text, caret);
    }

    /// True when the Java host is currently serving this field, even if egui's
    /// own focus bookkeeping dropped it for a frame (a common cause of lost
    /// Enter / typed characters on NativeActivity).
    pub fn is_active(id: u64) -> bool {
        FOCUS_ID.load(Ordering::Relaxed) == id && SHOWN.load(Ordering::Relaxed)
    }

    /// The system IME went away without Rust asking (back key / hide button).
    pub fn on_ime_hidden() {
        SHOWN.store(false, Ordering::Relaxed);
        USER_HIDDEN.store(true, Ordering::Relaxed);
    }

    pub fn start_frame() {
        WANT.store(false, Ordering::Relaxed);
    }

    /// Height of the on-screen keyboard in egui points, reported by Android.
    static KEYBOARD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    pub fn keyboard_height() -> f32 {
        f32::from_bits(KEYBOARD.load(Ordering::Relaxed))
    }

    /// No field wanted the keyboard for a while -> hide it.
    pub fn end_frame() {
        if WANT.load(Ordering::Relaxed) {
            MISSES.store(0, Ordering::Relaxed);
            return;
        }
        let misses = MISSES.fetch_add(1, Ordering::Relaxed) + 1;
        if misses >= HIDE_AFTER_FRAMES && SHOWN.swap(false, Ordering::Relaxed) {
            FOCUS_ID.store(0, Ordering::Relaxed);
            let gen = begin_host_replace("");
            call_hide(gen);
            USER_HIDDEN.store(false, Ordering::Relaxed);
        }
    }

    /// True while the keyboard is up but no field wants it any more.
    pub fn waiting_to_hide() -> bool {
        SHOWN.load(Ordering::Relaxed) && !WANT.load(Ordering::Relaxed)
    }

    /// 落单页 / 兑奖页右上角的扫码角标：让 Java 打开摄像头扫描活动。`lang` 是
    /// 当前语言码（zh/en/es），`mode` 区分来源：`redeem` 兑奖页（蓝色取景框 +
    /// 提示文字），`restore` 落单页恢复订单（参考图橙红圆角取景框、无提示）。
    pub fn start_scan(lang: &str, mode: &str) {
        call_start_scan(lang, mode);
    }

    /// Immediate hide, used when the page changes under an open keyboard.
    pub fn force_hide() {
        MISSES.store(0, Ordering::Relaxed);
        if SHOWN.swap(false, Ordering::Relaxed) {
            FOCUS_ID.store(0, Ordering::Relaxed);
            let gen = begin_host_replace("");
            call_hide(gen);
            USER_HIDDEN.store(false, Ordering::Relaxed);
        }
    }

    unsafe fn read_string(env: *mut JNIEnv, text: jstring) -> String {
        if text.is_null() {
            return String::new();
        }
        let (Some(get_chars), Some(release)) =
            ((**env).GetStringUTFChars, (**env).ReleaseStringUTFChars)
        else {
            return String::new();
        };
        let ptr = get_chars(env, text, std::ptr::null_mut());
        if ptr.is_null() {
            return String::new();
        }
        // GetStringUTFChars yields modified UTF-8; for BMP text (incl. Chinese)
        // that is byte-for-byte standard UTF-8.
        let value = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        release(env, text, ptr);
        value
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sanbiao_lite_MainActivity_onText(
        env: *mut JNIEnv,
        _class: jobject,
        text: jstring,
        cursor: jint,
    ) {
        let value = unsafe { read_string(env, text) };
        // Stamp with the arrival sequence, not the current epoch. Two normal
        // keystrokes share the same epoch; only a strictly increasing sequence
        // lets take() drop a composing echo that arrives after a backspace.
        push(Msg::Text(value, cursor.max(0) as usize, next_seq()));
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sanbiao_lite_MainActivity_onImeHeight(
        _env: *mut JNIEnv,
        _class: jobject,
        height: jfloat,
    ) {
        let value = if height.is_finite() && height > 0.0 {
            height
        } else {
            0.0
        };
        KEYBOARD.store(value.to_bits(), Ordering::Relaxed);
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sanbiao_lite_MainActivity_onEnter(
        _env: *mut JNIEnv,
        _class: jobject,
    ) {
        push(Msg::Enter);
    }

    /// Java 侧在 UI 线程完成 `setText()` 后回执替换代次。此时代次之前产生
    /// 的所有快照都已过期，统一作废；之后的按键快照才会被采纳。
    #[no_mangle]
    pub extern "system" fn Java_com_sanbiao_lite_MainActivity_onHostSynced(
        _env: *mut JNIEnv,
        _class: jobject,
        generation: jlong,
    ) {
        let gen = generation.max(0) as u64;
        if let Ok(mut gate) = gate().lock() {
            gate.ack(gen);
            HOST_SEQ.store(SEND_SEQ.load(Ordering::SeqCst), Ordering::SeqCst);
        }
        wake();
    }

    /// The IME inset dropped to zero without Rust requesting a hide (the user
    /// pressed back or the keyboard's own hide button). Remember that so the
    /// next field tap is treated as a fresh request.
    /// The system clipboard text returned by MainActivity.requestClipboard().
    #[no_mangle]
    pub extern "system" fn Java_com_sanbiao_lite_MainActivity_onClipboard(
        env: *mut JNIEnv,
        _class: jobject,
        text: jstring,
    ) {
        let value = unsafe { read_string(env, text) };
        if let Ok(mut slot) = crate::clipboard_inbox().lock() {
            *slot = Some(value);
        }
        wake();
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sanbiao_lite_MainActivity_onImeHidden(
        _env: *mut JNIEnv,
        _class: jobject,
    ) {
        on_ime_hidden();
        wake();
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Covers both resurrection paths in one test: the static IME state is
        /// process-global, so these scenarios must run serially in one function.
        #[test]
        fn stale_ime_snapshots_do_not_resurrect_deleted_text() {
            // (1) Submit clears the buffer, but an old "123" snapshot was queued.
            push(Msg::Text("123".to_owned(), 3, next_seq()));
            set_host_text("");
            assert!(
                take().is_empty(),
                "a snapshot from before the clear must not resurrect the number"
            );
            push(Msg::Text("5".to_owned(), 1, next_seq()));
            let messages = take();
            assert!(
                matches!(messages.as_slice(), [Msg::Text(text, 1, _)] if text == "5"),
                "fresh keystrokes must still reach the field"
            );
            assert_eq!(*host_text().lock().unwrap(), "5");

            // (2) Type "adm", then backspace to "ad". The IME replays a stale
            // "adm" echo (older sequence) that lands after the fresh snapshot.
            push(Msg::Text("adm".to_owned(), 3, next_seq()));
            let first = take();
            assert!(matches!(first.as_slice(), [Msg::Text(text, 3, _)] if text == "adm"));

            let fresh_seq = next_seq();
            push(Msg::Text("ad".to_owned(), 2, fresh_seq));
            push(Msg::Text("adm".to_owned(), 3, fresh_seq - 1));
            let messages = take();
            assert!(
                matches!(messages.as_slice(), [Msg::Text(text, 2, _)] if text == "ad"),
                "a late echo of the pre-backspace buffer must not restore it"
            );
            assert_eq!(*host_text().lock().unwrap(), "ad");
        }
    }
}

/// QR scanner bridge. `MainActivity` launches the camera activity; ZXing there
/// decodes the payload and calls back into the native method below, which queues
/// the text and wakes egui so the redeem page can react immediately.
#[cfg(target_os = "android")]
mod scan {
    use std::ffi::CStr;
    use std::sync::{Mutex, OnceLock};

    use jni_sys::*;

    static QUEUE: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    static REPAINT_CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

    fn queue() -> &'static Mutex<Vec<String>> {
        QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    pub fn set_ctx(ctx: eframe::egui::Context) {
        let _ = REPAINT_CTX.set(ctx);
    }

    pub fn take() -> Vec<String> {
        queue()
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sanbiao_lite_MainActivity_onScanResult(
        env: *mut JNIEnv,
        _class: jobject,
        text: jstring,
    ) {
        let value = if text.is_null() {
            String::new()
        } else {
            unsafe {
                let get_chars = (**env).GetStringUTFChars;
                let release = (**env).ReleaseStringUTFChars;
                if let (Some(get_chars), Some(release)) = (get_chars, release) {
                    let ptr = get_chars(env, text, std::ptr::null_mut());
                    if ptr.is_null() {
                        String::new()
                    } else {
                        let owned = CStr::from_ptr(ptr).to_string_lossy().into_owned();
                        release(env, text, ptr);
                        owned
                    }
                } else {
                    String::new()
                }
            }
        };
        if let Ok(mut q) = queue().lock() {
            q.push(value);
        }
        if let Some(ctx) = REPAINT_CTX.get() {
            ctx.request_repaint();
        }
    }
}

#[cfg(not(target_os = "android"))]
mod scan {
    use std::sync::{Mutex, OnceLock};

    static QUEUE: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

    /// Dev-only：桌面截图/测试用 `--scan-result <payload>` 把一条扫码结果
    /// 塞进与真机相同的队列，走 update() 里同一条消费路径。
    pub fn push_dev(text: &str) {
        let queue = QUEUE.get_or_init(|| Mutex::new(Vec::new()));
        if let Ok(mut q) = queue.lock() {
            q.push(text.to_owned());
        }
    }

    pub fn set_ctx(_ctx: eframe::egui::Context) {}
    pub fn take() -> Vec<String> {
        QUEUE
            .get_or_init(|| Mutex::new(Vec::new()))
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }
}

/// 蓝牙小票打印机桥（经典蓝牙 SPP + ESC/POS）。Java 侧 `Printer` 负责权限、
/// socket 连接与字节发送，结果通过 `onPrinterEvent` 回调入队，Rust 每帧取走。
#[cfg(target_os = "android")]
mod printer {
    use std::ffi::CStr;
    use std::sync::{Mutex, OnceLock};

    use jni_sys::*;

    static QUEUE: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    static REPAINT_CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

    fn queue() -> &'static Mutex<Vec<String>> {
        QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    pub fn set_ctx(ctx: eframe::egui::Context) {
        let _ = REPAINT_CTX.set(ctx);
    }

    pub fn take() -> Vec<String> {
        queue()
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    #[no_mangle]
    pub extern "system" fn Java_com_sanbiao_lite_MainActivity_onPrinterEvent(
        env: *mut JNIEnv,
        _class: jobject,
        event: jstring,
    ) {
        let value = if event.is_null() {
            String::new()
        } else {
            unsafe {
                let get_chars = (**env).GetStringUTFChars;
                let release = (**env).ReleaseStringUTFChars;
                if let (Some(get_chars), Some(release)) = (get_chars, release) {
                    let ptr = get_chars(env, event, std::ptr::null_mut());
                    if ptr.is_null() {
                        String::new()
                    } else {
                        let owned = CStr::from_ptr(ptr).to_string_lossy().into_owned();
                        release(env, event, ptr);
                        owned
                    }
                } else {
                    String::new()
                }
            }
        };
        if let Ok(mut q) = queue().lock() {
            q.push(value);
        }
        if let Some(ctx) = REPAINT_CTX.get() {
            ctx.request_repaint();
        }
    }

    /// 列出系统里已配对的蓝牙设备（结果以 `printers` 事件回传）。
    pub fn list_devices() {
        crate::ime::call_void("listPrinters");
    }

    /// 连接指定 MAC 地址的打印机（结果以 `connected` / `error` 事件回传）。
    pub fn connect(address: &str) {
        crate::ime::call_with_string("connectPrinter", address);
    }

    pub fn disconnect() {
        crate::ime::call_void("disconnectPrinter");
    }

    /// 发送 ESC/POS 字节流（结果以 `printed` / `error` 事件回传）。
    pub fn print_bytes(data: &[u8]) {
        crate::ime::call_with_bytes("printBytes", data);
    }

    pub fn open_settings() {
        crate::ime::call_void("openBluetoothSettings");
    }
}

#[cfg(not(target_os = "android"))]
mod printer {
    use std::sync::{Mutex, OnceLock};

    static QUEUE: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

    /// Dev-only：桌面截图/测试时把一条与真机格式相同的打印事件塞进队列。
    pub fn push_dev(event: &str) {
        let queue = QUEUE.get_or_init(|| Mutex::new(Vec::new()));
        if let Ok(mut q) = queue.lock() {
            q.push(event.to_owned());
        }
    }

    pub fn set_ctx(_ctx: eframe::egui::Context) {}
    pub fn take() -> Vec<String> {
        QUEUE
            .get_or_init(|| Mutex::new(Vec::new()))
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }
    pub fn list_devices() {}
    pub fn connect(_address: &str) {}
    pub fn disconnect() {}
    pub fn print_bytes(_data: &[u8]) {}
    pub fn open_settings() {}
}

/// Mirror a programmatic buffer change into the Android IME host. Desktop has
/// no Java EditText to keep in sync, so it is a no-op there.
#[cfg(target_os = "android")]
fn sync_ime_host(text: &str) {
    ime::set_host_text(text);
}

#[cfg(not(target_os = "android"))]
fn sync_ime_host(_text: &str) {}

/// 软键盘当前占用高度（逻辑像素）：Android 读真实 IME 高度，桌面截图
/// harness 可用 `--keyboard <px>` 模拟，方便核对键盘弹出时的布局。
fn keyboard_height() -> f32 {
    #[cfg(target_os = "android")]
    let real = ime::keyboard_height();
    #[cfg(not(target_os = "android"))]
    let real = 0.0_f32;
    real.max(simulated_keyboard_height())
}

fn simulated_keyboard_height() -> f32 {
    static VALUE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *VALUE.get_or_init(|| {
        let args: Vec<String> = std::env::args().collect();
        args.windows(2)
            .find(|pair| pair[0] == "--keyboard")
            .and_then(|pair| pair[1].trim().parse::<f32>().ok())
            .filter(|height| *height > 4.0)
            .unwrap_or(0.0)
    })
}

/// 落单页键盘弹出时，上方内容随号码增多平滑上移：按真实帧时间指数逼近
/// 目标偏移，避免一帧跳到位。
fn animate_shift(current: f32, target: f32, dt: f32) -> f32 {
    let next = current + (target - current) * (1.0 - (-dt * 10.0).exp());
    if (target - next).abs() < 0.3 {
        target
    } else {
        next
    }
}

/// 剪贴板读取结果的收件箱：Android 由 Java 回调写入，桌面由 arboard 同步写入。
fn clipboard_inbox() -> &'static std::sync::Mutex<Option<String>> {
    static INBOX: std::sync::OnceLock<std::sync::Mutex<Option<String>>> = std::sync::OnceLock::new();
    INBOX.get_or_init(|| std::sync::Mutex::new(None))
}

/// 取走上一帧请求的剪贴板文本；None 表示结果还没到。
fn take_clipboard_text() -> Option<String> {
    clipboard_inbox().lock().ok().and_then(|mut slot| slot.take())
}

/// 请求读取系统剪贴板；结果经收件箱在后续帧到达。
#[cfg(target_os = "android")]
fn request_clipboard_text() {
    ime::request_clipboard();
}

#[cfg(not(target_os = "android"))]
fn request_clipboard_text() {
    let text = arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get_text())
        .unwrap_or_default();
    if let Ok(mut slot) = clipboard_inbox().lock() {
        *slot = Some(text);
    }
}

/// 把裁好的电子单 PNG 交给系统分享面板。Android 走 JNI；桌面没有分享面板，
/// 文件已经落在磁盘上（截图 harness 用 `--slip-share-out` 指定路径）。
#[cfg(target_os = "android")]
fn share_slip_image(path: &Path) {
    ime::share_image(&path.to_string_lossy());
}

#[cfg(not(target_os = "android"))]
fn share_slip_image(_path: &Path) {}

/// 电子单分享图片的落盘位置：桌面 harness 可指定输出路径，否则写应用数据目录。
fn slip_share_path() -> PathBuf {
    if let Some(path) = std::env::args()
        .collect::<Vec<_>>()
        .windows(2)
        .find(|pair| pair[0] == "--slip-share-out")
        .map(|pair| PathBuf::from(&pair[1]))
    {
        return path;
    }
    base_data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("share")
        .join("receipt.png")
}

/// NativeActivity entry point (called by `android-activity` on a dedicated thread).
#[cfg(target_os = "android")]
#[no_mangle]
pub fn android_main(app: PlatformApp) {
    if let Some(dir) = app.internal_data_path() {
        let _ = std::fs::create_dir_all(dir.join("data"));
        let _ = DATA_DIR.set(dir);
    }
    ime::install(&app);
    let _ = run_app(Some(app));
}

fn run_app(android_app: Option<PlatformApp>) -> eframe::Result<()> {
    let screenshot_path = screenshot_argument();
    let initial_page = page_argument();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(t("三标捞多D · 简洁版"))
        .with_inner_size([430.0, 860.0])
        .with_min_inner_size([360.0, 640.0])
        .with_resizable(true);

    if let Some(size) = size_argument() {
        viewport = viewport.with_inner_size(size);
    }

    if screenshot_path.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        vsync: true,
        ..Default::default()
    };

    #[cfg(target_os = "android")]
    {
        options.android_app = android_app;
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = android_app;
    }

    eframe::run_native(
        "sanbiao-lite",
        options,
        Box::new(move |cc| {
            Ok(Box::new(App::new(
                cc,
                screenshot_path,
                initial_page,
            )))
        }),
    )
}

fn screenshot_argument() -> Option<PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--screenshot")
        .map(|pair| PathBuf::from(&pair[1]))
}

/// Optional `--size 900x800` override, so layout screenshots can be taken at
/// desktop widths as well as the default phone-sized window.
fn size_argument() -> Option<[f32; 2]> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2).find(|pair| pair[0] == "--size").and_then(|pair| {
        let (width, height) = pair[1].split_once('x')?;
        Some([width.trim().parse().ok()?, height.trim().parse().ok()?])
    })
}

fn page_argument() -> Page {
    let args: Vec<String> = std::env::args().collect();
    // 兼容旧的截图参数：--password-dialog 直达修改密码页。
    if args.iter().any(|arg| arg == "--password-dialog") {
        return Page::ChangePassword;
    }
    match args
        .windows(2)
        .find(|pair| pair[0] == "--page")
        .map(|pair| pair[1].as_str())
    {
        Some("new-order") => Page::NewOrder,
        Some("full-entry") => Page::FullEntry,
        Some("orders") => Page::Orders,
        Some("redeem") => Page::Redeem,
        Some("winning-tickets") => Page::WinningTickets,
        Some("winners") => Page::Winners,
        Some("people") => Page::People,
        Some("bluetooth") => Page::Bluetooth,
        Some("settings") => Page::Settings,
        Some("store-manage") => Page::StoreManage,
        Some("change-password") => Page::ChangePassword,
        Some("monthly") => Page::MonthlySummary,
        Some("users") => Page::UserManagement,
        _ => Page::Summary,
    }
}

/// `--scroll <px>` keeps the content area pinned at an offset, so a page taller
/// than the screen can be verified with several screenshots.
fn scroll_argument() -> Option<f32> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--scroll")
        .and_then(|pair| pair[1].trim().parse().ok())
}

/// Credential lookup kept only for local unit tests of the account model.
/// Real logins are verified by the server (`/v1/auth/login`); this never
/// decides whether a user may enter the app.
fn authenticate_accounts(accounts: &[Account], username: &str, password: &str) -> Option<Account> {
    accounts
        .iter()
        .find(|account| {
            account.username == username && password::verify_password(password, &account.password)
        })
        .cloned()
}

/// Dev-only: `--login <user>:<password>` pre-fills the login form so
/// role-restricted layouts can be captured. It no longer authenticates locally —
/// the screenshot harness goes through the same server check as a real login.
fn login_argument() -> Option<(String, String)> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--login")
        .and_then(|pair| {
            pair[1]
                .split_once(':')
                .map(|(user, pass)| (user.trim().to_owned(), pass.to_owned()))
        })
}

/// Dev-only（桌面）：截图脚本用该账号直接建立本地会话，绕过服务器校验。
#[cfg(not(target_os = "android"))]
fn harness_session_argument() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--harness-session")
        .map(|pair| pair[1].trim().to_owned())
}

/// Dev-only: `--user-edit <index>` opens the edit popup on a chosen account so
/// the second reference screen can be captured by the screenshot harness.
fn user_edit_argument() -> Option<usize> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--user-edit")
        .and_then(|pair| pair[1].trim().parse().ok())
}

/// Dev-only: `--new-user` opens the same popup in 新增 mode.
fn new_user_argument() -> bool {
    std::env::args().any(|arg| arg == "--new-user")
}

/// Dev-only: `--receipt-scroll <pt>` seeds the receipt scroll offset for screenshots.
fn receipt_scroll_argument() -> Option<f32> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--receipt-scroll")
        .and_then(|pair| pair[1].trim().parse().ok())
}

/// Dev-only: `--order-detail <index>` opens the receipt popup for screenshot checks.
fn order_detail_argument() -> Option<usize> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--order-detail")
        .and_then(|pair| pair[1].trim().parse().ok())
}

/// Dev-only: `--order-delete-confirm <index>` opens the single-order delete
/// confirmation dialog for screenshots.
fn order_delete_confirm_argument() -> Option<usize> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--order-delete-confirm")
        .and_then(|pair| pair[1].trim().parse().ok())
}

/// Dev-only: `--win-detail <period>` opens the read-only history drawer for screenshots.
fn win_detail_argument() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--win-detail")
        .map(|pair| pair[1].trim().to_owned())
}

/// Dev-only: `--paste-text "05-10\n11-2"` seeds the paste box for screenshot checks.
fn paste_text_argument() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--paste-text")
        .map(|pair| pair[1].replace("\\n", "\n"))
}

/// Dev-only: `--restore-text <no>` pre-fills the restore-order dialog for screenshots.
fn restore_text_argument() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--restore-text")
        .map(|pair| pair[1].trim().to_owned())
}

/// Dev-only: `--winning-detail <单号>` opens the winning-ticket detail modal
/// for that order (matched by order id or display ticket number).
#[cfg(not(target_os = "android"))]
fn winning_detail_argument() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--winning-detail")
        .map(|pair| pair[1].trim().to_owned())
}

/// Dev-only: `--scan-result <payload>` feeds a fake camera scan result through
/// the same queue the Android scanner uses, for desktop screenshot checks.
fn scan_result_argument() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--scan-result")
        .map(|pair| pair[1].clone())
}

/// Dev-only: `--toast <text>` seeds the top toast to reproduce long-message layout.
fn toast_argument() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--toast")
        .map(|pair| pair[1].clone())
}

fn blank_user_edit(users: &[ManagedUser]) -> UserEdit {
    UserEdit {
        index: users.len(),
        is_new: true,
        name: String::new(),
        account: String::new(),
        password: String::new(),
        commission: "0.12".to_owned(),
        limit_two: "200".to_owned(),
        limit_four: "10".to_owned(),
        new_digits: String::new(),
        new_limit: String::new(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Summary,
    NewOrder,
    FullEntry,
    Orders,
    Redeem,
    WinningTickets,
    Winners,
    People,
    Bluetooth,
    Settings,
    StoreManage,
    ChangePassword,
    MonthlySummary,
    UserManagement,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Summary => t("汇总"),
            Self::NewOrder => t("落单"),
            Self::FullEntry => t("输入全单"),
            Self::Orders => t("落单记录››"),
            Self::Redeem => t("兑奖"),
            Self::WinningTickets => t("中奖单子"),
            Self::Winners => t("中奖信息录入››"),
            Self::People => t("个人销售"),
            Self::Bluetooth => t("蓝牙打印"),
            Self::Settings => t("规则设置"),
            Self::StoreManage => t("店铺管理"),
            Self::ChangePassword => t("修改密码"),
            // The reference screen calls this page "余额" in the top bar.
            Self::MonthlySummary => t("余额"),
            // The 用户管理 screenshot includes the ">>" chevrons in the title.
            Self::UserManagement => t("用户管理››"),
        }
    }

    /// Label inside the corner drawer. The new entry is called 月度总结 there,
    /// matching the user's request, while the top bar mirrors the screenshot.
    fn menu_label(self) -> &'static str {
        match self {
            Self::MonthlySummary => t("月度总结"),
            Self::UserManagement => t("用户管理"),
            // 顶部标题保留参考图的 ›› 装饰；导航抽屉里只留干净的文字。
            Self::Winners => t("中奖信息录入"),
            Self::Orders => t("落单记录"),
            Self::WinningTickets => t("中奖单子"),
            _ => self.title(),
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Summary => t("按日期查看每日经营数据"),
            Self::NewOrder => t("录入号码并快速完成一张订单"),
            Self::FullEntry => t("按号码表一次录入整单，数量金额一目了然"),
            Self::Orders => t("搜索、核对与管理已保存的订单"),
            Self::Redeem => t("处理中奖订单的兑奖状态"),
            Self::WinningTickets => t("按日期查看中奖单子与兑奖状态"),
            Self::Winners => t("录入开奖号码并查看当前中奖结果"),
            Self::People => t("按日期与销售员查看每笔落单明细"),
            Self::Bluetooth => t("连接蓝牙打印设备后即可打印小票"),
            Self::Settings => t("集中调整价格、限量、赔率与佣金"),
            Self::StoreManage => t("维护店铺信息、佣金与各项赔率"),
            Self::ChangePassword => t("修改后需用新密码登录"),
            Self::MonthlySummary => t("按月查看销售额、支出与余额"),
            Self::UserManagement => t("维护用户账号、佣金与位数限制"),
        }
    }

    /// Menu order inside the corner drawer.
    fn menu() -> [Page; 12] {
        [
            Self::Summary,
            Self::WinningTickets,
            Self::MonthlySummary,
            Self::NewOrder,
            Self::FullEntry,
            Self::Orders,
            Self::Redeem,
            Self::Winners,
            Self::People,
            Self::UserManagement,
            Self::Bluetooth,
            Self::Settings,
        ]
    }

    /// Pages an 员工 account must never reach: management, accounting and the
    /// draw-number entry are administrator-only in the reference app.
    fn admin_only(self) -> bool {
        matches!(
            self,
            Self::MonthlySummary | Self::UserManagement | Self::Winners
        )
    }

    fn allowed(self, role: AccountRole) -> bool {
        !self.admin_only() || role.is_admin()
    }

    /// Drawer entries for the current account. Returned as a Vec so the two
    /// roles can share one list source instead of duplicating the order.
    fn menu_for(role: AccountRole) -> Vec<Page> {
        Self::menu().into_iter().filter(|page| page.allowed(role)).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TicketKind {
    TwoDigit,
    FourDigit,
}

impl TicketKind {
    fn digits(self) -> usize {
        match self {
            Self::TwoDigit => 2,
            Self::FourDigit => 4,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::TwoDigit => t("2 位数"),
            Self::FourDigit => t("4 位数"),
        }
    }
}

#[derive(Clone, PartialEq)]
struct Ticket {
    kind: TicketKind,
    number: String,
    quantity: u32,
}

#[derive(Clone, PartialEq)]
struct Order {
    id: String,
    date: String,
    seller: String,
    customer: String,
    tickets: Vec<Ticket>,
    total: f64,
    commission: f64,
    redeemed: bool,
    /// 落单时随机生成的二维码令牌；和单号一起编码进可扫描的二维码，
    /// 扫码后按它反查订单。随订单一起云同步，跨设备扫码也能识别。
    qr_token: String,
    /// 订单编号：落单时随机生成（1 个英文字母 + 12 位随机数字），展示在
    /// 落单页卡片顶部与票据上，并随订单入库、云同步到云端数据库。
    ticket_no: String,
    /// 软删除（作废）标记：删掉的单仍留在列表里显示「已删除」，但不计入
    /// 销售额 / 佣金 / 中奖 / 汇总统计。与同步层的硬删除墓碑 `deleted` 不同。
    voided: bool,
    /// 删除（作废）时间，格式 `MM/DD HH:MM`（如 `12/18 15:35`）；未删除为空串。
    /// 落单记录里在销售员下方显示红色「次单已删除 …」，随订单云同步。
    voided_at: String,
    /// 兑奖时间，格式 `YYYY-MM-DD HH:MM:SS.mmm`（如 `2026-12-17 04:52:40.824`）；
    /// 未兑奖为空串。中奖单子详情弹窗显示，随订单云同步。
    redeemed_at: String,
    /// 落单页「备注」填写的内容；随订单落库、云同步，并显示/打印在二维码上方。
    remark: String,
}

#[derive(Clone, PartialEq)]
struct Seller {
    name: String,
    store: String,
    commission_rate: f64,
    active: bool,
}

#[derive(Clone, PartialEq)]
struct Store {
    name: String,
    manager: String,
    license_end: String,
    monthly_sales: f64,
}

struct SellerRow {
    name: String,
    store: String,
    count: usize,
    sales: f64,
    commission: f64,
}

#[derive(Clone, PartialEq, Debug)]
struct Rules {
    /// 店铺管理页：店铺名（截图「Store Name」左栏）。
    store_name: String,
    /// 店铺管理页：彩票名称（截图「Store Name」右栏，如 nacional）。
    lottery_name: String,
    /// 店铺管理页：许可证数量（截图「Licencia / 许可证数量」）。
    license_count: f64,
    /// 店铺管理页：许可证金额（截图「Licencia」右栏数值）。
    license_amount: f64,
    price_two: f64,
    price_four: f64,
    limit_two: u32,
    limit_four: u32,
    seller_commission: f64,
    chance_first: f64,
    chance_second: f64,
    chance_third: f64,
    four_first_full: f64,
    four_first_three: f64,
    four_first_two: f64,
    four_first_last: f64,
    four_second_full: f64,
    four_second_three: f64,
    four_second_two: f64,
    four_third_full: f64,
    four_third_three: f64,
    four_third_two: f64,
    drawn_first: String,
    drawn_second: String,
    drawn_third: String,
    event_name: String,
    /// 锁单生效时间（本地时间 `YYYY-MM-DD HH:MM`）；空字符串表示未锁单。
    order_lock_at: String,
    /// 禁止购买的号码：2 位锁 2 位数票，4 位锁 4 位数票。
    locked_numbers: Vec<String>,
    /// 是否在票据上打印二维码。导航栏「二维码」开关控制；关闭后落单/票据
    /// 不再显示二维码。随 rules 一起云同步。
    qr_enabled: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            store_name: String::new(),
            lottery_name: "nacional".to_owned(),
            license_count: 3.0,
            license_amount: 200.0,
            price_two: 0.25,
            price_four: 1.0,
            limit_two: 2000,
            limit_four: 20,
            seller_commission: 0.5,
            chance_first: 56.0,
            chance_second: 12.0,
            chance_third: 8.0,
            four_first_full: 2000.0,
            four_first_three: 50.0,
            four_first_two: 3.0,
            four_first_last: 1.0,
            four_second_full: 600.0,
            four_second_three: 20.0,
            four_second_two: 2.0,
            four_third_full: 300.0,
            four_third_three: 10.0,
            four_third_two: 1.0,
            drawn_first: "1024".to_owned(),
            drawn_second: "8308".to_owned(),
            drawn_third: "2451".to_owned(),
            event_name: "第 127 期".to_owned(),
            order_lock_at: String::new(),
            locked_numbers: Vec::new(),
            qr_enabled: true,
        }
    }
}

/// 店铺管理页的可编辑草稿。数值先用字符串承载，点「更新」时统一解析回
/// `Rules`，这样在手机上输入数字不会被 IME 竞态吞字符，也不用每帧写盘。
#[derive(Clone, Default)]
struct StoreDraft {
    store_name: String,
    lottery_name: String,
    license_count: String,
    license_amount: String,
    commission: String,
    limit_two: String,
    price_two: String,
    limit_four: String,
    price_four: String,
    four_first_full: String,
    four_first_three: String,
    four_first_two: String,
    four_first_last: String,
    four_second_full: String,
    four_second_three: String,
    four_second_two: String,
    four_third_full: String,
    four_third_three: String,
    four_third_two: String,
    chance_first: String,
    chance_second: String,
    chance_third: String,
}

impl StoreDraft {
    fn from_rules(rules: &Rules) -> Self {
        let n = |value: f64| value.to_string();
        Self {
            store_name: rules.store_name.clone(),
            lottery_name: rules.lottery_name.clone(),
            license_count: n(rules.license_count),
            license_amount: n(rules.license_amount),
            commission: n(rules.seller_commission),
            limit_two: rules.limit_two.to_string(),
            price_two: n(rules.price_two),
            limit_four: rules.limit_four.to_string(),
            price_four: n(rules.price_four),
            four_first_full: n(rules.four_first_full),
            four_first_three: n(rules.four_first_three),
            four_first_two: n(rules.four_first_two),
            four_first_last: n(rules.four_first_last),
            four_second_full: n(rules.four_second_full),
            four_second_three: n(rules.four_second_three),
            four_second_two: n(rules.four_second_two),
            four_third_full: n(rules.four_third_full),
            four_third_three: n(rules.four_third_three),
            four_third_two: n(rules.four_third_two),
            chance_first: n(rules.chance_first),
            chance_second: n(rules.chance_second),
            chance_third: n(rules.chance_third),
        }
    }

    /// 把草稿解析回 `Rules`。任一数值非法就整体拒绝，避免写进半截数据。
    fn apply_to(&self, rules: &mut Rules) -> Result<(), ()> {
        macro_rules! num {
            ($field:ident) => {
                self.$field.trim().parse::<f64>().map_err(|_| ())?
            };
        }
        let u = |value: f64| -> u32 {
            if !value.is_finite() || value < 0.0 {
                0
            } else {
                value.round() as u32
            }
        };
        let license_count = num!(license_count);
        let license_amount = num!(license_amount);
        let commission = num!(commission);
        let limit_two = num!(limit_two);
        let price_two = num!(price_two);
        let limit_four = num!(limit_four);
        let price_four = num!(price_four);
        let four_first_full = num!(four_first_full);
        let four_first_three = num!(four_first_three);
        let four_first_two = num!(four_first_two);
        let four_first_last = num!(four_first_last);
        let four_second_full = num!(four_second_full);
        let four_second_three = num!(four_second_three);
        let four_second_two = num!(four_second_two);
        let four_third_full = num!(four_third_full);
        let four_third_three = num!(four_third_three);
        let four_third_two = num!(four_third_two);
        let chance_first = num!(chance_first);
        let chance_second = num!(chance_second);
        let chance_third = num!(chance_third);

        rules.store_name = self.store_name.clone();
        rules.lottery_name = self.lottery_name.clone();
        rules.license_count = license_count;
        rules.license_amount = license_amount;
        rules.seller_commission = commission;
        rules.limit_two = u(limit_two).max(1);
        rules.price_two = price_two;
        rules.limit_four = u(limit_four).max(1);
        rules.price_four = price_four;
        rules.four_first_full = four_first_full;
        rules.four_first_three = four_first_three;
        rules.four_first_two = four_first_two;
        rules.four_first_last = four_first_last;
        rules.four_second_full = four_second_full;
        rules.four_second_three = four_second_three;
        rules.four_second_two = four_second_two;
        rules.four_third_full = four_third_full;
        rules.four_third_three = four_third_three;
        rules.four_third_two = four_third_two;
        rules.chance_first = chance_first;
        rules.chance_second = chance_second;
        rules.chance_third = chance_third;
        Ok(())
    }
}

/// 往期中奖记录：每次在「中奖信息录入」页保存开奖号码时自动归档一期。
///
/// 独立成表（不走 `persist()` 的全量重写），归档时增量入库并入队同步，
/// 与账号体系一样对待，避免全量 diff 误伤云端历史。
#[derive(Clone, PartialEq)]
struct DrawRecord {
    /// 期号（如 `127`），同时作云端/本地主键，同期号再次开奖会覆盖。
    id: String,
    /// 开奖日期 `YYYY-MM-DD`，列表里显示为「开奖时间」。
    draw_date: String,
    limit_two: u32,
    limit_four: u32,
    /// 锁单时间 `YYYY-MM-DD HH:MM`，空表示未锁单。
    lock_at: String,
    first: String,
    second: String,
    third: String,
    /// 锁定的特别号码。
    locked: Vec<String>,
}

impl DrawRecord {
    /// 从当期规则快照出一期历史；`draw_date` 取今天。
    fn from_rules(rules: &Rules, draw_date: String) -> Self {
        Self {
            id: period_number(&rules.event_name),
            draw_date,
            limit_two: rules.limit_two,
            limit_four: rules.limit_four,
            lock_at: rules.order_lock_at.clone(),
            first: rules.drawn_first.clone(),
            second: rules.drawn_second.clone(),
            third: rules.drawn_third.clone(),
            locked: rules.locked_numbers.clone(),
        }
    }

    fn period_label(&self) -> String {
        crate::tf!("第{}期", self.id)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OrderFilter {
    All,
    Open,
    Redeemed,
}

/// Login-account hierarchy: 管理员 sees every page, 员工 only the sales
/// workflow. Persisted in `accounts.role`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AccountRole {
    Admin,
    Employee,
}

impl AccountRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Employee => "employee",
        }
    }

    fn from_str(value: &str) -> Self {
        if value == "admin" {
            Self::Admin
        } else {
            Self::Employee
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Admin => t("管理员"),
            Self::Employee => t("员工"),
        }
    }

    fn is_admin(self) -> bool {
        self == Self::Admin
    }
}

#[derive(Clone, PartialEq)]
struct Account {
    username: String,
    password: String,
    store: String,
    role: AccountRole,
}

/// One per-digit quota of a 用户管理 account, e.g. `2 位数限制: 200`.
#[derive(Clone, PartialEq)]
struct UserLimit {
    digits: u32,
    limit: u32,
}

/// Profile shown on the 用户管理 page. `account` is the key of the parent
/// `accounts` row; passwords live only in that table (the popup's 密码 field is
/// "set a new password", empty means unchanged). Commission is kept as text so
/// the reference's `0.12` / `0.2` spellings survive a round-trip unchanged.
#[derive(Clone, PartialEq)]
struct ManagedUser {
    name: String,
    account: String,
    commission: String,
    license_start: String,
    license_end: String,
    active: bool,
    limits: Vec<UserLimit>,
}

impl ManagedUser {
    fn limit_for(&self, digits: u32) -> u32 {
        self.limits
            .iter()
            .find(|l| l.digits == digits)
            .map(|l| l.limit)
            .unwrap_or(0)
    }

    fn set_limit(&mut self, digits: u32, limit: u32) {
        if let Some(entry) = self.limits.iter_mut().find(|l| l.digits == digits) {
            entry.limit = limit;
        } else {
            self.limits.push(UserLimit { digits, limit });
            self.limits.sort_by_key(|l| l.digits);
        }
    }
}

/// Editable copy of one row while the 用户管理 popup is open.
#[derive(Clone)]
struct UserEdit {
    index: usize,
    /// `true` when opened from "+ 新增账号": index == users.len().
    is_new: bool,
    /// Blank = keep the current password, exactly like the reference popup.
    name: String,
    account: String,
    password: String,
    commission: String,
    limit_two: String,
    limit_four: String,
    new_digits: String,
    new_limit: String,
}

fn seed_manage_users() -> Vec<ManagedUser> {
    let license_start = "2/6/2026".to_owned();
    let license_end = "2/6/2027".to_owned();
    vec![
        ManagedUser {
            name: "YAJAYRA".to_owned(),
            account: "c002".to_owned(),
            commission: "0.12".to_owned(),
            license_start: license_start.clone(),
            license_end: license_end.clone(),
            active: false,
            limits: vec![UserLimit { digits: 2, limit: 200 }, UserLimit { digits: 4, limit: 10 }],
        },
        ManagedUser {
            name: "红姐".to_owned(),
            account: "c003".to_owned(),
            commission: "0.2".to_owned(),
            license_start: license_start.clone(),
            license_end: license_end.clone(),
            active: true,
            limits: vec![UserLimit { digits: 2, limit: 200 }, UserLimit { digits: 4, limit: 10 }],
        },
        ManagedUser {
            name: "Yesica".to_owned(),
            account: "c004".to_owned(),
            commission: "0.13".to_owned(),
            license_start,
            license_end,
            active: true,
            limits: vec![UserLimit { digits: 2, limit: 200 }, UserLimit { digits: 4, limit: 10 }],
        },
    ]
}

/// Sum of every account's quota for one digit count, shown in the page header.
fn allocated_limit(users: &[ManagedUser], digits: u32) -> u32 {
    users.iter().map(|u| u.limit_for(digits)).sum()
}

/// Snapshot of everything `persist()` writes. Comparing the live state with
/// the last written snapshot lets idle frames (scrolling, animations, caret
/// blink) skip a full database rewrite.
#[derive(Clone, PartialEq)]
struct PersistedState {
    rules: Rules,
    orders: Vec<Order>,
    sellers: Vec<Seller>,
    stores: Vec<Store>,
    /// 当前连接的蓝牙打印机（`名称|地址`）：只写本机 settings，不随云同步。
    printer_device: String,
}

/// 账号体系（`accounts` / `manage_users` / `user_limits`）上一次写盘的内容。
///
/// 这三张表不走 `persist()` 的全量重写，只在用户点「更新 / 新增」时整体落库，
/// 所以单独留一份快照用来算差量，避免把整张账号表重复推上云。
#[derive(Clone, PartialEq)]
struct AccountSnapshot {
    accounts: Vec<Account>,
    users: Vec<ManagedUser>,
}

/// True when the live state still matches what was last written. Keeping this
/// as a separate function makes it testable: a forgotten field here would mean
/// silently losing a user's change.
fn persisted_state_unchanged(
    last: &PersistedState,
    rules: &Rules,
    orders: &[Order],
    sellers: &[Seller],
    stores: &[Store],
    printer_device: &str,
) -> bool {
    last.rules == *rules
        && last.orders.as_slice() == orders
        && last.sellers.as_slice() == sellers
        && last.stores.as_slice() == stores
        && last.printer_device == printer_device
}

/// 电子单预览要显示的已保存订单快照：点电子单会先完成落单，再把这张单的
/// 编号、时间、二维码载荷与号码列表定格到预览页上。
#[derive(Clone)]
struct SlipData {
    number: String,
    pedido: String,
    payload: String,
    tickets: Vec<Ticket>,
    remark: String,
}

struct App {
    page: Page,
    rules: Rules,
    orders: Vec<Order>,
    sellers: Vec<Seller>,
    stores: Vec<Store>,
    /// 往期中奖记录，独立增量同步；按开奖日期从新到旧在列表展示。
    draws: Vec<DrawRecord>,
    /// 中奖信息录入页的 tab：false=当前录入（默认），true=往期列表。
    winners_history_tab: bool,
    /// 只读抽屉里正在查看的往期记录（期号），None 表示抽屉关闭。
    winners_detail: Option<String>,
    draft_tickets: Vec<Ticket>,
    entry_kind: TicketKind,
    entry_number: String,
    /// 落单页顶部展示的订单编号：进入落单页时预生成，落单提交时随订单入库，
    /// 之后立即为新一单预生成下一个编号。
    draft_ticket_no: String,
    /// 「输入全单」号码表：下标 00–99 为该号码的节数输入文本，与草稿里
    /// 的 2 位数票保持同步。
    full_grid: Vec<String>,
    /// 进入页面时从草稿回填一次号码表（另一张落单页也会改同一份草稿）。
    full_synced: bool,
    /// 备注弹窗与备注内容（落单页）。
    order_remark: String,
    remark_open: bool,
    /// 落单页键盘弹出时上方内容的上移量（逻辑像素），按真实时间平滑逼近
    /// 目标值，号码增多时内容慢慢往上挪而不是一帧跳过去。
    new_order_shift: f32,
    /// 「电子单」整页预览：打开后盖住整个界面，顶部有返回与分享。
    draft_slip_open: bool,
    /// 电子单展示的订单内容（点电子单时先落单再定格）。
    slip_data: Option<SlipData>,
    /// 分享电子单：请求截屏 → 裁出票据区域 → 保存 PNG → 调系统分享。
    slip_share_pending: bool,
    slip_share_waiting: bool,
    /// 电子单票据框在屏幕上的位置（点），用于裁切分享图片。
    slip_receipt_rect: Option<Rect>,
    /// 仅截图 harness：点分享后把裁好的图片存到这个路径。
    slip_share_out: Option<PathBuf>,
    /// 「粘贴号码」弹窗：从剪贴板粘贴多行号码，实时解析后并入当前订单。
    paste_open: bool,
    paste_mode: PasteMode,
    paste_input: String,
    /// 蓝牙打印：已配对设备（名称、地址），来自 Android 系统蓝牙列表。
    printer_devices: Vec<(String, String)>,
    /// 是否已请求过设备列表（进入蓝牙页首次自动拉取）。
    printer_list_loaded: bool,
    /// 正在连接的设备名（连接期间在列表里显示「连接中…」）。
    printer_connecting: Option<String>,
    /// 当前 socket 是否已连上打印机（App 重启后本机设置里可能还留着设备名）。
    printer_connected: bool,
    /// 当前连接的打印设备（`名称|地址`），空字符串表示未连接。
    /// 只存本机 settings，不随 rules 云同步，各设备独立。
    printer_device: String,
    /// 打印时若尚未连接：先连接，成功后自动发送这份小票字节。
    printer_pending_print: Option<Vec<u8>>,
    /// 落单页左上角 TT 图标的「输入单号」弹窗：输入落单记录里的单号，
    /// 把该订单的号码恢复回当前草稿。
    restore_open: bool,
    restore_input: String,
    order_search: String,
    order_filter: OrderFilter,
    /// 中奖单子页：日期 / 店铺 / 范围筛选，以及当前展示的兑奖状态页签。
    winning_date: String,
    winning_store: String,
    winning_scope: String,
    winning_redeemed: bool,
    /// 中奖单子详情弹窗正在查看的订单 id（`None` 表示弹窗关闭）。
    winning_detail: Option<String>,
    redeem_search: String,
    /// 兑奖页扫到（或输入查到）的订单 id：页面下方展示这笔单的兑奖详情表。
    redeem_order: Option<String>,
    selected_order: Option<usize>,
    print_order: Option<usize>,
    /// 点「打印」但未连接打印设备时弹出的引导确认框。
    print_connect_confirm: bool,
    /// 中奖页锁单两操作（保存时间/解除锁单）点下后先存这里，
    /// 弹确认框，确认后才真正写入 rules.order_lock_at。
    lock_confirm: Option<LockAction>,
    /// 「保存开奖号码」点下后暂存三组号码，确认弹窗里点确认才写入 rules 并归档。
    draw_save_confirm: Option<[String; 3]>,
    editing_order: Option<usize>,
    edit_tickets: Vec<Ticket>,
    toast: Option<String>,
    /// 个人销售页的三个筛选：日期 / 门店 / 销售员。
    people_date: String,
    people_store: String,
    people_seller: String,
    accounts: Vec<Account>,
    current_user: Option<String>,
    current_store: String,
    summary_date: String,
    summary_store: String,
    /// Seller picked in the second filter of the summary page.
    summary_seller: String,
    /// Number chips: sort by number (the reference default) or by volume.
    summary_sort_by_number: bool,
    /// Corner drawer (phone width only). The wide layout keeps the fixed rail.
    drawer_open: bool,
    /// 抽屉动画线性进度 0..1：由 `advance_drawer_anim` 按真实时间推进，绘制时
    /// 再套缓动曲线。不再用 egui 的布尔动画（按帧累计、带透明度淡入），避免
    /// 手机上掉帧时忽快忽慢和滑出末尾突然消失。
    drawer_progress: f32,
    /// 上一帧时间戳（秒），用于按真实经过时间推进抽屉动画。
    drawer_tick: Option<f64>,
    /// 截图验证用：`--drawer-progress 0.5` 把抽屉停在指定进度，不播放动画。
    drawer_preview: Option<f32>,
    auth_username: String,
    auth_password: String,
    auth_error: Option<String>,
    /// 正在等服务器返回登录校验结果；期间禁用按钮，避免重复提交。
    auth_pending: bool,
    /// 下一帧把焦点移到密码框：用户名回车、登录失败或退出登录回填账号时。
    focus_password: bool,
    /// 后台登录校验线程的结果接收端（ureq 阻塞，不能在 UI 线程调用）。
    login_rx: Option<Receiver<sync::LoginOutcome>>,
    /// 截图 harness 用 --login 预填并自动校验，成功后跳回 --page 指定页。
    harness_page: Option<Page>,
    /// 管理员有效期到了仍能进页面，但业务写入全部锁住；员工不会用到这个字段
    /// （他们到期直接被挡在登录页）。云端下发新期限后会自动刷新。
    readonly_reason: Option<String>,
    db: Option<Connection>,
    /// Last state actually written to disk; `None` until the first persist.
    persisted: Option<PersistedState>,
    /// State as loaded from disk at startup. The first `persist()` diffs against
    /// this instead of an empty snapshot, otherwise that first write would look
    /// like "every row is new" and re-push the whole database to the cloud.
    loaded: Option<PersistedState>,
    screenshot_path: Option<PathBuf>,
    frame_count: u64,
    screenshot_requested: bool,
    screenshot_saved: bool,
    /// 落单记录里点了「删除」等待二次确认的订单下标。
    order_delete_confirm: Option<usize>,
    /// Set by either 退出登录 button; the dialog confirms before wiping the session.
    logout_confirm: bool,
    /// Bumped on every page change: text fields compare it against the epoch
    /// they were focused in, so changing tabs never re-opens the keyboard.
    focus_epoch: u64,
    /// Set by `set_page`; applied at the start of the next frame.
    pending_focus_reset: bool,
    /// A real IME Enter was reported this frame. Consumed directly by the order
    /// page so a submit cannot be lost if the injected egui key event is
    /// filtered by focus bookkeeping on NativeActivity.
    ime_enter_pending: bool,
    /// Inertia for the main scroll area (touch fling).
    fling: Fling,
    /// `--scroll <px>`: pins the scroll offset so a tall page can be captured
    /// in several screenshots. Only set by the dev screenshot path.
    initial_scroll: Option<f32>,
    /// Filters of the 月度总结 page: year, month (Chinese name) and scope.
    monthly_year: String,
    monthly_month: String,
    monthly_scope: String,
    /// Accounts on the 用户管理 page; persisted in their own tables.
    users: Vec<ManagedUser>,
    /// `Some` while the edit popup is open; holds a working copy of the row.
    user_edit: Option<UserEdit>,
    /// 云端同步：后台线程句柄 + 状态；未配置时为空转，不影响本地使用。
    sync: sync::SyncHandle,
    /// 设置页里的同步表单，改动即写回 settings 表。
    sync_url: String,
    sync_token: String,
    sync_enabled: bool,
    /// 上一次已提示过的同步错误，避免同一个错误反复弹 toast。
    sync_last_error: String,
    /// 账号三张表上次写盘的内容，用来算同步差量。
    account_baseline: Option<AccountSnapshot>,
    /// 上次看到的同步 revision；拉取改写过本地库就重载状态。
    sync_revision: i64,
    /// 界面语言（汉语 / 英语 / 西班牙语）。用 sync_ 前缀持久化，
    /// 避免被 persist() 的 `DELETE ... NOT LIKE 'sync%'` 清掉。
    language: Language,
    /// 语言切换弹窗是否打开（导航栏「语言」入口触发）。
    language_dialog: bool,
    /// 改密表单：旧密码 / 新密码 / 确认新密码。
    pwd_old: String,
    pwd_new: String,
    pwd_confirm: String,
    pwd_error: Option<String>,
    /// 正在等服务器返回改密结果；期间禁用提交，避免重复请求。
    pwd_pending: bool,
    /// 改密后台线程结果接收端（ureq 阻塞，不能在 UI 线程调用）。
    pwd_rx: Option<Receiver<sync::ChangePasswordOutcome>>,
    /// 版本检查：后台线程结果接收端、待展示的新版本与是否强制更新。
    update_rx: Option<Receiver<sync::UpdateCheckOutcome>>,
    update_checked: bool,
    update_info: Option<sync::UpdateInfo>,
    update_forced: bool,
    /// 规则设置底部「查看当前版本号」弹窗是否打开。
    version_window: bool,
    /// 弹窗内手动「检查更新」请求进行中。
    version_checking: bool,
    /// 手动检查的最近结果：`Ok(Some(info))` 有新版本，`Ok(None)` 已是最新，
    /// `Err(reason)` 检查失败；`None` 表示还没有结果（正在查）。
    version_result: Option<Result<Option<sync::UpdateInfo>, String>>,
    /// 手动检查的后台线程接收端（与启动检查的 `update_rx` 分开，互不干扰）。
    version_rx: Option<Receiver<sync::UpdateCheckOutcome>>,
    /// 同步死信明细弹窗是否打开与缓存内容。
    dead_letter_window: bool,
    dead_letters: Vec<sync::DeadLetter>,
    /// 死信弹窗里「清空全部」的二次确认状态。
    dead_letter_clear_confirm: bool,
    /// 从备份恢复弹窗：是否打开、备份文件列表（路径、文件名、字节数）、待确认恢复的文件。
    restore_window: bool,
    restore_files: Vec<(PathBuf, String, u64)>,
    restore_pending: Option<PathBuf>,
    /// 应用内下载更新包（Android）：后台线程结果接收端与「正在下载」标记。
    update_download_rx: Option<Receiver<sync::UpdateDownloadOutcome>>,
    update_downloading: bool,
    /// 店铺管理页草稿：进入页面时从 rules 灌入，点「更新」时写回。
    store_draft: StoreDraft,
    /// 本会话是否已从 rules 初始化过店铺草稿（进入店铺管理页时置 true）。
    store_draft_ready: bool,
}

/// Touch inertia bookkeeping for the scrollable content.
///
/// egui only starts its kinetic scroll when `pointer.velocity()` is non-zero on
/// the release frame, which on Android is usually already decayed to zero (the
/// finger is lifted between two frames). We therefore track the finger
/// ourselves and inject the remaining velocity into the scroll area.
#[derive(Default)]
struct Fling {
    last_pos: Option<Pos2>,
    last_time: f64,
    /// Finger velocity, points per second.
    hand: Vec2,
    /// Remaining scroll velocity to inject; positive `y` scrolls down.
    scroll: Vec2,
}

/// Chinese month labels, in calendar order, for the 月度总结 filters.
const MONTH_NAMES: [&str; 12] = [
    "一月", "二月", "三月", "四月", "五月", "六月",
    "七月", "八月", "九月", "十月", "十一月", "十二月",
];

fn month_index(name: &str) -> usize {
    MONTH_NAMES
        .iter()
        .position(|m| *m == name)
        .map(|i| i + 1)
        .unwrap_or(12)
}

/// `2026-01` — the date prefix orders of a given month share.
fn month_prefix(year: &str, month: usize) -> String {
    format!("{year}-{month:02}")
}

/// Sales, customer winnings and seller commission for one period. The
/// reference screen calls `sales - expense` the 余额 (balance).
#[derive(Clone, Copy, Default)]
struct MonthlyTotals {
    sales: f64,
    winnings: f64,
    commission: f64,
}

impl MonthlyTotals {
    fn expense(&self) -> f64 {
        self.winnings + self.commission
    }

    fn balance(&self) -> f64 {
        self.sales - self.expense()
    }

    fn add(&mut self, other: Self) {
        self.sales += other.sales;
        self.winnings += other.winnings;
        self.commission += other.commission;
    }
}

/// `B/. 962.00` — Balboa figures in the reference carry no thousands separator.
fn balboa(value: f64) -> String {
    let value = if value.abs() < 0.005 { 0.0 } else { value };
    format!("B/. {value:.2}")
}

fn monthly_figure(value: f64) -> String {
    let value = if value.abs() < 0.005 { 0.0 } else { value };
    format!("{value:.2}")
}

/// Painter::text has no bold flag (the bundled fonts have no bold face), so a
/// second pass offset by a fraction of a point gives the headline its weight.
fn paint_month_bold(
    painter: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: &str,
    size: f32,
    color: Color32,
) {
    let font = FontId::proportional(size);
    painter.text(pos, align, text, font.clone(), color);
    painter.text(pos + Vec2::new(0.6, 0.0), align, text, font, color);
}

fn paint_month_arrow(painter: &egui::Painter, center: Pos2, radius: f32, up: bool, color: Color32) {
    painter.circle_filled(center, radius, color);
    let dir = if up { -1.0 } else { 1.0 };
    let head = Pos2::new(center.x, center.y + dir * radius * 0.55);
    let base_y = center.y + dir * radius * 0.02;
    painter.add(egui::Shape::convex_polygon(
        vec![
            head,
            Pos2::new(center.x + radius * 0.42, base_y),
            Pos2::new(center.x - radius * 0.42, base_y),
        ],
        Color32::WHITE,
        Stroke::NONE,
    ));
    let stem = Rect::from_min_max(
        Pos2::new(center.x - radius * 0.17, (base_y).min(center.y - dir * radius * 0.5)),
        Pos2::new(center.x + radius * 0.17, (base_y).max(center.y - dir * radius * 0.5)),
    );
    painter.rect_filled(stem, 0.0, Color32::WHITE);
}

/// Rounded, outlined combo box used by the three 月度总结 filters.
/// 中奖单子页的圆角下拉框：白底灰边、左侧文字、右侧灰色小三角，点击弹出选项。
fn winning_select(
    ui: &mut egui::Ui,
    salt: &str,
    rect: Rect,
    value: &mut String,
    options: &[String],
    scale: f32,
) {
    let response = ui.interact(rect, ui.id().with(("winning_select", salt)), Sense::click());
    let painter = ui.painter().clone();
    let radius = 14.0 * scale;
    painter.rect_filled(rect, radius, Color32::WHITE);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.2_f32, WIN_BORDER),
        egui::StrokeKind::Inside,
    );
    let label_color = if value == "所有店铺" {
        Color32::from_rgb(138, 138, 138)
    } else {
        Color32::BLACK
    };
    let label = td(value);
    painter.text(
        Pos2::new(rect.left() + 16.0 * scale, rect.center().y),
        Align2::LEFT_CENTER,
        label.as_str(),
        FontId::proportional(16.0 * scale),
        label_color,
    );
    let arrow = Pos2::new(rect.right() - 22.0 * scale, rect.center().y + 1.0 * scale);
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(arrow.x - 5.0 * scale, arrow.y - 3.0 * scale),
            Pos2::new(arrow.x + 5.0 * scale, arrow.y - 3.0 * scale),
            Pos2::new(arrow.x, arrow.y + 3.5 * scale),
        ],
        Color32::from_rgb(150, 150, 150),
        Stroke::NONE,
    ));
    let popup_id = ui.make_persistent_id(("winning_popup", salt));
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    egui::popup::popup_below_widget(
        ui,
        popup_id,
        &response,
        egui::popup::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(rect.width() - 6.0);
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                for option in options {
                    if ui
                        .selectable_label(value == option, RichText::new(td(option)).size(13.0))
                        .clicked()
                    {
                        *value = option.clone();
                    }
                }
            });
        },
    );
}

fn monthly_select(
    ui: &mut egui::Ui,
    salt: &str,
    rect: Rect,
    value: &mut String,
    options: &[String],
    scale: f32,
) {
    let response = ui.interact(rect, ui.id().with(("monthly_select", salt)), Sense::click());
    let painter = ui.painter().clone();
    let radius = rect.height() * 0.5;
    painter.rect_filled(rect, radius, Color32::from_rgb(250, 250, 250));
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0_f32, Color32::from_rgb(154, 154, 154)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(rect.left() + 18.0 * scale, rect.center().y),
        Align2::LEFT_CENTER,
        td(value).as_str(),
        FontId::proportional(15.0 * scale),
        INK,
    );
    let a = Pos2::new(rect.right() - 22.0 * scale, rect.center().y);
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(a.x - 5.0 * scale, a.y - 2.5 * scale),
            Pos2::new(a.x + 5.0 * scale, a.y - 2.5 * scale),
            Pos2::new(a.x, a.y + 3.5 * scale),
        ],
        Color32::from_rgb(140, 140, 140),
        Stroke::NONE,
    ));

    let popup_id = ui.make_persistent_id(("monthly_popup", salt));
    if response.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    egui::popup::popup_below_widget(
        ui,
        popup_id,
        &response,
        egui::popup::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(rect.width() - 6.0);
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                for option in options {
                    if ui
                        .selectable_label(value == option, RichText::new(td(option)).size(13.0))
                        .clicked()
                    {
                        *value = option.clone();
                    }
                }
            });
        },
    );
}

/// Spanish warning printed under the QR code, transcribed verbatim from the
/// reference receipt. The last three lines are set heavier in the original.
/// 小票文本里的二维码占位行：屏幕预览绘制成点阵，ESC/POS 打印时替换成栅格指令。
const RECEIPT_QR_MARKER: &str = "{{SANBIAO_QR}}";

const AVISO_LINES: [&str; 10] = [
    "Revise su comprobante al ser",
    "emitido, de contener algun",
    "reclamo hacerlo de",
    "inmediato ya que el sistema",
    "permite corregirlo. NO ESPERE",
    "a que juegue el sorteo para",
    "reclamar y querer cobrar.",
    "Número que no este en",
    "elcomprobante, numero que",
    "NO SERA PAGADO",
];

/// 下一张落单的单号：取现有 `127-xxxx` 单号里最大的数字再加一。
/// 不能用 `orders.len() + 187`：删过单之后列表长度和最大单号脱节，
/// 新单号会撞上已有单号；而本地 `orders.id` 与云端 `orders` 主键都是 id，
/// 同号下单会导致两条记录互相覆盖、号码被合并到同一单。
fn next_order_id(orders: &[Order]) -> String {
    let max = orders
        .iter()
        .filter_map(|order| order.id.strip_prefix("127-"))
        .filter_map(|tail| tail.parse::<u32>().ok())
        .max()
        .unwrap_or(186);
    format!("127-{:04}", max + 1)
}

/// 订单编号展示值：优先用落单时随机生成并入库的 `ticket_no`（1 字母 + 12
/// 数字）；老订单没有该字段时，回退到由 id+日期派生出的稳定值，保证同一单
/// 每次显示一致。
fn order_no(order: &Order) -> String {
    if !order.ticket_no.is_empty() {
        return order.ticket_no.clone();
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in order.id.as_bytes().iter().chain(order.date.as_bytes()) {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("g{:012}", hash % 1_000_000_000_000)
}

/// 单号输入归一化：去掉空格 / 连字符 / 下划线并转大写，方便用户直接粘贴
/// 或手输（`s3015...` 与 `S3015...` 视为同一单）。
fn normalize_order_query(raw: &str) -> String {
    raw.chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '-' && *ch != '_')
        .flat_map(|ch| ch.to_uppercase())
        .collect()
}

/// 输入是否指向这笔订单：完整单号（忽略大小写 / 分隔符）、订单 id，或省略
/// 开头字母后只输入的 12 位数字部分。
fn order_matches_query(order: &Order, query: &str) -> bool {
    let no = normalize_order_query(&order_no(order));
    if no == query {
        return true;
    }
    let id = normalize_order_query(&order.id);
    if id == query {
        return true;
    }
    let digits = no.trim_start_matches(|ch: char| ch.is_ascii_alphabetic());
    !digits.is_empty() && digits.len() < no.len() && digits == query
}

/// 在落单记录里按单号找一笔可恢复的订单：跳过已删除（作废）的单。
fn find_restorable_order<'a>(orders: &'a [Order], raw: &str) -> Option<&'a Order> {
    let query = normalize_order_query(raw);
    if query.is_empty() {
        return None;
    }
    orders
        .iter()
        .find(|order| !order.voided && order_matches_query(order, &query))
}

/// 落单时随机生成的订单编号：1 个大写英文字母 + 12 位随机数字。字母用随机
/// 源、数字用纳秒时间 + 递增序号散列，保证连开多单也不撞号。随订单入库并
/// 云同步，是订单在界面与云端数据库里的正式编号。
fn new_ticket_no() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NONCE: AtomicU64 = AtomicU64::new(0);
    // 字母表避开易混字符（0/O、1/I 等），只用清晰的大写字母。
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = NONCE.fetch_add(1, Ordering::Relaxed);
    let seed = format!("{nanos}|{}|{seq}", std::process::id());
    let hash = fnv64(seed.as_bytes());
    let letter = LETTERS[(hash % LETTERS.len() as u64) as usize] as char;
    // 从 hash 里抽出低位 48 位当 12 位十进制数字（不足补零）。
    let digits = hash % 1_000_000_000_000;
    format!("{letter}{digits:012}")
}

fn fnv64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// 落单时生成的随机令牌：纳秒时间 + 进程号 + 递增序号，保证同一秒连开多单
/// 也不会撞码。令牌随订单入库并同步到云端，扫码时用它反查订单。
fn new_qr_token(order_id: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NONCE: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let seq = NONCE.fetch_add(1, Ordering::Relaxed);
    let seed = format!("{order_id}|{nanos}|{}|{seq}", std::process::id());
    format!("{:016x}", fnv64(seed.as_bytes()))
}

/// 老订单（升级前落的单）没有令牌：用单号+日期推一个稳定值，界面和扫码都
/// 认同一份，不会出现「同一单每次打开二维码都变」。
fn order_qr_token(order: &Order) -> String {
    if !order.qr_token.is_empty() {
        return order.qr_token.clone();
    }
    format!("{:016x}", fnv64(format!("{}|{}", order.id, order.date).as_bytes()))
}

/// 二维码里编码的内容。格式：`SANBIAO:<单号>:<令牌>`。
fn order_qr_payload(order: &Order) -> String {
    format!("SANBIAO:{}:{}", order.id, order_qr_token(order))
}

/// 扫码结果 → 单号。兼容直接输入/扫出纯单号的情况。
fn parse_order_scan(text: &str) -> Option<String> {
    let value = text.trim();
    if let Some(rest) = value.strip_prefix("SANBIAO:") {
        let id = rest.split(':').next().unwrap_or("").trim();
        if !id.is_empty() {
            return Some(id.to_owned());
        }
        return None;
    }
    if value.starts_with("127-") && value[4..].chars().all(|c| c.is_ascii_digit()) {
        return Some(value.to_owned());
    }
    None
}

/// 备注在小票上位于二维码上方。按 58mm 小票约 32 个字符一行换行，
/// 保留用户输入的换行，空备注不占版面。
fn receipt_remark_lines(remark: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in remark.trim().lines() {
        let mut current = String::new();
        for ch in paragraph.trim().chars() {
            current.push(ch);
            if current.chars().count() >= 32 {
                lines.push(std::mem::take(&mut current));
            }
        }
        if !current.trim().is_empty() {
            lines.push(current);
        }
    }
    lines
}

/// 小票行组装（纯函数，方便单测与预览/打印共用）：备注在二维码占位符上方，
/// 顺序与参考图一致；`qr_enabled` 关闭时不输出二维码占位符。
fn receipt_lines(rules: &Rules, order: &Order) -> Vec<String> {
    let weekday = spanish_weekday_name();
    let first = weekday.chars().next().unwrap_or('d');
    let title = format!(
        "{}{}",
        first.to_uppercase().collect::<String>(),
        &weekday[first.len_utf8()..]
    );
    let mut lines = vec![
        title,
        next_sunday_date_string(),
        format!("orderNo: {}", order_no(order)),
        format!("Pedido: {}", order.date),
        format!(
            "Chance {:.2}  Billete {:.2}",
            rules.price_two, rules.price_four
        ),
        "--------------------------------".to_owned(),
        "Numero  Cantidad  Subtotal".to_owned(),
    ];
    let mut total_qty = 0_u32;
    for ticket in &order.tickets {
        let price = match ticket.kind {
            TicketKind::TwoDigit => rules.price_two,
            TicketKind::FourDigit => rules.price_four,
        };
        let subtotal = ticket.quantity as f64 * price;
        total_qty = total_qty.saturating_add(ticket.quantity);
        lines.push(format!(
            "*{}*  {:<8} {:>8.2}",
            ticket.number, ticket.quantity, subtotal
        ));
    }
    lines.push("--------------------------------".to_owned());
    lines.push(format!("Total  {total_qty}  {:.2}", order.total));
    lines.push(format!("-{}-", order.seller));
    lines.extend(receipt_remark_lines(&order.remark));
    if rules.qr_enabled {
        lines.push(RECEIPT_QR_MARKER.to_owned());
    }
    lines.push("AVISO IMPORTANTE".to_owned());
    lines.extend(AVISO_LINES.iter().map(|line| (*line).to_owned()));
    lines
}

/// 用 qrcode 编码器生成真正的二维码点阵（25x25 假图案只留在测试里做对照）。
fn qr_payload_matrix(payload: &str) -> Option<Vec<Vec<bool>>> {
    let code = QrCode::with_error_correction_level(payload, EcLevel::M).ok()?;
    let n = code.width();
    let colors = code.to_colors();
    Some(
        (0..n)
            .map(|y| {
                (0..n)
                    .map(|x| colors[y * n + x] == qrcode::Color::Dark)
                    .collect()
            })
            .collect(),
    )
}

/// A 25x25 QR-looking pattern, deterministic per order. Visual only: the
/// reference screenshot's code carries no scannable payload.
fn qr_matrix(seed: u64) -> Vec<Vec<bool>> {
    const N: usize = 25;
    let mut m = vec![vec![false; N]; N];
    let mut state = seed | 1;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for y in 0..N {
        for x in 0..N {
            m[y][x] = next() % 100 < 48;
        }
    }
    let white = |m: &mut Vec<Vec<bool>>, ox: usize, oy: usize, w: usize, h: usize| {
        for y in oy..(oy + h).min(N) {
            for x in ox..(ox + w).min(N) {
                m[y][x] = false;
            }
        }
    };
    for (ox, oy) in [(0, 0), (N - 7, 0), (0, N - 7)] {
        white(&mut m, ox.saturating_sub(1), oy.saturating_sub(1), 9, 9);
        for dy in 0..7 {
            for dx in 0..7 {
                let edge = dx == 0 || dx == 6 || dy == 0 || dy == 6;
                let core = dx >= 2 && dx <= 4 && dy >= 2 && dy <= 4;
                m[oy + dy][ox + dx] = edge || core;
            }
        }
    }
    for i in 8..N - 8 {
        m[6][i] = i % 2 == 0;
        m[i][6] = i % 2 == 0;
    }
    let (ax, ay) = (N - 9, N - 9);
    white(&mut m, ax, ay, 5, 5);
    for dy in 0..5 {
        for dx in 0..5 {
            m[ay + dy][ax + dx] =
                dx == 0 || dx == 4 || dy == 0 || dy == 4 || (dx == 2 && dy == 2);
        }
    }
    m[N - 8][8] = true;
    for i in 0..9 {
        if i != 6 {
            m[8][i] = next() % 3 == 0;
            m[i][8] = next() % 3 == 0;
        }
    }
    m
}

/// 票据上的可扫描二维码：内容就是订单单号+随机令牌，扫码后可反查中奖情况。
fn paint_receipt_qr(painter: &egui::Painter, rect: Rect, payload: &str) {
    let matrix = qr_payload_matrix(payload).unwrap_or_else(|| qr_matrix(fnv64(payload.as_bytes())));
    let n = matrix.len();
    let cell = rect.width() / n as f32;
    for (y, row) in matrix.iter().enumerate() {
        for (x, dark) in row.iter().enumerate() {
            if *dark {
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(rect.min.x + x as f32 * cell, rect.min.y + y as f32 * cell),
                        Vec2::splat(cell * 1.02),
                    ),
                    0.0,
                    Color32::BLACK,
                );
            }
        }
    }
}

/// The two golden `發` seal icons flanking "Domingo" in the reference.
fn paint_seal(painter: &egui::Painter, rect: Rect, s: f32) {
    painter.rect_filled(rect, 2.0 * s, SEAL_GOLD);
    painter.rect_stroke(
        rect,
        2.0 * s,
        Stroke::new(0.8 * s, SEAL_GOLD_EDGE),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let r = rect.width() * 0.31;
    painter.circle_filled(c, r, SEAL_RED);
    painter.circle_stroke(c, r, Stroke::new(0.7 * s, Color32::from_rgb(120, 30, 26)));
    painter.text(
        c,
        Align2::CENTER_CENTER,
        "發",
        FontId::proportional(19.0 * s),
        Color32::from_rgb(255, 228, 155),
    );
    for (dx, dy) in [(0.16_f32, 0.16_f32), (0.84, 0.16), (0.16, 0.84), (0.84, 0.84)] {
        painter.circle_filled(
            Pos2::new(rect.min.x + rect.width() * dx, rect.min.y + rect.height() * dy),
            1.1 * s,
            SEAL_GOLD_EDGE,
        );
    }
}

impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot_path: Option<PathBuf>,
        initial_page: Page,
    ) -> Self {
        // 排查用：`--sync-once` 直接推送 + 拉取一次再退出，不进入 UI 循环。
        if std::env::args().any(|arg| arg == "--sync-once") {
            match sync::run_once(&database_path()) {
                Ok(note) => println!("[sync] {note}"),
                Err(err) => println!("[sync] failed: {err}"),
            }
            std::process::exit(0);
        }
        #[cfg(target_os = "android")]
        ime::set_ctx(cc.egui_ctx.clone());
        scan::set_ctx(cc.egui_ctx.clone());
        printer::set_ctx(cc.egui_ctx.clone());
        configure_fonts(&cc.egui_ctx);
        configure_style(&cc.egui_ctx);

        let (db, rules, sellers, stores, orders, draws) = Self::open_state();
        // 打印设备是「本机」配置：不放进 Rules，不参与云同步，各设备独立。
        let printer_device = db
            .as_ref()
            .and_then(|connection| setting_value(connection, "printer_device"))
            .unwrap_or_default();
        let accounts = load_accounts(db.as_ref());
        let users = load_manage_users(db.as_ref());
        // 登录一律由服务器裁决（/v1/auth/login）：本地 accounts 只是展示用的缓存，
        // 不再负责放行。`--autologin` 后门已删除；`--login` 只预填表单，截图脚本
        // 同样走服务器校验，拿不到服务器结果就停在登录页。
        let harness_login = login_argument();
        // 启动时一律未登录；截图脚本登录后跳回 --page 指定页，校验放到
        // LoginOutcome 处理里按服务器返回的 role 做。
        let page = initial_page;
        let drawer_initial_open = std::env::args().any(|arg| arg == "--drawer");
        let user_edit = if new_user_argument() {
            Some(blank_user_edit(&users))
        } else {
            user_edit_argument().and_then(|index| {
                users.get(index).map(|u| UserEdit {
                    index,
                    is_new: false,
                    name: u.name.clone(),
                    account: u.account.clone(),
                    password: String::new(),
                    commission: u.commission.clone(),
                    limit_two: u.limit_for(2).to_string(),
                    limit_four: u.limit_for(4).to_string(),
                    new_digits: String::new(),
                    new_limit: String::new(),
                })
            })
        };
        let summary_date = orders
            .iter()
            .map(order_day)
            .filter(|day| day != "今天")
            .max()
            .unwrap_or_default();
        // 首次 persist() 的 diff 基线 = 刚从磁盘读出来的状态。
        let loaded = Some(PersistedState {
            rules: rules.clone(),
            orders: orders.clone(),
            sellers: sellers.clone(),
            stores: stores.clone(),
            printer_device: printer_device.clone(),
        });
        // 设备标识要先落库，后台线程第一次推送才带得上。
        if let Some(connection) = db.as_ref() {
            sync::ensure_device_id(connection);
            // 账号体系首次启用同步时整体推一次，新设备才拉得到登录账号。
            sync::seed_accounts_once(connection);
        }
        // 外部配置文件导入：免去在手机上敲 48 位令牌（见 sync::PROVISION_PATHS）。
        if let Some(note) = sync::import_provision_file(&database_path()) {
            input_log(&format!("[sync] {note}"));
            println!("[sync] {note}");
        }
        let (sync_url, sync_token, sync_enabled) = match db.as_ref() {
            Some(connection) => (
                setting_value(connection, "sync_url")
                    .unwrap_or_else(|| sync::DEFAULT_BASE_URL.to_owned()),
                setting_value(connection, "sync_token").unwrap_or_default(),
                setting_value(connection, "sync_enabled")
                    .map(|value| value == "1")
                    .unwrap_or(false),
            ),
            None => (sync::DEFAULT_BASE_URL.to_owned(), String::new(), false),
        };
        let sync_handle = sync::SyncHandle::start(
            database_path(),
            if cfg!(target_os = "android") { "android" } else { "desktop" },
        );
        let sync_revision = sync_handle.status().revision;
        let language = db
            .as_ref()
            .and_then(|connection| setting_value(connection, "sync_language"))
            .map(|code| Language::from_code(&code))
            .unwrap_or_default();
        // 账号表不走 persist 的全量重写，差量基线就是刚加载出来的这份。
        let account_baseline = Some(AccountSnapshot {
            accounts: accounts.clone(),
            users: users.clone(),
        });

        let last_login_user = load_last_login_user(db.as_ref());
        let auth_prefill = harness_login
            .as_ref()
            .map(|(u, _)| u.clone())
            .unwrap_or_else(|| last_login_user.clone());
        let focus_password = harness_login.is_none() && !auth_prefill.is_empty();
        // 上次扫码/查询后停留在兑奖页的订单：切页、重载或重启后仍展示，
        // 直到重新扫码/查询或退出登录。
        let redeem_order = load_redeem_order(db.as_ref())
            .filter(|id| orders.iter().any(|order| &order.id == id && !order.voided));
        let mut app = Self {
            page,
            rules,
            orders,
            sellers,
            stores,
            draws,
            winners_history_tab: false,
            winners_detail: win_detail_argument(),
            draft_tickets: draft_argument(),
            entry_kind: if page == Page::FullEntry {
                TicketKind::FourDigit
            } else {
                TicketKind::TwoDigit
            },
            entry_number: String::new(),
            draft_ticket_no: String::new(),
            full_grid: vec![String::new(); 100],
            full_synced: false,
            order_remark: remark_argument().unwrap_or_default(),
            remark_open: false,
            new_order_shift: 0.0,
            draft_slip_open: std::env::args().any(|arg| arg == "--slip-open"),
            slip_data: None,
            slip_share_pending: std::env::args().any(|arg| arg == "--slip-share"),
            slip_share_waiting: false,
            slip_receipt_rect: None,
            slip_share_out: std::env::args()
                .collect::<Vec<_>>()
                .windows(2)
                .find(|pair| pair[0] == "--slip-share-out")
                .map(|pair| PathBuf::from(&pair[1])),
            paste_open: std::env::args().any(|arg| arg == "--paste-open"),
            paste_mode: if std::env::args().any(|arg| arg == "--paste-mode-qty") {
                PasteMode::QtyNumber
            } else {
                PasteMode::NumberQty
            },
            paste_input: paste_text_argument().unwrap_or_default(),
            printer_devices: Vec::new(),
            printer_list_loaded: false,
            printer_connecting: None,
            printer_connected: false,
            printer_device,
            printer_pending_print: None,
            restore_open: std::env::args().any(|arg| arg == "--restore-open"),
            restore_input: restore_text_argument().unwrap_or_default(),
            order_search: String::new(),
            order_filter: OrderFilter::All,
            winning_date: String::new(),
            winning_store: "所有店铺".to_owned(),
            winning_scope: "团体汇总".to_owned(),
            winning_redeemed: std::env::args().any(|arg| arg == "--winning-redeemed"),
            winning_detail: None,
            redeem_search: String::new(),
            redeem_order,
            selected_order: order_detail_argument(),
            print_order: None,
            print_connect_confirm: false,
            lock_confirm: None,
            draw_save_confirm: None,
            editing_order: None,
            edit_tickets: Vec::new(),
            toast: None,
            people_date: String::new(),
            people_store: "所有店铺".to_owned(),
            people_seller: String::new(),
            accounts,
            current_user: None,
            current_store: String::new(),
            summary_date,
            summary_store: "所有店铺".to_owned(),
            summary_seller: "全部销售员".to_owned(),
            summary_sort_by_number: true,
            drawer_open: drawer_initial_open,
            drawer_progress: if drawer_initial_open { 1.0 } else { 0.0 },
            drawer_tick: None,
            drawer_preview: std::env::args()
                .collect::<Vec<_>>()
                .windows(2)
                .find(|pair| pair[0] == "--drawer-progress")
                .and_then(|pair| pair[1].parse::<f32>().ok())
                .map(|value| value.clamp(0.0, 1.0)),
            // --login 只预填表单；校验仍走服务器，和真人点登录完全同一条路。
            auth_username: auth_prefill,
            auth_password: harness_login.as_ref().map(|(_, p)| p.clone()).unwrap_or_default(),
            auth_error: None,
            auth_pending: false,
            focus_password,
            login_rx: None,
            harness_page: harness_login.as_ref().map(|_| initial_page),
            readonly_reason: None,
            db,
            persisted: None,
            loaded,
            screenshot_path,
            frame_count: 0,
            screenshot_requested: false,
            screenshot_saved: false,
            order_delete_confirm: order_delete_confirm_argument(),
            logout_confirm: std::env::args().any(|arg| arg == "--logout-confirm"),
            focus_epoch: 0,
            pending_focus_reset: false,
            ime_enter_pending: false,
            fling: Fling::default(),
            initial_scroll: scroll_argument(),
            monthly_year: "2026".to_owned(),
            monthly_month: "十二月".to_owned(),
            monthly_scope: "团体汇总".to_owned(),
            users,
            user_edit,
            sync: sync_handle,
            sync_url: sync_url.clone(),
            sync_token: sync_token.clone(),
            sync_enabled,
            sync_last_error: String::new(),
            account_baseline,
            sync_revision,
            language,
            language_dialog: false,
            pwd_old: String::new(),
            pwd_new: String::new(),
            pwd_confirm: String::new(),
            pwd_error: None,
            pwd_pending: false,
            pwd_rx: None,
            update_rx: None,
            update_checked: false,
            update_info: None,
            update_forced: false,
            version_window: false,
            version_checking: false,
            version_result: None,
            version_rx: None,
            dead_letter_window: false,
            dead_letters: Vec::new(),
            dead_letter_clear_confirm: false,
            restore_window: false,
            restore_files: Vec::new(),
            restore_pending: None,
            update_download_rx: None,
            update_downloading: false,
            store_draft: StoreDraft::default(),
            store_draft_ready: false,
        };
        // 截图 harness 直接落到店铺管理页时，草稿也要有初值。
        if app.page == Page::StoreManage {
            app.store_draft = StoreDraft::from_rules(&app.rules);
            app.store_draft_ready = true;
        }
        // 启动即落在落单页（截图 harness）时也要有本单编号，电子单才能显示 orderNo。
        if app.page == Page::NewOrder && app.draft_ticket_no.is_empty() {
            app.draft_ticket_no = new_ticket_no();
        }
        // 截图 harness 的 --slip-open：用草稿直接铺一张电子单预览（不走落单写库）。
        if app.draft_slip_open {
            let number = app.draft_ticket_no.clone();
            let pedido = format!("{} {}", local_date_string(), local_time_secs_string());
            let payload = format!(
                "SANBIAO:{number}:{:016x}",
                fnv64(format!("draft|{number}|{pedido}").as_bytes())
            );
            app.slip_data = Some(SlipData {
                number,
                pedido,
                payload,
                tickets: app.draft_tickets.clone(),
                remark: app.order_remark.clone(),
            });
        }
        // 把启动读到的语言写入线程局部，首帧绘制前所有 t() 调用就已是正确语言。
        i18n::set_current(language);
        // 启动时先预热一条到云端的 TLS 连接：用户填账号密码的几秒里
        // 握手已在后台完成，点登录时走同一个 Agent 的连接池直接复用。
        // /v1/health 无需令牌；即使失败也不影响正常登录（大不了重新握手）。
        sync::warmup_async(&sync_url);
        // 本机记住的登录会话：退出 App 后再打开直接回到上次账号，不用重新
        // 输密码；停用/到期仍由本地许可闸门拦截，退出登录会清除会话。
        // 截图 harness 默认不自动恢复，避免影响登录页截图；可用 --auto-login 验证。
        let auto_restore = app.screenshot_path.is_none()
            || std::env::args().any(|arg| arg == "--auto-login");
        if harness_login.is_none() && auto_restore {
            app.restore_remembered_session();
        }
        // 截图 harness：--login 预填了账号密码，启动时就走一次服务器校验，
        // 和真人点登录完全同一条路径（拿不到服务器结果就停在登录页）。
        if let Some((user, pass)) = harness_login {
            app.login_rx = Some(sync::login_async(
                &sync_url, &sync_token, &user, &pass,
            ));
            app.auth_pending = true;
        }
        // Dev-only 桌面截图旁路：服务器校验在无外网的开发机上会失败，截图脚本
        // 用 `--harness-session <账号>` 直接从本地 accounts 建立会话以便拍页面。
        // `#[cfg(not(android))]` 保证这段绝不进 APK，真机登录逻辑完全不受影响。
        #[cfg(not(target_os = "android"))]
        if app.screenshot_path.is_some() {
            if let Some(user) = harness_session_argument() {
                let role = app
                    .accounts
                    .iter()
                    .find(|a| a.username == user)
                    .map(|a| a.role)
                    .unwrap_or(AccountRole::Employee);
                let store = app
                    .accounts
                    .iter()
                    .find(|a| a.username == user)
                    .map(|a| a.store.clone())
                    .unwrap_or_default();
                let (_, readonly) = license_gate(app.db.as_ref(), &user, role);
                app.current_user = Some(user);
                app.current_store = store;
                app.readonly_reason = readonly;
                app.harness_page = None;
            }
        }
        // 桌面验证用：模拟点击「电子单」——先落单保存，再打开预览。
        // 本机未设锁单时间时临时设一个今晚的期限，让落单窗口处于开放状态。
        #[cfg(not(target_os = "android"))]
        if app.current_user.is_some()
            && app.page == Page::NewOrder
            && std::env::args().any(|arg| arg == "--slip-save")
            && !app.draft_tickets.is_empty()
        {
            if app.rules.order_lock_at.is_empty() {
                app.rules.order_lock_at = format!("{} 23:59:59", local_date_string());
            }
            app.open_draft_slip();
        }
        // 桌面截图验证用：`--demo-orders` 铺一组与落单记录参考图一致的演示订单
        // （含已删除、带删除时间的行），只在内存里，不落库也不入同步队列。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--demo-orders") {
            app.orders = demo_order_rows();
            app.persisted = Some(PersistedState {
                rules: app.rules.clone(),
                orders: app.orders.clone(),
                sellers: app.sellers.clone(),
                stores: app.stores.clone(),
                printer_device: app.printer_device.clone(),
            });
        }
        // 桌面截图验证用：`--demo-winning` 铺一组与中奖单子参考图一致的演示订单
        // （未兑奖 6 笔 + 已兑奖 6 笔），只在内存里，不落库也不入同步队列。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--demo-winning") {
            app.orders = demo_winning_rows();
            app.persisted = Some(PersistedState {
                rules: app.rules.clone(),
                orders: app.orders.clone(),
                sellers: app.sellers.clone(),
                stores: app.stores.clone(),
                printer_device: app.printer_device.clone(),
            });
        }
        // 桌面截图验证用：`--demo-winning-ref` 铺一组与中奖单子详情参考图一致的
        // 演示数据（开奖号码 7124/3577/4935，一标 14 / 三标 2），配合
        // `--winning-detail <单号>` 打开对应订单的详情弹窗。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--demo-winning-ref") {
            app.rules.drawn_first = "7124".to_owned();
            app.rules.drawn_second = "3577".to_owned();
            app.rules.drawn_third = "4935".to_owned();
            app.rules.chance_first = 14.0;
            app.rules.chance_third = 2.0;
            app.orders = demo_winning_ref_rows();
            app.persisted = Some(PersistedState {
                rules: app.rules.clone(),
                orders: app.orders.clone(),
                sellers: app.sellers.clone(),
                stores: app.stores.clone(),
                printer_device: app.printer_device.clone(),
            });
        }
        // 桌面截图验证用：`--demo-redeem-ref` 铺一笔与兑奖页参考图一致的订单
        // （订单号 1797449328382、落单号码 *20*|5 *16*|5 *81*|5、合计 3.75），
        // 配合 `--page redeem --scan-result SANBIAO:demo-redeem-ref:x` 拍扫码后的
        // 兑奖详情表。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--demo-redeem-ref") {
            app.rules.drawn_first = "7124".to_owned();
            app.rules.drawn_second = "3577".to_owned();
            app.rules.drawn_third = "4935".to_owned();
            app.rules.chance_first = 14.0;
            app.rules.chance_third = 2.0;
            app.orders = demo_redeem_ref_rows();
            app.persisted = Some(PersistedState {
                rules: app.rules.clone(),
                orders: app.orders.clone(),
                sellers: app.sellers.clone(),
                stores: app.stores.clone(),
                printer_device: app.printer_device.clone(),
            });
        }
        #[cfg(not(target_os = "android"))]
        if let Some(query) = winning_detail_argument() {
            let found = app
                .orders
                .iter()
                .find(|order| {
                    order.id == query || order_no(order).eq_ignore_ascii_case(&query)
                })
                .map(|order| (order.id.clone(), order.redeemed));
            if let Some((id, redeemed)) = found {
                app.winning_detail = Some(id);
                app.winning_redeemed = redeemed;
            }
        }
        // 桌面验证用：`--restore-apply` 模拟在 TT 弹窗里输入 `--restore-text`
        // 的单号并确认，直接走恢复路径（配合 --demo-orders 拍恢复后的落单页）。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--restore-apply") {
            let text = app.restore_input.clone();
            let _ = app.restore_order_by_no(&text);
            app.restore_open = false;
        }
        // 桌面验证用：`--scan-result <payload>` 模拟摄像头扫到一张订单二维码，
        // 经 update() 的扫码结果队列走与真机完全相同的恢复路径。
        #[cfg(not(target_os = "android"))]
        if let Some(text) = scan_result_argument() {
            scan::push_dev(&text);
        }
        // 桌面验证用：`--toast <text>` 预置一条顶部提示，复现长文案撑宽页面的问题。
        #[cfg(not(target_os = "android"))]
        if let Some(text) = toast_argument() {
            app.toast = Some(text);
        }
        // 桌面验证用：`--demo-lock-reached` 把锁单时间设到过去，模拟已锁单、
        // 可录入开奖号码的状态（用于截取中奖信息录入页）。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--demo-lock-reached") {
            app.rules.order_lock_at = "2026-12-18 15:00:00".to_owned();
            app.persisted = Some(PersistedState {
                rules: app.rules.clone(),
                orders: app.orders.clone(),
                sellers: app.sellers.clone(),
                stores: app.stores.clone(),
                printer_device: app.printer_device.clone(),
            });
        }
        // 桌面验证用：`--draw-confirm` 打开「保存开奖号码」确认弹窗。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--draw-confirm") {
            app.draw_save_confirm = Some([
                app.rules.drawn_first.clone(),
                app.rules.drawn_second.clone(),
                app.rules.drawn_third.clone(),
            ]);
        }
        // 桌面验证用：`--demo-printer` 铺一组已配对蓝牙打印机并标记已连接，
        // 用于截取真实设备列表样式的蓝牙打印页。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--demo-printer") {
            app.printer_devices = vec![
                ("POS-58 蓝牙打印机".to_owned(), "AA:BB:CC:DD:EE:01".to_owned()),
                ("Xprinter XP-P322".to_owned(), "AA:BB:CC:DD:EE:02".to_owned()),
                ("佳博 GP-58 小票机".to_owned(), "AA:BB:CC:DD:EE:03".to_owned()),
            ];
            app.printer_list_loaded = true;
            app.printer_device = "POS-58 蓝牙打印机|AA:BB:CC:DD:EE:01".to_owned();
            app.printer_connected = true;
        }
        // 桌面验证用：`--drawer-disconnect` 直接走抽屉「断开打印机」的断开逻辑
        // （配合 --demo-printer 确认设备已清空、提示已断开）。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--drawer-disconnect") && app.disconnect_printer() {
            app.toast = Some(t("已断开打印设备").to_owned());
        }
        // 桌面验证用：`--demo-update` / `--demo-update-forced` 直接打开更新弹窗。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--demo-update" || arg == "--demo-update-forced") {
            app.update_checked = true;
            app.update_info = Some(sync::UpdateInfo {
                version_code: APP_VERSION_CODE + 1,
                version_name: "0.11.30".to_owned(),
                apk_url: "https://admin.sanbiaolaoduo.com/download/sanbiao-lite-0.11.30-arm64.apk"
                    .to_owned(),
                sha256: String::new(),
                notes: "1. 新增版本检查与更新弹窗\n2. 优化云端同步速度\n3. 修复若干界面问题".to_owned(),
                min_version_code: 0,
                published_at: "2026-12-19 10:00".to_owned(),
            });
            app.update_forced = std::env::args().any(|arg| arg == "--demo-update-forced");
        }
        // 桌面验证用：`--version-dialog`（检查中）/ `--version-dialog-latest`
        // （已是最新）/ `--version-dialog-new`（发现新版本）/ `--version-dialog-error`
        // （检查失败）打开规则设置底部的「当前版本号」弹窗并预置对应状态。
        #[cfg(not(target_os = "android"))]
        {
            let has = |flag: &str| std::env::args().any(|arg| arg == flag);
            if has("--version-dialog")
                || has("--version-dialog-latest")
                || has("--version-dialog-new")
                || has("--version-dialog-error")
            {
                app.update_checked = true;
                app.version_window = true;
                app.version_checking = false;
                if has("--version-dialog-latest") {
                    app.version_result = Some(Ok(None));
                } else if has("--version-dialog-new") {
                    app.version_result = Some(Ok(Some(sync::UpdateInfo {
                        version_code: APP_VERSION_CODE + 1,
                        version_name: "0.11.30".to_owned(),
                        apk_url:
                            "https://admin.sanbiaolaoduo.com/download/sanbiao-lite-0.11.30-arm64.apk"
                                .to_owned(),
                        sha256: String::new(),
                        notes: "1. 规则设置底部新增查看当前版本号与检查更新\n2. 优化云端同步速度"
                            .to_owned(),
                        min_version_code: 0,
                        published_at: "2026-12-19 10:00".to_owned(),
                    })));
                } else if has("--version-dialog-error") {
                    app.version_result = Some(Err("网络连接失败".to_owned()));
                } else {
                    app.version_checking = true;
                }
            }
        }
        // 桌面验证用：`--version-dialog-live` 真正发起一次线上检查（走网络）。
        #[cfg(not(target_os = "android"))]
        if std::env::args().any(|arg| arg == "--version-dialog-live") {
            app.update_checked = true;
            app.open_version_window();
        }
        // 桌面验证用：`--dead-letter-window` 打开死信明细弹窗；
        // `--export-backup` 启动即导出一次备份。
        #[cfg(not(target_os = "android"))]
        if app.screenshot_path.is_some() {
            let has = |flag: &str| std::env::args().any(|arg| arg == flag);
            if has("--dead-letter-window") {
                app.dead_letters = sync::dead_letters(&database_path());
                app.dead_letter_window = true;
            }
            if has("--export-backup") {
                app.export_backup();
            }
            if has("--restore-backup-window") {
                app.open_restore_window();
            }
            // `--import-backup <path>`：启动即从指定备份文件恢复，便于自动化验证。
            let args: Vec<String> = std::env::args().collect();
            if let Some(i) = args.iter().position(|a| a == "--import-backup") {
                if let Some(path) = args.get(i + 1) {
                    app.restore_backup_file(&PathBuf::from(path));
                }
            }
        }
        app
    }

    fn open_state() -> (Option<Connection>, Rules, Vec<Seller>, Vec<Store>, Vec<Order>, Vec<DrawRecord>) {
        let mut rules = Rules::default();
        let mut sellers = seed_sellers();
        let mut stores = seed_stores();
        // 不再注入演示订单：假单会经 persist() 写进本地库并推到云端。
        // 订单一律来自本地 SQLite / 云端同步，首次安装就是空列表。
        let mut orders: Vec<Order> = Vec::new();
        let mut draws: Vec<DrawRecord> = Vec::new();
        // 桌面端没有 Android 那个「入口先建 data 目录」的步骤，这里补上：
        // 目录不存在时 SQLite 直接打不开文件，会静默退化成纯种子模式。
        let path = database_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let db = Connection::open(path).ok();
        if let Some(connection) = &db {
            init_schema(connection);
            load_rules(connection, &mut rules);
            load_orders(connection, &mut orders);
            // 销售人员跟后台管理系统的员工走同一条链路：后台把员工同步成
            // `accounts` + `manage_users`，这里 join 回来当销售员列表；只有
            // 本机还没拿到任何账号数据（新装未同步）时才退回旧 sellers 表。
            match load_linked_sellers(connection, rules.seller_commission) {
                Some(linked) => sellers = linked,
                None => load_sellers(connection, &mut sellers),
            }
            // 店铺跟后台会员的门店字段走同一条链路：后台把员工的 store 同步到
            // `accounts.store`，这里取不重复门店当店铺列表；只有本机还没拿到
            // 任何账号（新装未同步）时才退回旧的本地 stores 表。
            match load_linked_stores(connection) {
                Some(linked) => stores = linked,
                None => load_stores(connection, &mut stores),
            }
            load_draws(connection, &mut draws);
        }

        (db, rules, sellers, stores, orders, draws)
    }

    /// 计入经营统计的订单：作废单（voided）留在列表里留痕，但不算钱。
    fn counted_orders(&self) -> impl Iterator<Item = &Order> {
        self.orders.iter().filter(|order| !order.voided)
    }
    fn total_sales(&self) -> f64 {
        self.counted_orders().map(|order| order.total).sum()
    }

    fn total_commission(&self) -> f64 {
        self.counted_orders().map(|order| order.commission).sum()
    }

    fn order_winnings(&self, order: &Order) -> f64 {
        order_winnings_for(&self.rules, order)
    }

    fn ticket_winnings(&self, ticket: &Ticket) -> f64 {
        ticket_winnings_for(&self.rules, ticket)
    }

    fn total_unredeemed(&self) -> f64 {
        self.counted_orders()
            .filter(|order| !order.redeemed)
            .map(|order| self.order_winnings(order))
            .sum()
    }

    fn total_redeemed(&self) -> f64 {
        self.counted_orders()
            .filter(|order| order.redeemed)
            .map(|order| self.order_winnings(order))
            .sum()
    }

    fn draft_total(&self) -> f64 {
        self.draft_tickets
            .iter()
            .map(|ticket| match ticket.kind {
                TicketKind::TwoDigit => ticket.quantity as f64 * self.rules.price_two,
                TicketKind::FourDigit => ticket.quantity as f64 * self.rules.price_four,
            })
            .sum()
    }

    /// Reserves the soft keyboard's footprint as a bottom panel so the page — and
    /// the navigation bar above it — stay clear of it. The window itself is not
    /// resized (`adjustNothing`), which keeps the surface from flickering.
    fn keyboard_gap(&self, ctx: &egui::Context) {
        let height = keyboard_height();
        if height > 4.0 {
            egui::TopBottomPanel::bottom("keyboard_gap")
                .exact_height(height)
                .resizable(false)
                .frame(Frame::new().fill(BG))
                .show(ctx, |_| {});
        }
    }

    fn set_page(&mut self, page: Page) {
        // Employee accounts cannot be navigated to the three admin-only pages,
        // even if a stale id or a dev argument asks for one.
        if !page.allowed(self.current_role()) {
            return;
        }
        if self.page != page {
            // Leaving a page must drop the text focus: otherwise the old field
            // keeps "sticky" focus on Android and the soft keyboard pops right
            // back up over the new page.
            self.pending_focus_reset = true;
            self.focus_epoch = self.focus_epoch.wrapping_add(1);
        }
        self.page = page;
        if page == Page::NewOrder {
            // 进入落单页时准备本单编号：还没落单就沿用已生成的编号，避免用户
            // 录号码途中编号跳变；从未生成过时才新生成一个。
            if self.draft_ticket_no.is_empty() {
                self.draft_ticket_no = new_ticket_no();
            }
        }
        if page == Page::FullEntry {
            // 落单页也写同一份草稿，回到输入全单时按草稿重新铺一次号码表；
            // 输入行默认 4 位数（号码表已经覆盖全部 2 位数）。
            self.full_synced = false;
            self.entry_kind = TicketKind::FourDigit;
            self.entry_number.clear();
        }
        self.selected_order = None;
        self.toast = None;
        self.drawer_open = false;
        self.remark_open = false;
        self.new_order_shift = 0.0;
        self.draft_slip_open = false;
        self.slip_data = None;
        self.slip_share_pending = false;
        self.slip_share_waiting = false;
        self.paste_open = false;
        self.restore_open = false;
        self.winning_detail = None;
        self.draw_save_confirm = None;
        // 删除确认绑在当时的列表下标上，切页后必须作废，免得删错行。
        self.order_delete_confirm = None;
    }

    /// Sample the finger while it is down and convert the release into a scroll
    /// velocity. egui's own kinetic scrolling needs `pointer.velocity()` to be
    /// non-zero on the release frame, which almost never happens on a phone, so
    /// we measure it ourselves and hand it to the scroll area in `apply_fling`.
    fn track_fling(&mut self, ctx: &egui::Context) {
        let (pos, down, released, time) = ctx.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.any_down(),
                i.pointer.any_released(),
                i.time,
            )
        });
        if down {
            if let (Some(p), Some(last)) = (pos, self.fling.last_pos) {
                let dt = (time - self.fling.last_time).max(0.001) as f32;
                let instant = (p - last) / dt;
                // Smoothed so a single jittery frame cannot fling the page.
                self.fling.hand = self.fling.hand * 0.55 + instant * 0.45;
            }
            self.fling.last_pos = pos;
            self.fling.last_time = time;
            self.fling.scroll = Vec2::ZERO;
        } else {
            if released && self.fling.hand.length() > 200.0 {
                let builtin = ctx.input(|i| i.pointer.velocity());
                // If egui already captured a velocity its own kinetic scroll will
                // run; adding ours would double the speed.
                if builtin.length() < 1.0 {
                    self.fling.scroll = self.fling.hand;
                    ctx.request_repaint();
                }
            }
            self.fling.last_pos = None;
            self.fling.hand = Vec2::ZERO;
        }
    }

    /// Feed the remaining fling velocity into the enclosing scroll area.
    fn apply_fling(&mut self, ui: &mut egui::Ui) {
        if self.fling.scroll == Vec2::ZERO {
            return;
        }
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        ui.scroll_with_delta_animation(
            self.fling.scroll * dt,
            egui::style::ScrollAnimation::none(),
        );
        let decay = 0.90_f32.powf(dt * 60.0);
        self.fling.scroll *= decay;
        if self.fling.scroll.length() < 24.0 {
            self.fling.scroll = Vec2::ZERO;
        } else {
            ui.ctx().request_repaint();
        }
    }

    fn auth_screen(&mut self, ui: &mut egui::Ui) {
        let user_id = egui::Id::new("auth-username");
        let pass_id = egui::Id::new("auth-password");
        if self.focus_password {
            ui.memory_mut(|m| m.request_focus(pass_id));
            self.focus_password = false;
        }

        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(60.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 30.0, GOLD);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "三",
                FontId::proportional(26.0),
                NAV,
            );
            ui.add_space(11.0);
            ui.label(RichText::new(t("三标捞多D")).size(22.0).strong().color(INK));
            ui.add_space(1.0);
            ui.label(RichText::new(t("简洁经营台")).size(11.5).color(MUTED));
            ui.add_space(22.0);

            let card_width = ui.available_width().min(348.0);
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(14.0)
                .inner_margin(Margin::symmetric(20, 22))
                .show(ui, |ui| {
                    ui.set_width((card_width - 40.0).max(240.0));
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.label(RichText::new(t("登录")).size(17.0).strong().color(INK));
                        ui.add_space(2.0);
                        ui.label(RichText::new(t("用门店账号进入经营台")).size(11.0).color(MUTED));
                        ui.add_space(18.0);

                        auth_field_label(ui, t("用户名"));
                        ui.add_space(6.0);
                        let user_field = soft_text_field(
                            ui,
                            user_id,
                            &mut self.auth_username,
                            t("请输入用户名"),
                            false,
                            46.0,
                        );
                        if user_field.changed {
                            self.auth_error = None;
                        }
                        ui.add_space(14.0);

                        auth_field_label(ui, t("密码"));
                        ui.add_space(6.0);
                        let pass_field = soft_text_field(
                            ui,
                            pass_id,
                            &mut self.auth_password,
                            t("请输入密码"),
                            true,
                            46.0,
                        );
                        if pass_field.changed {
                            self.auth_error = None;
                        }

                        // Reserved row: the error must not shift the layout.
                        ui.add_space(8.0);
                        let (error_rect, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 16.0),
                            Sense::hover(),
                        );
                        if let Some(error) = &self.auth_error {
                            ui.painter().text(
                                Pos2::new(error_rect.left(), error_rect.top()),
                                Align2::LEFT_TOP,
                                error,
                                FontId::proportional(11.0),
                                CORAL,
                            );
                        }

                        ui.add_space(4.0);
                        let ready = !self.auth_username.trim().is_empty()
                            && !self.auth_password.is_empty()
                            && !self.auth_pending;
                        let label = if self.auth_pending {
                            t("登录中")
                        } else {
                            t("登录")
                        };
                        let button = egui::Button::new(
                            RichText::new(label).size(14.0).strong().color(Color32::WHITE),
                        )
                        .fill(if ready {
                            TEAL
                        } else {
                            Color32::from_rgb(176, 186, 199)
                        })
                        .corner_radius(9.0);
                        let pressed = ui
                            .add_sized([ui.available_width(), 46.0], button)
                            .clicked();
                        if pressed || pass_field.submitted {
                            self.submit_auth();
                        } else if user_field.submitted {
                            if self.auth_password.is_empty() {
                                // 用户名框回车且密码还没填：跳到密码框，不直接提交。
                                self.focus_password = true;
                            } else {
                                self.submit_auth();
                            }
                        }
                    });
                });
        });
    }

    fn submit_auth(&mut self) {
        if self.auth_pending {
            return;
        }
        let username = self.auth_username.trim().to_owned();
        let password = self.auth_password.clone();
        if username.is_empty() || password.is_empty() {
            return;
        }
        // 账号密码不再本地比对：后台管理系统才是权威，交给服务器裁决。
        // ureq 阻塞，放到后台线程；结果在 update() 里 poll 处理。
        self.auth_pending = true;
        self.auth_error = None;
        self.login_rx = Some(sync::login_async(
            &self.sync_url,
            &self.sync_token,
            &username,
            &password,
        ));
    }

    /// 取回后台线程的登录校验结果。只有服务器判定通过才放行，
    /// 账号被后台删除/改密、或断网，都停在登录页。
    fn poll_login(&mut self) {
        let Some(rx) = self.login_rx.as_ref() else {
            return;
        };
        let outcome = match rx.try_recv() {
            Ok(outcome) => outcome,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.login_rx = None;
                self.auth_pending = false;
                self.auth_error = Some(t("校验线程异常退出，请重试").to_owned());
                return;
            }
        };
        self.login_rx = None;
        self.auth_pending = false;
        match outcome {
            sync::LoginOutcome::Authenticated {
                username,
                store,
                role,
                position,
                license,
                server_time,
                sync_token,
            } => {
                let role = AccountRole::from_str(&role);
                // 登录成功即按服务器时间校准本机时钟：锁单截止时刻与落单页
                // 倒计时都基于这个统一基准，各端算出的剩余时间才会一致。
                if server_time > 0 {
                    if let Some(db) = self.db.as_ref() {
                        sync::note_server_time(db, server_time);
                    }
                }
                // 期限闸门用服务器下发的许可行，和后台的停用/到期口径一致。
                let license_row = license.map(|lic| LicenseRow {
                    license_start: lic.license_start,
                    license_end: lic.license_end,
                    active: lic.active,
                });
                let (blocked, readonly) =
                    license_decision_row(license_row.as_ref(), role, &local_date_string());
                if let Some(reason) = blocked {
                    self.auth_password.clear();
                    sync_ime_host("");
                    self.readonly_reason = None;
                    self.auth_error = Some(reason);
                    return;
                }
                // 记住登录：写入本机会话（下次启动自动恢复）与上次登录账号
                // （退出登录后回填登录页用户名）。账号用服务器返回的规范写法。
                if let Some(db) = self.db.as_ref() {
                    save_last_login_user(Some(db), &username);
                    save_remembered_session(Some(db), &username, &store, role);
                }
                self.focus_password = false;
                self.readonly_reason = readonly;
                self.current_user = Some(username);
                self.current_store = store;
                self.auth_error = None;
                self.clear_auth_fields();
                // 服务器下发的同步令牌落库并立刻启用同步：新装设备不再需要
                // 手工推送 sync.json，登录成功即具备云同步能力。
                if !sync_token.trim().is_empty() {
                    if let Some(db) = self.db.as_ref() {
                        sync::remember_login_token(db, &sync_token);
                    }
                    self.sync_token = sync_token;
                    self.sync_enabled = true;
                    self.sync.wake();
                }
                // 服务器回带 position：同步本地展示用的 accounts 画像，
                // 让侧栏角色、销售员归属等和后台保持一致。
                self.adopt_remote_account(
                    self.current_user.clone().unwrap_or_default(),
                    self.current_store.clone(),
                    role,
                    position,
                );
                let target = self.harness_page.take().unwrap_or(Page::Summary);
                let target = if target.allowed(role) { target } else { Page::Summary };
                self.set_page(target);
                #[cfg(target_os = "android")]
                ime::force_hide();
            }
            sync::LoginOutcome::BadCredentials(reason) => {
                self.auth_password.clear();
                // 隐藏 EditText 里还留着刚才输错的密码：不同步清空，用户重输
                // 时输入法会把旧密码和新字符整串送回来。
                sync_ime_host("");
                self.auth_error = Some(reason);
                // 密码已清空：把焦点移回密码框，直接重输。
                self.focus_password = true;
            }
            sync::LoginOutcome::Error(reason) => {
                self.auth_error = Some(reason);
            }
        }
    }

    /// 用服务器返回的账号画像覆盖本地展示缓存（不写库、不触发同步）：
    /// 只影响角色/门店/排序这些展示字段，权威数据始终在后台。
    fn adopt_remote_account(&mut self, username: String, store: String, role: AccountRole, position: i64) {
        if username.is_empty() {
            return;
        }
        if let Some(existing) = self.accounts.iter_mut().find(|a| a.username == username) {
            existing.store = store.clone();
            existing.role = role;
        } else {
            let placeholder = Account {
                username: username.clone(),
                password: String::new(),
                store: store.clone(),
                role,
            };
            self.accounts.push(placeholder.clone());
            // 这只是登录后补的展示占位（密码为空），不能算本地改动：同步进基线，
            // 否则下一次 save_account_hierarchy 会把它当成新账号推上云，用空密码
            // 覆盖 D1 里的真实密码。等云端 pull 下发真实行后会整体重读覆盖。
            if let Some(baseline) = self.account_baseline.as_mut() {
                if !baseline.accounts.iter().any(|a| a.username == username) {
                    baseline.accounts.push(placeholder);
                }
            }
        }
        let _ = position; // 排序展示暂不消费，保留字段以便后续复用。
    }

    fn clear_auth_fields(&mut self) {
        self.auth_username.clear();
        self.auth_password.clear();
        sync_ime_host("");
    }

    /// 提交改密：服务器 D1 裁决旧密码，ureq 阻塞放到后台线程。
    fn submit_password_change(&mut self) {
        if self.pwd_pending {
            return;
        }
        let old_password = self.pwd_old.clone();
        let new_password = self.pwd_new.clone();
        let confirm = self.pwd_confirm.clone();
        let username = self.current_user.clone().unwrap_or_default();
        if username.is_empty() || old_password.is_empty() {
            return;
        }
        if new_password.len() < 4 || new_password.len() > 64 {
            self.pwd_error = Some(t("新密码长度需在 4 到 64 位之间").to_owned());
            return;
        }
        if new_password != confirm {
            self.pwd_error = Some(t("两次输入的新密码不一致").to_owned());
            return;
        }
        if new_password == old_password {
            self.pwd_error = Some(t("新密码不能与旧密码相同").to_owned());
            return;
        }
        self.pwd_pending = true;
        self.pwd_error = None;
        self.pwd_rx = Some(sync::change_password_async(
            &self.sync_url,
            &self.sync_token,
            &username,
            &old_password,
            &new_password,
        ));
    }

    /// 取回改密结果。成功后更新本地 accounts 密码与基线（否则下次账号
    /// 体系 diff 会把旧密码推回云端覆盖），并清空表单、关闭弹窗。
    fn poll_password_change(&mut self) {
        let Some(rx) = self.pwd_rx.as_ref() else {
            return;
        };
        let outcome = match rx.try_recv() {
            Ok(outcome) => outcome,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.pwd_rx = None;
                self.pwd_pending = false;
                self.pwd_error = Some(t("改密线程异常退出，请重试").to_owned());
                return;
            }
        };
        self.pwd_rx = None;
        self.pwd_pending = false;
        match outcome {
            sync::ChangePasswordOutcome::Ok {
                server_time,
                password_hash,
            } => {
                let new_password = self.pwd_new.clone();
                // 服务器返回的 p2$ 哈希优先；老版本 Worker 没返回时本地按同一
                // 算法（PBKDF2-HMAC-SHA256）生成，保证本地与 D1 存的都是哈希。
                let stored_hash = if password::is_hashed(&password_hash) {
                    password_hash
                } else {
                    password::hash_new_password(&new_password)
                };
                let username = self.current_user.clone().unwrap_or_default();
                // 校准时间。
                if server_time > 0 {
                    if let Some(db) = self.db.as_ref() {
                        sync::note_server_time(db, server_time);
                    }
                }
                // 同步内存 + 磁盘 + 基线，避免旧密码被 diff 推回。
                if let Some(account) = self.accounts.iter_mut().find(|a| a.username == username) {
                    account.password = stored_hash.clone();
                }
                if let Some(baseline) = self.account_baseline.as_mut() {
                    if let Some(account) = baseline.accounts.iter_mut().find(|a| a.username == username) {
                        account.password = stored_hash.clone();
                    }
                }
                if let Some(db) = self.db.as_ref() {
                    let _ = db.execute(
                        "UPDATE accounts SET password = ?1 WHERE username = ?2",
                        rusqlite::params![stored_hash, username],
                    );
                }
                self.pwd_old.clear();
                self.pwd_new.clear();
                self.pwd_confirm.clear();
                sync_ime_host("");
                self.pwd_error = None;
                // 改密成功留在页面，表单已清空；toast 提示需用新密码登录。
                self.toast = Some(t("密码已修改，请用新密码登录").to_owned());
            }
            sync::ChangePasswordOutcome::Rejected(reason) => {
                self.pwd_error = Some(reason);
            }
            sync::ChangePasswordOutcome::Error(reason) => {
                self.pwd_error = Some(reason);
            }
        }
    }

    /// 启动时查一次线上版本清单（后台线程，不阻塞界面）。结果回来后按
    /// 「是否强制 / 是否已点过稍后」决定要不要弹更新窗；网络失败静默忽略。
    fn poll_update(&mut self) {
        let Some(rx) = self.update_rx.as_ref() else {
            return;
        };
        let outcome = match rx.try_recv() {
            Ok(outcome) => outcome,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.update_rx = None;
                return;
            }
        };
        self.update_rx = None;
        if let sync::UpdateCheckOutcome::Available(info) = outcome {
            let skipped = self.update_skipped_version();
            match sync::update_prompt(APP_VERSION_CODE, skipped, &info) {
                sync::UpdatePrompt::None => {}
                sync::UpdatePrompt::Optional => {
                    self.update_info = Some(info);
                    self.update_forced = false;
                }
                sync::UpdatePrompt::Forced => {
                    self.update_info = Some(info);
                    self.update_forced = true;
                }
            }
        }
    }

    fn update_skipped_version(&self) -> u32 {
        self.db
            .as_ref()
            .and_then(|connection| setting_value(connection, UPDATE_SKIPPED_KEY))
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(0)
    }

    fn remember_update_skipped(&self, version_code: u32) {
        if let Some(connection) = self.db.as_ref() {
            save_setting(connection, UPDATE_SKIPPED_KEY, &version_code.to_string());
        }
    }

    /// 版本更新弹窗：显示新版本号、更新说明与「稍后 / 立即更新」；
    /// 强制更新时没有关闭按钮也不能点稍后，必须点「立即更新」。
    fn update_window(&mut self, ctx: &egui::Context) {
        let Some(info) = self.update_info.clone() else {
            return;
        };
        let forced = self.update_forced;
        let mut open = true;
        let mut update_now = false;
        let mut later = false;
        let mut window = dialog_window(t("软件更新"));
        if !forced {
            window = window.open(&mut open);
        }
        window.show(ctx, |ui| {
            ui.set_width(300.0);
            ui.label(
                RichText::new(crate::tf!("发现新版本 {}", info.version_name.as_str()))
                    .size(15.0)
                    .strong()
                    .color(INK),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(crate::tf!("当前版本 {}", APP_VERSION_NAME))
                    .size(11.5)
                    .color(MUTED),
            );
            ui.add_space(12.0);
            ui.label(RichText::new(t("更新内容")).size(12.0).strong().color(INK));
            ui.add_space(4.0);
            if info.notes.is_empty() {
                ui.label(RichText::new(t("暂无更新说明")).size(12.0).color(MUTED));
            } else {
                ui.label(RichText::new(info.notes.as_str()).size(12.0).color(MUTED));
            }
            if forced {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(t("此版本为必要更新，更新后才能继续使用"))
                        .size(11.5)
                        .color(CORAL),
                );
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                let button_width = ((ui.available_width() - 8.0) / 2.0).max(96.0);
                if !forced
                    && ui
                        .add_sized(
                            [button_width, 36.0],
                            egui::Button::new(RichText::new(t("稍后")).size(12.5).color(INK))
                                .fill(Color32::from_rgb(242, 242, 237))
                                .corner_radius(7.0),
                        )
                        .clicked()
                {
                    later = true;
                }
                let update_width = if forced {
                    ui.available_width()
                } else {
                    button_width
                };
                let update_label = if self.update_downloading {
                    t("正在下载更新…")
                } else {
                    t("立即更新")
                };
                if ui
                    .add_enabled(
                        !self.update_downloading,
                        egui::Button::new(
                            RichText::new(update_label).size(12.5).strong().color(Color32::WHITE),
                        )
                        .fill(BLUE)
                        .corner_radius(7.0)
                        .min_size(Vec2::new(update_width, 36.0)),
                    )
                    .clicked()
                {
                    update_now = true;
                }
            });
        });

        if update_now {
            self.update_now_action(&info.apk_url, &info.sha256);
            // 可选更新：桌面直接跳浏览器、或 Android 下载完成后再收起弹窗；
            // 强制更新保持弹窗，直到装上新版本重新启动。
            if !forced && !self.update_downloading {
                self.update_info = None;
            }
        } else if (later || !open) && !forced && !self.update_downloading {
            self.remember_update_skipped(info.version_code);
            self.update_info = None;
        }
    }

    /// 点「立即更新」后的动作：Android 在应用内下载并校验 SHA-256 再安装，
    /// 桌面端直接打开浏览器下载。
    #[cfg(target_os = "android")]
    fn update_now_action(&mut self, url: &str, sha256: &str) {
        self.start_update_download(url, sha256);
    }

    #[cfg(not(target_os = "android"))]
    fn update_now_action(&mut self, url: &str, sha256: &str) {
        let _ = sha256;
        open_update_url(url);
    }

    /// 启动应用内下载（Android）：后台线程拉取 APK → 校验 SHA-256 → 落盘。
    fn start_update_download(&mut self, url: &str, sha256: &str) {
        if self.update_downloading {
            return;
        }
        self.update_downloading = true;
        self.update_download_rx = Some(sync::download_update_async(
            url,
            sha256,
            update_apk_path(),
        ));
    }

    /// 收应用内下载结果：校验通过才拉起系统安装器；不通过给出提示、不安装。
    fn poll_update_download(&mut self) {
        let Some(rx) = self.update_download_rx.as_ref() else {
            return;
        };
        let outcome = match rx.try_recv() {
            Ok(outcome) => outcome,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.update_download_rx = None;
                self.update_downloading = false;
                self.toast = Some(t("更新下载线程异常退出，请重试").to_owned());
                return;
            }
        };
        self.update_download_rx = None;
        self.update_downloading = false;
        match outcome {
            sync::UpdateDownloadOutcome::Ready(path) => {
                self.toast = Some(t("安装包校验通过，正在打开安装器").to_owned());
                #[cfg(target_os = "android")]
                crate::ime::call_with_string("installApk", &path);
                #[cfg(not(target_os = "android"))]
                let _ = path;
                if !self.update_forced {
                    self.update_info = None;
                    self.version_window = false;
                }
            }
            sync::UpdateDownloadOutcome::HashMismatch { .. } => {
                self.toast = Some(t("安装包校验失败，已取消安装").to_owned());
            }
            sync::UpdateDownloadOutcome::Error(msg) => {
                self.toast = Some(crate::tf!("下载更新失败：{msg}", msg));
            }
        }
    }

    /// 导出本地数据备份（订单、号码、开奖、规则、账号哈希等）到 JSON 文件。
    /// Android 导出后弹出系统分享面板，方便保存到网盘或发给电脑。
    fn export_backup(&mut self) {
        let Some(db) = self.db.as_ref() else {
            self.toast = Some(t("本地数据库不可用，无法导出").to_owned());
            return;
        };
        let now = self.now_seconds();
        let date = local_date_from_seconds(now);
        let time = local_time_secs_from_seconds(now);
        let stamp = format!("{}-{}", date.replace('-', ""), time.replace(':', ""));
        let exported_at = format!("{date} {time}");
        let dir = self.backup_dir();
        match backup::write_backup_file(
            db,
            &dir,
            &stamp,
            APP_VERSION_NAME,
            APP_VERSION_CODE,
            &exported_at,
        ) {
            Ok(path) => {
                let shown = path.to_string_lossy().into_owned();
                self.toast = Some(crate::tf!("备份已导出：{}", shown));
                #[cfg(target_os = "android")]
                crate::ime::call_with_string("shareFile", &shown);
            }
            Err(err) => {
                self.toast = Some(crate::tf!("导出备份失败：{err}", err));
            }
        }
    }

    /// 打开「当前版本号」弹窗并立即在后台查一次线上清单（不阻塞界面）。
    fn open_version_window(&mut self) {
        self.version_window = true;
        self.start_version_check();
    }

    fn start_version_check(&mut self) {
        self.version_checking = true;
        self.version_result = None;
        self.version_rx = Some(sync::check_update_async(
            sync::DEFAULT_UPDATE_URL,
            APP_VERSION_CODE,
        ));
    }

    /// 收手动「检查更新」的后台结果，写进弹窗状态。
    fn poll_version_check(&mut self) {
        let Some(rx) = self.version_rx.as_ref() else {
            return;
        };
        let outcome = match rx.try_recv() {
            Ok(outcome) => outcome,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.version_rx = None;
                self.version_checking = false;
                self.version_result =
                    Some(Err(t("检查更新线程异常退出，请重试").to_owned()));
                return;
            }
        };
        self.version_rx = None;
        self.version_checking = false;
        self.version_result = Some(version_outcome_result(outcome));
    }

    /// 「当前版本号」弹窗：显示本机版本，展示检查结果，可重新检查或直接更新。
    fn version_window(&mut self, ctx: &egui::Context) {
        if !self.version_window {
            return;
        }
        let mut open = true;
        let mut close = false;
        let mut recheck = false;
        let mut update_now: Option<(String, String)> = None;
        let checking = self.version_checking;
        let result = self.version_result.clone();
        dialog_window(t("当前版本号"))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui.label(
                    RichText::new(crate::tf!(
                        "当前版本 v{}（版本号 {}）",
                        APP_VERSION_NAME,
                        APP_VERSION_CODE
                    ))
                    .size(13.5)
                    .strong()
                    .color(INK),
                );
                ui.add_space(12.0);
                match (&result, checking) {
                    (_, true) => {
                        ui.label(RichText::new(t("正在检查更新…")).size(12.0).color(MUTED));
                    }
                    (Some(Ok(Some(info))), _) => {
                        ui.label(
                            RichText::new(crate::tf!("发现新版本 v{}", info.version_name))
                                .size(14.0)
                                .strong()
                                .color(TEAL),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(t("更新内容")).size(12.0).strong().color(INK));
                        ui.add_space(4.0);
                        if info.notes.is_empty() {
                            ui.label(RichText::new(t("暂无更新说明")).size(12.0).color(MUTED));
                        } else {
                            ui.label(RichText::new(info.notes.as_str()).size(12.0).color(MUTED));
                        }
                        if APP_VERSION_CODE < info.min_version_code {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(t("此版本为必要更新，更新后才能继续使用"))
                                    .size(11.5)
                                    .color(CORAL),
                            );
                        }
                    }
                    (Some(Ok(None)), _) => {
                        ui.label(
                            RichText::new(t("当前已是最新版本")).size(12.5).color(TEAL),
                        );
                    }
                    (Some(Err(err)), _) => {
                        ui.label(
                            RichText::new(crate::tf!("检查更新失败：{err}", err))
                                .size(12.0)
                                .color(CORAL),
                        );
                    }
                    (None, false) => {}
                }
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let button_width = ((ui.available_width() - 8.0) / 2.0).max(96.0);
                    let new_version = matches!(&result, Some(Ok(Some(_))));
                    if ui
                        .add_sized(
                            [button_width, 36.0],
                            egui::Button::new(RichText::new(t("关闭")).size(12.5).color(INK))
                                .fill(Color32::from_rgb(242, 242, 237))
                                .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        close = true;
                    }
                    if new_version {
                        let update_label = if self.update_downloading {
                            t("正在下载更新…")
                        } else {
                            t("立即更新")
                        };
                        if ui
                            .add_enabled(
                                !self.update_downloading,
                                egui::Button::new(
                                    RichText::new(update_label)
                                        .size(12.5)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(BLUE)
                                .corner_radius(7.0)
                                .min_size(Vec2::new(button_width, 36.0)),
                            )
                            .clicked()
                        {
                            update_now = result.as_ref().and_then(|r| match r {
                                Ok(Some(info)) => {
                                    Some((info.apk_url.clone(), info.sha256.clone()))
                                }
                                _ => None,
                            });
                        }
                    } else if !checking
                        && ui
                            .add_sized(
                                [button_width, 36.0],
                                egui::Button::new(
                                    RichText::new(t("检查更新")).size(12.5).color(TEAL),
                                )
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0_f32, TEAL))
                                .corner_radius(7.0),
                            )
                            .clicked()
                    {
                        recheck = true;
                    }
                });
            });

        if update_now.is_some() || close || !open {
            // Android 点了立即更新后下载还在后台跑：保留弹窗显示「正在下载更新…」，
            // 等 poll_update_download 出结果再决定关闭或提示。
            if self.update_downloading && !close && open {
                self.version_window = true;
            } else {
                self.version_window = false;
                self.version_rx = None;
                self.version_checking = false;
            }
        }
        if let Some((url, sha256)) = update_now {
            self.update_now_action(&url, &sha256);
        }
        if recheck {
            self.start_version_check();
        }
    }

    fn logout(&mut self) {
        // 退出登录只清除「记住的会话」，保留上次登录账号用于回填登录页。
        clear_remembered_session(self.db.as_ref());
        self.current_user = None;
        self.current_store.clear();
        self.auth_username = load_last_login_user(self.db.as_ref());
        self.auth_password.clear();
        sync_ime_host("");
        self.auth_error = None;
        self.focus_password = !self.auth_username.is_empty();
        self.readonly_reason = None;
        self.logout_confirm = false;
        self.print_connect_confirm = false;
        self.lock_confirm = None;
        self.draw_save_confirm = None;
        self.remember_redeem_order(None);
        self.page = Page::Summary;
    }

    /// 启动时恢复上次登录会话（本机记住登录）。账号、门店、角色和许可闸门
    /// 都按本地数据复核；停用或到期会清掉会话并回到登录页说明原因。
    fn restore_remembered_session(&mut self) {
        let Some((user, store, role)) = load_remembered_session(self.db.as_ref()) else {
            return;
        };
        let (blocked, readonly) = license_gate(self.db.as_ref(), &user, role);
        if let Some(reason) = blocked {
            clear_remembered_session(self.db.as_ref());
            self.auth_username = user;
            self.auth_password.clear();
            self.auth_error = Some(reason);
            self.focus_password = true;
            return;
        }
        self.adopt_remote_account(user.clone(), store.clone(), role, 0);
        self.current_user = Some(user.clone());
        self.current_store = store;
        self.readonly_reason = readonly;
        self.auth_username = user;
        self.auth_password.clear();
        self.auth_error = None;
        if !self.page.allowed(role) {
            self.page = Page::Summary;
        }
    }

    /// 同步死信明细弹窗：列出被云端反复拒收的行（表、主键、原因、时间），
    /// 可逐条删除或清空全部；关闭后可在设置页点「重试死信」重新入队。
    fn dead_letter_window(&mut self, ctx: &egui::Context) {
        if !self.dead_letter_window {
            return;
        }
        let mut open = true;
        let mut delete_seq: Option<i64> = None;
        let mut confirm_clear = false;
        let mut do_clear = false;
        let confirming = self.dead_letter_clear_confirm;
        dialog_window(t("死信明细"))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(320.0);
                if self.dead_letters.is_empty() {
                    ui.label(RichText::new(t("暂无死信")).size(12.0).color(MUTED));
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            for item in &self.dead_letters {
                                let when = local_date_from_seconds(item.created_at / 1000);
                                let clock = local_time_secs_from_seconds(item.created_at / 1000);
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(format!("{} · {}", item.tbl, item.pk))
                                                .size(12.0)
                                                .strong()
                                                .color(INK),
                                        );
                                        ui.label(
                                            RichText::new(format!("{when} {clock} · {}", item.error))
                                                .size(11.0)
                                                .color(CORAL),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(t("删除")).size(11.0).color(CORAL),
                                                )
                                                .fill(SURFACE)
                                                .stroke(Stroke::new(1.0_f32, CORAL))
                                                .corner_radius(6.0)
                                                .min_size(Vec2::new(48.0, 28.0)),
                                            )
                                            .clicked()
                                        {
                                            delete_seq = Some(item.seq);
                                        }
                                    });
                                });
                                ui.add_space(8.0);
                            }
                        });
                }
                ui.add_space(12.0);
                if !self.dead_letters.is_empty() {
                    let clear_label = if confirming {
                        t("确认清空全部？")
                    } else {
                        t("清空全部")
                    };
                    if ui
                        .add_sized(
                            [ui.available_width(), 34.0],
                            egui::Button::new(RichText::new(clear_label).size(12.5).color(CORAL))
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0_f32, CORAL))
                                .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        if confirming {
                            do_clear = true;
                        } else {
                            confirm_clear = true;
                        }
                    }
                    ui.add_space(8.0);
                }
                if ui
                    .add_sized(
                        [ui.available_width(), 34.0],
                        egui::Button::new(RichText::new(t("关闭")).size(12.5).color(INK))
                            .fill(Color32::from_rgb(242, 242, 237))
                            .corner_radius(7.0),
                    )
                    .clicked()
                {
                    self.dead_letter_window = false;
                }
            });
        if let Some(seq) = delete_seq {
            if sync::delete_dead_letter(&database_path(), seq) {
                self.dead_letters.retain(|item| item.seq != seq);
                self.dead_letter_clear_confirm = false;
                self.toast = Some(t("已删除该条死信").to_owned());
            }
        }
        if confirm_clear {
            self.dead_letter_clear_confirm = true;
        }
        if do_clear {
            let removed = sync::clear_dead_letters(&database_path());
            self.dead_letters.clear();
            self.dead_letter_clear_confirm = false;
            self.toast = Some(crate::tf!("已清空死信（{} 条）", removed));
        }
        if !open {
            self.dead_letter_window = false;
            self.dead_letter_clear_confirm = false;
        }
    }

    /// 本地备份目录：数据目录下的 `backup/`。
    fn backup_dir(&self) -> PathBuf {
        base_data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("backup")
    }

    /// 打开「从备份恢复」弹窗并刷新备份文件列表。
    fn open_restore_window(&mut self) {
        self.restore_files = backup::list_backup_files(&self.backup_dir());
        self.restore_pending = None;
        self.restore_window = true;
    }

    /// 从指定备份文件恢复本地数据：事务内清空并导入，成功后刷新内存并触发同步。
    fn restore_backup_file(&mut self, path: &PathBuf) {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) => {
                self.toast = Some(crate::tf!("读取备份失败：{err}", err));
                return;
            }
        };
        let Some(db) = self.db.as_ref() else {
            self.toast = Some(t("本地数据库不可用，无法恢复").to_owned());
            return;
        };
        match backup::restore_from_json(db, &text) {
            Ok(summary) => {
                self.reload_from_db();
                self.restore_window = false;
                self.restore_pending = None;
                self.sync.wake();
                self.toast = Some(crate::tf!("已恢复备份：{}", summary.describe()));
            }
            Err(err) => {
                self.toast = Some(crate::tf!("恢复备份失败：{err}", err));
            }
        }
    }

    /// 从备份恢复弹窗：列出备份目录里的 JSON 备份，选中后二次确认再恢复。
    fn restore_window(&mut self, ctx: &egui::Context) {
        if !self.restore_window {
            return;
        }
        let mut open = true;
        let mut chosen: Option<PathBuf> = None;
        let mut confirmed = false;
        let mut cancelled = false;
        dialog_window(t("从备份恢复"))
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_width(340.0);
                if let Some(pending) = self.restore_pending.clone() {
                    let name = pending
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(t("确认恢复该备份？"))
                            .size(13.0)
                            .strong()
                            .color(INK),
                    );
                    ui.label(RichText::new(name).size(11.5).color(MUTED));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(t(
                            "恢复会覆盖当前本地的订单、开奖记录、规则与账号，并触发一次云同步；此操作不可撤销。",
                        ))
                        .size(11.5)
                        .color(CORAL),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add_sized(
                                [160.0, 34.0],
                                egui::Button::new(
                                    RichText::new(t("确认恢复")).size(12.5).color(Color32::WHITE),
                                )
                                .fill(CORAL)
                                .corner_radius(7.0),
                            )
                            .clicked()
                        {
                            confirmed = true;
                        }
                        if ui
                            .add_sized(
                                [160.0, 34.0],
                                egui::Button::new(RichText::new(t("取消")).size(12.5).color(INK))
                                    .fill(Color32::from_rgb(242, 242, 237))
                                    .corner_radius(7.0),
                            )
                            .clicked()
                        {
                            cancelled = true;
                        }
                    });
                } else if self.restore_files.is_empty() {
                    ui.label(
                        RichText::new(t("备份目录里还没有备份文件，请先导出备份"))
                            .size(12.0)
                            .color(MUTED),
                    );
                    ui.add_space(12.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 34.0],
                            egui::Button::new(RichText::new(t("关闭")).size(12.5).color(INK))
                                .fill(Color32::from_rgb(242, 242, 237))
                                .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        self.restore_window = false;
                    }
                } else {
                    ui.label(
                        RichText::new(t("选择要恢复的备份文件："))
                            .size(11.5)
                            .color(MUTED),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for (path, name, size) in &self.restore_files {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(name).size(11.5).strong().color(INK));
                                        ui.label(
                                            RichText::new(format!("{:.1} KB", *size as f64 / 1024.0))
                                                .size(10.5)
                                                .color(MUTED),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(t("恢复")).size(12.0).color(TEAL),
                                                )
                                                .fill(SURFACE)
                                                .stroke(Stroke::new(1.0_f32, TEAL))
                                                .corner_radius(7.0)
                                                .min_size(Vec2::new(72.0, 30.0)),
                                            )
                                            .clicked()
                                        {
                                            chosen = Some(path.clone());
                                        }
                                    });
                                });
                                ui.add_space(6.0);
                            }
                        });
                    ui.add_space(10.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 34.0],
                            egui::Button::new(RichText::new(t("关闭")).size(12.5).color(INK))
                                .fill(Color32::from_rgb(242, 242, 237))
                                .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        self.restore_window = false;
                    }
                }
            });
        if let Some(path) = chosen {
            self.restore_pending = Some(path);
        }
        if cancelled {
            self.restore_pending = None;
        }
        if confirmed {
            if let Some(path) = self.restore_pending.take() {
                self.restore_backup_file(&path);
            }
        }
        if !open {
            self.restore_window = false;
            self.restore_pending = None;
        }
    }

    /// Confirmation for the two manual 退出登录 buttons. A mis-tap on the phone
    /// should not silently end the session and lose unsaved form state.
    fn logout_window(&mut self, ctx: &egui::Context) {
        if !self.logout_confirm {
            return;
        }
        let mut open = true;
        let mut confirmed = false;
        let mut cancelled = false;
        dialog_window(t("退出登录"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(290.0);
                ui.label(
                    RichText::new(t("确定要退出登录吗？"))
                        .size(14.5)
                        .strong()
                        .color(INK),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(t("退出后需要重新输入账号和密码。"))
                        .size(11.5)
                        .color(MUTED),
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let button_width = ((ui.available_width() - 8.0) / 2.0).max(96.0);
                    if ui
                        .add_sized(
                            [button_width, 34.0],
                            egui::Button::new(RichText::new(t("取消")).size(12.5).color(INK))
                                .fill(Color32::from_rgb(242, 242, 237))
                                .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        cancelled = true;
                    }
                    if ui
                        .add_sized(
                            [button_width, 34.0],
                            egui::Button::new(
                                RichText::new(t("确认退出"))
                                    .size(12.5)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(CORAL)
                            .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        confirmed = true;
                    }
                });
            });

        if confirmed {
            self.logout();
        } else if cancelled || !open {
            self.logout_confirm = false;
        }
    }

    /// 导航栏「语言」入口：三语单选弹窗。选中后立即切换、写回设置并关闭。
    fn language_window(&mut self, ctx: &egui::Context) {
        if !self.language_dialog {
            return;
        }
        let mut open = true;
        let mut picked: Option<Language> = None;
        dialog_window(t("选择界面语言"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui.label(
                    RichText::new(t("选择界面语言"))
                        .size(15.0)
                        .strong()
                        .color(INK),
                );
                ui.add_space(4.0);
                ui.label(RichText::new(t("切换语言后界面立即更新。")).size(11.0).color(MUTED));
                ui.add_space(12.0);
                for lang in [Language::Chinese, Language::English, Language::Spanish] {
                    let label = if lang == self.language {
                        format!("✓  {}", lang.native_name())
                    } else {
                        lang.native_name().to_owned()
                    };
                    let selected = lang == self.language;
                    let button = egui::Button::new(
                        RichText::new(label)
                            .size(13.0)
                            .strong()
                            .color(if selected { Color32::WHITE } else { INK }),
                    )
                    .fill(if selected { TEAL } else { Color32::from_rgb(242, 242, 237) })
                    .corner_radius(8.0);
                    if ui.add_sized([ui.available_width(), 40.0], button).clicked() {
                        picked = Some(lang);
                    }
                    ui.add_space(6.0);
                }
            });

        if let Some(lang) = picked {
            self.language = lang;
            i18n::set_current(lang);
            if let Some(connection) = self.db.as_ref() {
                save_setting(connection, "sync_language", lang.code());
            }
            self.language_dialog = false;
        } else if !open {
            self.language_dialog = false;
        }
    }

    /// 「修改密码」页面：校验旧密码，两次输入新密码一致后提交服务器。
    /// 密码的权威在云端 D1，与登录同源；成功后同步本地副本，避免旧密码被
    /// 账号体系 diff 推回云端覆盖。
    fn change_password_page(&mut self, ui: &mut egui::Ui) {
        let old_id = egui::Id::new("pwd-old");
        let new_id = egui::Id::new("pwd-new");
        let confirm_id = egui::Id::new("pwd-confirm");
        let mut submit = false;

        ui.add_space(8.0);
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(10.0)
            .inner_margin(Margin::symmetric(18, 20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(t("修改密码"))
                        .size(17.0)
                        .strong()
                        .color(INK),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t("修改后需用新密码登录"))
                        .size(11.5)
                        .color(MUTED),
                );
                ui.add_space(16.0);

                auth_field_label(ui, t("旧密码"));
                ui.add_space(4.0);
                let old_field = soft_text_field(
                    ui,
                    old_id,
                    &mut self.pwd_old,
                    t("请输入旧密码"),
                    true,
                    44.0,
                );
                ui.add_space(12.0);

                auth_field_label(ui, t("新密码"));
                ui.add_space(4.0);
                let new_field = soft_text_field(
                    ui,
                    new_id,
                    &mut self.pwd_new,
                    t("请输入新密码"),
                    true,
                    44.0,
                );
                ui.add_space(12.0);

                auth_field_label(ui, t("确认新密码"));
                ui.add_space(4.0);
                let confirm_field = soft_text_field(
                    ui,
                    confirm_id,
                    &mut self.pwd_confirm,
                    t("请再次输入新密码"),
                    true,
                    44.0,
                );
                ui.add_space(12.0);

                if let Some(error) = &self.pwd_error {
                    ui.label(RichText::new(error).size(11.5).color(CORAL));
                } else {
                    ui.label(
                        RichText::new(t("新密码长度 4 到 64 位"))
                            .size(11.5)
                            .color(MUTED),
                    );
                }
                ui.add_space(14.0);

                let ready = self.pwd_old.len() >= 4
                    && self.pwd_new.len() >= 4
                    && self.pwd_confirm == self.pwd_new
                    && !self.pwd_pending;
                let submit_label = if self.pwd_pending {
                    t("修改中")
                } else {
                    t("确认修改")
                };
                let submit_button = egui::Button::new(
                    RichText::new(submit_label).size(14.5).strong().color(Color32::WHITE),
                )
                .fill(if ready { TEAL } else { Color32::from_rgb(176, 186, 199) })
                .corner_radius(9.0);
                if ui
                    .add_sized([ui.available_width(), 44.0], submit_button)
                    .clicked()
                {
                    submit = true;
                }
                ui.add_space(8.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 38.0],
                        egui::Button::new(RichText::new(t("取消")).size(13.5).color(INK))
                            .fill(Color32::from_rgb(242, 242, 237))
                            .corner_radius(9.0),
                    )
                    .clicked()
                {
                    self.set_page(Page::Summary);
                }
                // 输入框回车也提交。
                if old_field.submitted || new_field.submitted || confirm_field.submitted {
                    submit = true;
                }
            });

        if submit {
            self.submit_password_change();
        }
        ui.add_space(16.0);
    }

    /// 未连接打印设备时点「打印」的引导弹窗：去蓝牙页连接，或取消。
    fn print_connect_window(&mut self, ctx: &egui::Context) {
        if !self.print_connect_confirm {
            return;
        }
        let mut open = true;
        let mut go_bluetooth = false;
        let mut cancelled = false;
        dialog_window(t("未连接打印设备"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(290.0);
                ui.label(
                    RichText::new(t("尚未连接打印设备"))
                        .size(14.5)
                        .strong()
                        .color(INK),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(t("请先连接蓝牙打印设备，再打印查看的订单小票。"))
                        .size(11.5)
                        .color(MUTED),
                );
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let button_width = ((ui.available_width() - 8.0) / 2.0).max(96.0);
                    if ui
                        .add_sized(
                            [button_width, 34.0],
                            egui::Button::new(RichText::new(t("取消")).size(12.5).color(INK))
                                .fill(Color32::from_rgb(242, 242, 237))
                                .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        cancelled = true;
                    }
                    if ui
                        .add_sized(
                            [button_width, 34.0],
                            egui::Button::new(
                                RichText::new(t("去连接")).size(12.5).strong().color(Color32::WHITE),
                            )
                            .fill(BLUE)
                            .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        go_bluetooth = true;
                    }
                });
            });

        if go_bluetooth {
            self.print_connect_confirm = false;
            self.set_page(Page::Bluetooth);
        } else if cancelled || !open {
            self.print_connect_confirm = false;
        }
    }

    /// 中奖页锁单两操作的确认框：取消则丢弃，确认才写入 rules.order_lock_at
    /// 并给出提示。只有管理员能进中奖页，这里不再单独判角色。
    fn lock_confirm_window(&mut self, ctx: &egui::Context) {
        let Some(action) = self.lock_confirm.clone() else {
            return;
        };
        let mut open = true;
        let mut confirmed = false;
        let mut cancelled = false;
        let title = match action {
            LockAction::Unlock => t("解除锁单"),
            _ => t("锁单确认"),
        };
        dialog_window(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui.label(
                    RichText::new(title)
                        .size(15.0)
                        .strong()
                        .color(INK),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(action.confirm_text())
                        .size(12.0)
                        .color(MUTED),
                );
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    let button_width = ((ui.available_width() - 8.0) / 2.0).max(96.0);
                    if ui
                        .add_sized(
                            [button_width, 36.0],
                            egui::Button::new(
                                RichText::new(t("取消")).size(12.5).color(INK),
                            )
                            .fill(Color32::from_rgb(242, 242, 237))
                            .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        cancelled = true;
                    }
                    if ui
                        .add_sized(
                            [button_width, 36.0],
                            egui::Button::new(
                                RichText::new(t("确认")).size(12.5).strong().color(Color32::WHITE),
                            )
                            .fill(TEAL)
                            .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        confirmed = true;
                    }
                });
            });

        if confirmed {
            // 锁单截止时刻用服务器校准时钟生成；写入 rules 后随 settings.rules
            // 同步上云，各端再按同一基准算剩余时间。
            let now = self.now_seconds();
            let value = action.resolved_value(now);
            let mut message = action.done_message(&value);
            let starts_new_period = lock_starts_new_period(&action);
            if starts_new_period {
                if let Some(db) = self.db.as_ref() {
                    if let Some(record) = archive_draw(db, &self.rules) {
                        upsert_draw(&mut self.draws, record);
                    }
                }
                advance_period(&mut self.rules);
                message = crate::tf!(
                    "{}，已进入{}",
                    message,
                    current_period_label(&self.rules)
                );
            }
            self.rules.order_lock_at = value;
            self.toast = Some(message);
            self.lock_confirm = None;
            // 确认框在每帧 persist() 之后才处理：这里立刻落盘并入同步队列，
            // 不依赖下一帧（界面静止时可能不再出帧）导致规则改动没推上云。
            self.persist();
            if starts_new_period {
                self.sync.wake();
            }
        } else if cancelled || !open {
            self.lock_confirm = None;
        }
    }

    /// 「保存开奖号码」确认框：先弹窗确认这是当期的开奖号码，确认后才写入
    /// rules 并归档当期历史；取消则保留输入框里的草稿。
    fn draw_save_confirm_window(&mut self, ctx: &egui::Context) {
        let Some(values) = self.draw_save_confirm.clone() else {
            return;
        };
        let period = current_period_label(&self.rules);
        let mut open = true;
        let mut confirmed = false;
        let mut cancelled = false;
        let title = t("保存开奖号码");
        dialog_window(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui.label(RichText::new(title).size(15.0).strong().color(INK));
                ui.add_space(8.0);
                ui.label(
                    RichText::new(crate::tf!(
                        "确认将 {} / {} / {} 保存为{}的开奖号码吗？",
                        values[0],
                        values[1],
                        values[2],
                        period
                    ))
                    .size(12.0)
                    .color(MUTED),
                );
                ui.add_space(18.0);
                ui.horizontal(|ui| {
                    let button_width = ((ui.available_width() - 8.0) / 2.0).max(96.0);
                    if ui
                        .add_sized(
                            [button_width, 36.0],
                            egui::Button::new(RichText::new(t("取消")).size(12.5).color(INK))
                                .fill(Color32::from_rgb(242, 242, 237))
                                .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        cancelled = true;
                    }
                    if ui
                        .add_sized(
                            [button_width, 36.0],
                            egui::Button::new(
                                RichText::new(t("确认")).size(12.5).strong().color(Color32::WHITE),
                            )
                            .fill(TEAL)
                            .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        confirmed = true;
                    }
                });
            });

        if confirmed {
            self.draw_save_confirm = None;
            self.rules.drawn_first = values[0].clone();
            self.rules.drawn_second = values[1].clone();
            self.rules.drawn_third = values[2].clone();
            // 每次成功保存开奖号码即归档当期历史（同期号覆盖）。
            if let Some(db) = self.db.as_ref() {
                if let Some(record) = archive_draw(db, &self.rules) {
                    upsert_draw(&mut self.draws, record);
                    self.winners_history_tab = true;
                    // 同期号覆盖时 rules 可能没变，persist() 不会唤醒同步线程，
                    // 这里主动叫醒，保证归档行立刻进推送队列。
                    self.sync.wake();
                }
            }
            // 与锁单确认一致：立刻把 rules 落盘并入队 settings.rules，
            // 不依赖下一帧（静止时可能不再出帧）。
            self.persist();
            self.toast = Some(crate::tf!("{}开奖号码已保存，兑奖金额同步重算", period));
        } else if cancelled || !open {
            self.draw_save_confirm = None;
        }
    }

    /// 云同步可能在会话中途下发新期限：定期重算只读状态，续期后自动解锁。
    fn refresh_readonly(&mut self) {
        let Some(user) = self.current_user.clone() else {
            return;
        };
        let role = self
            .accounts
            .iter()
            .find(|a| a.username == user)
            .map(|a| a.role)
            .unwrap_or(AccountRole::Employee);
        let (blocked, readonly) = license_gate(self.db.as_ref(), &user, role);
        if let Some(reason) = blocked {
            // 停用（或员工到期）是硬闸门：会话中途下发也要立刻踢回登录页。
            self.logout();
            self.auth_error = Some(reason);
            return;
        }
        if readonly != self.readonly_reason {
            self.readonly_reason = readonly;
            // 切进只读的瞬间把已打开的编辑窗收起来，别留一个还能写的后门。
            if self.current_user.is_some() && self.readonly_reason.is_some() {
                self.user_edit = None;
                self.editing_order = None;
                self.order_delete_confirm = None;
            }
        }
    }

    /// Wide-screen rail: the same panel as the phone drawer, minus the slide.
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let height = ui.available_height();
        self.drawer_body(ui, width, height, true, false);
    }

    /// 按真实经过时间推进抽屉动画：每帧只走真实 dt（掉帧时限幅，不会瞬移），
    /// 动画期间主动请求下一帧，保证手机上也能匀速走完。
    fn advance_drawer_anim(&mut self, ctx: &egui::Context) {
        if let Some(preview) = self.drawer_preview {
            self.drawer_progress = preview;
            return;
        }
        let target = if self.drawer_open { 1.0 } else { 0.0 };
        let now = ctx.input(|input| input.time);
        let last = self.drawer_tick.replace(now).unwrap_or(now);
        if self.drawer_progress == target {
            return;
        }
        // 掉帧或从后台回来时 dt 可能很大，限幅到 50ms 避免动画一步跳完。
        let elapsed = ((now - last) as f32).clamp(0.0, 0.05);
        self.drawer_progress = drawer_step(self.drawer_progress, target, elapsed);
        if (target - self.drawer_progress).abs() > 0.0005 {
            // 还没走完：继续要帧，不等输入事件。
            ctx.request_repaint();
        } else {
            self.drawer_progress = target;
        }
    }

    /// 当前抽屉的缓动进度（0=完全收起，1=完全展开）。
    fn drawer_visual(&self) -> f32 {
        drawer_ease(self.drawer_progress)
    }

    /// Phone drawer: scrim plus a sliding panel anchored to the left edge.
    ///
    /// The drawer is painted into the foreground layer so it covers the top bar
    /// exactly like the reference screenshot, and the scrim swallows taps that
    /// would otherwise reach the page underneath.
    fn drawer_overlay(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let progress = self.drawer_progress;
        if progress <= 0.0005 {
            return;
        }
        let eased = self.drawer_visual();
        let width = (screen.width() * 0.68).min(320.0);
        let offset = -width * (1.0 - eased);

        // Only dim the strip that is NOT covered by the panel. A full-screen
        // scrim shares `Order::Foreground` with the panel, and egui resolves
        // same-order areas using last frame's order map - on some frames the
        // scrim ended up above the panel and dimmed the drawer itself.
        let scrim_min = Pos2::new(
            (screen.min.x + offset + width).max(screen.min.x),
            screen.min.y,
        );
        if scrim_min.x < screen.max.x {
            let scrim_rect = Rect::from_min_max(scrim_min, screen.max);
            // 遮罩透明度跟线性进度走：展开时均匀变暗，收起时均匀变亮。
            let scrim_alpha = (132.0 * progress.clamp(0.0, 1.0)) as u8;
            egui::Area::new(egui::Id::new("drawer_scrim"))
                .order(egui::Order::Foreground)
                .fixed_pos(scrim_min)
                // 关键：Area 默认会把自身夹回屏幕内，导致面板停在 x=0 只能淡入
                // 淡出、根本滑不动；关掉约束后 fixed_pos 的负偏移才能真正生效。
                .constrain(false)
                .show(ctx, |ui| {
                    let response = ui.allocate_rect(scrim_rect, Sense::click());
                    ui.painter().rect_filled(
                        scrim_rect,
                        0.0,
                        Color32::from_black_alpha(scrim_alpha),
                    );
                    if response.clicked() {
                        self.drawer_open = false;
                    }
                });
        }

        // A higher order guarantees the panel is painted (and hit-tested)
        // above the scrim, no matter how the same-order areas were arranged.
        egui::Area::new(egui::Id::new("drawer_panel"))
            .order(egui::Order::Tooltip)
            .fixed_pos(Pos2::new(screen.min.x + offset, screen.min.y))
            // 同上：不关约束的话负偏移会被夹回 0，面板只会原地淡入淡出。
            .constrain(false)
            .show(ctx, |ui| {
                // 面板始终保持不透明，只做位移：不做透明度淡入，避免滑入时
                // 透出底页形成重影，以及滑出末尾从半透明突然消失的跳变。
                self.drawer_body(ui, width, screen.height(), false, true);
            });
    }

    /// Account header + page list. Shared by the phone drawer and the wide rail
    /// so both layouts speak the same visual language.
    fn drawer_body(
        &mut self,
        ui: &mut egui::Ui,
        width: f32,
        height: f32,
        rail: bool,
        chrome: bool,
    ) {
        let (whole, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
        let painter = ui.painter().clone();
        if chrome {
            painter.rect_filled(whole, 0.0, NAV);
            // Soft shadow so the panel reads as a layer above the page.
            // 用横向渐变网格代替 7 条硬边竖线：由面板边缘向外平滑淡出，
            // 没有色阶断层，滑动时也不会看到条纹闪烁。
            let shadow_w = 18.0;
            let mut mesh = egui::epaint::Mesh::default();
            let near = Color32::from_black_alpha(58);
            let far = Color32::from_black_alpha(0);
            let x0 = whole.right();
            let x1 = whole.right() + shadow_w;
            mesh.colored_vertex(Pos2::new(x0, whole.top()), near);
            mesh.colored_vertex(Pos2::new(x1, whole.top()), far);
            mesh.colored_vertex(Pos2::new(x1, whole.bottom()), far);
            mesh.colored_vertex(Pos2::new(x0, whole.bottom()), near);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            painter.add(mesh);
        }
        let pad = if rail { 14.0 } else { 26.0 };
        let mut y = whole.top() + if rail { 20.0 } else { 30.0 };

        let avatar = Rect::from_min_size(
            Pos2::new(whole.left() + pad, y),
            Vec2::splat(if rail { 46.0 } else { 70.0 }),
        );
        paint_money_tree(&painter, avatar);
        let text_x = avatar.right() + if rail { 12.0 } else { 16.0 };
        // 面板右边缘留出同样的内边距，名字与有效期都限制在这条线内，
        // 避免「有效期 起 → 止」较长时溢出导航栏边缘。
        let text_max = (whole.right() - pad - text_x).max(0.0);
        let clipped = painter.with_clip_rect(Rect::from_min_max(
            Pos2::new(whole.left(), whole.top()),
            Pos2::new(whole.right(), whole.bottom()),
        ));
        let name_size = if rail { 16.0 } else { 18.5 };
        let name = self.nav_name();
        let mut name_galley =
            painter.layout_no_wrap(name.clone(), FontId::proportional(name_size), INK);
        if name_galley.size().x > text_max && text_max > 0.0 {
            let scaled = (name_size * text_max / name_galley.size().x).max(10.0);
            name_galley = painter.layout_no_wrap(name, FontId::proportional(scaled), INK);
        }
        clipped.galley(
            Pos2::new(
                text_x,
                avatar.top() + if rail { 10.0 } else { 14.0 } - name_galley.size().y * 0.5,
            ),
            name_galley,
            INK,
        );
        let role_y = avatar.top() + if rail { 27.0 } else { 36.0 };
        painter.text(
            Pos2::new(text_x, role_y),
            Align2::LEFT_CENTER,
            self.nav_role(),
            FontId::proportional(if rail { 12.0 } else { 13.5 }),
            MUTED,
        );
        // 用户名下方显示账户有效期，数值来自后台下发的 licenses（没有行退回
        // manage_users），与登录闸门同源；手机抽屉显示完整起止，宽屏侧栏空间
        // 有限只显示截止日。放不下完整起止时自动退回截止日，仍放不下就缩字号。
        let validity_y = role_y + if rail { 15.0 } else { 20.0 };
        let validity_size = if rail { 10.5 } else { 11.0 };
        let mut validity = self.nav_validity(!rail);
        let mut validity_galley = painter.layout_no_wrap(
            validity.clone(),
            FontId::proportional(validity_size),
            MUTED,
        );
        if validity_galley.size().x > text_max && !rail {
            validity = self.nav_validity(false);
            validity_galley = painter.layout_no_wrap(
                validity.clone(),
                FontId::proportional(validity_size),
                MUTED,
            );
        }
        if validity_galley.size().x > text_max && text_max > 0.0 {
            let scaled = (validity_size * text_max / validity_galley.size().x).max(8.0);
            validity_galley = painter.layout_no_wrap(validity, FontId::proportional(scaled), MUTED);
        }
        clipped.galley(
            Pos2::new(text_x, validity_y - validity_galley.size().y * 0.5),
            validity_galley,
            MUTED,
        );
        let rule_y = validity_y + if rail { 15.0 } else { 14.0 };
        painter.line_segment(
            [
                Pos2::new(text_x, rule_y),
                Pos2::new((text_x + if rail { 72.0 } else { 118.0 }).min(whole.right() - pad), rule_y),
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(148, 148, 148)),
        );

        y = rule_y.max(avatar.bottom()) + if rail { 16.0 } else { 28.0 };
        painter.line_segment(
            [
                Pos2::new(whole.left(), y),
                Pos2::new(whole.right(), y),
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(228, 226, 224)),
        );
        y += 6.0;

        let cell_h = 38.0;
        // 菜单行高按可用高度自适应：手机抽屉 13 行（12 个页面 + 语言），
        // 宽屏侧栏窗口较矮时同样压缩，保证底部 2×2 功能网格完整落在
        // 「退出登录」上方，不被遮挡。
        let item_h = if rail {
            ((height - y - 80.0 - 2.0 * cell_h) / 13.0).clamp(30.0, 42.0)
        } else {
            ((height - y - 80.0 - 2.0 * cell_h) / 13.0).clamp(34.0, 46.0)
        };
        for page in Page::menu_for(self.current_role()) {
            let row = Rect::from_min_size(Pos2::new(whole.left(), y), Vec2::new(width, item_h));
            let response = ui.interact(row, ui.id().with(("menu", page.menu_label())), Sense::click());
            if self.page == page {
                painter.rect_filled(row, 0.0, NAV_ACTIVE);
            } else if response.hovered() {
                painter.rect_filled(row, 0.0, Color32::from_rgb(247, 246, 244));
            }
            painter.text(
                Pos2::new(row.left() + pad, row.center().y),
                Align2::LEFT_CENTER,
                page.menu_label(),
                FontId::proportional(16.0),
                INK,
            );
            if response.clicked() {
                self.set_page(page);
            }
            y += item_h;
        }

        // 「语言」入口：紧接页面列表下方，点击打开三语切换弹窗。
        let lang_row = Rect::from_min_size(Pos2::new(whole.left(), y + 4.0), Vec2::new(width, item_h));
        let lang_resp = ui.interact(lang_row, ui.id().with("language_entry"), Sense::click());
        if lang_resp.hovered() {
            painter.rect_filled(lang_row, 0.0, Color32::from_rgb(247, 246, 244));
        }
        painter.text(
            Pos2::new(lang_row.left() + pad, lang_row.center().y),
            Align2::LEFT_CENTER,
            format!("{}   {}", t("语言"), self.language.native_name()),
            FontId::proportional(15.0),
            NAV_TEXT,
        );
        if lang_resp.clicked() {
            self.drawer_open = false;
            self.language_dialog = true;
        }
        y += item_h + 8.0;

        // 四个功能入口：店铺信息修改 / 修改密码 / 二维码开关 / 断开打印机。
        // 「二维码」已实现为开关：点击切换是否在票据上显示二维码，状态随
        // 规则持久化并云同步；其余仍是入口占位。
        // 用 2×2 紧凑网格，避免手机抽屉纵向空间不足、与底部退出登录重叠。
        let grid_top = y + 2.0;
        let grid_gap = 8.0;
        let cell_w = (width - pad * 2.0 - grid_gap) / 2.0;
        let action_labels = [
            t("店铺信息修改"),
            t("修改密码"),
            t("二维码"),
            t("断开打印机"),
        ];
        let qr_on = self.rules.qr_enabled;
        for (index, label) in action_labels.iter().enumerate() {
            let col = index % 2;
            let row = index / 2;
            let cell = Rect::from_min_size(
                Pos2::new(
                    whole.left() + pad + col as f32 * (cell_w + grid_gap),
                    grid_top + row as f32 * (cell_h + grid_gap),
                ),
                Vec2::new(cell_w, cell_h),
            );
            let resp = ui.interact(cell, ui.id().with(("nav_action", index)), Sense::click());
            let fill = if resp.hovered() {
                Color32::from_rgb(236, 243, 240)
            } else {
                SURFACE
            };
            painter.rect_filled(cell, 10.0, fill);
            painter.rect_stroke(
                cell,
                10.0,
                Stroke::new(1.0_f32, Color32::from_rgb(224, 232, 228)),
                egui::StrokeKind::Inside,
            );

            if index == 2 {
                // 二维码开关：左侧文字，右侧滑块胶囊（绿=开 / 灰=关）。
                let text_x = cell.left() + 12.0;
                painter.text(
                    Pos2::new(text_x, cell.center().y),
                    Align2::LEFT_CENTER,
                    *label,
                    FontId::proportional(if rail { 11.0 } else { 11.5 }),
                    NAV_TEXT,
                );
                let track = Rect::from_center_size(
                    Pos2::new(cell.right() - 22.0, cell.center().y),
                    Vec2::new(28.0, 15.0),
                );
                painter.rect_filled(
                    track,
                    7.5,
                    if qr_on {
                        Color32::from_rgb(0, 158, 134)
                    } else {
                        Color32::from_rgb(192, 198, 202)
                    },
                );
                let knob_x = if qr_on { track.right() - 8.0 } else { track.left() + 8.0 };
                painter.circle_filled(
                    Pos2::new(knob_x, track.center().y),
                    7.0,
                    Color32::WHITE,
                );
                if resp.clicked() {
                    self.rules.qr_enabled = !self.rules.qr_enabled;
                }
            } else {
                painter.text(
                    cell.center(),
                    Align2::CENTER_CENTER,
                    *label,
                    FontId::proportional(if rail { 11.0 } else { 11.5 }),
                    NAV_TEXT,
                );
                if resp.clicked() {
                    self.drawer_open = false;
                    if index == 0 {
                        // 店铺信息修改：进入店铺管理页（一比一还原参考图）。
                        self.set_page(Page::StoreManage);
                    } else if index == 1 {
                        // 修改密码：清空旧表单并进入修改密码页面。
                        self.pwd_old.clear();
                        self.pwd_new.clear();
                        self.pwd_confirm.clear();
                        sync_ime_host("");
                        self.pwd_error = None;
                        self.set_page(Page::ChangePassword);
                    } else {
                        // 断开打印机：清空本机连接并通知系统侧断开；未连接时提示。
                        if self.disconnect_printer() {
                            self.toast = Some(t("已断开打印设备").to_owned());
                        } else {
                            self.toast = Some(t("尚未连接打印设备").to_owned());
                        }
                    }
                }
            }
        }

        let logout = Rect::from_min_size(
            Pos2::new(whole.left(), whole.bottom() - 50.0),
            Vec2::new(width, 44.0),
        );
        let response = ui.interact(logout, ui.id().with("logout"), Sense::click());
        painter.text(
            Pos2::new(logout.left() + pad, logout.center().y),
            Align2::LEFT_CENTER,
            t("退出登录"),
            FontId::proportional(15.0),
            RED_FIG,
        );
        if response.clicked() {
            // 抽屉是 Tooltip 层；先收起它，确认窗才不会从导航下面冒出来。
            self.drawer_open = false;
            self.logout_confirm = true;
        }
    }

    /// 侧栏头像旁的名字：显示「昵称（账号）」，例如「红姐（c003）」。
    /// 昵称取员工档案 `manage_users.name`（管理员无档案时回退账号）；账号取
    /// 登录名 `current_user`。两者相同（如管理员 admin）时只显示一个，避免
    /// 「admin（admin）」这种重复。
    fn nav_name(&self) -> String {
        let Some(account) = self.current_user.as_deref() else {
            return t("未登录").to_owned();
        };
        Self::nav_display_name(account, &self.current_seller_name())
    }

    /// 侧栏头像旁的名字格式：「昵称（账号）」，例如「红姐（c003）」。
    /// 昵称与账号相同（管理员无员工档案时回退成账号）就只显示一个，避免重复。
    fn nav_display_name(account: &str, nickname: &str) -> String {
        if nickname.is_empty() || nickname == account {
            account.to_owned()
        } else {
            format!("{nickname}（{account}）")
        }
    }

    /// 落单记到当前登录员工名下：`manage_users.name` 就是后台同步下来的员工
    /// 姓名；管理员没有员工档案，退回登录账号。
    fn current_seller_name(&self) -> String {
        let Some(account) = self.current_user.as_deref() else {
            return t("现场").to_owned();
        };
        self.users
            .iter()
            .find(|user| user.account == account)
            .map(|user| user.name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| account.to_owned())
    }

    /// 落单记录的可见范围：管理员看全部（自己+员工），员工只看自己名下。
    /// 落单时 `seller` 存的是 `current_seller_name()`，所以用同一姓名过滤即可
    /// 精确圈定本人记录；管理员返回 None 表示不加限制。
    fn visible_seller(&self) -> Option<String> {
        if self.is_admin() {
            None
        } else {
            Some(self.current_seller_name())
        }
    }

    fn nav_role(&self) -> String {
        self.current_role().label().to_owned()
    }

    /// 侧栏用户名下方那行「有效期」。数据与登录闸门同源：先看后台单向下发的
    /// `licenses`，没有行再退回员工档案 `manage_users`；云同步拉到新期限后
    /// 下一次重绘就会读到新值。手机抽屉 `full_range` 显示起止，宽屏侧栏只显示
    /// 截止日。日期统一成后台列表的 `YYYY/MM/DD` 写法。
    fn nav_validity(&self, full_range: bool) -> String {
        let Some(user) = self.current_user.as_deref() else {
            return String::new();
        };
        let row = self
            .db
            .as_ref()
            .and_then(|db| load_license(db, user).or_else(|| load_manage_license(db, user)));
        let Some(row) = row else {
            return t("有效期未设置").to_owned();
        };
        let start = format_license_date(&row.license_start);
        let end = format_license_date(&row.license_end);
        match (start, end) {
            (Some(start), Some(end)) if full_range => crate::tf!("有效期 {} → {}", start, end),
            (_, Some(end)) => crate::tf!("有效期至 {}", end),
            _ => t("有效期未设置").to_owned(),
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let mobile = ui.available_width() < 620.0;
        let full = ui.available_rect_before_wrap();
        // 统一各页面页头高度：内容固定 60px 并垂直居中。落单记录 / 中奖单子
        // 是整页无外边距（full-bleed），这里补上与普通页面一致的顶部留白与
        // 左右内边距，切换页面时页头的高度和左右位置不再跳动。
        const BAR_HEIGHT: f32 = 60.0;
        let bleed = matches!(self.page, Page::Orders | Page::WinningTickets);
        let (pad_side, pad_top) = if bleed {
            if mobile { (26, 16) } else { (34, 20) }
        } else {
            (12, 0)
        };
        Frame::new()
            .fill(SURFACE)
            .inner_margin(Margin {
                left: pad_side,
                right: pad_side,
                top: pad_top,
                bottom: 0,
            })
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), BAR_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        if mobile {
                            if menu_button(ui, self.drawer_visual()).clicked() {
                                self.drawer_open = true;
                            }
                            ui.add_space(12.0);
                        }
                        ui.label(
                            RichText::new(self.page.title())
                                .size(if mobile { 19.0 } else { 22.0 })
                                .strong()
                                .color(INK),
                        );
                        if !mobile {
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(self.page.subtitle()).size(11.5).color(MUTED),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // 参考图：退出登录是纯红字，没有胶囊底色。
                            let logout = egui::Button::new(
                                RichText::new(t("退出登录"))
                                    .size(if mobile { 13.5 } else { 12.5 })
                                    .color(CORAL),
                            )
                            .frame(false);
                            if ui.add(logout).clicked() {
                                self.logout_confirm = true;
                            }
                            ui.add_space(8.0);
                            if bluetooth_icon_button(ui).clicked() {
                                self.set_page(Page::Bluetooth);
                            }
                        });
                    },
                );
            });
        // 顶栏与内容之间的一条极淡分隔线，给页面一个清晰的视觉起点。
        // 落单记录参考图是整页纯白、没有这条线。
        if self.page != Page::Orders && self.page != Page::WinningTickets {
            ui.painter().line_segment(
                [
                    Pos2::new(full.left(), full.bottom()),
                    Pos2::new(full.right(), full.bottom()),
                ],
                Stroke::new(1.0_f32, Color32::from_rgb(236, 240, 244)),
            );
        }
        ui.add_space(if mobile { 10.0 } else { 14.0 });
    }

    /// The field's own submit flag, the injected Enter key event, and the
    /// direct Android IME channel all describe the SAME physical key press.
    /// Merge them into one boolean so a number can never be added twice.
    fn order_submit_requested(submitted: bool, enter_pressed: bool, ime_enter: bool) -> bool {
        submitted || enter_pressed || ime_enter
    }

    /// 备注弹窗里的回车：直接确认并收起弹窗。桌面键盘走 egui 的
    /// `submitted`，Android 输入法另有直接通道，两者任一到达都算确认。
    fn remark_dialog_confirmed(submitted: bool, ime_enter: bool) -> bool {
        submitted || ime_enter
    }

    /// 「请输入单号」弹窗（参考图二）：白底小卡片，左侧带蓝色下划线的单号
    /// 输入框，右侧蓝色 OK 按钮；确认后按落单记录里的单号恢复订单号码。
    fn restore_dialog(&mut self, ctx: &egui::Context, ime_enter: bool) {
        let screen = ctx.screen_rect();
        #[cfg(target_os = "android")]
        let keyboard = ime::keyboard_height();
        #[cfg(not(target_os = "android"))]
        let keyboard = 0.0_f32;
        let dlg_w = (screen.width() - 64.0).clamp(280.0, 360.0);
        let margin = 16.0;
        let inner_w = dlg_w - margin * 2.0;
        let btn_w = 62.0;
        let btn_h = 38.0;
        let gap = 10.0;
        let field_w = inner_w - btn_w - gap;
        let inner_h = 46.0;
        let dlg_h = inner_h + margin * 2.0;

        let visible = self.restore_open;
        let mut submit_requested = false;
        let mut scrim_clicked = false;

        // 半透明遮罩：压暗底下的落单页并吞掉点击，避免误触底层按钮。
        egui::Area::new(egui::Id::new("restore_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(96));
                scrim_clicked = response.clicked();
            });

        let field_id = egui::Id::new("restore_no");
        egui::Window::new("restore_order")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size(Vec2::new(dlg_w, dlg_h))
            .anchor(Align2::CENTER_CENTER, Vec2::new(0.0, -(keyboard * 0.5)))
            .order(egui::Order::Debug)
            .frame(
                egui::Frame::new()
                    .fill(Color32::WHITE)
                    .corner_radius(6.0)
                    .inner_margin(Margin::same(margin as i8))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(70),
                    }),
            )
            .show(ctx, |ui| {
                let (root, _) =
                    ui.allocate_exact_size(Vec2::new(inner_w, inner_h), Sense::hover());
                let field_rect = Rect::from_min_size(
                    Pos2::new(root.left(), root.center().y - 20.0),
                    Vec2::new(field_w, 40.0),
                );
                if !ui.memory(|m| m.has_focus(field_id)) {
                    ui.memory_mut(|m| m.request_focus(field_id));
                }
                let mut submitted = false;
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(field_rect), |ui| {
                    let outcome = soft_text_field_styled(
                        ui,
                        field_id,
                        &mut self.restore_input,
                        t("请输入单号"),
                        false,
                        FieldStyle::new()
                            .height(40.0)
                            .width(field_w)
                            .text_size(17.0)
                            .underline()
                            .underline_color(ENTRY_BLUE),
                    );
                    submitted = outcome.submitted;
                });
                if submitted {
                    submit_requested = true;
                }
                let ok_rect = Rect::from_min_size(
                    Pos2::new(root.right() - btn_w, root.center().y - btn_h * 0.5),
                    Vec2::new(btn_w, btn_h),
                );
                ui.painter().rect_filled(ok_rect, 4.0, ENTRY_BLUE);
                ui.painter().text(
                    ok_rect.center(),
                    Align2::CENTER_CENTER,
                    "OK",
                    FontId::proportional(16.0),
                    Color32::WHITE,
                );
                if ui
                    .interact(ok_rect, ui.id().with("restore_ok"), Sense::click())
                    .clicked()
                {
                    submit_requested = true;
                }
            });

        let enter_pressed = ctx.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        pressed: true,
                        ..
                    }
                )
            })
        });
        if submit_requested || enter_pressed || ime_enter {
            let query = self.restore_input.clone();
            let _ = self.restore_order_by_no(&query);
        }
        if scrim_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.restore_open = false;
        }
        self.restore_open = self.restore_open && visible;
        if !self.restore_open {
            // 关闭弹窗：一起放掉输入框占着的焦点与键盘。
            ctx.memory_mut(|m| m.surrender_focus(field_id));
            ctx.data_mut(|d| d.remove::<(bool, u64)>(field_id.with("was-focused")));
            ctx.output_mut(|o| o.ime = None);
            #[cfg(target_os = "android")]
            ime::force_hide();
        }
    }

    /// 按单号在落单记录里找回订单，把它的号码装回当前草稿（参考图三）。
    /// 已删除（作废）的订单不能恢复；匹配忽略大小写、空格与连字符。
    fn restore_order_by_no(&mut self, raw: &str) -> bool {
        if normalize_order_query(raw).is_empty() {
            self.toast = Some(t("请输入单号").to_owned());
            return false;
        }
        let Some(order) = find_restorable_order(&self.orders, raw).cloned() else {
            self.toast = Some(t("未找到该单号").to_owned());
            return false;
        };
        self.draft_tickets = order.tickets.clone();
        // 号码表（输入全单页）按新草稿重新铺一次。
        self.full_synced = false;
        self.entry_number.clear();
        sync_ime_host("");
        self.restore_open = false;
        self.restore_input.clear();
        sync_ime_host("");
        let no = order_no(&order);
        self.toast = Some(crate::tf!("已恢复单号 {no}", no));
        true
    }

    /// 打开「电子单」整页预览：先按落单按钮同一条路径保存订单（落单记录
    /// 里立刻能查到），再把这张已落库订单的编号/时间/二维码定格到预览页。
    fn open_draft_slip(&mut self) {
        if self.draft_tickets.is_empty() {
            self.toast = Some(t("本单还没有号码").to_owned());
            return;
        }
        let Some(order) = self.save_order() else {
            return;
        };
        self.slip_data = Some(SlipData {
            number: order_no(&order),
            pedido: order.date.clone(),
            payload: order_qr_payload(&order),
            tickets: order.tickets.clone(),
            remark: order.remark.clone(),
        });
        self.draft_slip_open = true;
        self.slip_share_pending = false;
        self.slip_share_waiting = false;
        self.pending_focus_reset = true;
        self.focus_epoch = self.focus_epoch.wrapping_add(1);
    }

    /// 电子单整页：蓝色顶栏（返回 / 分享）+ 白底 + 居中票据，1:1 还原参考图。
    fn draft_slip_page(&mut self, ctx: &egui::Context) {
        let Some(slip) = self.slip_data.clone() else {
            self.draft_slip_open = false;
            return;
        };
        let screen = ctx.screen_rect();
        egui::CentralPanel::default()
            .frame(Frame::new().fill(Color32::WHITE).inner_margin(Margin::same(0)))
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::hover());
                let painter = ui.painter().clone();
                painter.rect_filled(rect, 0.0, Color32::WHITE);

                // ---- 蓝色顶栏 -------------------------------------------------
                let bar_h = 56.0_f32.max(rect.width() * 0.115);
                let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), bar_h));
                painter.rect_filled(bar, 0.0, SLIP_BAR_BLUE);
                let back_rect = Rect::from_min_size(rect.min, Vec2::new(bar_h, bar_h));
                if ui
                    .interact(back_rect, ui.id().with("slip_back"), Sense::click())
                    .clicked()
                {
                    self.draft_slip_open = false;
                    self.slip_data = None;
                    self.slip_share_pending = false;
                    self.slip_share_waiting = false;
                }
                let arrow_c = back_rect.center();
                let arrow = Stroke::new(2.2_f32, Color32::WHITE);
                painter.line_segment(
                    [arrow_c + Vec2::new(8.0, 0.0), arrow_c + Vec2::new(-8.0, 0.0)],
                    arrow,
                );
                painter.line_segment(
                    [arrow_c + Vec2::new(-8.0, 0.0), arrow_c + Vec2::new(-1.5, -7.0)],
                    arrow,
                );
                painter.line_segment(
                    [arrow_c + Vec2::new(-8.0, 0.0), arrow_c + Vec2::new(-1.5, 7.0)],
                    arrow,
                );

                let share_rect = Rect::from_min_size(
                    Pos2::new(bar.right() - bar_h, bar.top()),
                    Vec2::new(bar_h, bar_h),
                );
                if ui
                    .interact(share_rect, ui.id().with("slip_share"), Sense::click())
                    .clicked()
                {
                    self.slip_share_pending = true;
                    ctx.request_repaint();
                }
                paint_share_icon(&painter, share_rect.center());

                // ---- 票据 -----------------------------------------------------
                let avail_w = rect.width();
                let body_top = bar.bottom();
                let body_h = rect.bottom() - body_top;
                let base_w = 341.0_f32;
                let row_count = slip.tickets.len().max(1) as f32;
                let last_row_y = 293.0 + (row_count - 1.0) * 30.0;
                let base_h = last_row_y + 535.0;
                let width_scale = (avail_w * 0.66).min(360.0) / base_w;
                let height_scale = (body_h - 48.0) / base_h;
                let s = width_scale.min(height_scale.max(0.55));
                let receipt_size = Vec2::new(base_w * s, base_h * s);
                let top_gap = ((body_h - receipt_size.y) * 0.5).clamp(20.0, 96.0);
                let origin = Pos2::new(
                    rect.center().x - receipt_size.x * 0.5,
                    body_top + top_gap,
                );
                // 记录票据框（含描边与少量白边）在屏幕上的位置，分享时按它裁图。
                self.slip_receipt_rect = Some(Rect::from_min_size(
                    origin - Vec2::splat(6.0),
                    receipt_size + Vec2::splat(12.0),
                ));

                let p = ui.painter().with_clip_rect(Rect::from_min_max(
                    Pos2::new(rect.left(), body_top),
                    rect.max,
                ));
                let px = |v: f32| v * s;
                let at = |x: f32, y: f32| Pos2::new(origin.x + px(x), origin.y + px(y));
                let font = |size: f32| FontId::proportional(size * s);
                let text = |x: f32,
                            y: f32,
                            value: &str,
                            size: f32,
                            color: Color32,
                            align: Align2| {
                    p.text(at(x, y), align, value, font(size), color);
                };
                let bold = |x: f32, y: f32, value: &str, size: f32, color: Color32| {
                    p.text(at(x - 0.6, y), Align2::CENTER_CENTER, value, font(size), color);
                    p.text(at(x + 0.6, y), Align2::CENTER_CENTER, value, font(size), color);
                };
                let hairline = |y: f32| {
                    p.line_segment(
                        [at(20.0, y), at(316.0, y)],
                        Stroke::new(0.7 * s, Color32::from_rgb(215, 215, 215)),
                    );
                };

                // 外框
                p.rect_stroke(
                    Rect::from_min_size(origin, receipt_size),
                    0.0,
                    Stroke::new(1.1 * s, INK),
                    egui::StrokeKind::Inside,
                );

                paint_seal(&p, Rect::from_min_size(at(52.0, 29.0), Vec2::splat(px(49.0))), s);
                paint_seal(&p, Rect::from_min_size(at(239.0, 29.0), Vec2::splat(px(49.0))), s);
                let weekday = spanish_weekday_name();
                let first = weekday.chars().next().unwrap_or('d');
                let title = format!(
                    "{}{}",
                    first.to_uppercase().collect::<String>(),
                    &weekday[first.len_utf8()..]
                );
                text(170.0, 59.0, &title, 30.0, INK, Align2::CENTER_CENTER);
                text(
                    170.0,
                    104.0,
                    &next_sunday_date_string(),
                    25.0,
                    INK,
                    Align2::CENTER_CENTER,
                );
                let number = if slip.number.is_empty() {
                    "—".to_owned()
                } else {
                    slip.number.clone()
                };
                text(
                    20.0,
                    146.0,
                    &format!("orderNo: {number}"),
                    19.0,
                    INK,
                    Align2::LEFT_CENTER,
                );
                text(
                    20.0,
                    176.0,
                    &format!("Pedido: {}", slip.pedido),
                    19.0,
                    INK,
                    Align2::LEFT_CENTER,
                );
                text(
                    20.0,
                    204.0,
                    &format!(
                        "Chance {:.2}  Billete {:.2}",
                        self.rules.price_two, self.rules.price_four
                    ),
                    19.0,
                    INK,
                    Align2::LEFT_CENTER,
                );
                hairline(224.0);
                text(20.0, 250.0, "Numero", 19.0, INK, Align2::LEFT_CENTER);
                text(170.0, 250.0, "Cantidad", 19.0, INK, Align2::CENTER_CENTER);
                text(316.0, 250.0, "Subtotal", 19.0, INK, Align2::RIGHT_CENTER);

                let mut total_qty = 0u32;
                let mut total_money = 0.0_f64;
                let mut row_y = 293.0;
                for ticket in &slip.tickets {
                    let price = match ticket.kind {
                        TicketKind::TwoDigit => self.rules.price_two,
                        TicketKind::FourDigit => self.rules.price_four,
                    };
                    let subtotal = ticket.quantity as f64 * price;
                    text(
                        20.0,
                        row_y,
                        &format!("*{}*", ticket.number),
                        19.0,
                        INK,
                        Align2::LEFT_CENTER,
                    );
                    text(
                        170.0,
                        row_y,
                        &ticket.quantity.to_string(),
                        19.0,
                        INK,
                        Align2::CENTER_CENTER,
                    );
                    text(
                        316.0,
                        row_y,
                        &format!("{subtotal:.2}"),
                        19.0,
                        INK,
                        Align2::RIGHT_CENTER,
                    );
                    total_qty += ticket.quantity;
                    total_money += subtotal;
                    row_y += 30.0;
                }
                let last_y = 293.0 + (row_count - 1.0) * 30.0;
                hairline(last_y + 20.0);
                text(20.0, last_y + 43.0, "Total", 19.0, INK, Align2::LEFT_CENTER);
                text(
                    170.0,
                    last_y + 43.0,
                    &total_qty.to_string(),
                    19.0,
                    INK,
                    Align2::CENTER_CENTER,
                );
                text(
                    316.0,
                    last_y + 43.0,
                    &format!("{total_money:.2}"),
                    19.0,
                    INK,
                    Align2::RIGHT_CENTER,
                );
                text(
                    170.0,
                    last_y + 95.0,
                    "-主号 管理员三标-",
                    17.0,
                    INK,
                    Align2::CENTER_CENTER,
                );
                if self.rules.qr_enabled {
                    paint_receipt_qr(
                        &p,
                        Rect::from_min_size(at(122.0, last_y + 121.0), Vec2::splat(px(96.0))),
                        &slip.payload,
                    );
                }
                let aviso_y = last_y + 95.0 + 152.0;
                bold(170.0, aviso_y, "AVISO IMPORTANTE", 23.0, RECEIPT_BLUE);
                for (i, line_text) in AVISO_LINES.iter().enumerate() {
                    let y = aviso_y + 30.0 + i as f32 * 26.0;
                    let emphasize = i >= 7;
                    let color = if emphasize { RECEIPT_BLUE_DEEP } else { RECEIPT_BLUE };
                    if emphasize {
                        bold(170.0, y, line_text, 18.0, color);
                    } else {
                        text(170.0, y, line_text, 18.0, color, Align2::CENTER_CENTER);
                    }
                }
            });
    }

    /// 分享电子单：请求一帧截屏，把票据区域裁出来存成 PNG，再调系统分享。
    fn handle_slip_share(&mut self, ctx: &egui::Context) {
        if !self.draft_slip_open {
            self.slip_share_pending = false;
            self.slip_share_waiting = false;
            return;
        }
        if std::mem::take(&mut self.slip_share_pending) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.slip_share_waiting = true;
        }
        if !self.slip_share_waiting {
            return;
        }
        let shot = ctx.input(|input| {
            input.events.iter().find_map(|event| {
                if let egui::Event::Screenshot { image, .. } = event {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(image) = shot {
            self.slip_share_waiting = false;
            if let Some(rect) = self.slip_receipt_rect {
                let ppp = ctx.pixels_per_point();
                if let Some(cropped) = crop_color_image(&image, rect, ppp) {
                    let path = slip_share_path();
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    if save_color_image(&path, &cropped).is_ok() {
                        share_slip_image(&path);
                        if self.slip_share_out.is_some() {
                            // 截图 harness：裁完即可退出，方便脚本断言输出图。
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    }
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }

    /// 把草稿里的 2 位数票铺回号码表（进入页面时调用一次）。
    fn sync_full_grid_from_draft(&mut self) {
        self.full_grid = vec![String::new(); 100];
        for ticket in &self.draft_tickets {
            if ticket.kind == TicketKind::TwoDigit {
                if let Ok(index) = ticket.number.parse::<usize>() {
                    if index < self.full_grid.len() {
                        self.full_grid[index] = ticket.quantity.to_string();
                    }
                }
            }
        }
        self.full_synced = true;
    }

    /// 按号码查找或写入草稿里的 2 位数票；节数为 0 表示移除该号码。
    fn set_two_digit_quantity(&mut self, number: &str, quantity: u32) {
        if quantity == 0 {
            self.draft_tickets.retain(|ticket| {
                !(ticket.kind == TicketKind::TwoDigit && ticket.number == number)
            });
        } else if let Some(existing) = self
            .draft_tickets
            .iter_mut()
            .find(|ticket| ticket.kind == TicketKind::TwoDigit && ticket.number == number)
        {
            existing.quantity = quantity;
        } else {
            self.draft_tickets.push(Ticket {
                kind: TicketKind::TwoDigit,
                number: number.to_owned(),
                quantity,
            });
        }
    }

    /// 号码表某一格被输入法改写后：清洗为最多 4 位数字，校验锁单/锁定/限购，
    /// 通过后写回草稿；被拦下时把格子恢复原值并同步清空输入法宿主文本。
    fn on_full_grid_changed(&mut self, index: usize, number: &str) {
        let raw = self.full_grid[index].clone();
        let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).take(4).collect();
        if digits != raw {
            self.full_grid[index] = digits.clone();
        }
        let quantity: u32 = digits.parse::<u32>().unwrap_or(0);
        let current: u32 = self
            .draft_tickets
            .iter()
            .find(|ticket| ticket.kind == TicketKind::TwoDigit && ticket.number == number)
            .map(|ticket| ticket.quantity)
            .unwrap_or(0);
        if quantity == current {
            return;
        }
        let revert_text = if current == 0 {
            String::new()
        } else {
            current.to_string()
        };
        // 先取校准时钟：下面的 reject 闭包会独占借用 self，闭包之后不能再借。
        let now_secs = self.now_seconds();
        let mut reject = |toast: String| {
            self.full_grid[index] = revert_text.clone();
            sync_ime_host(&revert_text);
            self.toast = Some(toast);
        };
        if let Some(reason) = ordering_block_reason(&self.rules, now_secs) {
            reject(crate::tf!("{reason}，不能再购买号码", reason));
            return;
        }
        if number_is_locked(&self.rules, TicketKind::TwoDigit, number) {
            reject(crate::tf!("号码 {number} 已锁定，不能购买", number));
            return;
        }
        let others: u32 = self
            .draft_tickets
            .iter()
            .filter(|ticket| ticket.kind == TicketKind::TwoDigit && ticket.number != number)
            .map(|ticket| ticket.quantity)
            .sum();
        let limit = self.rules.limit_two;
        if others.saturating_add(quantity) > limit {
            reject(crate::tf!("超过本店限购数量：{limit}", limit));
            return;
        }
        self.set_two_digit_quantity(number, quantity);
    }

    /// 「输入全单」下方输入行提交：2 位数写入号码表，4 位数加入号码 chip。
    fn add_full_entry_ticket(&mut self) {
        let (number, quantity) = match parse_ticket_entry(&self.entry_number, self.entry_kind) {
            Ok(pair) => pair,
            Err(message) => {
                self.toast = Some(message);
                return;
            }
        };
        if let Some(reason) = ordering_block_reason(&self.rules, self.now_seconds()) {
            self.toast = Some(crate::tf!("{reason}，不能再购买号码", reason));
            return;
        }
        if number_is_locked(&self.rules, self.entry_kind, &number) {
            self.toast = Some(crate::tf!("号码 {number} 已锁定，不能购买", number));
            return;
        }
        let limit = match self.entry_kind {
            TicketKind::TwoDigit => self.rules.limit_two,
            TicketKind::FourDigit => self.rules.limit_four,
        };
        match self.entry_kind {
            TicketKind::TwoDigit => {
                let index = number.parse::<usize>().unwrap_or(0).min(99);
                if !self.full_synced {
                    self.sync_full_grid_from_draft();
                }
                let current: u32 = self
                    .draft_tickets
                    .iter()
                    .find(|ticket| ticket.kind == TicketKind::TwoDigit && ticket.number == number)
                    .map(|ticket| ticket.quantity)
                    .unwrap_or(0);
                let next = current.saturating_add(quantity);
                self.full_grid[index] = next.to_string();
                self.set_two_digit_quantity(&number, next);
                let total_by_kind: u32 = self
                    .draft_tickets
                    .iter()
                    .filter(|ticket| ticket.kind == TicketKind::TwoDigit)
                    .map(|ticket| ticket.quantity)
                    .sum();
                if total_by_kind > limit {
                    self.toast = Some(crate::tf!("超过本店限购数量：{limit}", limit));
                } else {
                    self.toast = Some(t("号码已加入订单").to_owned());
                }
            }
            TicketKind::FourDigit => {
                if let Some(existing) = self
                    .draft_tickets
                    .iter_mut()
                    .find(|ticket| ticket.kind == self.entry_kind && ticket.number == number)
                {
                    existing.quantity = existing.quantity.saturating_add(quantity);
                } else {
                    self.draft_tickets.push(Ticket {
                        kind: self.entry_kind,
                        number,
                        quantity,
                    });
                }
                let total_by_kind: u32 = self
                    .draft_tickets
                    .iter()
                    .filter(|ticket| ticket.kind == self.entry_kind)
                    .map(|ticket| ticket.quantity)
                    .sum();
                if total_by_kind > limit {
                    self.toast = Some(crate::tf!("超过本店限购数量：{limit}", limit));
                } else {
                    self.toast = Some(t("号码已加入订单").to_owned());
                }
            }
        }
        self.entry_number.clear();
        sync_ime_host("");
    }

    fn add_draft_ticket(&mut self) {
        let (number, quantity) = match parse_ticket_entry(&self.entry_number, self.entry_kind) {
            Ok(pair) => pair,
            Err(message) => {
                self.toast = Some(message);
                return;
            }
        };
        if let Some(reason) = ordering_block_reason(&self.rules, self.now_seconds()) {
            self.toast = Some(crate::tf!("{reason}，不能再购买号码", reason));
            return;
        }
        if number_is_locked(&self.rules, self.entry_kind, &number) {
            self.toast = Some(crate::tf!("号码 {number} 已锁定，不能购买", number));
            return;
        }
        if let Some(existing) = self
            .draft_tickets
            .iter_mut()
            .find(|ticket| ticket.kind == self.entry_kind && ticket.number == number)
        {
            existing.quantity = existing.quantity.saturating_add(quantity);
        } else {
            self.draft_tickets.push(Ticket {
                kind: self.entry_kind,
                number,
                quantity,
            });
        }
        let total_by_kind: u32 = self
            .draft_tickets
            .iter()
            .filter(|ticket| ticket.kind == self.entry_kind)
            .map(|ticket| ticket.quantity)
            .sum();
        let limit = match self.entry_kind {
            TicketKind::TwoDigit => self.rules.limit_two,
            TicketKind::FourDigit => self.rules.limit_four,
        };
        if total_by_kind > limit {
            self.toast = Some(crate::tf!("超过本店限购数量：{limit}", limit));
        } else {
            self.toast = Some(t("号码已加入订单").to_owned());
        }
        self.entry_number.clear();
        // The hidden EditText is the IME's source of truth. Leaving the old
        // number there makes the next keystroke report "<old><new>" as a whole
        // snapshot, so the just-submitted number comes straight back.
        sync_ime_host("");
    }

    fn save_order(&mut self) -> Option<Order> {
        // 管理员到期只读：即使某个 UI 入口漏过了禁用，也不能真的落单。
        if self.readonly_reason.is_some() {
            self.toast = Some(t("账号已到期，当前为只读模式，不能落单").to_owned());
            return None;
        }
        // 管理员设置的锁单时刻是唯一权威：仅在开设的窗口内可落单。
        if let Some(reason) = ordering_block_reason(&self.rules, self.now_seconds()) {
            self.toast = Some(crate::tf!("{reason}，不能落单", reason));
            return None;
        }
        // 号码可能在锁单前已加入草稿，保存前再拦一道。
        if let Some(number) = first_locked_ticket(&self.rules, &self.draft_tickets) {
            let number = number.to_owned();
            self.toast = Some(crate::tf!("号码 {number} 已锁定，不能落单", number));
            return None;
        }
        let total_by_kind = |kind: TicketKind| -> u32 {
            self.draft_tickets
                .iter()
                .filter(|ticket| ticket.kind == kind)
                .map(|ticket| ticket.quantity)
                .sum()
        };
        if total_by_kind(TicketKind::TwoDigit) > self.rules.limit_two
            || total_by_kind(TicketKind::FourDigit) > self.rules.limit_four
        {
            self.toast = Some(t("订单数量超过设置中的限购数量").to_owned());
            return None;
        }
        let total = self.draft_total();
        let id = next_order_id(&self.orders);
        let qr_token = new_qr_token(&id);
        // 落单页顶部展示的编号就是本单编号：直接入库存云端。
        let ticket_no = if self.draft_ticket_no.is_empty() {
            new_ticket_no()
        } else {
            std::mem::take(&mut self.draft_ticket_no)
        };
        let seller = self.current_seller_name();
        let order = Order {
            id,
            date: format!("{} {}", local_date_string(), local_time_secs_string()),
            seller,
            customer: "现场客户".to_owned(),
            tickets: std::mem::take(&mut self.draft_tickets),
            total,
            commission: total * self.rules.seller_commission,
            redeemed: false,
            qr_token,
            ticket_no,
            voided: false,
            voided_at: String::new(),
            redeemed_at: String::new(),
            remark: std::mem::take(&mut self.order_remark),
        };
        // 落单成功后为新一单预生成下一个编号，落单页顶部立即展示。
        self.draft_ticket_no = new_ticket_no();
        self.orders.insert(0, order.clone());
        for cell in &mut self.full_grid {
            cell.clear();
        }
        self.toast = Some(t("落单已保存").to_owned());
        Some(order)
    }

    /// 「落单」按钮的唯一提交入口：订单保存成功后立即出票。
    /// 打印未连接或发送失败只给出提示，不回滚已经保存的订单；「电子单」预览
    /// 仍直接调用 save_order()，不会因为查看电子单而重复打印。
    fn save_order_and_print(&mut self) {
        if let Some(order) = self.save_order() {
            self.print_order_ticket(&order);
        }
    }

    /// 处理 Android 蓝牙打印桥回传的事件：设备列表 / 连接结果 / 打印结果。
    /// 事件字段用 U+001F 分隔，设备记录内名称与地址用 U+001E 分隔。
    fn handle_printer_events(&mut self) {
        for event in printer::take() {
            let mut parts = event.split('\u{1f}');
            match parts.next().unwrap_or_default() {
                "printers" => {
                    let mut devices = Vec::new();
                    for record in parts {
                        if let Some((name, address)) = record.split_once('\u{1e}') {
                            devices.push((name.to_owned(), address.to_owned()));
                        }
                    }
                    self.printer_devices = devices;
                    self.printer_list_loaded = true;
                }
                "connected" => {
                    let record = parts.next().unwrap_or_default();
                    let (name, address) = record.split_once('\u{1e}').unwrap_or((record, ""));
                    self.printer_connected = true;
                    self.printer_connecting = None;
                    self.printer_device = format!("{name}|{address}");
                    self.toast = Some(crate::tf!("已连接打印设备：{name}", td(name)));
                    if let Some(bytes) = self.printer_pending_print.take() {
                        printer::print_bytes(&bytes);
                        self.toast = Some(t("正在发送到打印机…").to_owned());
                    }
                }
                "printed" => {
                    self.toast = Some(t("小票已发送到打印机").to_owned());
                }
                "disconnected" => {
                    self.printer_connected = false;
                    self.printer_connecting = None;
                }
                "disabled" => {
                    self.printer_connecting = None;
                    self.toast = Some(t("请先打开手机蓝牙").to_owned());
                }
                "error" => {
                    self.printer_connecting = None;
                    self.printer_pending_print = None;
                    let message = parts.next().unwrap_or_default();
                    if !message.is_empty() {
                        self.toast = Some(message.to_owned());
                    }
                }
                _ => {}
            }
        }
    }

    /// 落单记录点「打印」：已连接打印设备才打开预览；否则弹确认框引导去连接。
    fn request_print(&mut self, index: usize) {
        if printer_ready(&self.printer_device) {
            self.print_order = Some(index);
        } else {
            self.print_connect_confirm = true;
        }
    }

    /// 更新兑奖页当前展示的订单并写入本地设置：切换导航页面、数据重载或
    /// 重启 App 后回到兑奖页仍保留这笔单的详情，直到重新扫码/查询。
    fn remember_redeem_order(&mut self, order_id: Option<String>) {
        if self.redeem_order == order_id {
            return;
        }
        // 只读模式不写盘：内存里照常展示，但不落本地设置。
        if self.readonly_reason.is_none() {
            save_redeem_order(self.db.as_ref(), order_id.as_deref());
        }
        self.redeem_order = order_id;
    }

    fn redeem_page(&mut self, ui: &mut egui::Ui) {
        // 参考图：顶部一条下划线的「请输入单号」输入栏，右边一个扫码角标和
        // 蓝色「确定」按钮。下方不再列待兑奖 / 已兑奖表格；只有扫码（或输入
        // 单号点确定）查到订单后，才在页面下方生成这笔单的兑奖详情表。
        ui.add_space(2.0);
        let row_h = 44.0_f32;
        let button_w = 66.0_f32;
        let scan_w = 38.0_f32;
        let gap = 6.0_f32;
        let total_w = ui.available_width();
        let field_w = (total_w - button_w - scan_w - gap * 2.0).max(80.0);
        let (row, _) = ui.allocate_exact_size(
            Vec2::new(total_w, row_h + 10.0),
            Sense::hover(),
        );
        let painter = ui.painter().clone();

        let field_rect = Rect::from_min_size(row.min, Vec2::new(field_w, row_h));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(field_rect), |ui| {
            soft_text_field_styled(
                ui,
                egui::Id::new("redeem_search"),
                &mut self.redeem_search,
                t("请输入单号"),
                false,
                FieldStyle::new().height(row_h).underline(),
            );
        });
        // 参考图里那根下划线。
        painter.rect_filled(
            Rect::from_min_size(
                Pos2::new(row.min.x, row.min.y + row_h - 1.0),
                Vec2::new(field_w, 1.6),
            ),
            0.0,
            TEAL,
        );

        // 扫码角标：Android 上打开摄像头；桌面只给提示。
        let scan_rect = Rect::from_min_size(
            Pos2::new(row.min.x + field_w + gap, row.min.y),
            Vec2::new(scan_w, row_h),
        );
        let scan_resp = ui.interact(scan_rect, ui.id().with("redeem_scan"), Sense::click());
        if scan_resp.hovered() {
            painter.rect_filled(scan_rect, 5.0, TEAL_SOFT);
        }
        paint_scan_icon(&painter, scan_rect.center(), TEAL, 8.5);
        if scan_resp.clicked() {
            #[cfg(target_os = "android")]
            ime::start_scan(self.language.code(), "redeem");
            #[cfg(not(target_os = "android"))]
            {
                self.toast = Some(t("请在手机上使用摄像头扫码").to_owned());
            }
        }

        // 蓝色「确定」按钮：按输入的单号查订单并展示兑奖详情。
        let btn_rect = Rect::from_min_size(
            Pos2::new(scan_rect.right() + gap, row.min.y + 3.0),
            Vec2::new(button_w, row_h - 8.0),
        );
        let btn = ui.interact(btn_rect, ui.id().with("redeem_ok"), Sense::click());
        painter.rect_filled(
            btn_rect,
            5.0,
            if btn.hovered() {
                Color32::from_rgb(40, 108, 178)
            } else {
                TEAL
            },
        );
        painter.text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            t("确定"),
            FontId::proportional(13.5),
            Color32::WHITE,
        );
        if btn.clicked() {
            ui.memory_mut(|m| m.stop_text_input());
            #[cfg(target_os = "android")]
            ime::force_hide();
            let raw = self.redeem_search.trim().to_owned();
            if raw.is_empty() {
                self.toast = Some(t("请输入单号").to_owned());
            } else if let Some(order) = find_restorable_order(&self.orders, &raw) {
                self.remember_redeem_order(Some(order.id.clone()));
            } else {
                self.remember_redeem_order(None);
                self.toast = Some(t("未找到该单号").to_owned());
            }
        }

        // 下方：扫到 / 查到订单时生成兑奖详情表；没扫之前这里留白。
        let Some(id) = self.redeem_order.clone() else {
            return;
        };
        let Some(order) = self.orders.iter().find(|order| order.id == id).cloned() else {
            // 数据重载瞬间可能暂时查不到这笔单：保留已扫码的单号，等下一帧
            // 或同步回来继续展示，不要把它当成清空处理。
            return;
        };
        if order.voided {
            self.remember_redeem_order(None);
            return;
        }
        let width = ui.available_width();
        let s = width / REDEEM_DETAIL_WIDTH;
        let content_h = redeem_detail_layout(order.tickets.len()).content_h * s;
        let (canvas, _) = ui.allocate_exact_size(Vec2::new(width, content_h), Sense::hover());
        let painter = ui.painter().clone();
        paint_redeem_detail(ui, &painter, canvas.min, s, &order, &self.rules);
        ui.add_space(16.0);
    }

    /// 个人销售：日期 / 门店 / 销售员 三个筛选 +「Fecha / Sorteo」汇总条
    /// + 蓝色表头的横向滚动明细表（单号 / 备注 / 合计 / 中奖总金额 / 是否兑奖 / 落单时间）。
    fn people_page(&mut self, ui: &mut egui::Ui) {
        let dates = self.available_dates();
        if self.people_date.is_empty() || !dates.contains(&self.people_date) {
            if let Some(latest) = dates.last() {
                self.people_date = latest.clone();
            }
        }
        let date_options: Vec<String> = dates.iter().rev().cloned().collect();

        let mut store_options = vec!["所有店铺".to_owned()];
        for store in &self.stores {
            let name = store.name.trim();
            if !name.is_empty() && !store_options.iter().any(|option| option == name) {
                store_options.push(name.to_owned());
            }
        }
        if !store_options.iter().any(|option| option == &self.people_store) {
            self.people_store = "所有店铺".to_owned();
        }

        let visible = self.visible_seller();
        let mut seller_options: Vec<String> = Vec::new();
        if let Some(mine) = &visible {
            // 员工：销售员锁定为自己，只能查看本人落单记录。
            seller_options.push(mine.clone());
            self.people_seller = mine.clone();
        } else {
            for seller in &self.sellers {
                let name = seller.name.trim();
                if (self.people_store == "所有店铺" || seller.store == self.people_store)
                    && !name.is_empty()
                    && !seller_options.iter().any(|option| option == name)
                {
                    seller_options.push(name.to_owned());
                }
            }
            if !seller_options.iter().any(|option| option == &self.people_seller) {
                // 默认挑一位启用中的销售员，全停用时才退回第一位。
                self.people_seller = self
                    .sellers
                    .iter()
                    .find(|seller| {
                        seller.active
                            && (self.people_store == "所有店铺" || seller.store == self.people_store)
                    })
                    .map(|seller| seller.name.clone())
                    .or_else(|| seller_options.first().cloned())
                    .unwrap_or_default();
            }
        }

        let mut people_date = std::mem::take(&mut self.people_date);
        let mut people_store = std::mem::take(&mut self.people_store);
        let mut people_seller = std::mem::take(&mut self.people_seller);
        let sorteo = period_number(&self.rules.event_name);
        // 作废单不进个人销售的明细与汇总。
        let counted: Vec<Order> = self.counted_orders().cloned().collect();
        let rows = people_rows_for(&self.rules, &counted, &people_date, &people_seller);

        let total_width = ui.available_width().min(560.0);
        egui::Frame::new()
            .fill(Color32::WHITE)
            .corner_radius(14.0)
            .inner_margin(Margin::symmetric(8, 10))
            .show(ui, |ui| {
                ui.set_width(total_width - 16.0);
                // ── 筛选卡片 ──────────────────────────────────────────────
                egui::Frame::new()
                    .fill(BG)
                    .corner_radius(14.0)
                    .inner_margin(Margin::symmetric(11, 14))
                    .show(ui, |ui| {
                        let full = ui.available_width();
                        people_select_field(
                            ui,
                            "people_date",
                            full,
                            60.0,
                            &mut people_date,
                            &date_options,
                            false,
                        );
                        ui.add_space(16.0);
                        let gap = 16.0;
                        let half = (full - gap) * 0.5;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            let store_dim = people_store == "所有店铺";
                            let seller_dim = people_seller.is_empty();
                            people_select_field(
                                ui,
                                "people_store",
                                half,
                                60.0,
                                &mut people_store,
                                &store_options,
                                store_dim,
                            );
                            people_select_field(
                                ui,
                                "people_seller",
                                half,
                                60.0,
                                &mut people_seller,
                                &seller_options,
                                seller_dim,
                            );
                        });
                    });
                ui.add_space(16.0);
                // ── 明细卡片 ──────────────────────────────────────────────
                egui::Frame::new()
                    .fill(BG)
                    .corner_radius(14.0)
                    .inner_margin(Margin {
                        left: 11,
                        right: 11,
                        top: 15,
                        bottom: 14,
                    })
                    .show(ui, |ui| {
                        let full = ui.available_width();
                        paint_people_summary_strip(ui, full, &people_date, &sorteo);
                        ui.add_space(18.0);
                        let viewport = ui.available_width();
                        egui::ScrollArea::horizontal()
                            .id_salt("people_orders_scroll")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                paint_people_orders_table(ui, &rows, viewport);
                            });
                    });
            });
        self.people_date = people_date;
        self.people_store = people_store;
        self.people_seller = people_seller;
    }

    /// 店铺管理页：一比一还原参考图的下划线表单。所有字段先写进
    /// `store_draft`，点「更新」时统一解析回 `rules`，随后由 `persist()`
    /// 自动写盘并同步云端。
    fn store_manage_page(&mut self, ui: &mut egui::Ui) {
        if !self.store_draft_ready {
            self.store_draft = StoreDraft::from_rules(&self.rules);
            self.store_draft_ready = true;
        }
        let draft = &mut self.store_draft;

        ui.add_space(6.0);
        // Store Name（两列）：店铺名 / 彩票名称。
        ui.columns(2, |cols| {
            store_field(
                &mut cols[0],
                egui::Id::new("store_name"),
                t("Store Name"),
                &mut draft.store_name,
                false,
            );
            store_field(
                &mut cols[1],
                egui::Id::new("lottery_name"),
                "",
                &mut draft.lottery_name,
                false,
            );
        });
        ui.add_space(4.0);

        // 店铺佣金（单列）。
        store_field(
            ui,
            egui::Id::new("store_commission"),
            t("店铺佣金"),
            &mut draft.commission,
            true,
        );
        ui.add_space(4.0);

        // 2 位数限制 / 单价，4 位数限制 / 单价（两列）。
        ui.columns(2, |cols| {
            store_field(
                &mut cols[0],
                egui::Id::new("limit_two"),
                t("2 位数限制"),
                &mut draft.limit_two,
                true,
            );
            store_field(
                &mut cols[1],
                egui::Id::new("price_two"),
                t("2 位数单价"),
                &mut draft.price_two,
                true,
            );
        });
        ui.add_space(4.0);
        ui.columns(2, |cols| {
            store_field(
                &mut cols[0],
                egui::Id::new("limit_four"),
                t("4 位数限制"),
                &mut draft.limit_four,
                true,
            );
            store_field(
                &mut cols[1],
                egui::Id::new("price_four"),
                t("4 位数单价"),
                &mut draft.price_four,
                true,
            );
        });
        ui.add_space(10.0);

        // Licencia（居中添加粗标题）：许可证数量 / 许可证金额（两列）。
        store_center_title(ui, "Licencia", true);
        ui.add_space(4.0);
        ui.columns(2, |cols| {
            store_field(
                &mut cols[0],
                egui::Id::new("license_count"),
                t("许可证数量"),
                &mut draft.license_count,
                true,
            );
            store_field(
                &mut cols[1],
                egui::Id::new("license_amount"),
                t("许可证金额"),
                &mut draft.license_amount,
                true,
            );
        });
        ui.add_space(10.0);

        // 4位数>（居中添加粗标题）。
        store_center_title(ui, t("4位数>"), true);
        ui.add_space(6.0);

        // 一标（居中）：中4位 / 中前后3位数（两列），前后2位数 / 中1位（两列）。
        store_center_title(ui, t("一标"), false);
        ui.add_space(2.0);
        ui.columns(2, |cols| {
            store_field(
                &mut cols[0],
                egui::Id::new("four_first_full"),
                t("中4位"),
                &mut draft.four_first_full,
                true,
            );
            store_field(
                &mut cols[1],
                egui::Id::new("four_first_three"),
                t("中前后3位数"),
                &mut draft.four_first_three,
                true,
            );
        });
        ui.add_space(4.0);
        ui.columns(2, |cols| {
            store_field(
                &mut cols[0],
                egui::Id::new("four_first_two"),
                t("前后2位数"),
                &mut draft.four_first_two,
                true,
            );
            store_field(
                &mut cols[1],
                egui::Id::new("four_first_last"),
                t("中1位"),
                &mut draft.four_first_last,
                true,
            );
        });
        ui.add_space(8.0);

        // 二标（居中）：三列。
        store_center_title(ui, t("二标"), false);
        ui.add_space(2.0);
        ui.columns(3, |cols| {
            store_field(
                &mut cols[0],
                egui::Id::new("four_second_full"),
                t("中4位"),
                &mut draft.four_second_full,
                true,
            );
            store_field(
                &mut cols[1],
                egui::Id::new("four_second_three"),
                t("前后3位数"),
                &mut draft.four_second_three,
                true,
            );
            store_field(
                &mut cols[2],
                egui::Id::new("four_second_two"),
                t("中后面2位数"),
                &mut draft.four_second_two,
                true,
            );
        });
        ui.add_space(8.0);

        // 三标（居中）：三列。
        store_center_title(ui, t("三标"), false);
        ui.add_space(2.0);
        ui.columns(3, |cols| {
            store_field(
                &mut cols[0],
                egui::Id::new("four_third_full"),
                t("中4位"),
                &mut draft.four_third_full,
                true,
            );
            store_field(
                &mut cols[1],
                egui::Id::new("four_third_three"),
                t("前后中3位数"),
                &mut draft.four_third_three,
                true,
            );
            store_field(
                &mut cols[2],
                egui::Id::new("four_third_two"),
                t("后面2位数"),
                &mut draft.four_third_two,
                true,
            );
        });
        ui.add_space(10.0);

        // 2位数>（居中添加粗标题）：一标 / 二标 / 三标（三列）。
        store_center_title(ui, t("2位数>"), true);
        ui.add_space(6.0);
        ui.columns(3, |cols| {
            store_field(
                &mut cols[0],
                egui::Id::new("chance_first"),
                t("一标"),
                &mut draft.chance_first,
                true,
            );
            store_field(
                &mut cols[1],
                egui::Id::new("chance_second"),
                t("二标"),
                &mut draft.chance_second,
                true,
            );
            store_field(
                &mut cols[2],
                egui::Id::new("chance_third"),
                t("三标"),
                &mut draft.chance_third,
                true,
            );
        });
        ui.add_space(16.0);

        // 更新按钮（居中，蓝色）。
        let mut update = false;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::top_down(Align::Center), |ui| {
                let button = egui::Button::new(
                    RichText::new(t("更新")).size(13.0).color(Color32::WHITE),
                )
                .fill(BLUE)
                .corner_radius(7.0)
                .min_size(Vec2::new(72.0, 34.0));
                update = ui.add(button).clicked();
            });
        });
        if update {
            match self.store_draft.apply_to(&mut self.rules) {
                Ok(()) => {
                    self.toast = Some(t("店铺信息已更新").to_owned());
                    self.sync.wake();
                }
                Err(()) => {
                    self.toast = Some(t("数值格式不正确，请检查后重试").to_owned());
                }
            }
        }
        ui.add_space(24.0);
    }

    /// 锁单截止时刻与落单倒计时的唯一时间基准：本机墙钟秒 + 服务器校准偏差。
    /// 管理员写入、员工端读取都走这里，各设备时钟不一致时也能算出同一份剩余时间。
    /// 未登录 / 未校准时偏差为 0，退化为原来的本机时间。
    fn now_seconds(&self) -> i64 {
        let offset_secs = self
            .db
            .as_ref()
            .map(sync::clock_offset_ms)
            .unwrap_or(0)
            / 1_000;
        now_local_seconds() + offset_secs
    }

    fn persist(&mut self) {
        let Some(connection) = self.db.as_ref() else {
            return;
        };
        // 只读模式最后一道闸：开奖号码、订单、用户资料等一律不写盘。
        // 云端下发的新许可由同步线程自己的连接落库，不受这里影响。
        if self.readonly_reason.is_some() {
            return;
        }
        // `update()` runs on the render thread, so a full rewrite every frame
        // (DELETE 5 tables + INSERT every row + ~20 settings, each its own
        // journal/fsync) is what makes the phone feel sluggish. Idle frames —
        // scrolling, drawer animation, caret blink — change none of this state.
        if self.persisted.as_ref().is_some_and(|last| {
            persisted_state_unchanged(
                last,
                &self.rules,
                &self.orders,
                &self.sellers,
                &self.stores,
                &self.printer_device,
            )
        }) {
            return;
        }
        // One transaction for the whole rewrite: one journal + one fsync
        // instead of one per statement. Same data, same timing (write happens
        // on the frame the state actually changed).
        let _ = connection.execute_batch("BEGIN IMMEDIATE");
        let _ = connection.execute_batch(
            "DELETE FROM tickets;
             DELETE FROM orders;
             DELETE FROM sellers;
             DELETE FROM stores;
             -- 同步配置（sync_*）不属于业务状态，不能跟着这次重写一起删。
             DELETE FROM settings WHERE key NOT LIKE 'sync%';",
        );
        for order in &self.orders {
            let _ = connection.execute(
                "INSERT INTO orders(id, date, seller, customer, total, commission, redeemed, voided, qr_token, ticket_no, voided_at, redeemed_at, remark)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                params![
                    order.id,
                    order.date,
                    order.seller,
                    order.customer,
                    order.total,
                    order.commission,
                    order.redeemed as i64,
                    order.voided as i64,
                    order.qr_token,
                    order.ticket_no,
                    order.voided_at,
                    order.redeemed_at,
                    order.remark,
                ],
            );
            for ticket in &order.tickets {
                let _ = connection.execute(
                    "INSERT INTO tickets(order_id, kind, number, quantity)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        order.id,
                        ticket_kind_name(ticket.kind),
                        ticket.number,
                        ticket.quantity
                    ],
                );
            }
        }
        for seller in &self.sellers {
            let _ = connection.execute(
                "INSERT INTO sellers(name, store, commission_rate, active)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    seller.name,
                    seller.store,
                    seller.commission_rate,
                    seller.active as i64
                ],
            );
        }
        for store in &self.stores {
            let _ = connection.execute(
                "INSERT INTO stores(name, manager, license_end, monthly_sales)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    store.name,
                    store.manager,
                    store.license_end,
                    store.monthly_sales
                ],
            );
        }
        save_setting(connection, "store_name", &self.rules.store_name);
        save_setting(connection, "lottery_name", &self.rules.lottery_name);
        save_setting(connection, "license_count", &self.rules.license_count.to_string());
        save_setting(connection, "license_amount", &self.rules.license_amount.to_string());
        save_setting(connection, "price_two", &self.rules.price_two.to_string());
        save_setting(connection, "price_four", &self.rules.price_four.to_string());
        save_setting(connection, "limit_two", &self.rules.limit_two.to_string());
        save_setting(connection, "limit_four", &self.rules.limit_four.to_string());
        save_setting(
            connection,
            "seller_commission",
            &self.rules.seller_commission.to_string(),
        );
        save_setting(connection, "chance_first", &self.rules.chance_first.to_string());
        save_setting(connection, "chance_second", &self.rules.chance_second.to_string());
        save_setting(connection, "chance_third", &self.rules.chance_third.to_string());
        save_setting(
            connection,
            "four_first_full",
            &self.rules.four_first_full.to_string(),
        );
        save_setting(
            connection,
            "four_first_three",
            &self.rules.four_first_three.to_string(),
        );
        save_setting(
            connection,
            "four_first_two",
            &self.rules.four_first_two.to_string(),
        );
        save_setting(
            connection,
            "four_first_last",
            &self.rules.four_first_last.to_string(),
        );
        save_setting(
            connection,
            "four_second_full",
            &self.rules.four_second_full.to_string(),
        );
        save_setting(
            connection,
            "four_second_three",
            &self.rules.four_second_three.to_string(),
        );
        save_setting(
            connection,
            "four_second_two",
            &self.rules.four_second_two.to_string(),
        );
        save_setting(
            connection,
            "four_third_full",
            &self.rules.four_third_full.to_string(),
        );
        save_setting(
            connection,
            "four_third_three",
            &self.rules.four_third_three.to_string(),
        );
        save_setting(
            connection,
            "four_third_two",
            &self.rules.four_third_two.to_string(),
        );
        save_setting(connection, "drawn_first", &self.rules.drawn_first);
        save_setting(connection, "drawn_second", &self.rules.drawn_second);
        save_setting(connection, "drawn_third", &self.rules.drawn_third);
        save_setting(connection, "event_name", &self.rules.event_name);
        save_setting(connection, "order_lock_at", &self.rules.order_lock_at);
        save_setting(connection, "locked_numbers", &self.rules.locked_numbers.join(","));
        // 打印设备只存本机，不进 rules JSON、不入同步队列。
        save_setting(connection, "printer_device", &self.printer_device);
        // 兑奖页当前订单同样是本机界面状态：整库重写会先删掉非 sync 设置，
        // 这里补写回去，避免切页 / 重载后详情被清空。
        save_setting(
            connection,
            REDEEM_ORDER_SETTING,
            self.redeem_order.as_deref().unwrap_or(""),
        );
        save_setting(
            connection,
            "qr_enabled",
            if self.rules.qr_enabled { "1" } else { "0" },
        );
        record_sync_changes(
            connection,
            // 首次写盘用「加载时的状态」当基线，否则整库会被当成新增推一遍。
            self.persisted.as_ref().or(self.loaded.as_ref()),
            &self.rules,
            &self.orders,
            &self.sellers,
            &self.stores,
            // 时间戳要用服务端校准过的时钟，否则多设备冲突判定会错。
            sync::stamp_ms(connection),
        );
        if connection.execute_batch("COMMIT").is_ok() {
            self.persisted = Some(PersistedState {
                rules: self.rules.clone(),
                orders: self.orders.clone(),
                sellers: self.sellers.clone(),
                stores: self.stores.clone(),
                printer_device: self.printer_device.clone(),
            });
            // 首帧基线用完即弃，之后一律和「上次写盘」比较。
            self.loaded = None;
            // 只在真的写进磁盘后才叫醒后台线程。
            self.sync.wake();
        }
    }

    fn toast(&mut self, ui: &mut egui::Ui) {
        if let Some(message) = self.toast.clone() {
            let full_w = ui.available_width();
            Frame::new()
                .fill(Color32::from_rgb(26, 55, 64))
                .corner_radius(7.0)
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    // 长文案（如网络错误）必须换行：不换行会把 CentralPanel 的可用
                    // 宽度撑大，后面按 available_width() 缩放的页面（中奖单子等）
                    // 会被整体放大、右侧被裁掉。
                    ui.set_max_width((full_w - 24.0).max(120.0));
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("√").size(12.0).strong().color(GOLD));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("×").size(13.0).color(Color32::WHITE),
                                    )
                                    .frame(false),
                                )
                                .clicked()
                            {
                                self.toast = None;
                            }
                            let msg_w = (ui.available_width() - 6.0).max(60.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(msg_w, 0.0),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(message).size(11.5).color(Color32::WHITE),
                                        )
                                        .wrap(),
                                    );
                                },
                            );
                        });
                    });
                });
            ui.add_space(10.0);
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot_path.clone() else {
            return;
        };
        self.frame_count += 1;
        // `--login` 走服务器异步校验，固定 120 帧常在「登录中」过渡态就截图。
        // 有登录时等到会话就绪再计数；网络异常则用帧数上限兜底，避免脚本挂死。
        let login_pending = std::env::args().any(|arg| arg == "--login")
            && self.current_user.is_none();
        let login_timeout = self.frame_count >= 600; // ~10s @ 60fps
        if (login_timeout || (!login_pending && self.frame_count >= 120))
            && !self.screenshot_requested
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.screenshot_requested = true;
        }

        let screenshot = ctx.input(|input| {
            input.events.iter().find_map(|event| {
                if let egui::Event::Screenshot { image, .. } = event {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(image) = screenshot {
            if !self.screenshot_saved {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = save_color_image(&path, &image);
                self.screenshot_saved = true;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

/// The administrator plus one 员工 row per 用户管理 profile. The employee
/// accounts are the login side of the same hierarchy: `accounts.username`
/// is `manage_users.account`'s parent key.
fn seed_accounts() -> Vec<Account> {
    let mut accounts = vec![Account {
        username: "admin".to_owned(),
        password: "123456".to_owned(),
        store: "中心店".to_owned(),
        role: AccountRole::Admin,
    }];
    for user in seed_manage_users() {
        accounts.push(Account {
            username: user.account,
            // 种子账号同样只存哈希；明文默认密码仍是 123456（首次登录会要求修改）。
            password: password::hash_new_password("123456"),
            store: "中心店".to_owned(),
            role: AccountRole::Employee,
        });
    }
    accounts
}

fn database_path() -> PathBuf {
    base_data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("data")
        .join("sanbiao.db")
}

fn base_data_dir() -> Option<PathBuf> {
    if let Some(dir) = DATA_DIR.get() {
        return Some(dir.clone());
    }
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
}

/// 把「这次 persist 相对上一次快照的变化」写进 `sync_outbox`。
///
/// 调用点已在 `persist()` 的写事务里，所以入队和业务写库同生共死：
/// 提交失败时 outbox 一起回滚，不会出现「云端有、本地没有」。
/// 同一行多次修改只保留最后一次（按 tbl+pk 去重），避免队列膨胀。
fn record_sync_changes(
    connection: &Connection,
    prev: Option<&PersistedState>,
    rules: &Rules,
    orders: &[Order],
    sellers: &[Seller],
    stores: &[Store],
    now: i64,
) {
    use std::collections::{HashMap, HashSet};

    let queue = |tbl: &str, pk: &str, payload: serde_json::Value| {
        let _ = connection.execute(
            "DELETE FROM sync_outbox WHERE tbl = ?1 AND pk = ?2",
            params![tbl, pk],
        );
        let _ = connection.execute(
            "INSERT INTO sync_outbox(tbl, pk, payload, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![tbl, pk, payload.to_string(), now],
        );
        // 记下这一行本地的版本：拉取时更旧的远端行不会覆盖它。
        sync::note_local_version(connection, tbl, pk, now);
    };

    let ticket_key = |order_id: &str, kind: TicketKind, number: &str| {
        format!("{order_id}|{}|{number}", ticket_kind_name(kind))
    };

    // ---- 订单与票 ----
    let prev_orders: HashMap<&str, &Order> = prev
        .map(|p| p.orders.iter().map(|o| (o.id.as_str(), o)).collect())
        .unwrap_or_default();

    for order in orders {
        let old = prev_orders.get(order.id.as_str()).copied();
        if old == Some(order) {
            continue;
        }
        queue(
            "orders",
            &order.id,
            serde_json::json!({
                "id": order.id,
                "date": order.date,
                "seller": order.seller,
                "customer": order.customer,
                "total": order.total,
                "commission": order.commission,
                "redeemed": order.redeemed as i64,
                "voided": order.voided as i64,
                "qr_token": order.qr_token,
                "ticket_no": order.ticket_no,
                "voided_at": order.voided_at,
                "redeemed_at": order.redeemed_at,
                "remark": order.remark,
                "updated_at": now,
            }),
        );
        for ticket in &order.tickets {
            queue(
                "tickets",
                &ticket_key(&order.id, ticket.kind, &ticket.number),
                serde_json::json!({
                    "order_id": order.id,
                    "kind": ticket_kind_name(ticket.kind),
                    "number": ticket.number,
                    "quantity": ticket.quantity,
                    "updated_at": now,
                }),
            );
        }
        // 这一单被删掉的票要留墓碑，否则云端会一直保留旧票。
        if let Some(old) = old {
            let live: HashSet<String> = order
                .tickets
                .iter()
                .map(|t| ticket_key(&order.id, t.kind, &t.number))
                .collect();
            for ticket in &old.tickets {
                let key = ticket_key(&order.id, ticket.kind, &ticket.number);
                if live.contains(&key) {
                    continue;
                }
                queue(
                    "tickets",
                    &key,
                    serde_json::json!({
                        "order_id": order.id,
                        "kind": ticket_kind_name(ticket.kind),
                        "number": ticket.number,
                        "quantity": ticket.quantity,
                        "updated_at": now,
                        "deleted": 1,
                    }),
                );
            }
        }
    }

    for (id, old) in &prev_orders {
        if orders.iter().any(|order| order.id == *id) {
            continue;
        }
        queue(
            "orders",
            id,
            serde_json::json!({
                "id": old.id,
                "date": old.date,
                "seller": old.seller,
                "customer": old.customer,
                "total": old.total,
                "commission": old.commission,
                "redeemed": old.redeemed as i64,
                "voided": old.voided as i64,
                "qr_token": old.qr_token,
                "ticket_no": old.ticket_no,
                "voided_at": old.voided_at,
                "redeemed_at": old.redeemed_at,
                "updated_at": now,
                "deleted": 1,
            }),
        );
        for ticket in &old.tickets {
            queue(
                "tickets",
                &ticket_key(&old.id, ticket.kind, &ticket.number),
                serde_json::json!({
                    "order_id": old.id,
                    "kind": ticket_kind_name(ticket.kind),
                    "number": ticket.number,
                    "quantity": ticket.quantity,
                    "updated_at": now,
                    "deleted": 1,
                }),
            );
        }
    }

    // ---- 业务员 ----
    let prev_sellers: HashMap<&str, &Seller> = prev
        .map(|p| p.sellers.iter().map(|s| (s.name.as_str(), s)).collect())
        .unwrap_or_default();
    for seller in sellers {
        if prev_sellers.get(seller.name.as_str()).copied() == Some(seller) {
            continue;
        }
        queue(
            "sellers",
            &seller.name,
            serde_json::json!({
                "name": seller.name,
                "store": seller.store,
                "commission_rate": seller.commission_rate,
                "active": seller.active as i64,
                "updated_at": now,
            }),
        );
    }
    for (name, old) in &prev_sellers {
        if sellers.iter().any(|s| s.name == *name) {
            continue;
        }
        queue(
            "sellers",
            name,
            serde_json::json!({
                "name": old.name,
                "store": old.store,
                "commission_rate": old.commission_rate,
                "active": old.active as i64,
                "updated_at": now,
                "deleted": 1,
            }),
        );
    }

    // ---- 店铺 ----
    let prev_stores: HashMap<&str, &Store> = prev
        .map(|p| p.stores.iter().map(|s| (s.name.as_str(), s)).collect())
        .unwrap_or_default();
    for store in stores {
        if prev_stores.get(store.name.as_str()).copied() == Some(store) {
            continue;
        }
        queue(
            "stores",
            &store.name,
            serde_json::json!({
                "name": store.name,
                "manager": store.manager,
                "license_end": store.license_end,
                "monthly_sales": store.monthly_sales,
                "updated_at": now,
            }),
        );
    }
    for (name, old) in &prev_stores {
        if stores.iter().any(|s| s.name == *name) {
            continue;
        }
        queue(
            "stores",
            name,
            serde_json::json!({
                "name": old.name,
                "manager": old.manager,
                "license_end": old.license_end,
                "monthly_sales": old.monthly_sales,
                "updated_at": now,
                "deleted": 1,
            }),
        );
    }

    // ---- 规则与开奖号码：整体一个 JSON，永远只推一行 ----
    if prev.map(|p| &p.rules) != Some(rules) {
        queue(
            "settings",
            "rules",
            serde_json::json!({
                "key": "rules",
                "value": rules_json(rules),
                "updated_at": now,
            }),
        );
    }
}

/// 账号体系的差量入队：`accounts` / `manage_users` / `user_limits`。
///
/// 调用点在 `save_account_hierarchy()` 的写事务里，入队和落库同生共死。
/// 密码也在同步范围内（登录就是明文比对），只有拿到同步令牌才能读到。
fn record_account_changes(
    connection: &Connection,
    prev: Option<&AccountSnapshot>,
    accounts: &[Account],
    users: &[ManagedUser],
    now: i64,
) {
    use std::collections::HashMap;

    let queue = |tbl: &str, pk: &str, payload: serde_json::Value| {
        let _ = connection.execute(
            "DELETE FROM sync_outbox WHERE tbl = ?1 AND pk = ?2",
            params![tbl, pk],
        );
        let _ = connection.execute(
            "INSERT INTO sync_outbox(tbl, pk, payload, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![tbl, pk, payload.to_string(), now],
        );
        sync::note_local_version(connection, tbl, pk, now);
    };
    let limit_key = |account: &str, digits: u32| format!("{account}|{digits}");

    // ---- 登录账号 ----
    let prev_accounts: HashMap<&str, &Account> = prev
        .map(|p| p.accounts.iter().map(|a| (a.username.as_str(), a)).collect())
        .unwrap_or_default();
    for (index, account) in accounts.iter().enumerate() {
        if prev_accounts.get(account.username.as_str()).copied() == Some(account) {
            continue;
        }
        queue(
            "accounts",
            &account.username,
            serde_json::json!({
                "username": account.username,
                "password": account.password,
                "store": account.store,
                "role": account.role.as_str(),
                "position": index as i64,
                "updated_at": now,
            }),
        );
    }
    for (username, old) in &prev_accounts {
        if accounts.iter().any(|a| a.username == *username) {
            continue;
        }
        queue(
            "accounts",
            username,
            serde_json::json!({
                "username": old.username,
                "password": old.password,
                "store": old.store,
                "role": old.role.as_str(),
                "position": 0,
                "updated_at": now,
                "deleted": 1,
            }),
        );
    }

    // ---- 用户档案与位数限制 ----
    let prev_users: HashMap<&str, &ManagedUser> = prev
        .map(|p| p.users.iter().map(|u| (u.account.as_str(), u)).collect())
        .unwrap_or_default();
    for (index, user) in users.iter().enumerate() {
        let old = prev_users.get(user.account.as_str()).copied();
        if old == Some(user) {
            continue;
        }
        queue(
            "manage_users",
            &user.account,
            serde_json::json!({
                "account": user.account,
                "name": user.name,
                "commission": user.commission,
                "license_start": user.license_start,
                "license_end": user.license_end,
                "active": user.active as i64,
                "position": index as i64,
                "updated_at": now,
            }),
        );
        for limit in &user.limits {
            queue(
                "user_limits",
                &limit_key(&user.account, limit.digits),
                serde_json::json!({
                    "account": user.account,
                    "digits": limit.digits,
                    "limit_value": limit.limit,
                    "updated_at": now,
                }),
            );
        }
        // 被删掉的位数限制要留墓碑，否则云端会一直保留旧额度。
        if let Some(old) = old {
            for limit in &old.limits {
                if user.limits.iter().any(|l| l.digits == limit.digits) {
                    continue;
                }
                queue(
                    "user_limits",
                    &limit_key(&user.account, limit.digits),
                    serde_json::json!({
                        "account": user.account,
                        "digits": limit.digits,
                        "limit_value": limit.limit,
                        "updated_at": now,
                        "deleted": 1,
                    }),
                );
            }
        }
    }
    for (account, old) in &prev_users {
        if users.iter().any(|u| u.account == *account) {
            continue;
        }
        queue(
            "manage_users",
            account,
            serde_json::json!({
                "account": old.account,
                "name": old.name,
                "commission": old.commission,
                "license_start": old.license_start,
                "license_end": old.license_end,
                "active": old.active as i64,
                "position": 0,
                "updated_at": now,
                "deleted": 1,
            }),
        );
        for limit in &old.limits {
            queue(
                "user_limits",
                &limit_key(account, limit.digits),
                serde_json::json!({
                    "account": old.account,
                    "digits": limit.digits,
                    "limit_value": limit.limit,
                    "updated_at": now,
                    "deleted": 1,
                }),
            );
        }
    }
}

/// 规则 / 开奖号码的整体序列化，字段与 `Rules` 一一对应。
fn rules_json(rules: &Rules) -> String {
    serde_json::json!({
        "store_name": rules.store_name,
        "lottery_name": rules.lottery_name,
        "license_count": rules.license_count,
        "license_amount": rules.license_amount,
        "price_two": rules.price_two,
        "price_four": rules.price_four,
        "limit_two": rules.limit_two,
        "limit_four": rules.limit_four,
        "seller_commission": rules.seller_commission,
        "chance_first": rules.chance_first,
        "chance_second": rules.chance_second,
        "chance_third": rules.chance_third,
        "four_first_full": rules.four_first_full,
        "four_first_three": rules.four_first_three,
        "four_first_two": rules.four_first_two,
        "four_first_last": rules.four_first_last,
        "four_second_full": rules.four_second_full,
        "four_second_three": rules.four_second_three,
        "four_second_two": rules.four_second_two,
        "four_third_full": rules.four_third_full,
        "four_third_three": rules.four_third_three,
        "four_third_two": rules.four_third_two,
        "drawn_first": rules.drawn_first,
        "drawn_second": rules.drawn_second,
        "drawn_third": rules.drawn_third,
        "event_name": rules.event_name,
        "order_lock_at": rules.order_lock_at,
        "locked_numbers": rules.locked_numbers,
        "qr_enabled": rules.qr_enabled,
    })
    .to_string()
}

/// 本地库结构版本：加表或加列都要 +1，并在 [`migrate`] 里补一段迁移。
///
/// 1: 最初的结构（orders / tickets / sellers / stores / settings / outbox）
/// 3: 软删除（orders.voided）
/// 4: 落单二维码令牌（orders.qr_token），可扫码反查订单中奖情况
/// 5: 随机订单编号（orders.ticket_no），落单时生成、展示并云同步
/// 6: 删除时间（orders.voided_at），落单记录显示「次单已删除 MM/DD HH:MM」
/// 7: 兑奖时间（orders.redeemed_at），中奖单子详情显示「兑奖时间」
/// 8: 落单备注（orders.remark），小票显示/打印在二维码上方
const SCHEMA_VERSION: i64 = 8;

fn init_schema(connection: &Connection) {
    // WAL keeps the (now rare) rewrite off the render thread's critical path:
    // one append + one sync instead of a delete-journal dance per statement.
    // NORMAL is the standard mobile trade-off — process crashes still cannot
    // lose a committed transaction, only a full power loss could.
    let _ = connection.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;",
    );
    let _ = connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS orders(
            id TEXT PRIMARY KEY,
            date TEXT NOT NULL,
            seller TEXT NOT NULL,
            customer TEXT NOT NULL,
            total REAL NOT NULL,
            commission REAL NOT NULL,
            redeemed INTEGER NOT NULL,
            voided INTEGER NOT NULL DEFAULT 0,
            qr_token TEXT NOT NULL DEFAULT '',
            ticket_no TEXT NOT NULL DEFAULT '',
            voided_at TEXT NOT NULL DEFAULT '',
            redeemed_at TEXT NOT NULL DEFAULT '',
            remark TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS tickets(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            order_id TEXT NOT NULL,
            kind TEXT NOT NULL,
            number TEXT NOT NULL,
            quantity INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS sellers(
            name TEXT PRIMARY KEY,
            store TEXT NOT NULL,
            commission_rate REAL NOT NULL,
            active INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS stores(
            name TEXT PRIMARY KEY,
            manager TEXT NOT NULL,
            license_end TEXT NOT NULL,
            monthly_sales REAL NOT NULL
        );
        CREATE TABLE IF NOT EXISTS settings(
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS draws(
            id TEXT PRIMARY KEY,
            draw_date TEXT NOT NULL,
            limit_two INTEGER NOT NULL,
            limit_four INTEGER NOT NULL,
            lock_at TEXT NOT NULL,
            first TEXT NOT NULL,
            second TEXT NOT NULL,
            third TEXT NOT NULL,
            locked TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS sync_outbox(
            seq INTEGER PRIMARY KEY AUTOINCREMENT,
            tbl TEXT NOT NULL,
            pk TEXT NOT NULL,
            payload TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_outbox_tbl_pk ON sync_outbox(tbl, pk);",
    );

    // The first 用户管理 version keyed profiles by `name` and kept no login
    // table. Drop those two tables when the legacy `password` column is present;
    // they are rebuilt below with the account-keyed hierarchy.
    if table_has_column(connection, "manage_users", "password") {
        let _ = connection.execute_batch(
            "DROP TABLE IF EXISTS user_limits; DROP TABLE IF EXISTS manage_users;",
        );
    }
    let _ = connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS accounts(
            username TEXT PRIMARY KEY,
            password TEXT NOT NULL,
            store TEXT NOT NULL,
            role TEXT NOT NULL,
            position INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS manage_users(
            account TEXT PRIMARY KEY REFERENCES accounts(username) ON DELETE CASCADE,
            name TEXT NOT NULL,
            commission TEXT NOT NULL,
            license_start TEXT NOT NULL,
            license_end TEXT NOT NULL,
            active INTEGER NOT NULL,
            position INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS user_limits(
            account TEXT NOT NULL REFERENCES manage_users(account) ON DELETE CASCADE,
            digits INTEGER NOT NULL,
            limit_value INTEGER NOT NULL,
            PRIMARY KEY (account, digits)
        );
        -- 后台下发的登录许可：只读镜像，本机从不写它，所以不参与 outbox。
        -- 登录时优先看这张表，没有行再退回 manage_users 的期限（老数据 / 刚建的号）。
        CREATE TABLE IF NOT EXISTS licenses(
            account TEXT PRIMARY KEY,
            license_start TEXT NOT NULL,
            license_end TEXT NOT NULL,
            active INTEGER NOT NULL DEFAULT 1
        );",
    );
    migrate(connection);
}

/// 把老装机升级到 [`SCHEMA_VERSION`]。
///
/// 建表语句本身是 `IF NOT EXISTS`（老库重跑无害），但**新增列**不会自己长出来，
/// 所以每次改结构都要在这里补一步，并用 `PRAGMA user_version` 记住走到哪了。
fn migrate(connection: &Connection) {
    let from = connection
        .query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        .unwrap_or(0);
    if from >= SCHEMA_VERSION {
        return;
    }
    let _ = connection.execute_batch("BEGIN IMMEDIATE");
    if from < 2 {
        // 同步重试计数：连续被拒的行要能进死信，不能永远堵在队头。
        ensure_column(connection, "sync_outbox", "attempts", "INTEGER NOT NULL DEFAULT 0");
        ensure_column(connection, "sync_outbox", "last_error", "TEXT NOT NULL DEFAULT ''");
        let _ = connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS sync_dead_letter(
                seq INTEGER PRIMARY KEY AUTOINCREMENT,
                tbl TEXT NOT NULL,
                pk TEXT NOT NULL,
                payload TEXT NOT NULL,
                error TEXT NOT NULL,
                created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sync_state(
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sync_row_version(
                tbl TEXT NOT NULL,
                pk TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (tbl, pk)
            );
            CREATE INDEX IF NOT EXISTS idx_row_version_pk ON sync_row_version(tbl, pk);",
        );
    }
    if from < 3 {
        // 软删除：作废的单仍留在 orders 里，用 voided 标记，区别于同步墓碑 deleted。
        ensure_column(connection, "orders", "voided", "INTEGER NOT NULL DEFAULT 0");
    }
    if from < 4 {
        // 落单二维码：老订单留空，界面按需生成一个稳定令牌（见 order_qr_payload）。
        ensure_column(connection, "orders", "qr_token", "TEXT NOT NULL DEFAULT ''");
    }
    if from < 5 {
        // 随机订单编号：老订单留空，展示时 order_no() 回退到派生值。
        ensure_column(connection, "orders", "ticket_no", "TEXT NOT NULL DEFAULT ''");
    }
    if from < 6 {
        // 删除时间：老作废单留空，界面只显示「已删除」不带时间。
        ensure_column(connection, "orders", "voided_at", "TEXT NOT NULL DEFAULT ''");
    }
    if from < 7 {
        // 兑奖时间：老已兑奖单留空，详情弹窗只显示「已兑奖」不带时间。
        ensure_column(connection, "orders", "redeemed_at", "TEXT NOT NULL DEFAULT ''");
    }
    if from < 8 {
        // 落单备注：老订单默认为空，新订单在二维码上方显示并打印。
        ensure_column(connection, "orders", "remark", "TEXT NOT NULL DEFAULT ''");
    }
    let _ = connection.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION}"));
    let _ = connection.execute_batch("COMMIT");
}

fn ensure_column(connection: &Connection, table: &str, column: &str, decl: &str) {
    if table_has_column(connection, table, column) {
        return;
    }
    let _ = connection.execute_batch(&format!(
        "ALTER TABLE {table} ADD COLUMN {column} {decl}"
    ));
}

fn table_has_column(connection: &Connection, table: &str, column: &str) -> bool {
    connection
        .prepare(&format!("PRAGMA table_info({table})"))
        .and_then(|mut statement| {
            statement
                .query_map([], |row| row.get::<_, String>(1))
                .map(|rows| rows.flatten().any(|name| name == column))
        })
        .unwrap_or(false)
}

/// Login accounts. A fresh database has no `accounts` rows yet, so the admin
/// plus one employee per seeded 用户管理 profile are used.
fn load_accounts(connection: Option<&Connection>) -> Vec<Account> {
    let Some(connection) = connection else {
        return seed_accounts();
    };
    let mut accounts = Vec::new();
    if let Ok(mut statement) = connection.prepare(
        "SELECT username, password, store, role FROM accounts ORDER BY position, username",
    ) {
        if let Ok(rows) = statement.query_map([], |row| {
            Ok(Account {
                username: row.get(0)?,
                password: row.get(1)?,
                store: row.get(2)?,
                role: AccountRole::from_str(&row.get::<_, String>(3)?),
            })
        }) {
            accounts.extend(rows.flatten());
        }
    }
    if accounts.is_empty() {
        seed_accounts()
    } else {
        accounts
    }
}

/// Profiles for the 用户管理 page. `manage_users.account` is the parent key in
/// `accounts`; `user_limits` rows hang off the same key, so renaming a profile
/// or changing its login name never orphans a quota.
fn load_manage_users(connection: Option<&Connection>) -> Vec<ManagedUser> {
    let Some(connection) = connection else {
        return seed_manage_users();
    };
    let mut users = Vec::new();
    if let Ok(mut statement) = connection.prepare(
        "SELECT account, name, commission, license_start, license_end, active
         FROM manage_users ORDER BY position, account",
    ) {
        if let Ok(rows) = statement.query_map([], |row| {
            Ok(ManagedUser {
                account: row.get(0)?,
                name: row.get(1)?,
                commission: row.get(2)?,
                license_start: row.get(3)?,
                license_end: row.get(4)?,
                active: row.get::<_, i64>(5)? != 0,
                limits: Vec::new(),
            })
        }) {
            users.extend(rows.flatten());
        }
    }
    if users.is_empty() {
        return seed_manage_users();
    }
    if let Ok(mut statement) =
        connection.prepare("SELECT account, digits, limit_value FROM user_limits")
    {
        if let Ok(rows) = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, u32>(1)?,
                row.get::<_, u32>(2)?,
            ))
        }) {
            for (account, digits, limit) in rows.flatten() {
                if let Some(user) = users.iter_mut().find(|u| u.account == account) {
                    user.set_limit(digits, limit);
                }
            }
        }
    }
    users
}

/* ───────────────────────── 登录许可（有效期） ───────────────────────── */

/// 登录时读到的一行期限。两个来源：后台单独下发的 `licenses`（管理员没有
/// `manage_users` 档案行，只能走这条；员工两边都有，以它为准），以及员工档案
/// 自己的 `manage_users`——老库和新加的号靠它兜底。
#[derive(Clone, PartialEq)]
struct LicenseRow {
    license_start: String,
    license_end: String,
    /// 后台的「停用」开关。停用与到期是两回事：停用立刻生效、不看日期。
    active: bool,
}

/// `M/D/YYYY`（App 与 D1 的既有写法）和 `YYYY-MM-DD`（后台表单）都认，解析不出
/// 就当「没设期限」，绝不因为脏数据把老板锁在门外。
fn parse_license_date(text: &str) -> Option<(i64, u32, u32)> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let mut parts = text.split(['/', '-']);
    let first = parts.next()?.trim();
    let second = parts.next()?.trim();
    let third = parts.next()?.trim();
    if parts.next().is_some() {
        return None;
    }
    let a: i64 = first.parse().ok()?;
    let b: u32 = second.parse().ok()?;
    let c: u32 = third.parse().ok()?;
    // 四位开头是 `YYYY-MM-DD`，否则是 `M/D/YYYY`（月在前，不补零）。
    let (year, month, day) = if first.len() == 4 {
        (a, b, c)
    } else {
        (c as i64, a as u32, b)
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !(1900..=3000).contains(&year) {
        return None;
    }
    Some((year, month, day))
}

/// 把 `M/D/YYYY` / `YYYY-MM-DD` 统一成后台列表的 `YYYY/MM/DD` 写法；
/// 认不出的日期返回 `None`，由调用方显示「有效期未设置」。
fn format_license_date(text: &str) -> Option<String> {
    parse_license_date(text).map(|(year, month, day)| format!("{:04}/{:02}/{:02}", year, month, day))
}

/// 公历日期 → 距 1970-01-01 的天数（Howard Hinnant 的 days_from_civil）。
fn days_from_civil((year, month, day): (i64, u32, u32)) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = month as i64;
    let d = day as i64;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// 拦截原因；`None` 表示放行。截止日**当天仍然可用**，与后台列表的「剩余 0 天 /
/// 今天到期」口径一致。没设期限或格式认不出来也放行。
#[derive(Clone, Debug, PartialEq)]
struct LicenseReason {
    text: String,
    /// 停用是硬闸门：不管管理员还是员工，都不让进登录后的页面。
    /// 日期到期/未生效则软处理——管理员只读，员工拦登录。
    hard_stop: bool,
}

fn license_reason(row: Option<&LicenseRow>, today_text: &str) -> Option<LicenseReason> {
    let row = row?;
    // 「停用」优先于日期：后台按下停用就立刻挡人，不用等到期。
    if !row.active {
        return Some(LicenseReason {
            text: t("账号已停用，请联系管理员").to_string(),
            hard_stop: true,
        });
    }
    let today = days_from_civil(parse_license_date(today_text)?);
    if let Some(end) = parse_license_date(&row.license_end) {
        if today > days_from_civil(end) {
            return Some(LicenseReason {
                text: crate::tf!("账号已于 {} 到期，请联系管理员续期", row.license_end.trim()),
                hard_stop: false,
            });
        }
    }
    if let Some(start) = parse_license_date(&row.license_start) {
        if today < days_from_civil(start) {
            return Some(LicenseReason {
                text: crate::tf!("账号未生效（{} 起可用）", row.license_start.trim()),
                hard_stop: false,
            });
        }
    }
    None
}

fn license_block_reason(row: Option<&LicenseRow>, today_text: &str) -> Option<String> {
    license_reason(row, today_text).map(|reason| reason.text)
}

/// 登录闸门 + 只读闸门的唯一分流口，返回 `(拦登录的原因, 只读模式的原因)`。
///
/// 管理员在后台只是「身份」，到期不该被关在门外：给只读，不给写。
/// 员工仍按原口径到期禁登。停用则是硬闸门，所有人一律拦登录。
fn license_decision(
    connection: Option<&Connection>,
    account: &str,
    role: AccountRole,
    today_text: &str,
) -> (Option<String>, Option<String>) {
    let Some(connection) = connection else {
        return (None, None);
    };
    let row =
        load_license(connection, account).or_else(|| load_manage_license(connection, account));
    license_decision_row(row.as_ref(), role, today_text)
}

/// 与 `license_decision` 共用的分流逻辑，区别是许可行由调用方给：
/// 本地会话刷新走数据库读出的行，服务器登录校验走响应里下发的行。
fn license_decision_row(
    row: Option<&LicenseRow>,
    role: AccountRole,
    today_text: &str,
) -> (Option<String>, Option<String>) {
    let Some(reason) = license_reason(row, today_text) else {
        return (None, None);
    };
    if reason.hard_stop || !role.is_admin() {
        (Some(reason.text), None)
    } else {
        (None, Some(reason.text))
    }
}

fn load_license(connection: &Connection, account: &str) -> Option<LicenseRow> {
    connection
        .query_row(
            "SELECT license_start, license_end, active FROM licenses WHERE account = ?1",
            params![account],
            |row| {
                Ok(LicenseRow {
                    license_start: row.get(0)?,
                    license_end: row.get(1)?,
                    active: row.get::<_, i64>(2)? != 0,
                })
            },
        )
        .ok()
}

fn load_manage_license(connection: &Connection, account: &str) -> Option<LicenseRow> {
    connection
        .query_row(
            "SELECT license_start, license_end, active FROM manage_users WHERE account = ?1",
            params![account],
            |row| {
                Ok(LicenseRow {
                    license_start: row.get(0)?,
                    license_end: row.get(1)?,
                    active: row.get::<_, i64>(2)? != 0,
                })
            },
        )
        .ok()
}

/// 登录/只读闸门的唯一入口：真实登录界面和 `--login` 截图脚本都走这里。
///
/// 先看后台下发的 `licenses`（管理员只有这一条），没有行再退回员工档案。
/// 读不到库（纯种子模式）就不拦，宁可放行也不能把老板锁在门外。
fn license_gate(
    connection: Option<&Connection>,
    account: &str,
    role: AccountRole,
) -> (Option<String>, Option<String>) {
    license_decision(connection, account, role, &local_date_string())
}

impl App {
    /// The login lookup. Kept as one function so both the real 登录 screen and
    /// the dev `--login` harness exercise exactly the same credentials/role
    /// resolution.
    fn authenticate(&self, username: &str, password: &str) -> Option<Account> {
        authenticate_accounts(&self.accounts, username, password)
    }

    fn current_role(&self) -> AccountRole {
        self.current_user
            .as_ref()
            .and_then(|name| self.accounts.iter().find(|a| &a.username == name))
            .map(|a| a.role)
            .unwrap_or(AccountRole::Employee)
    }

    fn is_admin(&self) -> bool {
        self.current_role().is_admin()
    }

    /// Rewrite the whole account hierarchy in one transaction:
    /// `accounts` → `manage_users` → `user_limits`. Called on explicit 更新 /
    /// 新增 / + actions, never from the per-frame `persist()` path.
    fn save_account_hierarchy(&mut self) {
        let committed = {
            let Some(connection) = self.db.as_ref() else {
                return;
            };
            let _ = connection.execute_batch("BEGIN IMMEDIATE");
            let _ = connection.execute_batch(
                "DELETE FROM user_limits; DELETE FROM manage_users; DELETE FROM accounts;",
            );
            for (index, account) in self.accounts.iter().enumerate() {
                let _ = connection.execute(
                    "INSERT INTO accounts(username, password, store, role, position)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        account.username,
                        account.password,
                        account.store,
                        account.role.as_str(),
                        index as i64
                    ],
                );
            }
            for (index, user) in self.users.iter().enumerate() {
                // Foreign keys require the parent login row to exist.
                if !self.accounts.iter().any(|a| a.username == user.account) {
                    continue;
                }
                let _ = connection.execute(
                    "INSERT INTO manage_users(account, name, commission, license_start,
                 license_end, active, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        user.account,
                        user.name,
                        user.commission,
                        user.license_start,
                        user.license_end,
                        user.active as i64,
                        index as i64
                    ],
                );
                for limit in &user.limits {
                    let _ = connection.execute(
                        "INSERT INTO user_limits(account, digits, limit_value) VALUES (?1, ?2, ?3)",
                        params![user.account, limit.digits, limit.limit],
                    );
                }
            }
            // 账号改动也进同步队列，事务提交后才算数。
            record_account_changes(
                connection,
                self.account_baseline.as_ref(),
                &self.accounts,
                &self.users,
                sync::stamp_ms(connection),
            );
            connection.execute_batch("COMMIT").is_ok()
        };
        if committed {
            self.account_baseline = Some(AccountSnapshot {
                accounts: self.accounts.clone(),
                users: self.users.clone(),
            });
            self.sync.wake();
        }
    }

    /// 拉取改写过本地库之后，把内存状态整体从磁盘重读一遍。
    ///
    /// 不能只刷几张表：`rules` 是 22 个独立 settings 键，账号三张表也不进
    /// `persist()`，所以统一重读；再把 `persisted` 重置成这份快照，免得下一次
    /// `persist()` 把刚拉下来的数据当成「本地改动」又推回去。
    fn reload_from_db(&mut self) {
        let (_, rules, sellers, stores, orders, draws) = Self::open_state();
        let accounts = load_accounts(self.db.as_ref());
        let users = load_manage_users(self.db.as_ref());
        self.rules = rules;
        self.orders = orders;
        self.sellers = sellers;
        self.stores = stores;
        self.draws = draws;
        self.accounts = accounts;
        self.users = users;
        // 当前登录账号可能是登录响应补的占位（例如管理员不在员工名册），
        // 重载后若仍不在 accounts 里就按本机会话补回去，避免角色退回员工。
        if let Some(user) = self.current_user.clone() {
            if !self.accounts.iter().any(|a| a.username == user) {
                if let Some((session_user, store, role)) =
                    load_remembered_session(self.db.as_ref())
                {
                    if session_user == user {
                        self.accounts.push(Account {
                            username: session_user,
                            password: String::new(),
                            store,
                            role,
                        });
                    }
                }
            }
        }
        self.persisted = Some(PersistedState {
            rules: self.rules.clone(),
            orders: self.orders.clone(),
            sellers: self.sellers.clone(),
            stores: self.stores.clone(),
            printer_device: self.printer_device.clone(),
        });
        self.loaded = None;
        self.account_baseline = Some(AccountSnapshot {
            accounts: self.accounts.clone(),
            users: self.users.clone(),
        });
        // 这些索引指向的行可能刚被别的设备删掉了，先关掉避免越界。
        self.selected_order = None;
        self.editing_order = None;
        self.print_order = None;
        self.user_edit = None;
        self.order_delete_confirm = None;
    }
}

fn save_setting(connection: &Connection, key: &str, value: &str) {
    let _ = connection.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    );
}

fn setting_value(connection: &Connection, key: &str) -> Option<String> {
    connection
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .ok()
}

/// 兑奖页当前订单的本地设置键：扫码/查到的单号存这里，切页、重载或重启后
/// 回到兑奖页仍能看到同一笔单的详情，直到重新扫码/查询或退出登录。
const REDEEM_ORDER_SETTING: &str = "redeem_order";

fn load_redeem_order(db: Option<&Connection>) -> Option<String> {
    db.and_then(|connection| setting_value(connection, REDEEM_ORDER_SETTING))
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn save_redeem_order(db: Option<&Connection>, order_id: Option<&str>) {
    if let Some(connection) = db {
        let value = order_id.map(str::trim).unwrap_or("");
        let _ = save_setting(connection, REDEEM_ORDER_SETTING, value);
    }
}

/// 登录会话的本机持久化键（sync_ 前缀：persist 不会清理，也不随云端同步覆盖）。
/// 退出登录会清掉会话三项，只保留上次登录账号用于回填登录页。
const LAST_LOGIN_USER_KEY: &str = "sync_last_login_user";
const SESSION_USER_KEY: &str = "sync_session_user";
const SESSION_STORE_KEY: &str = "sync_session_store";
const SESSION_ROLE_KEY: &str = "sync_session_role";

fn load_last_login_user(db: Option<&Connection>) -> String {
    db.and_then(|connection| setting_value(connection, LAST_LOGIN_USER_KEY))
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_default()
}

fn save_last_login_user(db: Option<&Connection>, username: &str) {
    if let Some(connection) = db {
        let username = username.trim();
        if !username.is_empty() {
            save_setting(connection, LAST_LOGIN_USER_KEY, username);
        }
    }
}

/// 读取本机记住的登录会话：`(账号, 门店, 角色)`；没有记录返回 None。
fn load_remembered_session(db: Option<&Connection>) -> Option<(String, String, AccountRole)> {
    let connection = db?;
    let username = setting_value(connection, SESSION_USER_KEY)?
        .trim()
        .to_owned();
    if username.is_empty() {
        return None;
    }
    let store = setting_value(connection, SESSION_STORE_KEY).unwrap_or_default();
    let role =
        AccountRole::from_str(&setting_value(connection, SESSION_ROLE_KEY).unwrap_or_default());
    Some((username, store, role))
}

fn save_remembered_session(
    db: Option<&Connection>,
    username: &str,
    store: &str,
    role: AccountRole,
) {
    if let Some(connection) = db {
        save_setting(connection, SESSION_USER_KEY, username.trim());
        save_setting(connection, SESSION_STORE_KEY, store);
        save_setting(connection, SESSION_ROLE_KEY, role.as_str());
    }
}

fn clear_remembered_session(db: Option<&Connection>) {
    if let Some(connection) = db {
        let _ = connection.execute(
            "DELETE FROM settings WHERE key IN (?1, ?2, ?3)",
            params![SESSION_USER_KEY, SESSION_STORE_KEY, SESSION_ROLE_KEY],
        );
    }
}

fn load_rules(connection: &Connection, rules: &mut Rules) {
    let get_f64 = |key: &str| setting_value(connection, key).and_then(|value| value.parse().ok());
    if let Some(value) = setting_value(connection, "store_name") {
        rules.store_name = value;
    }
    if let Some(value) = setting_value(connection, "lottery_name") {
        rules.lottery_name = value;
    }
    if let Some(value) = get_f64("license_count") {
        rules.license_count = value;
    }
    if let Some(value) = get_f64("license_amount") {
        rules.license_amount = value;
    }
    if let Some(value) = get_f64("price_two") {
        rules.price_two = value;
    }
    if let Some(value) = get_f64("price_four") {
        rules.price_four = value;
    }
    if let Some(value) = setting_value(connection, "limit_two").and_then(|v| v.parse().ok()) {
        rules.limit_two = value;
    }
    if let Some(value) = setting_value(connection, "limit_four").and_then(|v| v.parse().ok()) {
        rules.limit_four = value;
    }
    if let Some(value) = get_f64("seller_commission") {
        rules.seller_commission = value;
    }
    if let Some(value) = get_f64("chance_first") {
        rules.chance_first = value;
    }
    if let Some(value) = get_f64("chance_second") {
        rules.chance_second = value;
    }
    if let Some(value) = get_f64("chance_third") {
        rules.chance_third = value;
    }
    if let Some(value) = get_f64("four_first_full") {
        rules.four_first_full = value;
    }
    if let Some(value) = get_f64("four_first_three") {
        rules.four_first_three = value;
    }
    if let Some(value) = get_f64("four_first_two") {
        rules.four_first_two = value;
    }
    if let Some(value) = get_f64("four_first_last") {
        rules.four_first_last = value;
    }
    if let Some(value) = get_f64("four_second_full") {
        rules.four_second_full = value;
    }
    if let Some(value) = get_f64("four_second_three") {
        rules.four_second_three = value;
    }
    if let Some(value) = get_f64("four_second_two") {
        rules.four_second_two = value;
    }
    if let Some(value) = get_f64("four_third_full") {
        rules.four_third_full = value;
    }
    if let Some(value) = get_f64("four_third_three") {
        rules.four_third_three = value;
    }
    if let Some(value) = get_f64("four_third_two") {
        rules.four_third_two = value;
    }
    if let Some(value) = setting_value(connection, "drawn_first") {
        rules.drawn_first = value;
    }
    if let Some(value) = setting_value(connection, "drawn_second") {
        rules.drawn_second = value;
    }
    if let Some(value) = setting_value(connection, "drawn_third") {
        rules.drawn_third = value;
    }
    if let Some(value) = setting_value(connection, "event_name") {
        rules.event_name = value;
    }
    if let Some(value) = setting_value(connection, "order_lock_at") {
        if value.is_empty() || parse_lock_datetime(&value).is_some() {
            rules.order_lock_at = value;
        }
    }
    if let Some(value) = setting_value(connection, "locked_numbers") {
        rules.locked_numbers = parse_locked_numbers(&value);
    }
    // 打印设备已拆出 Rules，只在 App 里按本机读取，不参与 rules 同步。
    if let Some(value) = setting_value(connection, "qr_enabled") {
        rules.qr_enabled = value == "1";
    }
}

fn load_orders(connection: &Connection, orders: &mut Vec<Order>) {
    // 老库可能缺后加的列（voided / qr_token / ticket_no / voided_at / redeemed_at）：
    // 缺哪列就用对应的默认值顶替，不必为每种组合写一条 SQL。
    let col = |name: &str, fallback: &str| -> String {
        if table_has_column(connection, "orders", name) {
            name.to_owned()
        } else {
            fallback.to_owned()
        }
    };
    let select = format!(
        "SELECT id, date, seller, customer, total, commission, redeemed, {}, {}, {}, {}, {}, {}
         FROM orders ORDER BY rowid DESC",
        col("voided", "0"),
        col("qr_token", "''"),
        col("ticket_no", "''"),
        col("voided_at", "''"),
        col("redeemed_at", "''"),
        col("remark", "''"),
    );
    let mut statement = connection.prepare(&select).ok();
    let Some(statement) = statement.as_mut() else {
        return;
    };
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, f64>(4)?,
                row.get::<_, f64>(5)?,
                row.get::<_, i64>(6)? != 0,
                row.get::<_, i64>(7)? != 0,
                row.get::<_, String>(8).unwrap_or_default(),
                row.get::<_, String>(9).unwrap_or_default(),
                row.get::<_, String>(10).unwrap_or_default(),
                row.get::<_, String>(11).unwrap_or_default(),
                row.get::<_, String>(12).unwrap_or_default(),
            ))
        })
        .ok();
    let Some(rows) = rows else { return };
    let mut loaded = Vec::new();
    for row in rows.flatten() {
        let (
            id,
            date,
            seller,
            customer,
            total,
            commission,
            redeemed,
            voided,
            qr_token,
            ticket_no,
            voided_at,
            redeemed_at,
            remark,
        ) = row;
        let tickets = load_tickets(connection, &id);
        loaded.push(Order {
            id,
            date,
            seller,
            customer,
            tickets,
            total,
            commission,
            redeemed,
            qr_token,
            ticket_no,
            voided,
            voided_at,
            redeemed_at,
            remark,
        });
    }
    if !loaded.is_empty() {
        *orders = loaded;
    }
}

fn load_tickets(connection: &Connection, order_id: &str) -> Vec<Ticket> {
    let mut statement = connection
        .prepare(
            "SELECT kind, number, quantity FROM tickets
             WHERE order_id = ?1 ORDER BY rowid",
        )
        .ok();
    let Some(statement) = statement.as_mut() else {
        return Vec::new();
    };
    let rows = statement
        .query_map(params![order_id], |row| {
            Ok(Ticket {
                kind: ticket_kind_from_name(&row.get::<_, String>(0)?),
                number: row.get(1)?,
                quantity: row.get(2)?,
            })
        })
        .ok();
    rows.map(|rows| rows.flatten().collect()).unwrap_or_default()
}

/// 后台佣金按小数字符串存（如 `0.12` = 12%），这里转成 App 的 `commission_rate`。
/// 空值 / 脏数据退回规则里的默认比例，不能因为解析失败让汇总卡片显示 0%。
fn parse_commission_rate(text: &str, fallback: f64) -> f64 {
    let trimmed = text.trim();
    let (number, percent) = match trimmed.strip_suffix('%') {
        Some(rest) => (rest.trim(), true),
        None => (trimmed, false),
    };
    match number.parse::<f64>() {
        Ok(rate) if rate.is_finite() && rate >= 0.0 => {
            if percent {
                rate / 100.0
            } else {
                rate
            }
        }
        _ => fallback,
    }
}

/// 个人销售页的「销售人员」= 后台管理系统里的员工。
///
/// 后台把会员拆成 `accounts`（登录 / 门店 / 角色）与 `manage_users`（姓名 /
/// 佣金 / 启停）两张表同步下来，这里按账号 join 回销售员：只取 `role =
/// 'employee'` 的员工，管理员不在员工列表里；同名只留第一条，避免筛选下拉
/// 出现重复项。本机还没有任何 `accounts` 行（新装、未同步）时返回 `None`，
/// 调用方退回旧的 `sellers` 表 / 种子数据。
fn load_linked_sellers(connection: &Connection, fallback_rate: f64) -> Option<Vec<Seller>> {
    let account_rows: i64 = connection
        .query_row("SELECT COUNT(*) FROM accounts", [], |row| row.get(0))
        .ok()?;
    if account_rows == 0 {
        return None;
    }
    let mut statement = connection
        .prepare(
            "SELECT m.name, a.store, m.commission, m.active
             FROM manage_users m
             JOIN accounts a ON a.username = m.account
             WHERE a.role = 'employee'
             ORDER BY a.position, m.position, m.account",
        )
        .ok()?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)? != 0,
            ))
        })
        .ok()?;
    let mut sellers: Vec<Seller> = Vec::new();
    for (name, store, commission, active) in rows.flatten() {
        let name = name.trim().to_owned();
        if name.is_empty() || sellers.iter().any(|seller| seller.name == name) {
            continue;
        }
        sellers.push(Seller {
            name,
            store: store.trim().to_owned(),
            commission_rate: parse_commission_rate(&commission, fallback_rate),
            active,
        });
    }
    Some(sellers)
}

/// 后台把会员同步成 `accounts`（含 store 门店字段）。汇总页/月度页/个人销售页
/// 的店铺下拉直接读这里的不重复门店，跟后台会员的门店保持一致；只有本机还没
/// 拿到任何账号数据（新装未同步）时才退回旧的本地 stores 表。
/// 本地 stores 表仅用于补齐「店长 / 到期 / 月销售」这些后台会员没有的展示字段。
fn load_linked_stores(connection: &Connection) -> Option<Vec<Store>> {
    let account_rows: i64 = connection
        .query_row("SELECT COUNT(*) FROM accounts", [], |row| row.get(0))
        .ok()?;
    if account_rows == 0 {
        return None;
    }
    let mut local: Vec<Store> = Vec::new();
    if let Ok(mut statement) =
        connection.prepare("SELECT name, manager, license_end, monthly_sales FROM stores")
    {
        if let Ok(rows) = statement.query_map([], |row| {
            Ok(Store {
                name: row.get(0)?,
                manager: row.get(1)?,
                license_end: row.get(2)?,
                monthly_sales: row.get(3)?,
            })
        }) {
            local.extend(rows.flatten());
        }
    }
    let mut names: Vec<String> = Vec::new();
    let mut statement = connection
        .prepare("SELECT DISTINCT TRIM(store) FROM accounts WHERE TRIM(store) <> '' ORDER BY 1")
        .ok()?;
    if let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) {
        for name in rows.flatten() {
            let name = name.trim().to_owned();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Some(
        names
            .into_iter()
            .map(|name| {
                local
                    .iter()
                    .find(|store| store.name == name)
                    .cloned()
                    .unwrap_or(Store {
                        name,
                        manager: String::new(),
                        license_end: String::new(),
                        monthly_sales: 0.0,
                    })
            })
            .collect(),
    )
}

fn load_sellers(connection: &Connection, sellers: &mut Vec<Seller>) {
    let mut statement = connection
        .prepare("SELECT name, store, commission_rate, active FROM sellers ORDER BY name")
        .ok();
    let Some(statement) = statement.as_mut() else {
        return;
    };
    let rows = statement
        .query_map([], |row| {
            Ok(Seller {
                name: row.get(0)?,
                store: row.get(1)?,
                commission_rate: row.get(2)?,
                active: row.get::<_, i64>(3)? != 0,
            })
        })
        .ok();
    if let Some(rows) = rows {
        let loaded: Vec<Seller> = rows.flatten().collect();
        if !loaded.is_empty() {
            *sellers = loaded;
        }
    }
}

fn load_stores(connection: &Connection, stores: &mut Vec<Store>) {
    let mut statement = connection
        .prepare("SELECT name, manager, license_end, monthly_sales FROM stores ORDER BY name")
        .ok();
    let Some(statement) = statement.as_mut() else {
        return;
    };
    let rows = statement
        .query_map([], |row| {
            Ok(Store {
                name: row.get(0)?,
                manager: row.get(1)?,
                license_end: row.get(2)?,
                monthly_sales: row.get(3)?,
            })
        })
        .ok();
    if let Some(rows) = rows {
        let loaded: Vec<Store> = rows.flatten().collect();
        if !loaded.is_empty() {
            *stores = loaded;
        }
    }
}

fn load_draws(connection: &Connection, draws: &mut Vec<DrawRecord>) {
    let mut statement = connection
        .prepare(
            "SELECT id, draw_date, limit_two, limit_four, lock_at, first, second, third, locked
             FROM draws ORDER BY draw_date DESC, id DESC",
        )
        .ok();
    let Some(statement) = statement.as_mut() else {
        return;
    };
    let rows = statement
        .query_map([], |row| {
            let locked: String = row.get(8)?;
            Ok(DrawRecord {
                id: row.get(0)?,
                draw_date: row.get(1)?,
                limit_two: row.get::<_, i64>(2)? as u32,
                limit_four: row.get::<_, i64>(3)? as u32,
                lock_at: row.get(4)?,
                first: row.get(5)?,
                second: row.get(6)?,
                third: row.get(7)?,
                locked: locked
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(str::to_owned)
                    .collect(),
            })
        })
        .ok();
    if let Some(rows) = rows {
        *draws = rows.flatten().collect();
    }
}

/// 把归档/拉取到的一期记录并入内存列表，同期号覆盖，按开奖日期从新到旧。
fn upsert_draw(draws: &mut Vec<DrawRecord>, record: DrawRecord) {
    if let Some(existing) = draws.iter_mut().find(|item| item.id == record.id) {
        *existing = record;
    } else {
        draws.push(record);
    }
    draws.sort_by(|a, b| b.draw_date.cmp(&a.draw_date).then(b.id.cmp(&a.id)));
}

/// 归档一期开奖记录：写本地 draws 表 + 入同步 outbox + 记本地版本。
/// 与账号体系一样是增量写，不进 `persist()` 的全量重写。
/// 同期号再次归档会覆盖（LWW 依赖 `now` 递增）。
fn archive_draw(connection: &Connection, rules: &Rules) -> Option<DrawRecord> {
    let record = DrawRecord::from_rules(rules, local_date_string());
    if record.id.is_empty() {
        return None;
    }
    // 与 persist() 一样用服务端校准过的时钟：多设备 LWW 判定才不会被本机偏差带歪。
    let now = sync::stamp_ms(connection);
    let locked_text = record.locked.join(",");
    let _ = connection.execute(
        "INSERT INTO draws(id, draw_date, limit_two, limit_four, lock_at, first, second, third, locked)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET
            draw_date = excluded.draw_date, limit_two = excluded.limit_two,
            limit_four = excluded.limit_four, lock_at = excluded.lock_at,
            first = excluded.first, second = excluded.second, third = excluded.third,
            locked = excluded.locked",
        params![
            record.id, record.draw_date, record.limit_two as i64, record.limit_four as i64,
            record.lock_at, record.first, record.second, record.third, locked_text,
        ],
    );
    let payload = serde_json::json!({
        "id": record.id,
        "draw_date": record.draw_date,
        "limit_two": record.limit_two,
        "limit_four": record.limit_four,
        "lock_at": record.lock_at,
        "first": record.first,
        "second": record.second,
        "third": record.third,
        "locked": locked_text,
        "updated_at": now,
        "deleted": 0,
    });
    let _ = connection.execute(
        "DELETE FROM sync_outbox WHERE tbl = 'draws' AND pk = ?1",
        params![record.id],
    );
    let _ = connection.execute(
        "INSERT INTO sync_outbox(tbl, pk, payload, created_at) VALUES ('draws', ?1, ?2, ?3)",
        params![record.id, payload.to_string(), now],
    );
    sync::note_local_version(connection, "draws", &record.id, now);
    Some(record)
}

/// Billete prize for one drawn number; shared by the App method and the
/// 个人销售 table so both read the same rules.
fn billete_place_prize_for(rules: &Rules, number: &str, drawn: &str, place: usize) -> f64 {
    if number == drawn {
        return match place {
            0 => rules.four_first_full,
            1 => rules.four_second_full,
            _ => rules.four_third_full,
        };
    }
    if prefix(number, 3) == prefix(drawn, 3) {
        return match place {
            0 => rules.four_first_three,
            1 => rules.four_second_three,
            _ => rules.four_third_three,
        };
    }
    if prefix(number, 2) == prefix(drawn, 2) {
        return match place {
            0 => rules.four_first_two,
            1 => rules.four_second_two,
            _ => rules.four_third_two,
        };
    }
    if place == 0 && prefix(number, 1) == prefix(drawn, 1) {
        rules.four_first_last
    } else {
        0.0
    }
}

fn ticket_kind_name(kind: TicketKind) -> &'static str {
    match kind {
        TicketKind::TwoDigit => "two",
        TicketKind::FourDigit => "four",
    }
}

fn ticket_kind_from_name(name: &str) -> TicketKind {
    match name {
        "four" => TicketKind::FourDigit,
        _ => TicketKind::TwoDigit,
    }
}

fn seed_sellers() -> Vec<Seller> {
    vec![
        Seller {
            name: "陈晨".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.05,
            active: true,
        },
        Seller {
            name: "林海".to_owned(),
            store: "东区店".to_owned(),
            commission_rate: 0.04,
            active: true,
        },
        Seller {
            name: "周敏".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.05,
            active: true,
        },
        Seller {
            name: "方琪".to_owned(),
            store: "北区店".to_owned(),
            commission_rate: 0.04,
            active: false,
        },
    ]
}

fn seed_stores() -> Vec<Store> {
    vec![
        Store {
            name: "中心店".to_owned(),
            manager: "陈晨".to_owned(),
            license_end: "2027-06-30".to_owned(),
            monthly_sales: 6840.0,
        },
        Store {
            name: "东区店".to_owned(),
            manager: "林海".to_owned(),
            license_end: "2027-03-18".to_owned(),
            monthly_sales: 4210.0,
        },
        Store {
            name: "北区店".to_owned(),
            manager: "方琪".to_owned(),
            license_end: "2026-12-31".to_owned(),
            monthly_sales: 1430.0,
        },
    ]
}

/// 所有确认框 / 详情窗统一走这里：放在最高的 Debug 交互层，
/// 避免被导航抽屉（Tooltip 层）或页面卡片盖住。手机上从抽屉点退出时，
/// 弹窗必须浮在导航之上，这条规则对所有窗口一视同仁。
fn dialog_window(title: impl Into<egui::WidgetText>) -> egui::Window<'static> {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Debug)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 每帧先用当前语言刷新线程局部；切换语言后下一帧所有文案立即跟随。
        i18n::set_current(self.language);
        // 抽屉动画按真实时间推进（不受掉帧影响），必须在绘制页头和抽屉之前更新。
        self.advance_drawer_anim(ctx);
        // 相机扫码结果：落单页扫码 → 把订单号码恢复到当前草稿（不改动落单
        // 记录）；其他页面（兑奖页）→ 跳到兑奖页并把识别出的单号填进搜索框。
        if self.current_user.is_some() {
            for text in scan::take() {
                if self.page == Page::NewOrder {
                    if let Some(id) = parse_order_scan(&text) {
                        let _ = self.restore_order_by_no(&id);
                    } else {
                        self.toast = Some(t("二维码无法识别为订单").to_owned());
                    }
                    ctx.request_repaint();
                    continue;
                }
                if let Some(id) = parse_order_scan(&text) {
                    self.set_page(Page::Redeem);
                    // 兑奖页：扫到的单号直接查订单，页面下方生成这笔单的兑奖
                    // 详情表；查不到就清空表格并提示。
                    if let Some(order) = find_restorable_order(&self.orders, &id).cloned() {
                        let no = order_no(&order);
                        self.remember_redeem_order(Some(order.id));
                        // 参考图扫码后输入栏回到占位提示，详情表在下方展开。
                        self.redeem_search.clear();
                        sync_ime_host("");
                        self.toast = Some(crate::tf!("已识别订单 {no}", no));
                    } else {
                        self.remember_redeem_order(None);
                        self.toast = Some(t("未找到该单号").to_owned());
                    }
                } else {
                    self.toast = Some(t("二维码无法识别为订单").to_owned());
                }
                ctx.request_repaint();
            }
            // 蓝牙打印桥事件：设备列表 / 连接结果 / 打印结果。
            self.handle_printer_events();
        }
        if self.auth_pending || self.login_rx.is_some() {
            self.poll_login();
            // 等网络期间保持出帧，否则结果回来了界面也不刷新。
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        // 改密结果：与登录一样保持出帧，避免静止界面收不到后台响应。
        if self.pwd_pending || self.pwd_rx.is_some() {
            self.poll_password_change();
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        // 版本检查：冷启动后台查一次线上清单，结果回来才决定是否弹更新窗。
        if !self.update_checked {
            self.update_checked = true;
            self.update_rx = Some(sync::check_update_async(
                sync::DEFAULT_UPDATE_URL,
                APP_VERSION_CODE,
            ));
        }
        if self.update_rx.is_some() {
            self.poll_update();
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        // 手动「检查更新」：同样保持出帧，等结果回来刷新弹窗。
        if self.version_rx.is_some() {
            self.poll_version_check();
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        // 应用内下载更新包：等待期间保持出帧，下载完成后校验并拉起安装器。
        if self.update_download_rx.is_some() {
            self.poll_update_download();
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        // 后台同步线程的结果：成功只更新状态，失败提示一次（同一错误不重复弹）。
        for event in self.sync.poll() {
            match event {
                sync::Event::Failed(err) => {
                    if err != self.sync_last_error {
                        self.sync_last_error = err.clone();
                        self.toast = Some(crate::tf!("云同步失败：{err}", err));
                    }
                }
                sync::Event::Pushed => self.sync_last_error.clear(),
                sync::Event::Pulled(rows) => {
                    self.sync_last_error.clear();
                    self.toast = Some(crate::tf!("已从云端拉取 {rows} 行", rows));
                    // 事件本身就说明本地库被改过：直接重载，别等 revision 比对。
                    self.reload_from_db();
                }
                sync::Event::DeadLettered(count) => {
                    self.toast = Some(crate::tf!("{count} 行同步失败已转入死信，可在设置页重试", count));
                }
            }
        }
        // 拉取改写过本地库（revision 变化）→ 在绘制和 persist 之前重载。
        let revision = self.sync.status().revision;
        if revision != self.sync_revision {
            self.sync_revision = revision;
            self.reload_from_db();
        }
        // 不碰屏幕时 egui 不再出帧：已登录时落单页顶部倒计时要按秒跳动，
        // 所以每秒补一帧；云同步开着时同样需要补帧让云端改动自己浮上来。
        if self.current_user.is_some() || self.sync.status().enabled {
            ctx.request_repaint_after(Duration::from_millis(1_000));
        }
        // 后台改了期限/停用状态后，会话里也要跟着变，别等下次登录。
        if self.current_user.is_some() && self.frame_count % 30 == 0 {
            self.refresh_readonly();
        }
        // Text coming back from the Android IME is queued by JNI callbacks and
        // turned into ordinary egui events here, before anything is drawn.
        #[cfg(target_os = "android")]
        {
            self.ime_enter_pending = false;
            ime::start_frame();
            // The hidden EditText owns the real text while the keyboard is up,
            // so it is the source of truth: keep only the final state of the
            // frame and hand it to whichever field has focus.
            let mut host_text: Option<(String, usize)> = None;
            let mut submitted_by_ime = false;
            for message in ime::take() {
                match message {
                    ime::Msg::Text(text, cursor, _) => host_text = Some((text, cursor)),
                    ime::Msg::Enter => submitted_by_ime = true,
                }
            }
            ctx.data_mut(|d| d.remove::<(String, usize)>(ime_text_id()));
            if submitted_by_ime {
                // Keep a direct channel to the order page as well as the key
                // event: the Java bridge reports Enter on its own thread, and
                // focus bookkeeping on a NativeActivity may drop the injected
                // event for that one frame.
                self.ime_enter_pending = true;
                ctx.input_mut(|input| {
                    input.events.push(egui::Event::Key {
                        key: egui::Key::Enter,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    });
                });
            }
            if let Some(state) = host_text {
                ctx.data_mut(|d| d.insert_temp(ime_text_id(), state));
            }
        }
        if std::mem::take(&mut self.pending_focus_reset) {
            // Drop the caret and hide the soft keyboard as soon as the page
            // changes, and publish the new focus epoch so every field forgets
            // that it used to be focused.
            ctx.memory_mut(|m| m.stop_text_input());
            ctx.output_mut(|o| o.ime = None);
            let epoch = self.focus_epoch;
            ctx.data_mut(|d| {
                d.insert_temp(focus_epoch_id(), epoch);
                d.remove::<egui::Id>(sticky_claim_id());
            });
            #[cfg(target_os = "android")]
            ime::force_hide();
        }
        // Only one field may reclaim focus per frame; reset the claim each frame.
        ctx.data_mut(|d| d.remove::<egui::Id>(sticky_claim_id()));
        self.track_fling(ctx);

        if self.current_user.is_some() {
            let mobile = ctx.screen_rect().width() < 900.0;
            self.keyboard_gap(ctx);
            if self.draft_slip_open {
                // 电子单整页预览：盖住常规页面（无抽屉、无顶栏），顶部自带返回/分享。
                self.draft_slip_page(ctx);
                self.handle_slip_share(ctx);
            } else {
            if !mobile {
                egui::SidePanel::left("navigation")
                    .exact_width(226.0)
                    .resizable(false)
                    .frame(Frame::new().fill(NAV).inner_margin(Margin::same(0)))
                    .show(ctx, |ui| self.sidebar(ui));
            }

            // 落单记录参考图是整页纯白无外边距：中央面板直接铺白，由页面自己留边。
            // 兑奖页参考图也是纯白底，但保留 14px 左右边距，所以只换底色不换边距。
            let orders_full_bleed =
                self.page == Page::Orders || self.page == Page::WinningTickets;
            let redeem_white = self.page == Page::Redeem;
            egui::CentralPanel::default()
                .frame(
                    Frame::new()
                        .fill(if orders_full_bleed || redeem_white {
                            SURFACE
                        } else {
                            BG
                        })
                        .inner_margin(if orders_full_bleed {
                            Margin::same(0)
                        } else if mobile {
                            Margin::symmetric(14, 16)
                        } else {
                            Margin::symmetric(22, 20)
                        }),
                )
                .show(ctx, |ui| {
                    let panel_w = ui.available_width();
                    self.top_bar(ui);
                    self.toast(ui);
                    // 顶部横幅无论多长都不能把页面撑宽，否则后续按
                    // available_width() 缩放的页面会被放大并裁掉右侧。
                    ui.set_max_width(panel_w);
                    if let Some(reason) = self.readonly_reason.clone() {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(255, 244, 224))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(230, 170, 80)))
                            .inner_margin(Margin::symmetric(12, 9))
                            .corner_radius(8.0)
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(crate::tf!("只读模式 · {reason}\n可查看数据、切换页面，但不能落单、开奖或修改资料", reason))
                                    .color(Color32::from_rgb(120, 72, 12)),
                                );
                            });
                        ui.add_space(8.0);
                    }
                    let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
                    if let Some(offset) = self.initial_scroll {
                        scroll = scroll.vertical_scroll_offset(offset);
                    }
                    scroll.show(ui, |ui| {
                            self.apply_fling(ui);
                            // A permission can change while a page is open
                            // (logout/login); never render an admin-only page
                            // to an employee for even one frame.
                            if !self.page.allowed(self.current_role()) {
                                self.page = Page::Summary;
                            }
                            // 管理员到期只丢写权限、不丢看权限：整页控件在 egui
                            // 层统一禁用，顶部页签与侧栏仍可切换查看。
                            ui.scope(|ui| {
                                if self.readonly_reason.is_some() {
                                    ui.disable();
                                }
                                match self.page {
                                    Page::Summary => self.summary_page(ui),
                                    Page::NewOrder => self.new_order_page(ui),
                                    Page::FullEntry => self.full_entry_page(ui),
                                    Page::Orders => self.orders_page(ui),
                                    Page::Redeem => self.redeem_page(ui),
                                    Page::WinningTickets => self.winning_tickets_page(ui),
                                    Page::Winners => self.winners_page(ui),
                                    Page::People => self.people_page(ui),
                                    Page::Bluetooth => self.bluetooth_page(ui),
                                    Page::Settings => self.settings_page(ui),
                                    Page::StoreManage => self.store_manage_page(ui),
                                    Page::ChangePassword => self.change_password_page(ui),
                                    Page::MonthlySummary => self.monthly_summary_page(ui),
                                    Page::UserManagement => self.user_management_page(ui),
                                }
                            });
                        });
                });
            if mobile {
                self.drawer_overlay(ctx);
            }
            }
            self.order_details_window(ctx);
            self.print_preview_window(ctx);
            self.edit_order_window(ctx);
            self.user_edit_window(ctx);
            self.winning_detail_window(ctx);
            // 往期开奖详情只读抽屉（需要 Page::Winners 下点击「查看」打开）。
            if let Some(id) = self.winners_detail.clone() {
                if let Some(draw) = self.draws.iter().find(|d| d.id == id).cloned() {
                    if draw_winners_detail(ctx, &draw) {
                        self.winners_detail = None;
                    }
                } else {
                    self.winners_detail = None;
                }
            }
            self.persist();
        } else {
            self.keyboard_gap(ctx);
            egui::CentralPanel::default()
                .frame(
                    Frame::new()
                        .fill(BG)
                        .inner_margin(Margin::symmetric(18, 16)),
                )
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.auth_screen(ui));
                });
        }

        // Manual logout confirmation (both entry points live in the logged-in
        // view). Placed after both branches so it is never missed.
        self.logout_window(ctx);
        self.print_connect_window(ctx);
        self.lock_confirm_window(ctx);
        self.draw_save_confirm_window(ctx);
        self.update_window(ctx);
        self.version_window(ctx);
        self.dead_letter_window(ctx);
        self.restore_window(ctx);
        self.language_window(ctx);
        self.handle_screenshot(ctx);

        #[cfg(target_os = "android")]
        {
            ime::end_frame();
            // Frames stop coming once nothing is animating, so keep ticking while
            // the keyboard is up but unwanted (otherwise it would never close).
            // Keyboard raising/retrying is handled on the Java UI thread, which
            // has its own timer and does not depend on egui frames.
            if ime::waiting_to_hide() {
                ctx.request_repaint_after(Duration::from_millis(70));
            }
        }
    }
}

/// Dev-only 截图素材：与落单记录参考图一致的 6 笔演示订单。
#[cfg(not(target_os = "android"))]
/// 中奖单子页桌面截图演示数据：单号/金额对照参考图，号码按默认开奖号码
/// （1024 / 8308 / 2451）构造，确保每笔都能算出中奖金额。
fn demo_winning_rows() -> Vec<Order> {
    let four = |number: &str, quantity: u32| Ticket {
        kind: TicketKind::FourDigit,
        number: number.to_owned(),
        quantity,
    };
    let two = |number: &str, quantity: u32| Ticket {
        kind: TicketKind::TwoDigit,
        number: number.to_owned(),
        quantity,
    };
    let mk = |index: usize,
              ticket_no: &str,
              date: &str,
              total: f64,
              tickets: Vec<Ticket>,
              redeemed: bool|
     -> Order {
        Order {
            id: format!("demo-win-{index}-{ticket_no}"),
            date: date.to_owned(),
            seller: "主号 管理员三标".to_owned(),
            customer: "散客".to_owned(),
            tickets,
            total,
            commission: total * 0.05,
            redeemed,
            qr_token: String::new(),
            ticket_no: ticket_no.to_owned(),
            voided: false,
            voided_at: String::new(),
            redeemed_at: if redeemed {
                "2026-12-17 04:52:40.824".to_owned()
            } else {
                String::new()
            },
            remark: String::new(),
        }
    };
    vec![
        // 未兑奖
        mk(1, "b797450398206", "2026-12-16 18:05:11", 345.0, vec![four("1025", 14)], false),
        mk(2, "a797448582785", "2026-12-16 17:42:03", 15.0, vec![four("1999", 1)], false),
        mk(3, "V797448051728", "2026-12-16 17:20:44", 21.0, vec![four("8399", 1)], false),
        mk(4, "T797447457595", "2026-12-16 16:58:19", 16.0, vec![four("2499", 6)], false),
        mk(5, "J797446145782", "2026-12-16 16:31:52", 40.0, vec![four("1999", 5)], false),
        mk(6, "J797443906942", "2026-12-16 15:54:08", 3.75, vec![four("1998", 1)], false),
        // 已兑奖
        mk(7, "q797450565951", "2026-12-16 18:12:30", 47.5, vec![two("24", 1)], true),
        mk(8, "K797449005978", "2026-12-16 17:48:10", 86.0, vec![two("24", 1)], true),
        mk(9, "p797448758111", "2026-12-16 17:33:27", 2.5, vec![two("24", 1)], true),
        mk(10, "a797448582785", "2026-12-16 17:42:03", 15.0, vec![two("24", 1)], true),
        mk(11, "M797447420099", "2026-12-16 16:55:01", 7.0, vec![two("24", 1)], true),
        mk(12, "m797443623397", "2026-12-16 15:50:44", 13.0, vec![two("24", 1)], true),
    ]
}

/// 中奖单子详情参考图演示数据：开奖号码 7124/3577/4935（一标 24、二标 77、
/// 三标 35），未兑奖 L797449780187（*24*|2 + *22*|1，得奖 $28）与已兑奖
/// X797441975844（*15*|10 + *35*|6，得奖 $12，兑奖时间 2026-12-17 04:52:40.824）。
#[cfg(not(target_os = "android"))]
/// 桌面截图验证用：与兑奖页参考图一致的一笔订单（开奖号码 7124/3577/4935，
/// 落单号码 *20*|5 *16*|5 *81*|5，合计 3.75）。
fn demo_redeem_ref_rows() -> Vec<Order> {
    let two = |number: &str, quantity: u32| Ticket {
        kind: TicketKind::TwoDigit,
        number: number.to_owned(),
        quantity,
    };
    vec![Order {
        id: "demo-redeem-ref".to_owned(),
        date: "2026-12-16 10:00:00".to_owned(),
        seller: "主号 管理员三标".to_owned(),
        customer: "散客".to_owned(),
        tickets: vec![two("20", 5), two("16", 5), two("81", 5)],
        total: 3.75,
        commission: 3.75 * 0.05,
        redeemed: false,
        qr_token: String::new(),
        ticket_no: "1797449328382".to_owned(),
        voided: false,
        voided_at: String::new(),
        redeemed_at: String::new(),
        remark: "放门口，谢谢".to_owned(),
    }]
}

fn demo_winning_ref_rows() -> Vec<Order> {
    let two = |number: &str, quantity: u32| Ticket {
        kind: TicketKind::TwoDigit,
        number: number.to_owned(),
        quantity,
    };
    let mk = |id: &str,
              ticket_no: &str,
              date: &str,
              total: f64,
              tickets: Vec<Ticket>,
              redeemed_at: &str|
     -> Order {
        Order {
            id: id.to_owned(),
            date: date.to_owned(),
            seller: "主号 管理员三标".to_owned(),
            customer: "散客".to_owned(),
            tickets,
            total,
            commission: total * 0.05,
            redeemed: !redeemed_at.is_empty(),
            qr_token: String::new(),
            ticket_no: ticket_no.to_owned(),
            voided: false,
            voided_at: String::new(),
            redeemed_at: redeemed_at.to_owned(),
            remark: String::new(),
        }
    };
    vec![
        mk(
            "demo-ref-unredeemed",
            "L797449780187",
            "2026-12-16 18:05:11",
            0.75,
            vec![two("24", 2), two("22", 1)],
            "",
        ),
        mk(
            "demo-ref-redeemed",
            "X797441975844",
            "2026-12-16 17:42:03",
            4.0,
            vec![two("15", 10), two("35", 6)],
            "2026-12-17 04:52:40.824",
        ),
    ]
}

fn demo_order_rows() -> Vec<Order> {
    let mk = |ticket_no: &str,
              date: &str,
              seller: &str,
              total: f64,
              voided_at: &str,
              tickets: Vec<Ticket>|
     -> Order {
        Order {
            id: format!("demo-{ticket_no}"),
            date: date.to_owned(),
            seller: seller.to_owned(),
            customer: "散客".to_owned(),
            tickets,
            total,
            commission: total * 0.05,
            redeemed: false,
            qr_token: String::new(),
            ticket_no: ticket_no.to_owned(),
            voided: !voided_at.is_empty(),
            voided_at: voided_at.to_owned(),
            redeemed_at: String::new(),
            remark: String::new(),
        }
    };
    let two = |number: &str, quantity: u32| Ticket {
        kind: TicketKind::TwoDigit,
        number: number.to_owned(),
        quantity,
    };
    vec![
        mk(
            "e797579680141",
            "2026-12-18 15:41:20",
            "主号 管理员三标",
            131.0,
            "",
            vec![two("13", 2)],
        ),
        mk(
            "Y797579333034",
            "2026-12-18 15:35:32",
            "主号 管理员三标",
            0.75,
            "12/18 15:35",
            vec![two("13", 2)],
        ),
        mk(
            "v797526945353",
            "2026-12-18 01:02:25",
            "主号 管理员三标",
            0.75,
            "12/18 01:03",
            vec![two("13", 2)],
        ),
        mk(
            "X797526599848",
            "2026-12-18 00:56:39",
            "主号 管理员三标",
            2.0,
            "12/18 00:58",
            vec![two("13", 2)],
        ),
        mk(
            "z797450903327",
            "2026-12-17 03:55:02",
            "鸿哥",
            37.5,
            "",
            vec![two("17", 50), two("37", 100)],
        ),
        mk(
            "q797450863344",
            "2026-12-17 03:54:22",
            "鸿哥",
            8.0,
            "",
            vec![two("13", 2)],
        ),
    ]
}

fn seed_orders(rules: &Rules) -> Vec<Order> {
    let mut orders = Vec::new();
    let seeds = vec![
        (
            "127-0186",
            "2026-12-11 14:28",
            "陈晨",
            "散客",
            vec![
                Ticket {
                    kind: TicketKind::TwoDigit,
                    number: "27".to_owned(),
                    quantity: 4,
                },
                Ticket {
                    kind: TicketKind::FourDigit,
                    number: "1024".to_owned(),
                    quantity: 1,
                },
            ],
            false,
        ),
        (
            "127-0185",
            "2026-12-11 14:19",
            "林海",
            "散客",
            vec![
                Ticket {
                    kind: TicketKind::TwoDigit,
                    number: "08".to_owned(),
                    quantity: 6,
                },
                Ticket {
                    kind: TicketKind::TwoDigit,
                    number: "27".to_owned(),
                    quantity: 2,
                },
            ],
            true,
        ),
        (
            "127-0184",
            "2026-12-10 14:02",
            "周敏",
            "会员 038",
            vec![Ticket {
                kind: TicketKind::FourDigit,
                number: "8324".to_owned(),
                quantity: 2,
            }],
            false,
        ),
        (
            "127-0183",
            "2026-12-10 13:47",
            "陈晨",
            "散客",
            vec![
                Ticket {
                    kind: TicketKind::TwoDigit,
                    number: "51".to_owned(),
                    quantity: 3,
                },
                Ticket {
                    kind: TicketKind::FourDigit,
                    number: "1024".to_owned(),
                    quantity: 2,
                },
            ],
            true,
        ),
        (
            "127-0182",
            "2026-12-09 13:21",
            "林海",
            "散客",
            vec![Ticket {
                kind: TicketKind::TwoDigit,
                number: "27".to_owned(),
                quantity: 1,
            }],
            false,
        ),
    ];
    for (id, date, seller, customer, tickets, redeemed) in seeds {
        let total: f64 = tickets
            .iter()
            .map(|ticket| match ticket.kind {
                TicketKind::TwoDigit => ticket.quantity as f64 * rules.price_two,
                TicketKind::FourDigit => ticket.quantity as f64 * rules.price_four,
            })
            .sum();
        orders.push(Order {
            id: id.to_owned(),
            date: date.to_owned(),
            seller: seller.to_owned(),
            customer: customer.to_owned(),
            tickets,
            total,
            commission: total * rules.seller_commission,
            redeemed,
            qr_token: String::new(),
            ticket_no: String::new(),
            voided: false,
            voided_at: String::new(),
            redeemed_at: String::new(),
            remark: String::new(),
        });
    }
    orders
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for path in [
        r"C:/Windows/Fonts/Deng.ttf",
        r"C:/Windows/Fonts/simhei.ttf",
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/system/fonts/NotoSansCJK-Regular.ttc",
        "/system/fonts/NotoSansSC-Regular.otf",
        "/product/fonts/NotoSansCJK-Regular.ttc",
        "/system/fonts/DroidSansFallback.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            // TTC 字体集合（如 Android 的 NotoSansCJK-Regular.ttc、macOS 的 PingFang.ttc）
            // 第 0 个 face 往往是日文，直接用会按日文字形渲染汉字——「门」会变成日式略字
            // （冂 中间一竖）。这里按 name 表挑出简体中文（SC）face 再交给 egui。
            let index = cjk_face_index(&bytes);
            let mut data = FontData::from_owned(bytes);
            data.index = index;
            fonts.font_data.insert("cjk".to_owned(), data.into());
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk".to_owned());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push("cjk".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

/// 返回字体文件里简体中文（SC）face 的索引：TTF/OTF 单字体恒为 0；
/// TTC 集合按 name 表里的家族名找 SC / Simplified 那个 face，
/// 找不到时退回第 0 个 face。
fn cjk_face_index(bytes: &[u8]) -> u32 {
    fn u16_be(bytes: &[u8], at: usize) -> Option<u16> {
        let b = bytes.get(at..at + 2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32_be(bytes: &[u8], at: usize) -> Option<u32> {
        let b = bytes.get(at..at + 4)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    if bytes.get(0..4) != Some(b"ttcf") {
        return 0;
    }
    let faces = u32_be(bytes, 8).unwrap_or(0) as usize;
    for i in 0..faces.min(64) {
        let Some(face) = u32_be(bytes, 12 + i * 4).map(|v| v as usize) else {
            break;
        };
        let Some(table_count) = u16_be(bytes, face + 4) else {
            continue;
        };
        let mut name_table = None;
        for t in 0..table_count as usize {
            let rec = face + 12 + t * 16;
            if bytes.get(rec..rec + 4) == Some(b"name") {
                name_table = u32_be(bytes, rec + 8).map(|v| v as usize);
                break;
            }
        }
        let Some(name) = name_table else { continue };
        let Some(count) = u16_be(bytes, name + 2) else {
            continue;
        };
        let Some(strings) = u16_be(bytes, name + 4).map(|v| v as usize) else {
            continue;
        };
        let mut family = String::new();
        let mut full = String::new();
        for r in 0..count as usize {
            let rec = name + 6 + r * 12;
            let (Some(platform), Some(encoding), Some(name_id), Some(len), Some(offset)) = (
                u16_be(bytes, rec),
                u16_be(bytes, rec + 2),
                u16_be(bytes, rec + 6),
                u16_be(bytes, rec + 8),
                u16_be(bytes, rec + 10),
            ) else {
                continue;
            };
            if platform != 3
                || (encoding != 1 && encoding != 10)
                || (name_id != 1 && name_id != 4)
            {
                continue;
            }
            let start = name + strings + offset as usize;
            let Some(raw) = bytes.get(start..start + len as usize) else {
                continue;
            };
            let units: Vec<u16> = raw
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            let text = String::from_utf16_lossy(&units);
            if name_id == 1 {
                family = text;
            } else {
                full = text;
            }
        }
        let label = format!("{family} {full}");
        let is_sc = label
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|word| word == "SC" || word == "Simplified");
        if is_sc {
            return i as u32;
        }
    }
    0
}

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.override_text_color = Some(INK);
    visuals.selection.bg_fill = TEAL_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, TEAL);
    // 统一的柔和控件外观：更白的底、更淡的中性描边、更大的圆角，
    // hover/active 只用主色的极浅色调，避免灰黄混杂的脏旧感。
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(255, 255, 255);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.hovered.bg_fill = TEAL_SOFT;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(170, 197, 226));
    visuals.widgets.active.bg_fill = TEAL_SOFT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, TEAL);
    visuals.widgets.inactive.corner_radius = 8.0.into();
    visuals.widgets.hovered.corner_radius = 8.0.into();
    visuals.widgets.active.corner_radius = 8.0.into();
    visuals.widgets.noninteractive.corner_radius = 8.0.into();
    visuals.window_corner_radius = 12.0.into();
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(10.0, 9.0);
    style.spacing.button_padding = Vec2::new(14.0, 8.0);
    style.spacing.interact_size.y = 34.0;
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(13.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(11.0, FontFamily::Proportional),
    );
    ctx.set_style(style);
}

fn metric_card(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    detail: &str,
    accent: Color32,
    accent_soft: Color32,
) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(8.0)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(88.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).size(10.5).color(MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 4.0, accent);
                });
            });
            ui.label(RichText::new(value).size(23.0).strong().color(INK));
            Frame::new()
                .fill(accent_soft)
                .corner_radius(5.0)
                .inner_margin(Margin::symmetric(7, 3))
                .show(ui, |ui| {
                    ui.label(RichText::new(detail).size(9.5).color(accent));
                });
        });
}

fn two_app_columns(
    ui: &mut egui::Ui,
    app: &mut App,
    left: fn(&mut App, &mut egui::Ui),
    right: fn(&mut App, &mut egui::Ui),
) {
    if ui.available_width() < 640.0 {
        ui.vertical(|ui| {
            left(app, ui);
            ui.add_space(12.0);
            right(app, ui);
        });
    } else {
        ui.horizontal_top(|ui| {
            let width = (ui.available_width() - 14.0) / 2.0;
            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                left(app, ui);
            });
            ui.add_space(14.0);
            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                right(app, ui);
            });
        });
    }
}

fn two_panels(
    ui: &mut egui::Ui,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    if ui.available_width() < 640.0 {
        ui.vertical(|ui| {
            left(ui);
            ui.add_space(12.0);
            right(ui);
        });
    } else {
        ui.horizontal_top(|ui| {
            let width = (ui.available_width() - 14.0) / 2.0;
            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                left(ui);
            });
            ui.add_space(14.0);
            ui.allocate_ui_with_layout(Vec2::new(width, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                right(ui);
            });
        });
    }
}

fn seller_summary_panel(ui: &mut egui::Ui, rows: &[SellerRow]) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(8.0)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            section_heading(ui, t("今日销售汇总"), t("按销售人员"));
            ui.add_space(10.0);
            Grid::new("seller_summary")
                .num_columns(3)
                .spacing([16.0, 9.0])
                .striped(true)
                .show(ui, |ui| {
                    table_header(ui, t("销售人员"));
                    table_header(ui, t("落单"));
                    table_header(ui, t("佣金"));
                    ui.end_row();
                    for row in rows {
                        ui.allocate_ui_with_layout(
                            Vec2::new(160.0, 34.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                avatar(ui, &row.name, TEAL);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&row.name).size(12.5).color(INK));
                                    ui.label(RichText::new(&row.store).size(10.5).color(MUTED));
                                });
                            },
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(crate::tf!("{} 单", row.count))
                                    .size(11.5)
                                    .color(INK),
                            );
                            ui.label(RichText::new(money(row.sales)).size(10.0).color(MUTED));
                        });
                        ui.label(RichText::new(money(row.commission)).size(11.5).color(TEAL));
                        ui.end_row();
                    }
                });
        });
}

fn recent_orders_panel(ui: &mut egui::Ui, orders: &[Order]) -> Option<String> {
    let mut clicked = None;
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(8.0)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            section_heading(ui, t("最近落单"), t("最新 5 笔"));
            ui.add_space(8.0);
            for (index, order) in orders.iter().take(5).enumerate() {
                let response = ui
                    .horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&order.id).size(12.0).strong().color(INK));
                            ui.label(
                                RichText::new(crate::tf!(
                                    "{} · {} 项",
                                    order.seller,
                                    order.tickets.len()
                                ))
                                .size(10.5)
                                .color(MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(money(order.total))
                                    .size(12.0)
                                    .strong()
                                    .color(INK),
                            );
                            status_pill(ui, order.redeemed);
                        });
                    })
                    .response;
                if response.interact(Sense::click()).clicked() {
                    clicked = Some(order.id.clone());
                }
                if index < 4 {
                    ui.separator();
                }
            }
        });
    clicked
}

fn quick_tile(
    ui: &mut egui::Ui,
    width: f32,
    symbol: &str,
    title: &str,
    detail: &str,
    background: Color32,
    color: Color32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::click());
    let fill = if response.hovered() {
        background.gamma_multiply(0.9)
    } else {
        background
    };
    ui.painter().rect_filled(rect, 7.0, fill);
    ui.painter().text(
        Pos2::new(rect.min.x + 18.0, rect.center().y),
        Align2::CENTER_CENTER,
        symbol,
        FontId::proportional(17.0),
        color,
    );
    ui.painter().text(
        Pos2::new(rect.min.x + 34.0, rect.center().y - 8.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(11.5),
        INK,
    );
    ui.painter().text(
        Pos2::new(rect.min.x + 34.0, rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        detail,
        FontId::proportional(9.5),
        MUTED,
    );
    response
}

fn sales_chart(ui: &mut egui::Ui, orders: &[Order]) {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(8.0)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            section_heading(ui, t("近 7 天走势"), t("每日销售额"));
            ui.add_space(10.0);
            let values = [
                58.0,
                67.0,
                62.0,
                74.0,
                69.0,
                76.0,
                orders.iter().map(|o| o.total).sum::<f64>(),
            ];
            let labels = [t("四"), t("五"), t("六"), t("日"), t("一"), t("二"), t("今")];
            let height = 160.0;
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
            let painter = ui.painter();
            for index in 0..4 {
                let y = rect.top() + 14.0 + index as f32 * 36.0;
                painter.line_segment(
                    [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                    Stroke::new(1.0_f32, Color32::from_rgb(237, 236, 229)),
                );
            }
            let max = values.iter().copied().fold(1.0_f64, f64::max);
            let mut points = Vec::new();
            let step = rect.width() / (values.len() - 1) as f32;
            for (index, value) in values.iter().enumerate() {
                let x = rect.left() + index as f32 * step;
                let y = rect.bottom() - 22.0 - ((*value / max) as f32 * (rect.height() - 42.0));
                points.push(Pos2::new(x, y));
                painter.text(
                    Pos2::new(x, rect.bottom() - 4.0),
                    Align2::CENTER_BOTTOM,
                    labels[index],
                    FontId::proportional(9.0),
                    MUTED,
                );
            }
            painter.add(egui::Shape::line(
                points.clone(),
                Stroke::new(2.2_f32, TEAL),
            ));
            for point in points {
                painter.circle_filled(point, 3.8, SURFACE);
                painter.circle_stroke(point, 3.8, Stroke::new(2.0_f32, TEAL));
            }
        });
}

fn section_heading(ui: &mut egui::Ui, title: &str, detail: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(14.0).strong().color(INK));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(detail).size(10.0).color(MUTED));
        });
    });
}

fn table_header(ui: &mut egui::Ui, value: &str) {
    ui.label(RichText::new(value).size(10.0).strong().color(MUTED));
}

fn avatar(ui: &mut egui::Ui, name: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 13.0, color.gamma_multiply(0.14));
    let first = name.chars().next().unwrap_or('?');
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        first,
        FontId::proportional(11.0),
        color,
    );
}

/// 落单记录行内按钮触发的动作。
#[derive(Clone, Copy, PartialEq, Eq)]
enum OrderRowAction {
    None,
    View,
    Edit,
    Print,
    Delete,
}

/// 落单记录的一行：左侧编号 / 时间 / 销售员（绿色）/ 删除时间（红色，仅已删除）/
/// 金额（橙色），右侧 2×2 彩色按钮（查看 / 修改 / 打印 / 删除）；已删除的单只在
/// 右列留一个「查看」按钮。整行白底，行间用细线分隔。
fn order_row_widget(ui: &mut egui::Ui, order: &Order) -> OrderRowAction {
    let mut action = OrderRowAction::None;
    let btn_w = 86.0_f32;
    let btn_h = 34.0_f32;
    let gap = 8.0_f32;
    let grid_w = btn_w * 2.0 + gap;
    let grid_h = btn_h * 2.0 + gap;
    Frame::new()
        .fill(SURFACE)
        .inner_margin(Margin {
            left: 0,
            right: 0,
            top: 14,
            bottom: 14,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.label(
                        RichText::new(order_no(order))
                            .size(16.0)
                            .strong()
                            .color(INK),
                    );
                    ui.label(RichText::new(&order.date).size(12.5).color(INK));
                    ui.label(
                        RichText::new(&order.seller)
                            .size(12.5)
                            .color(ORDER_SELLER_GREEN),
                    );
                    if order.voided {
                        let line = if order.voided_at.is_empty() {
                            t("已删除").to_owned()
                        } else {
                            crate::tf!("次单已删除 {}", order.voided_at)
                        };
                        ui.label(RichText::new(line).size(12.5).color(ORDER_DELETED_RED));
                    }
                    ui.add_space(1.0);
                    ui.label(
                        RichText::new(format!("$ {:.2}", order.total))
                            .size(17.0)
                            .color(ORDER_AMOUNT_ORANGE),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(grid_w, grid_h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                            if order.voided {
                                ui.horizontal(|ui| {
                                    ui.add_space(btn_w + gap);
                                    if order_action_button(
                                        ui,
                                        t("查看"),
                                        ORDER_BTN_BLUE,
                                        btn_w,
                                        btn_h,
                                    ) {
                                        action = OrderRowAction::View;
                                    }
                                });
                            } else {
                                ui.horizontal(|ui| {
                                    if order_action_button(
                                        ui,
                                        t("查看"),
                                        ORDER_BTN_BLUE,
                                        btn_w,
                                        btn_h,
                                    ) {
                                        action = OrderRowAction::View;
                                    }
                                    if order_action_button(
                                        ui,
                                        t("修改"),
                                        ORDER_BTN_ORANGE,
                                        btn_w,
                                        btn_h,
                                    ) {
                                        action = OrderRowAction::Edit;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if order_action_button(
                                        ui,
                                        t("打印"),
                                        ORDER_BTN_GREEN,
                                        btn_w,
                                        btn_h,
                                    ) {
                                        action = OrderRowAction::Print;
                                    }
                                    if order_action_button(
                                        ui,
                                        t("删除"),
                                        ORDER_BTN_RED,
                                        btn_w,
                                        btn_h,
                                    ) {
                                        action = OrderRowAction::Delete;
                                    }
                                });
                            }
                        },
                    );
                });
            });
        });
    action
}

/// 落单记录行内的彩色圆角按钮（白字、轻微底部投影，对照参考截图）。
fn order_action_button(
    ui: &mut egui::Ui,
    label: &str,
    color: Color32,
    width: f32,
    height: f32,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let fill = if response.hovered() {
        color.gamma_multiply(0.88)
    } else {
        color
    };
    let painter = ui.painter();
    let shadow = Rect::from_min_size(rect.min + Vec2::new(0.0, 1.5), rect.size());
    painter.rect_filled(shadow, 5.0, Color32::from_rgba_unmultiplied(0, 0, 0, 26));
    painter.rect_filled(rect, 5.0, fill);
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13.5),
        Color32::WHITE,
    );
    response.clicked()
}

/// 落单记录搜索栏右侧的放大镜图标。
fn paint_search_icon(painter: &egui::Painter, center: Pos2, color: Color32, size: f32) {
    let r = size * 0.62;
    let lens = center + Vec2::new(-size * 0.14, -size * 0.14);
    painter.circle_stroke(lens, r, Stroke::new(1.7_f32, color));
    let dir = Vec2::new(0.7071, 0.7071);
    painter.line_segment(
        [
            lens + dir * (r * 0.78),
            lens + dir * (r + size * 0.55),
        ],
        Stroke::new(2.0_f32, color),
    );
}

fn status_pill(ui: &mut egui::Ui, redeemed: bool) {
    let (text, color, background) = if redeemed {
        (t("已兑奖"), TEAL, TEAL_SOFT)
    } else {
        (t("未兑奖"), CORAL, CORAL_SOFT)
    };
    Frame::new()
        .fill(background)
        .corner_radius(10.0)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(9.5).strong().color(color));
        });
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(10.5).strong().color(MUTED));
}

fn auth_field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).strong().color(INK));
}

/// Outcome of one frame of [`soft_text_field`].
struct FieldOutcome {
    changed: bool,
    submitted: bool,
}

/// Size and appearance knobs for [`soft_text_field_styled`]. The default is a
/// full-width field with proportional text, which is what the auth screen uses.
struct FieldStyle {
    /// `None` means "fill the remaining width".
    width: Option<f32>,
    height: f32,
    font: FontId,
    radius: f32,
    focus_color: Color32,
    /// When set, the field keeps this border (and a white fill) even unfocused.
    border_color: Option<Color32>,
    /// Digits-only field: asks the Android IME for a numeric input type, which
    /// commits each key directly instead of running a Chinese composing session.
    numeric: bool,
    /// 用户管理 popup: no box, just a hairline under the value.
    underline: bool,
    /// 自定义下划线颜色（None 沿用默认灰色 USER_UNDERLINE）。
    underline_color: Option<Color32>,
}

/// Which page-generation the fields belong to; bumped on every `set_page`.
fn focus_epoch_id() -> egui::Id {
    egui::Id::new("soft_field_focus_epoch")
}

/// Holds the id of the one field allowed to reclaim focus this frame.
/// Slot carrying the hidden EditText's text snapshot for the focused field.
fn ime_text_id() -> egui::Id {
    egui::Id::new("ime_host_text")
}

fn sticky_claim_id() -> egui::Id {
    egui::Id::new("soft_field_sticky_claim")
}

fn focus_epoch(ctx: &egui::Context) -> u64 {
    ctx.data(|d| d.get_temp::<u64>(focus_epoch_id()).unwrap_or(0))
}

/// Diagnostic sink for the soft-keyboard path; `adb logcat -s sanbiao` shows it.
#[cfg(target_os = "android")]
fn input_log(message: &str) {
    #[link(name = "log")]
    extern "C" {
        fn __android_log_write(prio: i32, tag: *const std::os::raw::c_char, text: *const std::os::raw::c_char) -> i32;
    }
    if let (Ok(text), Ok(tag)) = (
        std::ffi::CString::new(message),
        std::ffi::CString::new("sanbiao"),
    ) {
        unsafe {
            __android_log_write(4, tag.as_ptr(), text.as_ptr());
        }
    }
}

#[cfg(not(target_os = "android"))]
fn input_log(_message: &str) {}

impl FieldStyle {
    fn new() -> Self {
        Self {
            width: None,
            height: 34.0,
            font: FontId::proportional(15.5),
            radius: 10.0,
            focus_color: TEAL,
            border_color: None,
            numeric: false,
            underline: false,
            underline_color: None,
        }
    }

    fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    fn height(mut self, height: f32) -> Self {
        self.height = height;
        self
    }

    fn text_size(mut self, size: f32) -> Self {
        self.font = FontId::proportional(size);
        self
    }

    fn mono_size(mut self, size: f32) -> Self {
        self.font = FontId::monospace(size);
        self
    }

    fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    fn focus_color(mut self, color: Color32) -> Self {
        self.focus_color = color;
        self
    }

    fn border_color(mut self, color: Color32) -> Self {
        self.border_color = Some(color);
        self
    }

    fn numeric(mut self) -> Self {
        self.numeric = true;
        self
    }

    fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    fn underline_color(mut self, color: Color32) -> Self {
        self.underline_color = Some(color);
        self
    }
}

/// Full-width field with the default look.
fn soft_text_field(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &mut String,
    hint: &str,
    password: bool,
    height: f32,
) -> FieldOutcome {
    soft_text_field_styled(ui, id, text, hint, password, FieldStyle::new().height(height))
}

/// A single-line text field that owns its caret and applies key/text events
/// directly to the buffer.
///
/// `egui::TextEdit` routes input through its own selection state: every
/// `Event::Text` first does `delete_selected(cursor_range)` and only then
/// inserts. On Android the caret/focus round-trip through the soft keyboard is
/// not stable frame to frame, so a burst of characters ends up replacing the
/// previous ones instead of appending — typing a whole word leaves a single
/// letter behind. This field keeps the caret in `Memory` and only ever inserts
/// at that index, so no character can be swallowed by a stale selection.
fn soft_text_field_styled(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &mut String,
    hint: &str,
    password: bool,
    style: FieldStyle,
) -> FieldOutcome {
    let width = match style.width {
        // A fixed width may overflow a very narrow window; the field clips its
        // own text, so clamping to the available width just avoids the layout
        // being pushed sideways.
        Some(width) => width.min(ui.available_width().max(0.0)).max(1.0),
        None => ui.available_width(),
    };    let height = style.height;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    // Interact with an explicit id: `allocate_exact_size` would register the
    // widget under an auto id, and egui's dead-man switch then drops the focus
    // we requested for `id` on the next pass.
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::Text);
    let font = style.font;
    let pad = if style.underline { 0.0 } else { 13.0 };
    let caret_key = id.with("caret");
    let focus_key = id.with("was-focused");

    let focused_now = ui.memory(|m| m.has_focus(id));
    // `was-focused` is tagged with the page epoch: after a tab switch the tag is
    // stale, so the field must not silently reclaim focus (and the keyboard).
    let epoch = focus_epoch(ui.ctx());
    let (was_focused, was_epoch) = ui
        .data(|d| d.get_temp::<(bool, u64)>(focus_key))
        .unwrap_or((false, epoch));
    let was_focused = was_focused && was_epoch == epoch;
    let nobody_focused = ui.memory(|m| m.focused().is_none());
    // Only one field may reclaim focus per frame, otherwise two fields both
    // accept the same key events and each letter lands twice.
    let claimed = ui.data(|d| d.get_temp::<egui::Id>(sticky_claim_id()));
    let can_claim = claimed.is_none() || claimed == Some(id);
    let sticky = cfg!(target_os = "android") && was_focused && nobody_focused && can_claim;
    if sticky {
        ui.memory_mut(|m| m.request_focus(id));
        ui.data_mut(|d| d.insert_temp(sticky_claim_id(), id));
    }
    // The Java host may still be serving this field on frames where egui's own
    // focus bookkeeping hiccups (NativeActivity has no real focus owner). Keep
    // accepting input then, so a character or Enter is never silently dropped.
    #[cfg(target_os = "android")]
    let ime_active = ime::is_active(id.value());
    #[cfg(not(target_os = "android"))]
    let ime_active = false;
    let accept_input = focused_now || sticky || ime_active;

    // Text the IME is still composing (pinyin, prediction…). It is shown but not
    // written into the buffer until the IME commits it.
    let composing_key = id.with("composing");
    let mut composing = ui
        .data(|d| d.get_temp::<String>(composing_key))
        .unwrap_or_default();

    let mut caret = ui
        .data(|d| d.get_temp::<usize>(caret_key))
        .unwrap_or_else(|| text.chars().count())
        .min(text.chars().count());

    if response.clicked() {
        ui.memory_mut(|m| m.request_focus(id));
        if let Some(pos) = response.interact_pointer_pos() {
            let shown = display_text(text, password);
            let galley = ui.fonts(|f| f.layout_no_wrap(shown, font.clone(), INK));
            let (offset, _) = scroll_offset(ui, text, password, caret, &font, rect.width() - pad * 2.0);
            let galley_pos = Pos2::new(rect.left() + pad - offset, rect.center().y - galley.size().y / 2.0);
            let local = Vec2::new(pos.x - galley_pos.x, pos.y - galley_pos.y);
            caret = galley.cursor_from_pos(local).ccursor.index.min(text.chars().count());
        }
        // An explicit tap is the authoritative "raise the keyboard" request:
        // it also clears a previous user-initiated dismiss, which a mere focus
        // change cannot do.
        #[cfg(target_os = "android")]
        ime::focus(id.value(), text.as_str(), caret, style.numeric);
    }

    let mut changed = false;
    let mut submitted = false;

    if accept_input {
        // Text typed on the Android soft keyboard arrives as a whole-buffer
        // snapshot (the hidden EditText tracks it), never as per-character
        // events, because IMEs compose instead of emitting keys.
        #[cfg(target_os = "android")]
        {
            if let Some((host_text, host_caret)) =
                ui.data(|d| d.get_temp::<(String, usize)>(ime_text_id()))
            {
                ui.data_mut(|d| d.remove::<(String, usize)>(ime_text_id()));
                // These fields are single line: any newline the IME slipped in
                // means "confirm", and other control characters are dropped.
                let mut enter = false;
                let cleaned: String = host_text
                    .chars()
                    .filter(|ch| {
                        if *ch == '\n' || *ch == '\r' {
                            enter = true;
                            false
                        } else {
                            !ch.is_control()
                        }
                    })
                    .collect();
                if cleaned != *text {
                    *text = cleaned;
                    changed = true;
                }
                if enter {
                    submitted = true;
                }
                caret = host_caret.min(text.chars().count());
            }
        }
        let events = ui.input(|i| i.events.clone());
        let mut chars: Vec<char> = text.chars().collect();
        caret = caret.min(chars.len());
        for event in events {
            match event {
                egui::Event::Text(inserted) | egui::Event::Ime(egui::ImeEvent::Commit(inserted)) => {
                    // Commit replaces whatever the IME was composing, so drop the
                    // preview before appending the real text.
                    composing.clear();
                    for ch in inserted.chars() {
                        if ch.is_control() {
                            continue;
                        }
                        chars.insert(caret, ch);
                        caret += 1;
                        changed = true;
                    }
                }
                egui::Event::Ime(egui::ImeEvent::Preedit(preedit)) => {
                    composing = preedit;
                }
                egui::Event::Ime(egui::ImeEvent::Disabled) => {
                    composing.clear();
                }
                egui::Event::Paste(inserted) => {
                    for ch in inserted.chars() {
                        if ch.is_control() {
                            continue;
                        }
                        chars.insert(caret, ch);
                        caret += 1;
                        changed = true;
                    }
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => match key {
                    // Desktop convenience: Ctrl/Cmd+C copies the whole buffer
                    // (the field has no selection model, so "copy all" is the
                    // only sensible meaning).
                    egui::Key::C if modifiers.command => {
                        if !text.is_empty() {
                            ui.ctx().copy_text(text.clone());
                        }
                    }
                    egui::Key::Backspace => {
                        if caret > 0 {
                            caret -= 1;
                            chars.remove(caret);
                            changed = true;
                        }
                    }
                    egui::Key::Delete => {
                        if caret < chars.len() {
                            chars.remove(caret);
                            changed = true;
                        }
                    }
                    egui::Key::ArrowLeft => caret = caret.saturating_sub(1),
                    egui::Key::ArrowRight => caret = (caret + 1).min(chars.len()),
                    egui::Key::Home => caret = 0,
                    egui::Key::End => caret = chars.len(),
                    egui::Key::Enter => submitted = true,
                    _ => {
                        let _ = modifiers;
                    }
                },
                _ => {}
            }
        }
        if changed {
            *text = chars.into_iter().collect();
        }
        caret = caret.min(text.chars().count());
    }

    ui.data_mut(|d| {
        d.insert_temp(caret_key, caret);
        d.insert_temp(focus_key, (focused_now || sticky, epoch));
        d.insert_temp(composing_key, composing.clone());
    });

    // ---- paint ------------------------------------------------------------
    let focused = focused_now || sticky || ime_active;
    if style.underline {
        // The 用户管理 popup uses bare underlined values, not boxed fields.
        let (color, width) = match style.underline_color {
            Some(color) => (color, 1.8_f32),
            None => (USER_UNDERLINE, 1.0_f32),
        };
        ui.painter().line_segment(
            [
                Pos2::new(rect.left(), rect.bottom() - 1.0),
                Pos2::new(rect.right(), rect.bottom() - 1.0),
            ],
            Stroke::new(width, color),
        );
    } else {
        let bg = if focused || style.border_color.is_some() {
            SURFACE
        } else {
            Color32::from_rgb(250, 251, 253)
        };
        let stroke = if let Some(color) = style.border_color {
            Stroke::new(1.6_f32, color)
        } else if focused {
            Stroke::new(1.6_f32, style.focus_color)
        } else {
            Stroke::new(1.0_f32, BORDER)
        };
        ui.painter()
            .rect(rect, style.radius, bg, stroke, egui::StrokeKind::Inside);
    }

    let clip_pad = if style.underline { 0.0 } else { 7.0 };
    let clip = Rect::from_min_max(
        Pos2::new(rect.left() + clip_pad, rect.top() + 3.0),
        Pos2::new(rect.right() - clip_pad, rect.bottom() - 3.0),
    );
    let painter = ui.painter().with_clip_rect(clip);

    let shown = display_text(text, password);
    let galley = ui.fonts(|f| f.layout_no_wrap(shown.clone(), font.clone(), INK));
    let (offset, caret_px) = scroll_offset(ui, text, password, caret, &font, rect.width() - pad * 2.0);
    let text_pos = Pos2::new(rect.left() + pad - offset, rect.center().y - galley.size().y / 2.0);

    if text.is_empty() && composing.is_empty() {
        let hint_galley = ui.fonts(|f| f.layout_no_wrap(hint.to_owned(), font.clone(), MUTED));
        painter.galley(
            Pos2::new(rect.left() + pad, rect.center().y - hint_galley.size().y / 2.0),
            hint_galley,
            MUTED,
        );
    } else {
        let text_color = if focused { INK } else { Color32::from_rgb(48, 64, 71) };
        if !shown.is_empty() {
            painter.galley(text_pos, galley.clone(), text_color);
        }
        if !composing.is_empty() {
            // Show the IME's in-progress text right after the caret so typing
            // pinyin or a predicted word is not invisible.
            let preview = if password {
                "\u{2022}".repeat(composing.chars().count())
            } else {
                composing.clone()
            };
            let start = Pos2::new(text_pos.x + caret_px, text_pos.y);
            let preview_galley = ui.fonts(|f| f.layout_no_wrap(preview, font.clone(), MUTED));
            let width = preview_galley.size().x;
            painter.galley(start, preview_galley, MUTED);
            painter.line_segment(
                [
                    Pos2::new(start.x, start.y + galley.size().y - 1.0),
                    Pos2::new(start.x + width, start.y + galley.size().y - 1.0),
                ],
                Stroke::new(1.0_f32, MUTED),
            );
        }
    }

    let caret_rect = Rect::from_min_size(
        Pos2::new(rect.left() + pad + caret_px - offset - 0.8, text_pos.y + 1.0),
        Vec2::new(1.6, galley.size().y.max(16.0) - 2.0),
    );

    if focused {
        let blink = (ui.input(|i| i.time) * 1.8) as i64 % 2 == 0;
        if blink {
            painter.rect_filled(caret_rect, 1.0, TEAL);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(400));
        #[cfg(target_os = "android")]
        {
            // The Java bridge owns the IME: it focuses a 1x1 view that has a
            // real InputConnection. winit's own IME plumbing has no connection
            // on a NativeActivity and would just fight over the focus.
            ime::want(id.value(), text, caret, style.numeric);
            // The scroll area shrinks by the keyboard's height, so simply asking
            // it to reveal the field is enough to keep it above the keyboard.
            // Re-run on focus gain and whenever that height changes, and leave
            // manual scrolling alone otherwise.
            let keyboard = ime::keyboard_height();
            let kb_key = id.with("ime-kb");
            let seen = ui.data(|d| d.get_temp::<f32>(kb_key)).unwrap_or(-1.0);
            if !was_focused || (keyboard - seen).abs() > 1.0 {
                ui.data_mut(|d| d.insert_temp(kb_key, keyboard));
                ui.scroll_to_rect(rect.expand2(Vec2::new(0.0, 14.0)), None);
            }
        }
        #[cfg(not(target_os = "android"))]
        ui.ctx().output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                rect,
                cursor_rect: caret_rect,
            });
        });
    }

    FieldOutcome {
        changed,
        submitted,
    }
}

/// 自绘多行文本区（「粘贴号码」弹窗左侧输入框）。
///
/// 与 [`soft_text_field_styled`] 共用一套焦点 / 输入法桥机制，区别是多行显示：
/// 按 `\n` 分行，Enter 插入换行，粘贴保留换行；Android 上走多行 IME 宿主。
/// 返回文本是否被修改。
fn multiline_text_area(
    ui: &mut egui::Ui,
    id: egui::Id,
    text: &mut String,
    rect: Rect,
    hint: &str,
    border: Color32,
    font_size: f32,
) -> bool {
    let font = FontId::proportional(font_size);
    let pad = 12.0;
    let line_h = font_size * 1.75;
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::Text);
    let caret_key = id.with("caret");
    let focus_key = id.with("was-focused");

    let focused_now = ui.memory(|m| m.has_focus(id));
    let epoch = focus_epoch(ui.ctx());
    let (was_focused, was_epoch) = ui
        .data(|d| d.get_temp::<(bool, u64)>(focus_key))
        .unwrap_or((false, epoch));
    let was_focused = was_focused && was_epoch == epoch;
    let nobody_focused = ui.memory(|m| m.focused().is_none());
    let claimed = ui.data(|d| d.get_temp::<egui::Id>(sticky_claim_id()));
    let can_claim = claimed.is_none() || claimed == Some(id);
    let sticky = cfg!(target_os = "android") && was_focused && nobody_focused && can_claim;
    if sticky {
        ui.memory_mut(|m| m.request_focus(id));
        ui.data_mut(|d| d.insert_temp(sticky_claim_id(), id));
    }
    #[cfg(target_os = "android")]
    let ime_active = ime::is_active(id.value());
    #[cfg(not(target_os = "android"))]
    let ime_active = false;
    let accept_input = focused_now || sticky || ime_active;

    let mut caret = ui
        .data(|d| d.get_temp::<usize>(caret_key))
        .unwrap_or_else(|| text.chars().count())
        .min(text.chars().count());
    let mut changed = false;

    if response.clicked() {
        ui.memory_mut(|m| m.request_focus(id));
        if let Some(pos) = response.interact_pointer_pos() {
            caret = multiline_caret_from_pos(ui, text, &font, rect, pad, line_h, pos);
        }
        #[cfg(target_os = "android")]
        ime::focus_multiline(id.value(), text, caret);
    }

    if accept_input {
        // Android IME host snapshot（整段文本 + 光标，换行原样保留）。
        #[cfg(target_os = "android")]
        {
            if let Some((host_text, host_caret)) =
                ui.data(|d| d.get_temp::<(String, usize)>(ime_text_id()))
            {
                ui.data_mut(|d| d.remove::<(String, usize)>(ime_text_id()));
                if host_text != *text {
                    *text = host_text;
                    changed = true;
                }
                caret = host_caret.min(text.chars().count());
            }
        }
        let events = ui.input(|i| i.events.clone());
        let mut chars: Vec<char> = text.chars().collect();
        caret = caret.min(chars.len());
        for event in events {
            match event {
                egui::Event::Text(inserted) | egui::Event::Ime(egui::ImeEvent::Commit(inserted)) => {
                    for ch in inserted.chars() {
                        if ch == '\r' || (ch.is_control() && ch != '\n') {
                            continue;
                        }
                        chars.insert(caret, ch);
                        caret += 1;
                        changed = true;
                    }
                }
                egui::Event::Paste(inserted) => {
                    let normalized = inserted.replace("\r\n", "\n").replace('\r', "\n");
                    for ch in normalized.chars() {
                        if ch.is_control() && ch != '\n' {
                            continue;
                        }
                        chars.insert(caret, ch);
                        caret += 1;
                        changed = true;
                    }
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => match key {
                    egui::Key::C if modifiers.command => {
                        if !text.is_empty() {
                            ui.ctx().copy_text(text.clone());
                        }
                    }
                    egui::Key::Enter => {
                        chars.insert(caret, '\n');
                        caret += 1;
                        changed = true;
                    }
                    egui::Key::Backspace => {
                        if caret > 0 {
                            caret -= 1;
                            chars.remove(caret);
                            changed = true;
                        }
                    }
                    egui::Key::Delete => {
                        if caret < chars.len() {
                            chars.remove(caret);
                            changed = true;
                        }
                    }
                    egui::Key::ArrowLeft => caret = caret.saturating_sub(1),
                    egui::Key::ArrowRight => caret = (caret + 1).min(chars.len()),
                    egui::Key::ArrowUp => caret = multiline_vertical_move(&chars, caret, -1),
                    egui::Key::ArrowDown => caret = multiline_vertical_move(&chars, caret, 1),
                    egui::Key::Home => caret = multiline_line_bounds(&chars, caret).0,
                    egui::Key::End => caret = multiline_line_bounds(&chars, caret).1,
                    _ => {}
                },
                _ => {}
            }
        }
        if changed {
            *text = chars.into_iter().collect();
        }
        caret = caret.min(text.chars().count());
    }

    ui.data_mut(|d| {
        d.insert_temp(caret_key, caret);
        d.insert_temp(focus_key, (focused_now || sticky, epoch));
    });

    // ---- paint ------------------------------------------------------------
    ui.painter().rect(
        rect,
        8.0,
        Color32::WHITE,
        Stroke::new(1.2_f32, border),
        egui::StrokeKind::Inside,
    );
    let focused = focused_now || sticky || ime_active;
    let painter = ui.painter().with_clip_rect(rect.shrink(2.0));
    let text_color = PASTE_RED;

    if text.is_empty() {
        for (row, line) in hint.lines().enumerate() {
            let y = rect.top() + pad + row as f32 * line_h;
            if y > rect.bottom() - 6.0 {
                break;
            }
            let galley = ui.fonts(|f| f.layout_no_wrap(line.to_owned(), font.clone(), MUTED));
            painter.galley(Pos2::new(rect.left() + pad, y), galley, MUTED);
        }
    } else {
        let mut offset = 0usize;
        let mut caret_pos: Option<Pos2> = None;
        let lines: Vec<&str> = text.split('\n').collect();
        for (row, line) in lines.iter().enumerate() {
            let y = rect.top() + pad + row as f32 * line_h;
            if y > rect.bottom() - 4.0 {
                break;
            }
            let line_chars = line.chars().count();
            if caret >= offset && caret <= offset + line_chars {
                let col = caret - offset;
                let prefix: String = line.chars().take(col).collect();
                let prefix_w = ui
                    .fonts(|f| f.layout_no_wrap(prefix, font.clone(), text_color))
                    .size()
                    .x;
                caret_pos = Some(Pos2::new(rect.left() + pad + prefix_w, y));
            }
            if !line.is_empty() {
                let galley =
                    ui.fonts(|f| f.layout_no_wrap((*line).to_owned(), font.clone(), text_color));
                painter.galley(Pos2::new(rect.left() + pad, y), galley, text_color);
            }
            offset += line_chars + 1;
        }
        if focused {
            if let Some(pos) = caret_pos {
                let blink = (ui.input(|i| i.time) * 1.8) as i64 % 2 == 0;
                if blink {
                    painter.rect_filled(
                        Rect::from_min_size(
                            Pos2::new(pos.x, pos.y + 2.0),
                            Vec2::new(1.6, line_h - 4.0),
                        ),
                        1.0,
                        PASTE_RED,
                    );
                }
            }
            ui.ctx().request_repaint_after(Duration::from_millis(400));
        }
    }

    if focused {
        #[cfg(target_os = "android")]
        ime::want_multiline(id.value(), text, caret);
        #[cfg(not(target_os = "android"))]
        {
            let caret_row = text.chars().take(caret).filter(|ch| *ch == '\n').count() as f32;
            let caret_y = rect.top() + pad + caret_row * line_h;
            ui.ctx().output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    rect,
                    cursor_rect: Rect::from_min_size(
                        Pos2::new(rect.left() + pad, caret_y),
                        Vec2::new(1.0, line_h),
                    ),
                });
            });
        }
    }

    changed
}

/// 多行文本中光标所在行的 `[start, end)` 字符索引（不含换行符）。
fn multiline_line_bounds(chars: &[char], caret: usize) -> (usize, usize) {
    let caret = caret.min(chars.len());
    let mut start = caret;
    while start > 0 && chars[start - 1] != '\n' {
        start -= 1;
    }
    let mut end = caret;
    while end < chars.len() && chars[end] != '\n' {
        end += 1;
    }
    (start, end)
}

/// 上下方向键：保持列号移到相邻行（到头时停在原处）。
fn multiline_vertical_move(chars: &[char], caret: usize, delta: i32) -> usize {
    let caret = caret.min(chars.len());
    let (start, end) = multiline_line_bounds(chars, caret);
    let col = caret - start;
    if delta < 0 {
        if start == 0 {
            return caret;
        }
        let prev_end = start - 1;
        let mut prev_start = prev_end;
        while prev_start > 0 && chars[prev_start - 1] != '\n' {
            prev_start -= 1;
        }
        (prev_start + col).min(prev_end)
    } else {
        if end >= chars.len() {
            return caret;
        }
        let next_start = end + 1;
        let mut next_end = next_start;
        while next_end < chars.len() && chars[next_end] != '\n' {
            next_end += 1;
        }
        (next_start + col).min(next_end)
    }
}

/// 点击定位：按行高和该行前缀宽度求出最近的字符索引。
fn multiline_caret_from_pos(
    ui: &egui::Ui,
    text: &str,
    font: &FontId,
    rect: Rect,
    pad: f32,
    line_h: f32,
    pos: Pos2,
) -> usize {
    let lines: Vec<&str> = text.split('\n').collect();
    let row = (((pos.y - rect.top() - pad) / line_h).floor().max(0.0) as usize)
        .min(lines.len().saturating_sub(1));
    let mut offset = 0usize;
    for line in lines.iter().take(row) {
        offset += line.chars().count() + 1;
    }
    let line_chars: Vec<char> = lines[row].chars().collect();
    let target_x = (pos.x - rect.left() - pad).max(0.0);
    let mut best = 0usize;
    let mut best_diff = f32::INFINITY;
    for col in 0..=line_chars.len() {
        let prefix: String = line_chars.iter().take(col).collect();
        let width = ui
            .fonts(|f| f.layout_no_wrap(prefix, font.clone(), INK))
            .size()
            .x;
        let diff = (width - target_x).abs();
        if diff < best_diff {
            best_diff = diff;
            best = col;
        }
    }
    offset + best
}

fn display_text(text: &str, password: bool) -> String {
    if password {
        "\u{2022}".repeat(text.chars().count())
    } else {
        text.to_owned()
    }
}

/// Horizontal scroll amount and caret x position, both relative to the text
/// origin. Keeps the caret visible in a narrow single-line field.
fn scroll_offset(
    ui: &egui::Ui,
    text: &str,
    password: bool,
    caret: usize,
    font: &FontId,
    inner_width: f32,
) -> (f32, f32) {
    let shown = display_text(text, password);
    let prefix: String = shown.chars().take(caret).collect();
    let caret_px = ui
        .fonts(|f| f.layout_no_wrap(prefix, font.clone(), INK))
        .size()
        .x;
    let full_px = ui
        .fonts(|f| f.layout_no_wrap(shown, font.clone(), INK))
        .size()
        .x;
    let max_offset = (full_px - inner_width).max(0.0);
    let offset = (caret_px - inner_width).max(0.0).min(max_offset);
    (offset, caret_px)
}

// ── summary page: flat table primitives ─────────────────────────────
//
// The reference screenshot draws everything as one flat bordered grid: a sand
// band as the section title, grey cells, and a handful of tinted cells for the
// totals. Hand-painting the grid gives exact control over spans and widths,
// which `Grid` cannot do (its column widths are cached per id and shared by
// every row).

struct TCell {
    text: String,
    weight: f32,
    bg: Color32,
    color: Color32,
    size: f32,
}

impl TCell {
    fn figure(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            weight: 1.0,
            bg: CARD_GREY,
            color: INK,
            size: 13.0,
        }
    }

    fn label(text: impl Into<String>) -> Self {
        Self::figure(text)
    }

    fn plain(value: u32) -> Self {
        Self::figure(value.to_string())
    }

    fn plain_text(text: String) -> Self {
        Self::figure(text)
    }

    fn link(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            weight: 2.0,
            bg: CARD_GREY,
            color: LINK_BLUE,
            size: 13.5,
        }
    }

    fn red(mut self) -> Self {
        self.color = RED_FIG;
        self
    }

    fn tint(mut self, bg: Color32) -> Self {
        self.bg = bg;
        self
    }

    fn span(mut self, weight: f32) -> Self {
        self.weight = weight;
        self
    }
}

struct TRow {
    cells: Vec<TCell>,
    height: f32,
}

impl TRow {
    fn new(cells: Vec<TCell>, height: f32) -> Self {
        Self { cells, height }
    }

    /// The date / period strip at the very top of the summary card.
    fn wide(cells: Vec<TCell>) -> Self {
        Self::new(cells, 48.0)
    }

    /// Sand-coloured section title spanning `span` columns.
    fn band(text: &str, span: f32) -> Self {
        Self::new(vec![TCell::figure(text).tint(BAR_SAND).span(span).bigger()], 38.0)
    }

    fn head(labels: &[&str]) -> Self {
        Self::new(
            labels.iter().map(|label| TCell::label(*label)).collect(),
            40.0,
        )
    }

    fn body(cells: Vec<TCell>) -> Self {
        Self::new(cells, 40.0)
    }

    /// Two cells split 50/50 — used by every "合计" row.
    fn pair(left: TCell, right: TCell) -> Self {
        Self::new(vec![left.span(1.0), right.span(1.0)], 40.0)
    }

    fn half(label: &str, value: String, tone: Option<Color32>) -> Self {
        let right = match tone {
            Some(bg) => TCell::figure(value).tint(bg),
            None => TCell::figure(value),
        };
        Self::pair(TCell::label(label), right)
    }

    fn pair_blue(label: &str, value: String) -> Self {
        Self::new(
            vec![
                TCell::label(label).tint(CARD_BLUE).span(2.0),
                TCell::figure(value).tint(CARD_BLUE).span(2.0),
            ],
            40.0,
        )
    }
}

impl TCell {
    fn bigger(mut self) -> Self {
        self.size = 14.0;
        self
    }
}

/// Draws the rows top to bottom across the full available width and returns the
/// rect of every row, so callers can hit-test a specific stripe (the winners
/// link sits inside the salmon block).
fn draw_table(ui: &mut egui::Ui, rows: &[TRow]) -> Vec<Rect> {
    let width = ui.available_width().max(1.0);
    let height: f32 = rows.iter().map(|row| row.height).sum();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().clone();
    let mut bands = Vec::with_capacity(rows.len());
    let mut top = rect.top();
    for row in rows {
        let total: f32 = row.cells.iter().map(|cell| cell.weight).sum::<f32>().max(0.001);
        let mut left = rect.left();
        for cell in &row.cells {
            let w = width * cell.weight / total;
            let cell_rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(w, row.height));
            painter.rect_filled(cell_rect, 0.0, cell.bg);
            painter.rect_stroke(
                cell_rect,
                0.0,
                Stroke::new(1.0_f32, TBL_LINE),
                egui::StrokeKind::Inside,
            );
            if !cell.text.is_empty() {
                painter.text(
                    cell_rect.center(),
                    Align2::CENTER_CENTER,
                    &cell.text,
                    FontId::proportional(cell.size),
                    cell.color,
                );
            }
            left += w;
        }
        bands.push(Rect::from_min_size(
            Pos2::new(rect.left(), top),
            Vec2::new(width, row.height),
        ));
        top += row.height;
    }
    bands
}

/// Number chips: `*07*|3` with the count tinted yellow, red when the number won.
fn draw_chips(ui: &mut egui::Ui, chips: &[(u8, String, u32, bool)]) {
    let chip_w = 96.0;
    let chip_h = 30.0;
    let gap = 10.0;
    let available = ui.available_width();
    let per_row = (((available + gap) / (chip_w + gap)).floor() as usize).max(1);
    let font = FontId::proportional(13.5);
    for chunk in chips.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (_, number, quantity, win) in chunk {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(chip_w, chip_h), Sense::hover());
                let painter = ui.painter().clone();
                painter.rect_filled(rect, 2.0, if *win { CHIP_RED } else { CHIP_BLUE });
                let front = painter.layout_no_wrap(
                    format!("*{number}*|"),
                    font.clone(),
                    Color32::WHITE,
                );
                let tail =
                    painter.layout_no_wrap(quantity.to_string(), font.clone(), CHIP_QTY);
                let front_w = front.size().x;
                let total_w = front_w + tail.size().x;
                let x = rect.center().x - total_w * 0.5;
                let y = rect.center().y - front.size().y * 0.5;
                painter.galley(Pos2::new(x, y), front, Color32::WHITE);
                painter.galley(Pos2::new(x + front_w, y), tail, CHIP_QTY);
            }
        });
    }
}

/// Rounded picker that opens a popup list — the reference look for the two
/// filter rows (egui's own ComboBox cannot match the border/radius/arrow).
fn select_field(
    ui: &mut egui::Ui,
    salt: &str,
    width: f32,
    value: &mut String,
    options: &[String],
    dim: bool,
) {
    let height = 42.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let painter = ui.painter().clone();
    let fill = if response.hovered() {
        Color32::from_rgb(251, 247, 245)
    } else {
        Color32::from_rgb(254, 250, 249)
    };
    painter.rect_filled(rect, 12.0, fill);
    painter.rect_stroke(
        rect,
        12.0,
        Stroke::new(1.0_f32, Color32::from_rgb(186, 184, 182)),
        egui::StrokeKind::Inside,
    );
    painter.text(
        Pos2::new(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        td(value).as_str(),
        FontId::proportional(13.5),
        if dim { MUTED } else { INK },
    );
    let arrow_x = rect.right() - 18.0;
    let arrow_y = rect.center().y;
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(arrow_x - 5.0, arrow_y - 2.5),
            Pos2::new(arrow_x + 5.0, arrow_y - 2.5),
            Pos2::new(arrow_x, arrow_y + 3.5),
        ],
        Color32::from_rgb(142, 142, 142),
        Stroke::NONE,
    ));

    let popup_id = ui.make_persistent_id(("select_field", salt));
    if response.clicked() {
        ui.memory_mut(|memory| memory.toggle_popup(popup_id));
    }
    egui::popup::popup_below_widget(
        ui,
        popup_id,
        &response,
        egui::popup::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width((width - 6.0).max(140.0));
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for option in options {
                        if ui
                            .selectable_label(value == option, RichText::new(td(option)).size(13.0))
                            .clicked()
                        {
                            *value = option.clone();
                        }
                    }
                });
        },
    );
}

/// One row of the 个人销售 detail table.
struct PeopleRow {
    order_no: String,
    remark: String,
    total: String,
    winnings: String,
    redeemed: String,
    time: String,
}

/// Column titles and widths (egui points) of the wide, horizontally scrollable
/// 个人销售 table. Total width is wider than a phone card on purpose: the
/// reference scrolls sideways through 单号 → 落单时间.
const PEOPLE_COLS: [(&str, f32); 6] = [
    ("单号", 185.0),
    ("备注", 185.0),
    ("合计", 148.0),
    ("中奖总金额", 148.0),
    ("是否兑奖", 151.0),
    ("落单时间", 185.0),
];
const PEOPLE_TABLE_W: f32 = 1002.0;
const PEOPLE_HEADER_H: f32 = 38.0;
const PEOPLE_ROW_H: f32 = 40.0;

/// "2026-12-17 03:28" → "12-17 03:28"（明细表的落单时间列）。
fn short_order_time(date: &str) -> String {
    match date.split_once(' ') {
        Some((day, time)) if day.len() == 10 => format!("{} {time}", &day[5..]),
        _ => date.to_owned(),
    }
}

/// 规则口径下的单笔订单中奖总金额（与汇总页/兑奖页同一套赔率）。
fn rules_order_winnings(rules: &Rules, order: &Order) -> f64 {
    order
        .tickets
        .iter()
        .map(|ticket| match ticket.kind {
            TicketKind::TwoDigit => chance_prize(rules, ticket.number.trim(), ticket.quantity),
            TicketKind::FourDigit => {
                let number = ticket.number.trim();
                let drawn = [
                    rules.drawn_first.as_str(),
                    rules.drawn_second.as_str(),
                    rules.drawn_third.as_str(),
                ];
                let best = drawn
                    .iter()
                    .enumerate()
                    .map(|(place, drawn)| billete_place_prize_for(rules, number, drawn, place))
                    .fold(0.0_f64, f64::max);
                ticket.quantity as f64 * best
            }
        })
        .sum()
}

/// 个人销售明细：按日期 + 销售员筛出订单，最新落单的排在最上面。
fn people_rows_for(rules: &Rules, orders: &[Order], date: &str, seller: &str) -> Vec<PeopleRow> {
    if date.is_empty() || seller.is_empty() {
        return Vec::new();
    }
    let mut picked: Vec<&Order> = orders
        .iter()
        .filter(|order| order_day(order) == date && order.seller == seller)
        .collect();
    picked.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.id.cmp(&a.id)));
    picked
        .into_iter()
        .map(|order| PeopleRow {
            order_no: order_no(order),
            remark: String::new(),
            total: plain(order.total),
            winnings: num(rules_order_winnings(rules, order)),
            redeemed: if order.redeemed {
                t("已兑奖").to_owned()
            } else {
                t("未中奖").to_owned()
            },
            time: short_order_time(&order.date),
        })
        .collect()
}

/// 个人销售页的圆角下拉框：60 高的描边胶囊 + 左侧文字 + 右侧灰色小三角。
fn people_select_field(
    ui: &mut egui::Ui,
    salt: &str,
    width: f32,
    height: f32,
    value: &mut String,
    options: &[String],
    dim: bool,
) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let painter = ui.painter().clone();
    let fill = if response.hovered() {
        Color32::from_rgb(252, 247, 245)
    } else {
        BG
    };
    painter.rect_filled(rect, 14.0, fill);
    painter.rect_stroke(
        rect,
        14.0,
        Stroke::new(1.0_f32, Color32::from_rgb(158, 154, 153)),
        egui::StrokeKind::Inside,
    );
    let text_color = if dim {
        Color32::from_rgb(128, 128, 128)
    } else {
        INK
    };
    painter.text(
        Pos2::new(rect.left() + 36.0, rect.center().y),
        Align2::LEFT_CENTER,
        td(value).as_str(),
        FontId::proportional(15.0),
        text_color,
    );
    let arrow = Pos2::new(rect.right() - 25.0, rect.center().y);
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(arrow.x - 5.5, arrow.y - 2.6),
            Pos2::new(arrow.x + 5.5, arrow.y - 2.6),
            Pos2::new(arrow.x, arrow.y + 3.2),
        ],
        Color32::from_rgb(120, 120, 120),
        Stroke::NONE,
    ));

    let popup_id = ui.make_persistent_id(("people_select", salt));
    if response.clicked() {
        ui.memory_mut(|memory| memory.toggle_popup(popup_id));
    }
    egui::popup::popup_below_widget(
        ui,
        popup_id,
        &response,
        egui::popup::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width((width - 6.0).max(140.0));
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    if options.is_empty() {
                        ui.label(RichText::new(t("暂无可选项")).size(13.0).color(MUTED));
                    }
                    for option in options {
                        if ui
                            .selectable_label(value == option, RichText::new(td(option)).size(13.0))
                            .clicked()
                        {
                            *value = option.clone();
                        }
                    }
                });
        },
    );
}

/// Fecha | 日期 | Sorteo | 期数 的四等分汇总条。
fn paint_people_summary_strip(ui: &mut egui::Ui, width: f32, date: &str, sorteo: &str) {
    let height = 50.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().clone();
    let line = Color32::from_rgb(184, 180, 181);
    let cells = [t("日期"), date, t("期数"), sorteo];
    let cw = width / 4.0;
    for (index, text) in cells.iter().enumerate() {
        let left = rect.left() + cw * index as f32;
        let cell = Rect::from_min_max(
            Pos2::new(left, rect.top()),
            Pos2::new(left + cw, rect.bottom()),
        );
        if index > 0 {
            painter.line_segment(
                [Pos2::new(left, rect.top()), Pos2::new(left, rect.bottom())],
                Stroke::new(1.0_f32, line),
            );
        }
        painter.text(
            cell.center(),
            Align2::CENTER_CENTER,
            *text,
            FontId::proportional(15.0),
            INK,
        );
    }
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0_f32, line),
        egui::StrokeKind::Inside,
    );
}

/// 蓝色表头 + 细灰网格的明细表，宽度固定为 [`PEOPLE_TABLE_W`]，由外层横向滚动。
fn paint_people_orders_table(ui: &mut egui::Ui, rows: &[PeopleRow], viewport: f32) {
    let width = PEOPLE_TABLE_W;
    let body_rows = rows.len().max(1);
    let height = PEOPLE_HEADER_H + body_rows as f32 * PEOPLE_ROW_H;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().clone();
    let header_bg = Color32::from_rgb(194, 221, 248);
    let header_line = Color32::from_rgb(166, 190, 214);
    let grid = Color32::from_rgb(184, 180, 179);
    let vline = Color32::from_rgb(165, 162, 160);

    let header_rect = Rect::from_min_size(rect.min, Vec2::new(width, PEOPLE_HEADER_H));
    painter.rect_filled(header_rect, 0.0, header_bg);
    let mut x = rect.left();
    for (index, (title, col_w)) in PEOPLE_COLS.iter().enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(x, rect.top()),
            Vec2::new(*col_w, PEOPLE_HEADER_H),
        );
        painter.text(
            cell.center(),
            Align2::CENTER_CENTER,
            t(*title),
            FontId::proportional(15.0),
            Color32::from_rgb(20, 20, 20),
        );
        if index > 0 {
            painter.line_segment(
                [
                    Pos2::new(x, header_rect.top()),
                    Pos2::new(x, header_rect.bottom()),
                ],
                Stroke::new(1.0_f32, header_line),
            );
        }
        x += *col_w;
    }
    painter.rect_stroke(
        header_rect,
        0.0,
        Stroke::new(1.0_f32, header_line),
        egui::StrokeKind::Inside,
    );

    let body_top = header_rect.bottom();
    if rows.is_empty() {
        painter.line_segment(
            [
                Pos2::new(rect.left(), body_top),
                Pos2::new(rect.right(), body_top),
            ],
            Stroke::new(1.0_f32, grid),
        );
    } else {
        for (row_index, row) in rows.iter().enumerate() {
            let top = body_top + row_index as f32 * PEOPLE_ROW_H;
            let bottom = top + PEOPLE_ROW_H;
            painter.line_segment(
                [
                    Pos2::new(rect.left(), top),
                    Pos2::new(rect.right(), top),
                ],
                Stroke::new(1.0_f32, grid),
            );
            let cells = [
                row.order_no.as_str(),
                row.remark.as_str(),
                row.total.as_str(),
                row.winnings.as_str(),
                row.redeemed.as_str(),
                row.time.as_str(),
            ];
            let mut cx = rect.left();
            for (col_index, (_, col_w)) in PEOPLE_COLS.iter().enumerate() {
                let cell = Rect::from_min_max(
                    Pos2::new(cx, top),
                    Pos2::new(cx + *col_w, bottom),
                );
                painter.text(
                    cell.center(),
                    Align2::CENTER_CENTER,
                    cells[col_index],
                    FontId::proportional(15.0),
                    INK,
                );
                cx += *col_w;
            }
        }
    }

    let body_bottom = rect.bottom();
    let mut vx = rect.left();
    for (index, (_, col_w)) in PEOPLE_COLS.iter().enumerate() {
        if index > 0 {
            painter.line_segment(
                [Pos2::new(vx, body_top), Pos2::new(vx, body_bottom)],
                Stroke::new(1.0_f32, vline),
            );
        }
        vx += *col_w;
    }
    painter.line_segment(
        [
            Pos2::new(rect.left(), body_top),
            Pos2::new(rect.left(), body_bottom),
        ],
        Stroke::new(1.0_f32, grid),
    );
    painter.line_segment(
        [
            Pos2::new(rect.left(), body_bottom),
            Pos2::new(rect.right(), body_bottom),
        ],
        Stroke::new(1.0_f32, grid),
    );

    if rows.is_empty() {
        // 空状态文字放在表格下方，不占用表格行、不与网格线重叠。
        let text_rect = ui
            .allocate_exact_size(Vec2::new(width, PEOPLE_ROW_H), Sense::hover())
            .0;
        painter.text(
            Pos2::new(
                text_rect.left() + viewport.min(width) * 0.5,
                text_rect.center().y,
            ),
            Align2::CENTER_CENTER,
            t("暂无落单记录"),
            FontId::proportional(15.0),
            MUTED,
        );
    }
}

/// Round black "›" query button next to the date picker.
fn round_query_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::click());
    let painter = ui.painter().clone();
    let center = rect.center();
    painter.circle_filled(center, 21.0, Color32::from_rgb(254, 250, 249));
    painter.circle_stroke(center, 20.0, Stroke::new(1.6_f32, INK));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x - 4.5, center.y - 7.0),
            Pos2::new(center.x + 7.0, center.y),
            Pos2::new(center.x - 4.5, center.y + 7.0),
        ],
        INK,
        Stroke::NONE,
    ));
    response
}

/// 抽屉展开时长（秒）：展开稍慢留出收尾，收起略快显得跟手。
const DRAWER_OPEN_SECS: f32 = 0.30;
const DRAWER_CLOSE_SECS: f32 = 0.24;

/// 三次贝塞尔缓动：给定时间进度 x（0..1），求曲线上的 y。
/// 与 CSS `cubic-bezier(x1, y1, x2, y2)` 同义，二分反解参数 t。
fn cubic_bezier_y(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..18 {
        let t = (lo + hi) * 0.5;
        let bx = 3.0 * (1.0 - t) * (1.0 - t) * t * x1
            + 3.0 * (1.0 - t) * t * t * x2
            + t * t * t;
        if bx < x {
            lo = t;
        } else {
            hi = t;
        }
    }
    let t = (lo + hi) * 0.5;
    3.0 * (1.0 - t) * (1.0 - t) * t * y1 + 3.0 * (1.0 - t) * t * t * y2 + t * t * t
}

/// 抽屉位移缓动：cubic-bezier(0.25, 0.46, 0.45, 0.94)。
/// 起步速度有限（不像 cubic_out 第一帧就冲到最大速度），中段顺滑滑过、
/// 尾段缓慢减速停住；展开和收起共用同一条单调曲线，动画中途反向也不会跳变。
fn drawer_ease(progress: f32) -> f32 {
    cubic_bezier_y(progress, 0.25, 0.46, 0.45, 0.94)
}

/// 单帧推进抽屉进度：按方向选时长（展开稍慢、收起略快），
/// `elapsed` 为真实经过秒数（调用方已限幅），到达目标即停住。
fn drawer_step(progress: f32, target: f32, elapsed: f32) -> f32 {
    let duration = if target > progress {
        DRAWER_OPEN_SECS
    } else {
        DRAWER_CLOSE_SECS
    };
    let step = elapsed.max(0.0) / duration;
    if target > progress {
        (progress + step).min(target)
    } else {
        (progress - step).max(target)
    }
}

/// Three-bar menu glyph that opens the drawer. `open` (0..=1) animates the
/// glyph into a close cross while the drawer slides in.
fn menu_button(ui: &mut egui::Ui, open: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let painter = ui.painter().clone();
    let center = rect.center();
    let t = open.clamp(0.0, 1.0);
    let angle = std::f32::consts::FRAC_PI_4 * t;
    let half = 9.0_f32;
    let gap = 6.0_f32 * (1.0 - t);
    let rotate = |dx: f32, dy: f32, a: f32| -> Vec2 {
        Vec2::new(dx * a.cos() - dy * a.sin(), dx * a.sin() + dy * a.cos())
    };
    let stroke = Stroke::new(1.8_f32, INK);
    // 上下两条：打开时绕中心旋转成 X 的两笔。
    let top = rotate(-half, -gap, angle);
    let top_end = rotate(half, -gap, angle);
    painter.line_segment([center + top, center + top_end], stroke);
    let bottom = rotate(-half, gap, -angle);
    let bottom_end = rotate(half, gap, -angle);
    painter.line_segment([center + bottom, center + bottom_end], stroke);
    // 中间一条：随打开进度缩短并淡出。
    if t < 0.999 {
        let shrink = half * (1.0 - t);
        painter.line_segment(
            [
                Pos2::new(center.x - shrink, center.y),
                Pos2::new(center.x + shrink, center.y),
            ],
            Stroke::new(1.8_f32, INK.gamma_multiply(1.0 - t)),
        );
    }
    response
}

/// Small printer glyph that jumps to the bluetooth/print dialog.
fn printer_icon_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let painter = ui.painter().clone();
    let center = rect.center();
    let dark = Color32::from_rgb(58, 58, 58);
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(center.x - 6.0, center.y - 11.0),
            Pos2::new(center.x + 6.0, center.y - 4.0),
        ),
        1.0,
        dark,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(center.x - 10.0, center.y - 5.0),
            Pos2::new(center.x + 10.0, center.y + 4.0),
        ),
        1.5,
        INK,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(center.x - 6.0, center.y + 3.0),
            Pos2::new(center.x + 6.0, center.y + 11.0),
        ),
        1.0,
        dark,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(center.x - 8.0, center.y + 5.0),
            Pos2::new(center.x + 8.0, center.y + 8.5),
        ),
        0.0,
        Color32::WHITE,
    );
    response
}

/// Little golden "money tree" for the drawer header — the reference uses a
/// bitmap, we paint a stylised version so the app ships without another asset.
fn paint_money_tree(painter: &egui::Painter, rect: Rect) {
    let center = rect.center();
    let size = rect.width();
    let trunk = Color32::from_rgb(154, 114, 74);
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x - size * 0.055, rect.bottom() - size * 0.06),
            Pos2::new(center.x + size * 0.055, rect.bottom() - size * 0.06),
            Pos2::new(center.x + size * 0.022, center.y),
            Pos2::new(center.x - size * 0.022, center.y),
        ],
        trunk,
        Stroke::NONE,
    ));
    painter.line_segment(
        [
            Pos2::new(center.x, rect.bottom() - size * 0.10),
            Pos2::new(center.x - size * 0.14, rect.bottom() - size * 0.02),
        ],
        Stroke::new(2.0_f32, trunk),
    );
    painter.line_segment(
        [
            Pos2::new(center.x, rect.bottom() - size * 0.10),
            Pos2::new(center.x + size * 0.14, rect.bottom() - size * 0.02),
        ],
        Stroke::new(2.0_f32, trunk),
    );
    let canopy = [
        (0.00, -0.36, 0.30),
        (-0.26, -0.22, 0.24),
        (0.26, -0.22, 0.24),
        (-0.34, 0.02, 0.20),
        (0.34, 0.02, 0.20),
        (0.00, -0.05, 0.26),
    ];
    for (dx, dy, radius) in canopy {
        painter.circle_filled(
            Pos2::new(center.x + dx * size, center.y + dy * size),
            radius * size,
            Color32::from_rgb(240, 196, 62),
        );
    }
    for (dx, dy) in [(-0.18, -0.30), (0.16, -0.34), (-0.30, 0.00), (0.28, -0.04)] {
        painter.circle_filled(
            Pos2::new(center.x + dx * size, center.y + dy * size),
            size * 0.055,
            Color32::from_rgb(222, 168, 40),
        );
    }
}

/// "第 127 期" -> "127"; falls back to the raw label when it holds no number.
fn period_number(event_name: &str) -> String {
    let digits: String = event_name.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        event_name.to_owned()
    } else {
        digits
    }
}

/// 当前期数的显示文案，如 `第127期`（与往期记录卡片同一写法）。
fn current_period_label(rules: &Rules) -> String {
    crate::tf!("第{}期", period_number(&rules.event_name))
}

/// 锁单确认后是否开始新的一期：保存新的锁单时间会归档上一期并把期号 +1
/// （「更新开奖号码」右上角期数同步跟随）；解除锁单不换期。
fn lock_starts_new_period(action: &LockAction) -> bool {
    match action {
        LockAction::Save(_) => true,
        LockAction::Unlock => false,
    }
}

/// 开始新的一期：期号 +1 并清空开奖号码（上一期已先归档到往期记录）。
fn advance_period(rules: &mut Rules) {
    rules.event_name = next_period_name(&rules.event_name);
    rules.drawn_first.clear();
    rules.drawn_second.clear();
    rules.drawn_third.clear();
}

/// 下一期的事件名：把第一段数字 +1，保留前后缀与数字宽度，
/// 如 `第 127 期` → `第 128 期`、`第 099 期` → `第 100 期`；没有数字则原样返回。
fn next_period_name(event_name: &str) -> String {
    let Some(start) = event_name
        .char_indices()
        .find(|(_, c)| c.is_ascii_digit())
        .map(|(index, _)| index)
    else {
        return event_name.to_owned();
    };
    let width = event_name[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .count();
    let end = start + width;
    let current: u64 = event_name[start..end].parse().unwrap_or(0);
    let next = format!("{:0width$}", current.saturating_add(1), width = width);
    format!("{}{}{}", &event_name[..start], next, &event_name[end..])
}

/// Plain two-decimal figure — the tables in the reference never show a currency
/// symbol, only the bold P/L block does.
fn plain(value: f64) -> String {
    format!("{value:.2}")
}

/// Same as [`plain`] but with trailing zeros dropped, for the `节数|金额` cells.
fn num(value: f64) -> String {
    let text = format!("{value:.2}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// 中奖单子详情里「合计」的金额：保留至少一位小数（0.75 → `0.75`，4.0 → `4.0`）。
fn detail_number(value: f64) -> String {
    let text = format!("{value:.2}");
    let trimmed = text.trim_end_matches('0');
    if let Some(stem) = trimmed.strip_suffix('.') {
        format!("{stem}.0")
    } else {
        trimmed.to_owned()
    }
}

thread_local! {
    // `Context::load_texture` allocates a fresh texture id on every call, so
    // decoding inside update() would leak one 128x128 texture per frame.
    static BLUETOOTH_TEXTURE: std::cell::RefCell<Option<egui::TextureHandle>> =
        const { std::cell::RefCell::new(None) };
}

fn bluetooth_icon_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    // Draw the classic glyph as a texture. Hand-painting it with line_segment
    // produces a crooked scribble: egui's strokes have butt caps and the
    // diagonals never merge into the solid rune. tests-fixtures/picture-3.png is
    // the exact icon the user wants, so use it pixel-for-pixel.
    let texture = BLUETOOTH_TEXTURE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            if let Ok(rgba) =
                image::load_from_memory(include_bytes!("../tests-fixtures/picture-3.png"))
                    .map(|loaded| loaded.to_rgba8())
            {
                let (w, h) = rgba.dimensions();
                *slot = Some(ui.ctx().load_texture(
                    "bluetooth-classic",
                    egui::ColorImage::from_rgba_unmultiplied(
                        [w as usize, h as usize],
                        rgba.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        slot.clone()
    });
    if let Some(texture) = texture {
        ui.painter().image(
            texture.id(),
            Rect::from_center_size(rect.center(), Vec2::splat(24.0)),
            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    response
}

fn bordered_cell(ui: &mut egui::Ui, text: &str, header: bool, width: f32) {
    let mut rich_text = RichText::new(text)
        .size(if header { 10.5 } else { 11.5 })
        .color(if header { MUTED } else { INK });
    if header {
        rich_text = rich_text.strong();
    }
    Frame::new()
        .fill(if header {
            Color32::from_rgb(242, 242, 237)
        } else {
            SURFACE
        })
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.add_sized([width, 30.0], egui::Label::new(rich_text));
        });
}

fn summary_stat(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    Frame::new()
        .fill(accent.gamma_multiply(0.12))
        .corner_radius(7.0)
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(10.0).color(MUTED));
            ui.label(RichText::new(value).size(17.0).strong().color(INK));
        });
}

/// 店铺管理页的字段容器：上方灰色小标签，下方一条带下划线的可编辑输入。
/// 用 `soft_text_field_styled` 的 underline 样式，保证 Android 上逐字符输入
/// 不被 IME 组合缓冲区吞掉。
fn store_field(ui: &mut egui::Ui, id: egui::Id, label: &str, value: &mut String, numeric: bool) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(10.5).color(MUTED));
        let style = FieldStyle::new()
            .underline()
            .height(26.0)
            .text_size(13.0);
        let style = if numeric { style.numeric() } else { style };
        soft_text_field_styled(ui, id, value, "", false, style);
    });
}

/// 店铺管理页的居中添加粗标题（Licencia / 4位数> / 2位数> / 一标…）。
fn store_center_title(ui: &mut egui::Ui, title: &str, strong: bool) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::top_down(Align::Center), |ui| {
            let text = RichText::new(title).size(if strong { 14.0 } else { 12.5 });
            let text = if strong { text.strong().color(INK) } else { text.color(INK) };
            ui.label(text);
        });
    });
}

/// 规则设置页是否可编辑：只有管理员能改价格、限购、赔率与云同步配置，
/// 员工账号进入该页仅可查看（只读）。
fn settings_editable(role: AccountRole) -> bool {
    role.is_admin()
}

/// 汇总页「销售员」筛选的选项与选中值：员工账号固定为登录账号本人
/// （`visible_seller` 传入 `current_seller_name()`：员工姓名，没有姓名时回退
/// 登录账号），下拉里也只有本人一项；管理员仍可选「全部销售员」或任意销售员。
fn summary_seller_choice(
    visible_seller: Option<String>,
    all_sellers: Vec<String>,
    current: &str,
) -> (Vec<String>, String) {
    if let Some(mine) = visible_seller {
        return (vec![mine.clone()], mine);
    }
    let mut options = vec!["全部销售员".to_owned()];
    for name in all_sellers {
        if !options.iter().any(|existing| existing == &name) {
            options.push(name);
        }
    }
    let chosen = if options.iter().any(|name| name == current) {
        current.to_owned()
    } else {
        "全部销售员".to_owned()
    };
    (options, chosen)
}

/// 汇总页的销售员名册：在后台同步的员工列表基础上，补齐所有还没覆盖到的
/// 登录账号（管理员落单时 `seller` 记的是登录账号，没有员工档案；无姓名的
/// 员工也会回退成账号）。这样「所有店铺」与具体门店、「全部销售员」与具体
/// 销售员的筛选口径一致，管理员自己的订单不会切到门店就消失，底部销售员
/// 卡片也和下拉选项一一对应。
pub(crate) fn summary_roster(
    accounts: &[Account],
    users: &[ManagedUser],
    sellers: &[Seller],
    fallback_rate: f64,
) -> Vec<Seller> {
    let mut roster: Vec<Seller> = sellers.to_vec();
    for account in accounts {
        let user = users.iter().find(|user| user.account == account.username);
        let name = user
            .map(|user| user.name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| account.username.clone());
        if name.is_empty() || roster.iter().any(|seller| seller.name == name) {
            continue;
        }
        let rate = user
            .map(|user| parse_commission_rate(&user.commission, fallback_rate))
            .unwrap_or(fallback_rate);
        roster.push(Seller {
            name,
            store: account.store.trim().to_owned(),
            commission_rate: rate,
            active: user.map(|user| user.active).unwrap_or(true),
        });
    }
    roster
}

/// 某位销售员的佣金比例：名册里有就用他自己的，否则退回全局规则。
pub(crate) fn seller_rate_for(roster: &[Seller], name: &str, fallback: f64) -> f64 {
    roster
        .iter()
        .find(|seller| seller.name == name)
        .map(|seller| seller.commission_rate)
        .unwrap_or(fallback)
}

/// 店铺与销售员联动：店铺切到具体门店后，不属于该门店的销售员回到
/// 「全部销售员」；「所有店铺」则保留当前选中的销售员。
pub(crate) fn normalize_summary_seller(roster: &[Seller], store: &str, seller: &mut String) {
    if store != "所有店铺" && seller.as_str() != "全部销售员" {
        let belongs = roster
            .iter()
            .any(|entry| entry.name == *seller && entry.store == store);
        if !belongs {
            *seller = "全部销售员".to_owned();
        }
    }
}

/// 用户明确切换了店铺下拉（包括从具体门店切回「所有店铺」）时，把销售员 /
/// 人员筛选一律重置为默认的「全部」项。否则先选了某位销售员再切回所有店铺，
/// 筛选仍停留在那个人身上，页面看起来就只剩一个销售员的数据。
pub(crate) fn reset_choice_on_store_change(
    store_before: &str,
    store_after: &str,
    choice: &mut String,
    all_label: &str,
) {
    if store_before != store_after {
        *choice = all_label.to_owned();
    }
}

/// 汇总页顶部各表共用的合计数据。
#[derive(Debug, Default, PartialEq)]
pub(crate) struct SummaryTotals {
    pub two_qty: u32,
    pub two_sales: f64,
    pub two_commission: f64,
    pub four_qty: u32,
    pub four_sales: f64,
    pub four_commission: f64,
    pub winnings: f64,
}

/// 按订单汇总两位数/四位数销量、佣金与中奖金额。佣金按每位销售员自己的
/// 费率计算，不能拿全局默认比例一刀切；这样「全部销售员 / 所有店铺」的
/// 合计才能和底部各销售员卡片逐人对上。
pub(crate) fn summary_totals_for(orders: &[&Order], roster: &[Seller], rules: &Rules) -> SummaryTotals {
    let mut totals = SummaryTotals::default();
    for order in orders {
        let rate = seller_rate_for(roster, &order.seller, rules.seller_commission);
        for ticket in &order.tickets {
            let quantity = ticket.quantity as f64;
            match ticket.kind {
                TicketKind::TwoDigit => {
                    totals.two_qty += ticket.quantity;
                    let amount = quantity * rules.price_two;
                    totals.two_sales += amount;
                    totals.two_commission += amount * rate;
                }
                TicketKind::FourDigit => {
                    totals.four_qty += ticket.quantity;
                    let amount = quantity * rules.price_four;
                    totals.four_sales += amount;
                    totals.four_commission += amount * rate;
                }
            }
            totals.winnings += ticket_winnings_for(rules, ticket);
        }
    }
    totals
}

/// 汇总页订单筛选：排除作废单，按日期、门店（经销售员归属映射）与销售员过滤。
pub(crate) fn summary_orders_for<'a>(
    orders: &'a [Order],
    roster: &[Seller],
    date: &str,
    store: &str,
    seller: &str,
) -> Vec<&'a Order> {
    orders
        .iter()
        .filter(|order| !order.voided)
        .filter(|order| order_day(order) == date)
        .filter(|order| {
            store == "所有店铺"
                || roster
                    .iter()
                    .any(|entry| entry.name == order.seller && entry.store == store)
        })
        .filter(|order| seller == "全部销售员" || order.seller == seller)
        .collect()
}

fn settings_number_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f64,
    suffix: &str,
    speed: f64,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("* {label}")).size(11.5).color(INK));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(suffix).size(10.5).color(MUTED));
            changed = ui
                .add(
                    egui::DragValue::new(value)
                        .speed(speed)
                        .range(0.0..=1_000_000.0)
                        .fixed_decimals(if speed < 1.0 { 2 } else { 0 }),
                )
                .changed();
        });
    });
    ui.separator();
    changed
}

fn settings_u32_row(ui: &mut egui::Ui, label: &str, value: &mut u32, suffix: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("* {label}")).size(11.5).color(INK));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(suffix).size(10.5).color(MUTED));
            changed = ui
                .add(egui::DragValue::new(value).speed(1.0).range(1..=10_000))
                .changed();
        });
    });
    ui.separator();
    changed
}

fn settings_percent_row(ui: &mut egui::Ui, label: &str, value: &mut f64) -> bool {
    let mut percent = *value * 100.0;
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("* {label}")).size(11.5).color(INK));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new("%").size(10.5).color(MUTED));
            if ui
                .add(
                    egui::DragValue::new(&mut percent)
                        .speed(0.1)
                        .range(0.0..=100.0)
                        .fixed_decimals(1),
                )
                .changed()
            {
                *value = percent / 100.0;
                changed = true;
            }
        });
    });
    ui.separator();
    changed
}

/// 落单记录的可见范围判断：`scope` 为 None（管理员）看全部；为 Some(姓名)
/// （员工）只看 seller 等于该姓名的记录。两个查看页面共用同一口径。
/// 单张号码按当前开奖规则能中的奖金（2 位数走赔率表，4 位数取三标里最高的一标）。
/// `order_winnings_for` 逐张求和得到整单奖金。
fn ticket_winnings_for(rules: &Rules, ticket: &Ticket) -> f64 {
    match ticket.kind {
        TicketKind::TwoDigit => chance_prize(rules, ticket.number.trim(), ticket.quantity),
        TicketKind::FourDigit => {
            let number = ticket.number.trim();
            let drawn = [
                rules.drawn_first.as_str(),
                rules.drawn_second.as_str(),
                rules.drawn_third.as_str(),
            ];
            let best = drawn
                .iter()
                .enumerate()
                .map(|(place, drawn)| billete_place_prize_for(rules, number, drawn, place))
                .fold(0.0_f64, f64::max);
            ticket.quantity as f64 * best
        }
    }
}

/// 一笔订单按当前开奖规则能中的总奖金；中奖单子页与统计共用同一套算法。
fn order_winnings_for(rules: &Rules, order: &Order) -> f64 {
    order
        .tickets
        .iter()
        .map(|ticket| ticket_winnings_for(rules, ticket))
        .sum()
}

/// 中奖单子页的日期下拉选项：有中奖订单的落单日期，从新到旧；没有则退回今天。
fn winning_date_list<'a>(
    orders: impl Iterator<Item = &'a Order>,
    rules: &Rules,
) -> Vec<String> {
    let mut dates: Vec<String> = orders
        .filter(|order| !order.voided)
        .filter(|order| order_winnings_for(rules, order) > 0.0)
        .filter_map(|order| order.date.get(..10).map(|value| value.to_owned()))
        .collect();
    dates.sort();
    dates.dedup();
    dates.reverse();
    if dates.is_empty() {
        dates.push(local_date_string());
    }
    dates
}

/// 「所有店铺」筛选：店铺名通过销售员归属映射到订单。
fn store_matches_order(sellers: &[Seller], order: &Order, store: &str) -> bool {
    if store == "所有店铺" {
        return true;
    }
    sellers
        .iter()
        .any(|seller| seller.name == order.seller && seller.store == store)
}

/// 中奖单子页右侧「人员」下拉的选项与选中值：只列当前店铺范围内的销售员
/// （所有店铺时列全部名册），当前选中的人不属于该店铺时回到「团体汇总」。
pub(crate) fn winning_scope_choice(
    roster: &[Seller],
    store: &str,
    current: &str,
) -> (Vec<String>, String) {
    let mut options = vec!["团体汇总".to_owned()];
    for seller in roster {
        if (store == "所有店铺" || seller.store == store)
            && !options.iter().any(|existing| existing == &seller.name)
        {
            options.push(seller.name.clone());
        }
    }
    let chosen = if options.iter().any(|name| name == current) {
        current.to_owned()
    } else {
        "团体汇总".to_owned()
    };
    (options, chosen)
}

/// 中奖单子页选中具体人员时，左侧「所有店铺」自动跟随到该人员所属门店
/// （没有门店归属的人员回到「所有店铺」）；「团体汇总」保持当前店铺。
pub(crate) fn winning_store_for_scope(roster: &[Seller], scope: &str, current: &str) -> String {
    if scope == "团体汇总" {
        return current.to_owned();
    }
    let Some(seller) = roster.iter().find(|seller| seller.name == scope) else {
        return current.to_owned();
    };
    let store = seller.store.trim();
    if store.is_empty() {
        "所有店铺".to_owned()
    } else if store != current {
        store.to_owned()
    } else {
        current.to_owned()
    }
}

/// 中奖单子页人员筛选：团体汇总 = 当前店铺的全部销售员，具体姓名 = 该人。
pub(crate) fn winning_scope_matches(order: &Order, scope: &str) -> bool {
    scope == "团体汇总" || order.seller == scope
}

/// 中奖单子列表的筛选：排除作废单，按可见范围（员工只看本人）、兑奖页签、
/// 日期、店铺（经销售员归属映射）与人员过滤，只保留有中奖的订单。
pub(crate) fn winning_ticket_indices(
    orders: &[Order],
    roster: &[Seller],
    rules: &Rules,
    date: &str,
    store: &str,
    scope: &str,
    redeemed: bool,
    visible_seller: Option<&str>,
) -> Vec<usize> {
    orders
        .iter()
        .enumerate()
        .filter(|(_, order)| visible_seller.map_or(true, |seller| order.seller == seller))
        .filter(|(_, order)| !order.voided)
        .filter(|(_, order)| order.redeemed == redeemed)
        .filter(|(_, order)| order.date.starts_with(date))
        .filter(|(_, order)| store_matches_order(roster, order, store))
        .filter(|(_, order)| winning_scope_matches(order, scope))
        .filter(|(_, order)| order_winnings_for(rules, order) > 0.0)
        .map(|(index, _)| index)
        .collect()
}

/// 中奖单子列表的排序键：单号去掉首字母，只比较后面的数字部分。
fn winning_sort_key(order: &Order) -> String {
    order_no(order)
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .collect()
}

/// 中奖单子详情弹窗「中奖情况」表的一行：一个开奖号码（一标/二标/三标）。
struct WinningDetailFourRow {
    drawn: String,
    /// 中4位 / 中3位 / 中2位 / 中1位 的（中奖节数, 得奖金额）；`None` 表示该标
    /// 不设这一级别（二标/三标没有中1位），界面留空。
    levels: [Option<(u32, f64)>; 4],
}

/// 中奖单子详情弹窗「2位数中奖情况」表的一行。
struct WinningDetailTwoRow {
    quantity: u32,
    amount: f64,
}

/// 一笔订单的中奖明细（按开奖号码逐级统计，与汇总页同一套口径）。
struct OrderWinningDetail {
    four_rows: Vec<WinningDetailFourRow>,
    two_rows: Vec<WinningDetailTwoRow>,
    four_total: f64,
    two_total: f64,
}

fn order_winning_detail(rules: &Rules, order: &Order) -> OrderWinningDetail {
    let mut four_rows = Vec::with_capacity(3);
    let mut four_total = 0.0_f64;
    for place in 0..3 {
        let drawn = match place {
            0 => rules.drawn_first.clone(),
            1 => rules.drawn_second.clone(),
            _ => rules.drawn_third.clone(),
        };
        let mut levels: [Option<(u32, f64)>; 4] = [None, None, None, None];
        for level in 1..=4 {
            // 中1位只对一标有效；二标/三标该列在参考图里是空白。
            if level == 1 && place != 0 {
                continue;
            }
            let mut quantity = 0_u32;
            let mut amount = 0.0_f64;
            for ticket in &order.tickets {
                if ticket.kind != TicketKind::FourDigit {
                    continue;
                }
                let number = ticket.number.trim();
                if billete_level(number, &drawn, place) == Some(level) {
                    quantity += ticket.quantity;
                    amount += ticket.quantity as f64
                        * billete_place_prize_for(rules, number, &drawn, place);
                }
            }
            four_total += amount;
            levels[level - 1] = Some((quantity, amount));
        }
        four_rows.push(WinningDetailFourRow { drawn, levels });
    }
    let mut two_rows = Vec::with_capacity(3);
    let mut two_total = 0.0_f64;
    for place in 0..3 {
        let drawn = match place {
            0 => &rules.drawn_first,
            1 => &rules.drawn_second,
            _ => &rules.drawn_third,
        };
        let number = suffix(drawn, 2);
        let mut quantity = 0_u32;
        let mut amount = 0.0_f64;
        for ticket in &order.tickets {
            if ticket.kind != TicketKind::TwoDigit {
                continue;
            }
            if ticket.number.trim() != number {
                continue;
            }
            let prize = chance_place_prize(rules, ticket.number.trim(), ticket.quantity, place);
            if prize > 0.0 {
                quantity += ticket.quantity;
                amount += prize;
            }
        }
        two_total += amount;
        two_rows.push(WinningDetailTwoRow { quantity, amount });
    }
    OrderWinningDetail {
        four_rows,
        two_rows,
        four_total,
        two_total,
    }
}

/// 详情弹窗表格里的一个单元格。
struct DetailCell {
    /// 横跨的列数（合并单元格用）。
    span: usize,
    text: String,
    color: Color32,
    bg: Option<Color32>,
    bold: bool,
}

impl DetailCell {
    fn new(text: impl Into<String>, color: Color32) -> Self {
        Self {
            span: 1,
            text: text.into(),
            color,
            bg: None,
            bold: false,
        }
    }
    fn span(mut self, span: usize) -> Self {
        self.span = span;
        self
    }
    fn bg(mut self, bg: Color32) -> Self {
        self.bg = Some(bg);
        self
    }
    fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
}

/// 在画布上画一张带细灰边框的表格：`origin` 为左上角，`col_widths` 与
/// `rows`（行高、单元格）都是 300 宽设计稿坐标，按 `s` 缩放。返回表格高度
/// （设计稿单位）。
fn paint_detail_table(
    ui: &egui::Ui,
    painter: &egui::Painter,
    origin: Pos2,
    s: f32,
    font_size: f32,
    border: Color32,
    col_widths: &[f32],
    rows: &[(f32, Vec<DetailCell>)],
) -> f32 {
    let mut y = origin.y;
    let mut total = 0.0_f32;
    let font = FontId::proportional(font_size * s);
    for (row_h, cells) in rows {
        let h = row_h * s;
        let mut x = origin.x;
        let mut col = 0_usize;
        for cell in cells {
            let span = cell.span.max(1);
            let end = (col + span).min(col_widths.len());
            let w: f32 = col_widths[col.min(col_widths.len())..end].iter().sum::<f32>() * s;
            let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h));
            if let Some(bg) = cell.bg {
                painter.rect_filled(rect, 0.0, bg);
            }
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0_f32, border),
                egui::StrokeKind::Inside,
            );
            let galley = ui.fonts(|f| f.layout_no_wrap(cell.text.clone(), font.clone(), cell.color));
            let pos = Pos2::new(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            );
            painter.galley(pos, galley.clone(), cell.color);
            if cell.bold {
                painter.galley(pos + Vec2::new(0.6 * s, 0.0), galley, cell.color);
            }
            x += w;
            col += span;
        }
        y += h;
        total += *row_h;
    }
    total
}

/// 画一行「标签: 值」：标签常规字重，值可选加粗（双描偏移模拟粗体）。
/// 返回占用的宽度。
fn paint_detail_line(
    ui: &egui::Ui,
    painter: &egui::Painter,
    left_center: Pos2,
    s: f32,
    font_size: f32,
    label: &str,
    value: &str,
    value_bold: bool,
) -> f32 {
    let font = FontId::proportional(font_size * s);
    let mut cursor = left_center.x;
    let label_galley =
        ui.fonts(|f| f.layout_no_wrap(label.to_owned(), font.clone(), Color32::BLACK));
    let label_w = label_galley.size().x;
    painter.galley(
        Pos2::new(cursor, left_center.y - label_galley.size().y * 0.5),
        label_galley,
        Color32::BLACK,
    );
    cursor += label_w;
    if !value.is_empty() {
        let value_galley =
            ui.fonts(|f| f.layout_no_wrap(value.to_owned(), font, Color32::BLACK));
        let value_w = value_galley.size().x;
        let pos = Pos2::new(cursor, left_center.y - value_galley.size().y * 0.5);
        painter.galley(pos, value_galley.clone(), Color32::BLACK);
        if value_bold {
            painter.galley(pos + Vec2::new(0.6 * s, 0.0), value_galley, Color32::BLACK);
        }
        cursor += value_w;
    }
    cursor - left_center.x
}

/// 兑奖页详情表的设计稿宽度（对应 360 宽屏幕下左右各留 14px 后的内容宽）。
const REDEEM_DETAIL_WIDTH: f32 = 331.0;
/// 兑奖页详情表配色（对照参考图取色）。
const RD_BORDER: Color32 = Color32::from_rgb(178, 178, 178);
const RD_PEACH: Color32 = Color32::from_rgb(250, 225, 184);
const RD_GREEN: Color32 = Color32::from_rgb(175, 214, 170);
const RD_DIVIDER: Color32 = Color32::from_rgb(241, 241, 241);

/// 兑奖页详情表各行在输入栏下方的纵向位置（设计稿单位，0 为输入栏下方开始
/// 处）。落单号码每行 3 个胶囊，票数多时自动往下加行。
struct RedeemDetailLayout {
    label_cy: f32,
    t1_top: f32,
    date_cy: f32,
    no_cy: f32,
    tickets_cy: f32,
    divider_y: f32,
    pills_top: f32,
    total_cy: f32,
    amount_label_cy: f32,
    t2_top: f32,
    t3_top: f32,
    prize_cy: f32,
    redeemed_cy: f32,
    time_cy: f32,
    content_h: f32,
}

fn redeem_detail_layout(ticket_count: usize) -> RedeemDetailLayout {
    let row = 35.8_f32;
    let pill_rows = ticket_count.div_ceil(3);
    let pills_h = if pill_rows == 0 {
        0.0_f32
    } else {
        pill_rows as f32 * 28.0 + (pill_rows as f32 - 1.0) * 8.0
    };
    let label_cy = 36.0_f32;
    let t1_top = 42.0_f32;
    let date_cy = 172.7_f32;
    let no_cy = 206.0_f32;
    let tickets_cy = 239.0_f32;
    let divider_y = 256.85_f32;
    let pills_top = 268.0_f32;
    let total_cy = pills_top + pills_h + 27.3;
    let amount_label_cy = total_cy + 33.3;
    let t2_top = amount_label_cy + 10.2;
    let t3_top = t2_top + row * 6.0 + 14.4;
    let prize_cy = t3_top + row * 5.0 + 24.0;
    let redeemed_cy = prize_cy + 33.0;
    let time_cy = redeemed_cy + 34.0;
    RedeemDetailLayout {
        label_cy,
        t1_top,
        date_cy,
        no_cy,
        tickets_cy,
        divider_y,
        pills_top,
        total_cy,
        amount_label_cy,
        t2_top,
        t3_top,
        prize_cy,
        redeemed_cy,
        time_cy,
        content_h: time_cy + 24.0,
    }
}

/// 在兑奖页输入栏下方画出参考图样式的整宽兑奖详情表：中奖号码表、日期 /
/// 订单号 / 落单号码胶囊、合计、落款金额、四位数与两位数中奖明细、得奖金额、
/// 是否兑奖与兑奖时间。`origin` 为详情区左上角，`s` 为缩放系数；返回内容总高
/// （像素）。
fn paint_redeem_detail(
    ui: &egui::Ui,
    painter: &egui::Painter,
    origin: Pos2,
    s: f32,
    order: &Order,
    rules: &Rules,
) -> f32 {
    let layout = redeem_detail_layout(order.tickets.len());
    let detail = order_winning_detail(rules, order);
    let ticket_wins: Vec<bool> = order
        .tickets
        .iter()
        .map(|ticket| ticket_winnings_for(rules, ticket) > 0.0)
        .collect();
    let winning_amount = order_winnings_for(rules, order);
    let font_size = 14.0_f32;
    let row_h = 35.8_f32;
    let x0 = origin.x;
    let y0 = origin.y;
    let at = |x: f32, y: f32| Pos2::new(x0 + x * s, y0 + y * s);

    // ---- 中奖号码 --------------------------------------------------------
    paint_detail_line(
        ui,
        painter,
        at(0.0, layout.label_cy),
        s,
        font_size,
        t("中奖号码:"),
        "",
        false,
    );
    let mut t1_rows: Vec<(f32, Vec<DetailCell>)> = Vec::new();
    t1_rows.push((
        row_h,
        [t("一标"), t("二标"), t("三标")]
            .iter()
            .map(|label| DetailCell::new(*label, Color32::BLACK))
            .collect(),
    ));
    let short: Vec<DetailCell> = detail
        .four_rows
        .iter()
        .map(|row| {
            let shown = if row.drawn.trim().is_empty() {
                "null".to_owned()
            } else {
                suffix(&row.drawn, 2)
            };
            DetailCell::new(shown, WD_RED)
        })
        .collect();
    t1_rows.push((row_h, short));
    let full: Vec<DetailCell> = detail
        .four_rows
        .iter()
        .map(|row| {
            let shown = if row.drawn.trim().is_empty() {
                "null".to_owned()
            } else {
                row.drawn.clone()
            };
            DetailCell::new(shown, WD_RED)
        })
        .collect();
    t1_rows.push((row_h, full));
    paint_detail_table(
        ui,
        painter,
        at(0.0, layout.t1_top),
        s,
        font_size,
        RD_BORDER,
        &[110.3, 110.3, 110.4],
        &t1_rows,
    );

    // ---- 日期 / 订单号 / 落单号码 ----------------------------------------
    paint_detail_line(
        ui,
        painter,
        at(0.0, layout.date_cy),
        s,
        font_size,
        &format!("{} ", t("日期:")),
        order.date.get(..10).unwrap_or(&order.date),
        false,
    );
    paint_detail_line(
        ui,
        painter,
        at(0.0, layout.no_cy),
        s,
        font_size,
        t("订单号: :"),
        &order_no(order),
        false,
    );
    paint_detail_line(
        ui,
        painter,
        at(0.0, layout.tickets_cy),
        s,
        font_size,
        t("落单号码:"),
        "",
        false,
    );
    painter.hline(
        x0..=(x0 + REDEEM_DETAIL_WIDTH * s),
        y0 + layout.divider_y * s,
        Stroke::new(1.0_f32, RD_DIVIDER),
    );
    let col_w = REDEEM_DETAIL_WIDTH / 3.0;
    for (index, ticket) in order.tickets.iter().enumerate() {
        let row = index / 3;
        let col = index % 3;
        let center = at(
            (col as f32 + 0.5) * col_w,
            layout.pills_top + row as f32 * 36.0 + 14.0,
        );
        if ticket_wins.get(index).copied().unwrap_or(false) {
            let pill = Rect::from_center_size(center, Vec2::new(100.0 * s, 28.0 * s));
            painter.rect_filled(pill, 2.0 * s, WD_PINK);
        }
        let text = format!("*{}*|{}", ticket.number, ticket.quantity);
        let font = FontId::proportional(font_size * s);
        let galley = ui.fonts(|f| f.layout_no_wrap(text, font, WD_PURPLE));
        let pos = Pos2::new(
            center.x - galley.size().x * 0.5,
            center.y - galley.size().y * 0.5,
        );
        painter.galley(pos, galley.clone(), WD_PURPLE);
        painter.galley(pos + Vec2::new(0.5 * s, 0.0), galley, WD_PURPLE);
    }
    paint_detail_line(
        ui,
        painter,
        at(0.0, layout.total_cy),
        s,
        font_size,
        &format!("{}  ", t("合计:")),
        &detail_number(order.total),
        false,
    );
    paint_detail_line(
        ui,
        painter,
        at(0.0, layout.amount_label_cy),
        s,
        font_size,
        t("落款金额:"),
        "",
        false,
    );

    // ---- 中奖情况（4 位数逐级） ------------------------------------------
    let mut t2_rows: Vec<(f32, Vec<DetailCell>)> = Vec::new();
    t2_rows.push((
        row_h,
        vec![DetailCell::new(t("中奖情况"), Color32::BLACK)
            .span(5)
            .bg(RD_PEACH)],
    ));
    t2_rows.push((
        row_h,
        [t("号码"), t("中4位"), t("中3位"), t("中2位"), t("中1位")]
            .iter()
            .map(|label| DetailCell::new(*label, Color32::BLACK))
            .collect(),
    ));
    for row in &detail.four_rows {
        let shown = if row.drawn.trim().is_empty() {
            "null".to_owned()
        } else {
            row.drawn.clone()
        };
        let mut cells = vec![DetailCell::new(shown, WD_RED)];
        // levels 下标 0..3 对应中1位..中4位，表格从左到右是中4位..中1位。
        for level in row.levels.iter().rev() {
            match level {
                Some((qty, amount)) => cells.push(DetailCell::new(
                    format!("{qty}|{}", num(*amount)),
                    Color32::BLACK,
                )),
                None => cells.push(DetailCell::new("", Color32::BLACK)),
            }
        }
        t2_rows.push((row_h, cells));
    }
    t2_rows.push((
        row_h,
        vec![
            DetailCell::new(t("中奖金额合计"), Color32::BLACK)
                .span(4)
                .bg(RD_GREEN),
            DetailCell::new(num(detail.four_total), Color32::BLACK).bg(RD_GREEN),
        ],
    ));
    paint_detail_table(
        ui,
        painter,
        at(0.0, layout.t2_top),
        s,
        font_size,
        RD_BORDER,
        &[66.2, 66.2, 66.2, 66.2, 66.2],
        &t2_rows,
    );

    // ---- 2位数中奖情况 ----------------------------------------------------
    let mut t3_rows: Vec<(f32, Vec<DetailCell>)> = Vec::new();
    t3_rows.push((
        row_h,
        vec![
            DetailCell::new(t("2位数中奖情况"), Color32::BLACK),
            DetailCell::new(t("中奖节数"), Color32::BLACK),
            DetailCell::new(t("得奖金额"), Color32::BLACK),
        ],
    ));
    for (place, row) in detail.two_rows.iter().enumerate() {
        let label = [t("一标"), t("二标"), t("三标")][place];
        t3_rows.push((
            row_h,
            vec![
                DetailCell::new(label, Color32::BLACK),
                DetailCell::new(row.quantity.to_string(), Color32::BLACK),
                DetailCell::new(num(row.amount), Color32::BLACK),
            ],
        ));
    }
    t3_rows.push((
        row_h,
        vec![
            DetailCell::new(t("合计"), Color32::BLACK).span(2).bg(RD_GREEN),
            DetailCell::new(num(detail.two_total), Color32::BLACK).bg(RD_GREEN),
        ],
    ));
    paint_detail_table(
        ui,
        painter,
        at(0.0, layout.t3_top),
        s,
        font_size,
        RD_BORDER,
        &[141.6, 94.5, 94.9],
        &t3_rows,
    );

    // ---- 得奖金额 / 是否兑奖 / 兑奖时间 -----------------------------------
    paint_detail_line(
        ui,
        painter,
        at(0.0, layout.prize_cy),
        s,
        font_size,
        &format!("{} ", t("得奖金额:")),
        &format!("${}", num(winning_amount)),
        true,
    );
    let redeemed_text = if order.redeemed {
        t("已兑奖")
    } else {
        t("未兑奖")
    };
    paint_detail_line(
        ui,
        painter,
        at(0.0, layout.redeemed_cy),
        s,
        font_size,
        &format!("{} ", t("是否兑奖:")),
        redeemed_text,
        true,
    );
    paint_detail_line(
        ui,
        painter,
        at(0.0, layout.time_cy),
        s,
        font_size,
        &format!("{} ", t("兑奖时间:")),
        &order.redeemed_at,
        true,
    );

    layout.content_h * s
}

fn order_visible(scope: &Option<String>, order: &Order) -> bool {
    match scope {
        Some(seller) => order.seller == *seller,
        None => true,
    }
}

/// 是否已连接可用的打印设备：设备名为空（含纯空白）视为未连接。
fn printer_ready(device: &str) -> bool {
    !device.trim().is_empty()
}

/// 断开打印机时复位本机连接状态（设备、已连接标记、连接中、待发送字节），
/// 返回复位前是否处于已连接 / 连接中。供侧栏「断开打印机」与蓝牙页「断开连接」共用。
fn reset_printer_link(
    device: &mut String,
    connected: &mut bool,
    connecting: &mut Option<String>,
    pending_print: &mut Option<Vec<u8>>,
) -> bool {
    let was_linked = !device.trim().is_empty() || *connected || connecting.is_some();
    device.clear();
    *connected = false;
    *connecting = None;
    *pending_print = None;
    was_linked
}

/// 本机 `printer_device` 在 Android 上存 `名称|地址`（蓝牙设备名 + MAC），
/// 桌面演示或旧版数据只有名称。取展示名用这个函数。
fn printer_device_name(stored: &str) -> &str {
    stored.split_once('|').map(|(name, _)| name).unwrap_or(stored)
}

/// 取蓝牙设备地址；旧版纯名称数据或空地址返回 None。
fn printer_device_addr(stored: &str) -> Option<&str> {
    stored
        .split_once('|')
        .map(|(_, addr)| addr.trim())
        .filter(|addr| !addr.is_empty())
}

/// 用系统浏览器打开 APK 下载地址：Android 走 `MainActivity.openUrl`，
/// 桌面端调用系统默认浏览器。下载完成后由用户点安装包覆盖安装。
/// 手动「检查更新」的结果归类：有新版 / 已是最新 / 失败原因。
fn version_outcome_result(
    outcome: sync::UpdateCheckOutcome,
) -> Result<Option<sync::UpdateInfo>, String> {
    match outcome {
        sync::UpdateCheckOutcome::Available(info) => Ok(Some(info)),
        sync::UpdateCheckOutcome::UpToDate => Ok(None),
        sync::UpdateCheckOutcome::Error(err) => Err(err),
    }
}

/// 应用内更新包落盘位置：应用私有 files 目录（Android 与 ShareProvider 同根，
/// 安装器经 content:// 读取；桌面端仅用于开发验证）。
fn update_apk_path() -> PathBuf {
    base_data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("update")
        .join("sanbiao-lite-update.apk")
}

fn open_update_url(url: &str) {
    #[cfg(target_os = "android")]
    {
        crate::ime::call_with_string("openUrl", url);
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(all(not(target_os = "android"), not(target_os = "windows")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

/// 把 `receipt_text` 的纯文本小票封装成 ESC/POS 指令流（58mm 热敏机，32 列）。
/// 保留这个无二维码入口供旧测试和桌面文本验证使用。
fn escpos_receipt(receipt: &str) -> Vec<u8> {
    escpos_receipt_with_qr(receipt, None)
}

/// 小票中的 `RECEIPT_QR_MARKER` 会被替换成真实订单二维码的栅格位图，
/// 不会把占位文字打到纸上，也不依赖打印机厂商实现原生 QR 指令。
fn escpos_receipt_with_qr(receipt: &str, qr_payload: Option<&str>) -> Vec<u8> {
    const ESC_INIT: [u8; 2] = [0x1B, 0x40];
    const ALIGN_CENTER: [u8; 3] = [0x1B, 0x61, 0x01];
    const ALIGN_LEFT: [u8; 3] = [0x1B, 0x61, 0x00];
    const BOLD_ON: [u8; 3] = [0x1B, 0x45, 0x01];
    const BOLD_OFF: [u8; 3] = [0x1B, 0x45, 0x00];
    const SIZE_DOUBLE: [u8; 3] = [0x1D, 0x21, 0x11];
    const SIZE_NORMAL: [u8; 3] = [0x1D, 0x21, 0x00];
    const FEED: [u8; 3] = [0x1B, 0x64, 0x04];
    const CUT: [u8; 3] = [0x1D, 0x56, 0x00];

    let mut out = Vec::with_capacity(receipt.len() + 12_000);
    out.extend_from_slice(&ESC_INIT);
    let mut lines = receipt.lines();
    if let Some(first) = lines.next() {
        out.extend_from_slice(&ALIGN_CENTER);
        out.extend_from_slice(&BOLD_ON);
        out.extend_from_slice(&SIZE_DOUBLE);
        out.extend_from_slice(&cp850_encode(first));
        out.push(b'\n');
        out.extend_from_slice(&SIZE_NORMAL);
        out.extend_from_slice(&BOLD_OFF);
        out.extend_from_slice(&ALIGN_LEFT);
    }
    let mut centered = false;
    for line in lines {
        if line == RECEIPT_QR_MARKER {
            if let Some(payload) = qr_payload {
                if let Some(qr) = escpos_qr_raster(payload) {
                    out.extend_from_slice(&qr);
                    centered = true;
                }
            }
            continue;
        }
        if line == "AVISO IMPORTANTE" {
            out.extend_from_slice(&ALIGN_CENTER);
            out.extend_from_slice(&BOLD_ON);
            out.extend_from_slice(&cp850_encode(line));
            out.push(b'\n');
            out.extend_from_slice(&BOLD_OFF);
            centered = true;
            continue;
        }
        let seller = line.len() > 2
            && line.starts_with('-')
            && line.ends_with('-')
            && !line.chars().all(|ch| ch == '-');
        if seller && !centered {
            out.extend_from_slice(&ALIGN_CENTER);
            centered = true;
        }
        out.extend_from_slice(&cp850_encode(line));
        out.push(b'\n');
    }
    out.extend_from_slice(&FEED);
    out.extend_from_slice(&CUT);
    out
}

/// 生成通用 ESC/POS 栅格二维码（`GS v 0`）。包含 4 个模块的静区，
/// 目标宽约 240 dots，适用于常见 58mm / 384 dots 热敏打印机。
fn escpos_qr_raster(payload: &str) -> Option<Vec<u8>> {
    const QUIET_ZONE: usize = 4;
    let matrix = qr_payload_matrix(payload)?;
    let modules = matrix.len() + QUIET_ZONE * 2;
    let scale = (240 / modules).clamp(2, 8);
    let width = modules * scale;
    let row_bytes = width.div_ceil(8);
    let height = width;
    let data_len = row_bytes.checked_mul(height)?;
    let mut out = Vec::with_capacity(11 + data_len + 1);
    // 居中 + GS v 0，模式 0，x/y 尺寸均为小端 16 位。
    out.extend_from_slice(&[0x1B, 0x61, 0x01, 0x1D, 0x76, 0x30, 0x00]);
    out.extend_from_slice(&(row_bytes as u16).to_le_bytes());
    out.extend_from_slice(&(height as u16).to_le_bytes());
    for y in 0..height {
        let module_y = y / scale;
        for byte_x in 0..row_bytes {
            let mut byte = 0_u8;
            for bit in 0..8 {
                let x = byte_x * 8 + bit;
                if x >= width {
                    continue;
                }
                let module_x = x / scale;
                let dark = module_x >= QUIET_ZONE
                    && module_y >= QUIET_ZONE
                    && module_x < modules - QUIET_ZONE
                    && module_y < modules - QUIET_ZONE
                    && matrix[module_y - QUIET_ZONE][module_x - QUIET_ZONE];
                if dark {
                    byte |= 0x80 >> bit;
                }
            }
            out.push(byte);
        }
    }
    out.push(b'\n');
    Some(out)
}

/// 小票文本编码：ASCII 直通；常见西语重音/符号按 CP850 单字节输出（热敏机
/// 默认代码页）；中文等无法表示的字符替换成 `?`，避免打印机乱码。
fn cp850_encode(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii() {
            out.push(ch as u8);
        } else if let Some(byte) = cp850_char(ch) {
            out.push(byte);
        } else {
            out.push(b'?');
        }
    }
    out
}

fn cp850_char(ch: char) -> Option<u8> {
    Some(match ch {
        'Ç' => 0x80,
        'ü' => 0x81,
        'é' => 0x82,
        'â' => 0x83,
        'ä' => 0x84,
        'à' => 0x85,
        'å' => 0x86,
        'ç' => 0x87,
        'ê' => 0x88,
        'ë' => 0x89,
        'è' => 0x8A,
        'ï' => 0x8B,
        'î' => 0x8C,
        'ì' => 0x8D,
        'Ä' => 0x8E,
        'Å' => 0x8F,
        'É' => 0x90,
        'æ' => 0x91,
        'Æ' => 0x92,
        'ô' => 0x93,
        'ö' => 0x94,
        'ò' => 0x95,
        'û' => 0x96,
        'ù' => 0x97,
        'ÿ' => 0x98,
        'Ö' => 0x99,
        'Ü' => 0x9A,
        'ø' => 0x9B,
        '£' => 0x9C,
        'Ø' => 0x9D,
        '×' => 0x9E,
        'ƒ' => 0x9F,
        'á' => 0xA0,
        'í' => 0xA1,
        'ó' => 0xA2,
        'ú' => 0xA3,
        'ñ' => 0xA4,
        'Ñ' => 0xA5,
        'ª' => 0xA6,
        'º' => 0xA7,
        '¿' => 0xA8,
        '®' => 0xA9,
        '¬' => 0xAA,
        '½' => 0xAB,
        '¼' => 0xAC,
        '¡' => 0xAD,
        '«' => 0xAE,
        '»' => 0xAF,
        'Á' => 0xB5,
        'Â' => 0xB6,
        'À' => 0xB7,
        '©' => 0xB8,
        '¢' => 0xBD,
        '¥' => 0xBE,
        'ã' => 0xC6,
        'Ã' => 0xC7,
        'ð' => 0xD0,
        'Ð' => 0xD1,
        'Ê' => 0xD2,
        'Ë' => 0xD3,
        'È' => 0xD4,
        'Í' => 0xD6,
        'Î' => 0xD7,
        'Ï' => 0xD8,
        'Ì' => 0xDE,
        'Ó' => 0xE0,
        'ß' => 0xE1,
        'Ô' => 0xE2,
        'Ò' => 0xE3,
        'õ' => 0xE4,
        'Õ' => 0xE5,
        'µ' => 0xE6,
        'þ' => 0xE7,
        'Þ' => 0xE8,
        'Ú' => 0xE9,
        'Û' => 0xEA,
        'Ù' => 0xEB,
        'ý' => 0xEC,
        'Ý' => 0xED,
        '±' => 0xF1,
        '¾' => 0xF3,
        '¶' => 0xF4,
        '§' => 0xF5,
        '÷' => 0xF6,
        '°' => 0xF8,
        '¨' => 0xF9,
        '·' => 0xFA,
        '¹' => 0xFB,
        '³' => 0xFC,
        '²' => 0xFD,
        _ => return None,
    })
}

fn order_matches(order: &Order, query: &str) -> bool {
    if query.trim().is_empty() {
        return true;
    }
    let query = query.to_lowercase();
    order.id.to_lowercase().contains(&query)
        || order.seller.to_lowercase().contains(&query)
        || order.customer.to_lowercase().contains(&query)
        || order
            .tickets
            .iter()
            .any(|ticket| ticket.number.contains(&query))
}

fn order_day(order: &Order) -> String {
    order
        .date
        .split_whitespace()
        .next()
        .unwrap_or("今天")
        .to_owned()
}

fn matches_drawn(ticket: &Ticket, drawn: &str) -> bool {
    ticket.number == drawn
}

/// Two-digit prize for one ticket line. The prize table holds fixed money per
/// ticket, so the result must never be scaled by the ticket price: a hit on the
/// first draw's last two digits pays $56 whether a ticket costs $0.25 or $1.00.
///
/// The three draws are scored independently, so one line can collect several
/// prizes at once: buying `21` when the draws end in `21` / `21` / `21` pays
/// 56 + 12 + 8 = 76.
fn chance_prize(rules: &Rules, number: &str, quantity: u32) -> f64 {
    (0..3)
        .map(|place| chance_place_prize(rules, number, quantity, place))
        .sum()
}

/// Prize from a single draw only, used by the per-place breakdown table so a
/// multi-hit ticket is counted once per row instead of repeating its total.
fn chance_place_prize(rules: &Rules, number: &str, quantity: u32, place: usize) -> f64 {
    let (drawn, prize) = match place {
        0 => (&rules.drawn_first, rules.chance_first),
        1 => (&rules.drawn_second, rules.chance_second),
        _ => (&rules.drawn_third, rules.chance_third),
    };
    if number == suffix(drawn, 2) {
        quantity as f64 * prize
    } else {
        0.0
    }
}

#[cfg(test)]
mod order_enter_tests;

#[cfg(test)]
mod monthly_tests;

#[cfg(test)]
mod prize_tests;

fn billete_level(number: &str, drawn: &str, place: usize) -> Option<usize> {
    if number == drawn {
        return Some(4);
    }
    if prefix(number, 3) == prefix(drawn, 3) {
        return Some(3);
    }
    if prefix(number, 2) == prefix(drawn, 2) {
        return Some(2);
    }
    if place == 0 && prefix(number, 1) == prefix(drawn, 1) {
        return Some(1);
    }
    None
}

fn local_date_string() -> String {
    local_date_from_seconds(now_local_seconds())
}

/// 票据上的星期名固定用西班牙语（原始小票版式），不随界面语言变化。
fn spanish_weekday_name() -> &'static str {
    const ES: [&str; 7] = [
        "domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado",
    ];
    let days = now_local_seconds().div_euclid(86_400);
    let index = (days + 4).rem_euclid(7) as usize;
    ES[index]
}

/// 下一期开奖日（最近的星期日，含今天）的日期 `YYYY-MM-DD`，纯函数便于测试。
fn next_sunday_date_from_seconds(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let weekday = (days + 4).rem_euclid(7); // 0 = 星期日
    let add = (7 - weekday) % 7;
    local_date_from_seconds((days + add) * 86_400)
}

fn next_sunday_date_string() -> String {
    next_sunday_date_from_seconds(now_local_seconds())
}

/// 从整屏截图里裁出票据区域（`rect` 为 egui 点坐标，按 `ppp` 换算像素）。
fn crop_color_image(
    image: &egui::ColorImage,
    rect: Rect,
    ppp: f32,
) -> Option<egui::ColorImage> {
    let width = image.size[0];
    let height = image.size[1];
    if width == 0 || height == 0 || ppp <= 0.0 {
        return None;
    }
    let x0 = ((rect.min.x * ppp).floor() as i64).clamp(0, width as i64) as usize;
    let y0 = ((rect.min.y * ppp).floor() as i64).clamp(0, height as i64) as usize;
    let x1 = ((rect.max.x * ppp).ceil() as i64).clamp(0, width as i64) as usize;
    let y1 = ((rect.max.y * ppp).ceil() as i64).clamp(0, height as i64) as usize;
    let cw = x1.saturating_sub(x0);
    let ch = y1.saturating_sub(y0);
    if cw == 0 || ch == 0 {
        return None;
    }
    let mut pixels = Vec::with_capacity(cw * ch);
    for y in y0..y1 {
        let start = y * width + x0;
        pixels.extend_from_slice(&image.pixels[start..start + cw]);
    }
    Some(egui::ColorImage {
        size: [cw, ch],
        pixels,
    })
}

/// 电子单右上角的白色分享图标：三个圆点用两条线连起来。
fn paint_share_icon(painter: &egui::Painter, c: Pos2) {
    let color = Color32::WHITE;
    let r = 3.2_f32;
    let left = c + Vec2::new(-8.0_f32, 0.0);
    let top = c + Vec2::new(8.0_f32, -8.0);
    let bottom = c + Vec2::new(8.0_f32, 8.0);
    painter.line_segment([left, top], Stroke::new(2.0_f32, color));
    painter.line_segment([left, bottom], Stroke::new(2.0_f32, color));
    for p in [left, top, bottom] {
        painter.circle_filled(p, r, color);
    }
}

/// 把「已带本地时区偏移」的秒数格式化成本地日期，纯函数便于测试。
fn local_date_from_seconds(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// 落单 / 锁单用的本地时间，精确到秒：`HH:MM:SS`。
fn local_time_secs_from_seconds(seconds: i64) -> String {
    let within = seconds.rem_euclid(86_400);
    let hour = within / 3_600;
    let minute = (within % 3_600) / 60;
    let second = within % 60;
    format!("{hour:02}:{minute:02}:{second:02}")
}

fn local_time_secs_string() -> String {
    local_time_secs_from_seconds(now_local_seconds())
}

/// 落单记录里「次单已删除」用的短时间：`MM/DD HH:MM`（如 `12/18 15:35`）。
fn local_month_day_time(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let (_, month, day) = civil_from_days(days);
    let within = seconds.rem_euclid(86_400);
    let hour = within / 3_600;
    let minute = (within % 3_600) / 60;
    format!("{month:02}/{day:02} {hour:02}:{minute:02}")
}

/// 软删除一笔订单：标作废并记下删除时刻（`MM/DD HH:MM`），列表里据此显示
/// 「次单已删除 …」。
fn mark_order_voided(order: &mut Order, now_seconds: i64) {
    order.voided = true;
    order.voided_at = local_month_day_time(now_seconds);
}

/// 兑奖时间：本地时间 `YYYY-MM-DD HH:MM:SS.mmm`（参考图格式，如
/// `2026-12-17 04:52:40.824`），纯函数便于测试。
fn local_full_timestamp_from(seconds: i64, millis: u32) -> String {
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let within = seconds.rem_euclid(86_400);
    let hour = within / 3_600;
    let minute = (within % 3_600) / 60;
    let second = within % 60;
    format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}.{:03}",
        millis % 1_000
    )
}

fn now_local_timestamp() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    local_full_timestamp_from(now_local_seconds(), now.subsec_millis())
}

/// 标记一笔订单已兑奖并记下兑奖时刻（已兑奖状态与时间随订单一起云同步）。
fn mark_order_redeemed(order: &mut Order, timestamp: String) {
    order.redeemed = true;
    order.redeemed_at = timestamp;
}

fn now_local_seconds() -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    now + 8 * 3_600
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

fn suffix(value: &str, length: usize) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= length {
        value.to_owned()
    } else {
        chars[chars.len() - length..].iter().collect()
    }
}

fn prefix(value: &str, length: usize) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() <= length {
        value.to_owned()
    } else {
        chars[..length].iter().collect()
    }
}

fn money(value: f64) -> String {
    // `-0.0` and sub-cent noise must never print as "$-0.00".
    if value.abs() < 0.005 {
        "$0.00".to_owned()
    } else if value < 0.0 {
        format!("-${:.2}", -value)
    } else {
        format!("${value:.2}")
    }
}

fn save_color_image(path: &Path, image: &egui::ColorImage) -> Result<(), String> {
    let width = image.size[0] as u32;
    let height = image.size[1] as u32;
    let mut pixels = Vec::with_capacity(image.pixels.len() * 4);
    for pixel in &image.pixels {
        pixels.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b(), pixel.a()]);
    }
    let buffer =
        image::RgbaImage::from_raw(width, height, pixels).ok_or("invalid screenshot buffer")?;
    buffer.save(path).map_err(|error| error.to_string())
}

#[cfg(test)]
mod field_tests;

// ---- 落单页参考图复刻：倒计时、票面手绘与输入解析 -------------------------

/// 落单页倒计时右侧的状态文字：已锁单 > 本期锁单时刻 > 未开设新期。
/// 截止时间完全以管理员设置的锁单时刻为准，不再有固定的 15:00 开奖。
fn countdown_badge(rules: &Rules, now_secs: i64) -> Option<String> {
    if order_lock_reason(rules, now_secs).is_some() {
        return Some(t("已锁单").to_owned());
    }
    if let Some(badge) = lock_time_badge(rules) {
        return Some(badge);
    }
    Some(t("未开设新期").to_owned())
}

/// 唯一的下单窗口判定：管理员设置的锁单时刻是唯一权威截止时间。
/// 保存锁单时间 = 开设新的一期；只有当前时间早于该时刻才可以落单。
/// 返回 `Some(原因)` 表示禁止落单：已过锁单时刻给出锁单原因，
/// 未设置合法锁单时刻表示尚未开设新期。返回 `None` 表示窗口开放。
fn ordering_block_reason(rules: &Rules, now_secs: i64) -> Option<String> {
    if let Some(reason) = order_lock_reason(rules, now_secs) {
        return Some(reason);
    }
    if parse_lock_datetime(&rules.order_lock_at).is_none() {
        return Some(t("尚未开设新期（未设置锁单时间）").to_owned());
    }
    None
}

#[cfg(test)]
fn ordering_open(rules: &Rules, now_secs: i64) -> bool {
    ordering_block_reason(rules, now_secs).is_none()
}

/// 把界面上选择的本地时间解析成与 `now_local_seconds()` 同一时区的秒数。
/// 同时接受精确到秒的 `YYYY-MM-DD HH:MM:SS`（19 字符）与旧的 `YYYY-MM-DD HH:MM`
/// （16 字符，秒按 0 处理），保证历史锁单数据同步下来后依然有效。
/// 格式或日期非法返回 `None`，绝不把脏数据当成锁单开关。
fn parse_lock_datetime(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let has_seconds = match bytes.len() {
        16 => false,
        19 => true,
        _ => return None,
    };
    if bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b' '
        || bytes[13] != b':'
        || (has_seconds && bytes[16] != b':')
    {
        return None;
    }
    let digits = |from: usize, to: usize| -> Option<i64> {
        text.get(from..to)?
            .bytes()
            .try_fold(0_i64, |value, byte| {
                if byte.is_ascii_digit() {
                    Some(value * 10 + i64::from(byte - b'0'))
                } else {
                    None
                }
            })
    };
    let year = digits(0, 4)?;
    let month = digits(5, 7)?;
    let day = digits(8, 10)?;
    let hour = digits(11, 13)?;
    let minute = digits(14, 16)?;
    let second = if has_seconds { digits(17, 19)? } else { 0 };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=max_day).contains(&day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil((year, month as u32, day as u32));
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

/// 中奖号码页「锁单时间」的选择器状态：日期走日历弹窗，时间走钟面弹窗，
/// 样式参照安卓系统的日期 / 时间选择对话框。
#[derive(Clone, Copy)]
struct LockPickerState {
    /// 0 关闭，1 日期弹窗，2 时间弹窗。
    open: u8,
    view_year: i64,
    view_month: u32,
    sel_year: i64,
    sel_month: u32,
    sel_day: u32,
    /// 24 小时制。
    hour: u32,
    minute: u32,
    /// 秒（0..59，拨盘按 5 秒刻度选取）。
    second: u32,
    /// 时间弹窗当前拨哪一段：0 小时、1 分钟、2 秒。
    dial_segment: u8,
}

impl Default for LockPickerState {
    fn default() -> Self {
        let (year, month, day) = civil_from_days(now_local_seconds().div_euclid(86_400));
        Self {
            open: 0,
            view_year: year,
            view_month: month,
            sel_year: year,
            sel_month: month,
            sel_day: day,
            hour: 15,
            minute: 0,
            second: 0,
            dial_segment: 0,
        }
    }
}

fn leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap_year(year) => 29,
        2 => 28,
        _ => 30,
    }
}

/// 0 = 周日，…，6 = 周六。
fn weekday_sunday0(year: i64, month: u32, day: u32) -> i64 {
    (days_from_civil((year, month, day)) + 4).rem_euclid(7)
}

/// 点击日期 / 时间字段的样式：白底描边圆角框，右侧下拉箭头，显示已选值。
fn lock_picker_field(
    ui: &mut egui::Ui,
    value: &str,
    placeholder: &str,
    width: f32,
    height: f32,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let fill = if response.hovered() {
        Color32::from_rgb(247, 249, 252)
    } else {
        Color32::WHITE
    };
    let stroke = if response.hovered() {
        Stroke::new(1.0_f32, USER_BLUE.gamma_multiply(0.75))
    } else {
        Stroke::new(1.0_f32, BORDER)
    };
    ui.painter()
        .rect(rect, 5.0, fill, stroke, egui::StrokeKind::Inside);
    let empty = value.is_empty();
    let text = if empty { placeholder } else { value };
    let color = if empty { MUTED } else { INK };
    ui.painter().text(
        Pos2::new(rect.min.x + 11.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        FontId::monospace(14.0),
        color,
    );
    let cx = rect.max.x - 16.0;
    let cy = rect.center().y;
    let arrow = Stroke::new(1.4_f32, MUTED);
    ui.painter()
        .line_segment([Pos2::new(cx - 4.0, cy - 2.0), Pos2::new(cx, cy + 2.5)], arrow);
    ui.painter()
        .line_segment([Pos2::new(cx, cy + 2.5), Pos2::new(cx + 4.0, cy - 2.0)], arrow);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// 画日期 / 时间弹窗。返回 `Some((1, "YYYY-MM-DD"))` 或 `Some((2, "HH:MM"))`
/// 表示点了「确定」，取消、点遮罩或按 Esc 返回 `None`。
/// 往期开奖详情只读抽屉：遮罩 + 白色卡片，X / 点遮罩 / Esc 关闭。
/// 返回 true 表示本帧请求关闭。
fn draw_winners_detail(ctx: &egui::Context, draw: &DrawRecord) -> bool {
    let screen = ctx.screen_rect();
    let scrim_clicked = egui::Area::new(egui::Id::new("win_detail_scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let response = ui.allocate_rect(screen, Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha(140));
            response.clicked()
        })
        .inner;

    let mut close = scrim_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let scale = (screen.width() / 500.0).min(screen.height() / 1100.0);
    let px = |v: f32| v * scale;
    let card = Rect::from_center_size(
        screen.center(),
        Vec2::new(px(410.0), px(940.0)),
    );
    egui::Area::new(egui::Id::new("win_detail_card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(card.min)
        .show(ctx, |ui| {
            let (whole, _) = ui.allocate_exact_size(card.size(), Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(whole, px(8.0), SURFACE);
            let at = |x: f32, y: f32| Pos2::new(card.min.x + px(x), card.min.y + px(y));
            let font = |size: f32| FontId::proportional(size * scale);

            // 右上角关闭 X
            let close_rect = Rect::from_min_size(at(352.0, 26.0), Vec2::new(px(34.0), px(34.0)));
            if ui
                .interact(close_rect, ui.id().with("win_detail_close"), Sense::click())
                .clicked()
            {
                close = true;
            }
            painter.text(
                close_rect.center(),
                Align2::CENTER_CENTER,
                "×",
                font(26.0),
                INK,
            );

            // 2 位数 / 4 位数限制
            let label_y = 78.0_f32;
            painter.text(at(24.0, label_y), Align2::LEFT_TOP, t("2位数限制"), font(13.0), MUTED);
            painter.text(at(214.0, label_y), Align2::LEFT_TOP, t("4 位数限制"), font(13.0), MUTED);
            painter.text(
                at(24.0, label_y + 22.0),
                Align2::LEFT_TOP,
                draw.limit_two.to_string(),
                font(19.0),
                INK,
            );
            painter.text(
                at(214.0, label_y + 22.0),
                Align2::LEFT_TOP,
                draw.limit_four.to_string(),
                font(19.0),
                INK,
            );
            for x in [24.0_f32, 214.0_f32] {
                painter.line_segment(
                    [at(x, label_y + 50.0), at(x + 166.0, label_y + 50.0)],
                    Stroke::new(1.0_f32, BORDER),
                );
            }

            // 锁单时间
            let lock_y = 158.0_f32;
            painter.text(at(24.0, lock_y), Align2::LEFT_TOP, t("锁单时间:"), font(16.0), INK);
            let field_y = lock_y + 28.0;
            let (date_text, time_text) = match draw.lock_at.split_once(' ') {
                Some((d, t)) => (d.to_owned(), t.to_owned()),
                None => (draw.lock_at.clone(), String::new()),
            };
            let draw_field = |x: f32, w: f32, text: &str| {
                let r = Rect::from_min_size(at(x, field_y), Vec2::new(px(w), px(44.0)));
                painter.rect_filled(r, px(5.0), SURFACE);
                painter.rect_stroke(r, px(5.0), Stroke::new(1.0_f32, BORDER), egui::StrokeKind::Outside);
                painter.text(r.center(), Align2::CENTER_CENTER, text, font(15.0), INK);
            };
            draw_field(24.0, 168.0, &date_text);
            draw_field(200.0, 92.0, &time_text);
            let confirm_rect = Rect::from_min_size(at(300.0, field_y), Vec2::new(px(78.0), px(44.0)));
            painter.rect_filled(confirm_rect, px(5.0), BLUE);
            painter.text(confirm_rect.center(), Align2::CENTER_CENTER, t("确认"), font(14.0), Color32::WHITE);

            // 中奖号码 (nacional)
            let prize_y = 250.0_f32;
            painter.text(
                at(24.0, prize_y),
                Align2::LEFT_TOP,
                t("中奖号码: (nacional)"),
                font(17.0),
                CORAL,
            );
            let table_top = prize_y + 32.0;
            let col_w = 118.0_f32;
            let row_h = 44.0_f32;
            let table_left = 24.0_f32;
            for (col, label) in [t("一标"), t("二标"), t("三标")].iter().enumerate() {
                let cell = Rect::from_min_size(
                    at(table_left + col as f32 * col_w, table_top),
                    Vec2::new(px(col_w), px(row_h)),
                );
                painter.rect_filled(cell, 0.0, CARD_BLUE);
                painter.rect_stroke(cell, 0.0, Stroke::new(1.0_f32, BORDER), egui::StrokeKind::Outside);
                painter.text(cell.center(), Align2::CENTER_CENTER, *label, font(15.0), INK);
            }
            let values = [&draw.first, &draw.second, &draw.third];
            for (col, value) in values.iter().enumerate() {
                let cell = Rect::from_min_size(
                    at(table_left + col as f32 * col_w, table_top + row_h),
                    Vec2::new(px(col_w), px(row_h)),
                );
                painter.rect_filled(cell, 0.0, SURFACE);
                painter.rect_stroke(cell, 0.0, Stroke::new(1.0_f32, BORDER), egui::StrokeKind::Outside);
                painter.text(cell.center(), Align2::CENTER_CENTER, value, font(16.0), INK);
            }
            let prize_confirm = Rect::from_min_size(
                at(300.0, table_top + row_h * 2.0 + 10.0),
                Vec2::new(px(78.0), px(44.0)),
            );
            painter.rect_filled(prize_confirm, px(5.0), BLUE);
            painter.text(prize_confirm.center(), Align2::CENTER_CENTER, t("确认"), font(14.0), Color32::WHITE);

            // 锁特别号码
            let locked_y = table_top + row_h * 2.0 + 84.0;
            painter.text(at(24.0, locked_y), Align2::LEFT_TOP, t("锁特别号码:"), font(16.0), INK);
            let plus_rect = Rect::from_min_size(at(300.0, locked_y - 4.0), Vec2::new(px(78.0), px(44.0)));
            painter.rect_filled(plus_rect, px(5.0), BLUE);
            painter.text(plus_rect.center(), Align2::CENTER_CENTER, "+", font(24.0), Color32::WHITE);
            for (row, number) in draw.locked.iter().enumerate() {
                painter.text(
                    at(30.0, locked_y + 40.0 + row as f32 * 30.0),
                    Align2::LEFT_TOP,
                    number,
                    font(15.0),
                    INK,
                );
            }
        });
    close
}

fn draw_lock_picker(ctx: &egui::Context, state: &mut LockPickerState) -> Option<(u8, String)> {
    if state.open == 0 {
        return None;
    }
    let screen = ctx.screen_rect();
    let is_date = state.open == 1;
    let (base_w, base_h) = (330.0_f32, 512.0_f32);
    let s = ((screen.width() - 36.0) / base_w)
        .min((screen.height() - 56.0) / base_h)
        .min(1.45)
        .max(0.35);
    let card = Rect::from_center_size(screen.center(), Vec2::new(base_w * s, base_h * s));
    let px = |v: f32| v * s;
    let at = |x: f32, y: f32| Pos2::new(card.min.x + px(x), card.min.y + px(y));
    let rect_at =
        |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(at(x, y), Vec2::new(px(w), px(h)));
    let font = |size: f32| FontId::proportional(size * s);
    const BLUE: Color32 = Color32::from_rgb(66, 158, 242);
    const BLUE_SOFT: Color32 = Color32::from_rgb(226, 240, 253);
    const THUMB_GRAY: Color32 = Color32::from_rgb(236, 236, 236);

    let mut outcome: Option<(u8, String)> = None;
    let mut close = false;
    let scrim_clicked = egui::Area::new(egui::Id::new("lock_picker_scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let response = ui.allocate_rect(screen, Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha(140));
            response.clicked()
        })
        .inner;
    if scrim_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }

    egui::Area::new(egui::Id::new("lock_picker_card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(card.min)
        .show(ctx, |ui| {
            let (whole, _) = ui.allocate_exact_size(card.size(), Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(
                whole.translate(Vec2::new(0.0, px(2.0))).expand(px(2.0)),
                px(5.0),
                Color32::from_black_alpha(38),
            );
            painter.rect_filled(whole, px(4.0), Color32::WHITE);

            if is_date {
                // ---- 日期弹窗 -------------------------------------------------
                let header = Rect::from_min_size(whole.min, Vec2::new(whole.width(), px(110.0)));
                painter.rect_filled(header, px(4.0), BLUE);
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new(header.min.x, header.max.y - px(8.0)),
                        Vec2::new(header.width(), px(8.0)),
                    ),
                    0.0,
                    BLUE,
                );
                painter.text(
                    at(18.0, 20.0),
                    Align2::LEFT_CENTER,
                    t("选择日期"),
                    font(12.0),
                    Color32::from_white_alpha(235),
                );
                let weekday = t(["周日", "周一", "周二", "周三", "周四", "周五", "周六"]
                    [weekday_sunday0(state.sel_year, state.sel_month, state.sel_day) as usize]);
                let title = crate::tf!("{}月{}日{}", state.sel_month, state.sel_day, td(weekday));
                painter.text(
                    at(18.0, 60.0),
                    Align2::LEFT_CENTER,
                    title,
                    font(30.0),
                    Color32::WHITE,
                );

                // 年月标题 + 下拉小三角 + 上下月箭头。
                let month_label = crate::tf!("{}年{}月", state.view_year, state.view_month);
                painter.text(
                    at(20.0, 136.0),
                    Align2::LEFT_CENTER,
                    month_label.clone(),
                    font(14.0),
                    INK,
                );
                let label_w = painter
                    .layout_no_wrap(month_label, font(14.0), INK)
                    .size()
                    .x;
                let caret_x = at(20.0, 136.0).x + label_w + px(8.0);
                let caret_y = at(20.0, 136.0).y;
                let caret_stroke = Stroke::new(1.4_f32, MUTED);
                painter.line_segment(
                    [
                        Pos2::new(caret_x - px(4.0), caret_y - px(2.0)),
                        Pos2::new(caret_x, caret_y + px(2.5)),
                    ],
                    caret_stroke,
                );
                painter.line_segment(
                    [
                        Pos2::new(caret_x, caret_y + px(2.5)),
                        Pos2::new(caret_x + px(4.0), caret_y - px(2.0)),
                    ],
                    caret_stroke,
                );
                let prev_rect = rect_at(262.0, 120.0, 34.0, 32.0);
                let next_rect = rect_at(296.0, 120.0, 34.0, 32.0);
                if ui
                    .interact(prev_rect, ui.id().with("lp_prev_month"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    if state.view_month > 1 {
                        state.view_month -= 1;
                    } else {
                        state.view_month = 12;
                        state.view_year -= 1;
                    }
                    state.sel_year = state.view_year;
                    state.sel_month = state.view_month;
                    state.sel_day = state.sel_day.min(days_in_month(state.view_year, state.view_month));
                }
                if ui
                    .interact(next_rect, ui.id().with("lp_next_month"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    if state.view_month < 12 {
                        state.view_month += 1;
                    } else {
                        state.view_month = 1;
                        state.view_year += 1;
                    }
                    state.sel_year = state.view_year;
                    state.sel_month = state.view_month;
                    state.sel_day = state.sel_day.min(days_in_month(state.view_year, state.view_month));
                }
                let chevron = Stroke::new(1.8_f32, MUTED);
                let pc = prev_rect.center();
                painter.line_segment(
                    [
                        Pos2::new(pc.x + px(3.0), pc.y - px(5.5)),
                        Pos2::new(pc.x - px(2.5), pc.y),
                    ],
                    chevron,
                );
                painter.line_segment(
                    [
                        Pos2::new(pc.x - px(2.5), pc.y),
                        Pos2::new(pc.x + px(3.0), pc.y + px(5.5)),
                    ],
                    chevron,
                );
                let nc = next_rect.center();
                painter.line_segment(
                    [
                        Pos2::new(nc.x - px(3.0), nc.y - px(5.5)),
                        Pos2::new(nc.x + px(2.5), nc.y),
                    ],
                    chevron,
                );
                painter.line_segment(
                    [
                        Pos2::new(nc.x + px(2.5), nc.y),
                        Pos2::new(nc.x - px(3.0), nc.y + px(5.5)),
                    ],
                    chevron,
                );

                let grid_x = 16.0;
                let col_w = (base_w - grid_x * 2.0) / 7.0;
                for (col, name) in [t("日"), t("一"), t("二"), t("三"), t("四"), t("五"), t("六")].iter().enumerate() {
                    painter.text(
                        at(grid_x + (col as f32 + 0.5) * col_w, 172.0),
                        Align2::CENTER_CENTER,
                        t(*name),
                        font(12.0),
                        MUTED,
                    );
                }
                let grid_y = 196.0;
                let row_h = 42.0;
                let first_weekday = weekday_sunday0(state.view_year, state.view_month, 1) as i64;
                let last_day = days_in_month(state.view_year, state.view_month) as i64;
                let today = civil_from_days(now_local_seconds().div_euclid(86_400));
                for row in 0..6_i64 {
                    for col in 0..7_i64 {
                        let day = row * 7 + col - first_weekday + 1;
                        if !(1..=last_day).contains(&day) {
                            continue;
                        }
                        let center = at(
                            grid_x + (col as f32 + 0.5) * col_w,
                            grid_y + (row as f32 + 0.5) * row_h,
                        );
                        let selected = state.sel_year == state.view_year
                            && state.sel_month == state.view_month
                            && state.sel_day as i64 == day;
                        if selected {
                            painter.circle_filled(center, px(17.0), BLUE);
                        } else if today == (state.view_year, state.view_month, day as u32) {
                            painter.circle_stroke(center, px(16.0), Stroke::new(1.2_f32, BLUE));
                        }
                        painter.text(
                            center,
                            Align2::CENTER_CENTER,
                            day.to_string(),
                            font(15.0),
                            if selected { Color32::WHITE } else { INK },
                        );
                        let hit = Rect::from_center_size(center, Vec2::splat(px(38.0)));
                        if ui
                            .interact(hit, ui.id().with(("lp_day", row, col)), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            state.sel_year = state.view_year;
                            state.sel_month = state.view_month;
                            state.sel_day = day as u32;
                        }
                    }
                }
            } else {
                // ---- 时间弹窗 -------------------------------------------------
                painter.text(
                    at(18.0, 20.0),
                    Align2::LEFT_CENTER,
                    t("选择时间"),
                    font(12.0),
                    MUTED,
                );
                let am_rect = rect_at(14.0, 32.0, 38.0, 28.0);
                let pm_rect = rect_at(14.0, 62.0, 38.0, 28.0);
                let pm = state.hour >= 12;
                for (rect, label, active) in [
                    (am_rect, t("上午"), !pm),
                    (pm_rect, t("下午"), pm),
                ] {
                    if active {
                        painter.rect_filled(rect, px(2.0), BLUE_SOFT);
                    }
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        label,
                        font(13.0),
                        if active { BLUE } else { MUTED },
                    );
                }
                if ui
                    .interact(am_rect, ui.id().with("lp_ampm"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    state.hour %= 12;
                }
                if ui
                    .interact(pm_rect, ui.id().with("lp_ampm_pm"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    state.hour = state.hour % 12 + 12;
                }
                let hour_rect = rect_at(56.0, 32.0, 68.0, 56.0);
                let minute_rect = rect_at(138.0, 32.0, 68.0, 56.0);
                let second_rect = rect_at(220.0, 32.0, 68.0, 56.0);
                let seg = state.dial_segment;
                painter.rect_filled(hour_rect, px(2.0), if seg == 0 { BLUE_SOFT } else { THUMB_GRAY });
                painter.rect_filled(minute_rect, px(2.0), if seg == 1 { BLUE_SOFT } else { THUMB_GRAY });
                painter.rect_filled(second_rect, px(2.0), if seg == 2 { BLUE_SOFT } else { THUMB_GRAY });
                let hour12 = if state.hour % 12 == 0 { 12 } else { state.hour % 12 };
                painter.text(
                    hour_rect.center(),
                    Align2::CENTER_CENTER,
                    hour12.to_string(),
                    font(28.0),
                    if seg == 0 { BLUE } else { INK },
                );
                painter.text(at(126.0, 60.0), Align2::CENTER_CENTER, "：", font(24.0), INK);
                painter.text(
                    minute_rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{:02}", state.minute),
                    font(28.0),
                    if seg == 1 { BLUE } else { INK },
                );
                painter.text(at(208.0, 60.0), Align2::CENTER_CENTER, "：", font(24.0), INK);
                painter.text(
                    second_rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{:02}", state.second),
                    font(28.0),
                    if seg == 2 { BLUE } else { INK },
                );
                if ui
                    .interact(hour_rect, ui.id().with("lp_hour_box"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    state.dial_segment = 0;
                }
                if ui
                    .interact(minute_rect, ui.id().with("lp_minute_box"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    state.dial_segment = 1;
                }
                if ui
                    .interact(second_rect, ui.id().with("lp_second_box"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    state.dial_segment = 2;
                }

                // 钟面：小时 1..12；分钟/秒 00,05,…55。12 个刻度都在外圈。
                let center = at(165.0, 286.0);
                let radius = px(96.0);
                painter.circle_filled(center, radius, Color32::from_rgb(250, 250, 250));
                painter.circle_stroke(
                    center,
                    radius,
                    Stroke::new(1.0_f32, Color32::from_rgb(232, 232, 232)),
                );
                let ring = radius * 0.74;
                let bubble = px(18.0);
                let tick_pos = |index: i64, r: f32| -> Pos2 {
                    let angle = (index as f32) * 30.0_f32.to_radians();
                    center + Vec2::new(angle.sin() * r, -angle.cos() * r)
                };
                let sel_index = if seg == 0 {
                    if hour12 == 12 { 0 } else { hour12 as i64 }
                } else if seg == 1 {
                    (state.minute / 5) as i64
                } else {
                    (state.second / 5) as i64
                };
                let selected_pos = tick_pos(sel_index, ring);
                painter.line_segment([center, selected_pos], Stroke::new(2.0_f32, BLUE));
                painter.circle_filled(center, px(3.5), BLUE);
                for index in 0..12_i64 {
                    let pos = tick_pos(index, ring);
                    let label = if seg == 0 {
                        (if index == 0 { 12 } else { index }).to_string()
                    } else {
                        format!("{:02}", index * 5)
                    };
                    if index == sel_index {
                        painter.circle_filled(pos, bubble, BLUE);
                        painter.text(
                            pos,
                            Align2::CENTER_CENTER,
                            label,
                            font(14.0),
                            Color32::WHITE,
                        );
                    } else {
                        painter.text(
                            pos,
                            Align2::CENTER_CENTER,
                            label,
                            font(if seg == 0 { 14.0 } else { 13.0 }),
                            Color32::from_rgb(50, 50, 50),
                        );
                    }
                }
                let dial_rect = Rect::from_center_size(center, Vec2::splat(radius * 2.3));
                let dial_response = ui
                    .interact(dial_rect, ui.id().with("lp_dial"), Sense::click_and_drag())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if dial_response.clicked() || dial_response.dragged() {
                    if let Some(pos) = dial_response.interact_pointer_pos() {
                        let v = pos - center;
                        if v.length() <= radius * 1.12 {
                            let mut deg = v.x.atan2(-v.y).to_degrees();
                            if deg < 0.0 {
                                deg += 360.0;
                            }
                            let index = ((deg / 30.0).round() as i64).rem_euclid(12);
                            if seg == 0 {
                                let h12 = if index == 0 { 12 } else { index as u32 };
                                state.hour = (h12 % 12) + if pm { 12 } else { 0 };
                                state.dial_segment = 1;
                            } else {
                                let value = (index * 5).rem_euclid(60) as u32;
                                if seg == 1 {
                                    state.minute = value;
                                } else {
                                    state.second = value;
                                }
                            }
                        }
                    }
                }
            }

            // 底部按钮：取消 / 确定。
            let cancel_rect = rect_at(206.0, 468.0, 46.0, 34.0);
            let ok_rect = rect_at(264.0, 468.0, 46.0, 34.0);
            painter.text(
                cancel_rect.center(),
                Align2::CENTER_CENTER,
                t("取消"),
                font(14.0),
                BLUE,
            );
            painter.text(ok_rect.center(), Align2::CENTER_CENTER, t("确定"), font(14.0), BLUE);
            if ui
                .interact(cancel_rect, ui.id().with("lp_cancel"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                close = true;
            }
            if ui
                .interact(ok_rect, ui.id().with("lp_ok"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                if is_date {
                    outcome = Some((
                        1,
                        format!(
                            "{:04}-{:02}-{:02}",
                            state.sel_year, state.sel_month, state.sel_day
                        ),
                    ));
                } else {
                    outcome = Some((
                        2,
                        format!("{:02}:{:02}:{:02}", state.hour, state.minute, state.second),
                    ));
                }
            }
        });

    if let Some(value) = outcome {
        state.open = 0;
        return Some(value);
    }
    if close {
        state.open = 0;
    }
    None
}

/// 中奖页两种锁单操作，点击后先记录动作、弹确认框，确认后才写入 rules。
#[derive(Clone, Debug, PartialEq, Eq)]
enum LockAction {
    /// 保存指定的锁单时间（`YYYY-MM-DD HH:MM[:SS]`）。
    Save(String),
    /// 解除锁单。
    Unlock,
}

impl LockAction {
    /// 确认框正文：告诉用户这一步会造成什么后果。
    fn confirm_text(&self) -> String {
        match self {
            LockAction::Save(value) => {
                crate::tf!("确定把锁单时间设为 {value} 吗？\n到点后所有销售员都不能再落单。", value)
            }
            LockAction::Unlock => t("确定解除锁单吗？\n确认后恢复落单。").to_owned(),
        }
    }

    /// 确认后真正写入 `rules.order_lock_at` 的值。
    fn resolved_value(&self, _now_secs: i64) -> String {
        match self {
            LockAction::Save(value) => value.clone(),
            LockAction::Unlock => String::new(),
        }
    }

    /// 确认后的提示文案。
    fn done_message(&self, value: &str) -> String {
        match self {
            LockAction::Save(_) => crate::tf!("锁单时间已设为 {value}", value),
            LockAction::Unlock => t("已解除锁单").to_owned(),
        }
    }
}

/// 到了锁单时间（含整分）就禁止落单；未设置或时间无法识别一律放行。
fn order_lock_reason(rules: &Rules, now_secs: i64) -> Option<String> {
    if rules.order_lock_at.is_empty() {
        return None;
    }
    let deadline = parse_lock_datetime(&rules.order_lock_at)?;
    if now_secs >= deadline {
        Some(crate::tf!("已于 {} 锁单", rules.order_lock_at))
    } else {
        None
    }
}

/// 从一段自由输入里挑出合法的 2 位 / 4 位号码，顺序保留、去掉重复。
fn parse_locked_numbers(text: &str) -> Vec<String> {
    let mut result: Vec<String> = Vec::new();
    for part in text.split(|c: char| !c.is_ascii_digit()) {
        if (part.len() == 2 || part.len() == 4) && !result.iter().any(|old| old == part) {
            result.push(part.to_owned());
        }
    }
    result
}

/// 锁定号码按位数区分票种：两位锁 Chance，四位锁 Billete。
fn number_is_locked(rules: &Rules, kind: TicketKind, number: &str) -> bool {
    let digits = kind.digits();
    rules
        .locked_numbers
        .iter()
        .any(|locked| locked.len() == digits && locked == number)
}

/// 草稿里可能混进锁单前加入的号码，保存前统一找出来。
fn first_locked_ticket<'a>(rules: &Rules, tickets: &'a [Ticket]) -> Option<&'a str> {
    tickets
        .iter()
        .find(|ticket| number_is_locked(rules, ticket.kind, &ticket.number))
        .map(|ticket| ticket.number.as_str())
}

/// 解析落单输入框里的 `号码*节数` / `号码|节数` / 连写数字三种写法，
/// 返回 `(号码, 节数)`；节数必须大于 0，号码位数由票种决定。
fn parse_ticket_entry(input: &str, kind: TicketKind) -> Result<(String, u32), String> {
    let expected = kind.digits();
    let normalized: String = input
        .chars()
        .filter(|c| *c != '*' && !c.is_whitespace())
        .collect();
    let parts: Vec<&str> = normalized.split('|').collect();
    let bad = || {
        crate::tf!(
            "请输入 {expected} 位号码与节数，例如 {}",
            expected,
            if expected == 2 { "12*3" } else { "5464*1" }
        )
    };
    match parts.as_slice() {
        [number, count]
            if number.len() == expected
                && number.chars().all(|c| c.is_ascii_digit())
                && !count.is_empty()
                && count.chars().all(|c| c.is_ascii_digit()) =>
        {
            match count.parse::<u32>() {
                Ok(quantity) if quantity > 0 => Ok((number.to_string(), quantity)),
                _ => Err(t("号码后的节数无效").to_owned()),
            }
        }
        [text] if text.len() >= expected && text.chars().all(|c| c.is_ascii_digit()) => {
            if text.len() == expected {
                Ok((text.to_string(), 1))
            } else {
                let (number, count) = text.split_at(expected);
                match count.parse::<u32>() {
                    Ok(quantity) if quantity > 0 => Ok((number.to_owned(), quantity)),
                    _ => Err(t("号码后的节数无效").to_owned()),
                }
            }
        }
        _ => Err(bad()),
    }
}

/// 「粘贴号码」弹窗的两种输入格式。
#[derive(Clone, Copy, PartialEq, Eq)]
enum PasteMode {
    /// 号码在前：`05-10` → 05 × 10
    NumberQty,
    /// 数量在前：`10-05` → 05 × 10
    QtyNumber,
}

impl PasteMode {
    /// 左侧输入框为空时的灰色示例文本。
    fn hint(self) -> &'static str {
        match self {
            Self::NumberQty => "00-1\n11-1\n05 15\n1111-1",
            Self::QtyNumber => "1-00\n1-11\n15 05\n1-1111",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::NumberQty => t("号码 - 数量"),
            Self::QtyNumber => t("数量 - 号码"),
        }
    }

    fn example(self) -> &'static str {
        match self {
            Self::NumberQty => "05-10 → 05 × 10",
            Self::QtyNumber => "10-05 → 05 × 10",
        }
    }
}

/// 解析粘贴进来的多行号码文本，返回按号码合并后的票列表。
///
/// 每行一个票，支持这些写法：
/// - `05-10` / `05 15` / `05*10` / `05|10` / `05，10`（分隔符后按模式决定哪边是号码）
/// - 连写数字：`12` → 12 × 1；`123` → 12 × 3；`4213` → 4213 × 1；`42131` → 4213 × 1
/// - 本单复制出来的 `*05*|10`
///
/// 号码必须是 2 位或 4 位纯数字；无效行直接忽略。同一号码多次出现时数量累加，
/// 并保留首次出现的顺序。
fn parse_paste_tickets(input: &str, mode: PasteMode) -> Vec<Ticket> {
    let mut merged: Vec<Ticket> = Vec::new();
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cleaned = trimmed.replace('*', " ");
        let tokens: Vec<&str> = cleaned
            .split(|c: char| {
                c.is_whitespace()
                    || matches!(
                        c,
                        '-' | '—' | '–' | '|' | ',' | '，' | '、' | ':' | '：' | '=' | '×' | 'x' | 'X'
                    )
            })
            .filter(|token| !token.is_empty())
            .collect();
        let parsed = match tokens.as_slice() {
            // 只有一串纯数字才按连写拆分；`05-` 这种缺数量的半截行直接忽略。
            [number] if trimmed.chars().all(|c| c.is_ascii_digit()) => parse_pasted_single(number),
            [a, b] => {
                let (number, qty) = match mode {
                    PasteMode::NumberQty => (*a, *b),
                    PasteMode::QtyNumber => (*b, *a),
                };
                parse_pasted_pair(number, qty)
            }
            _ => None,
        };
        let Some((kind, number, quantity)) = parsed else {
            continue;
        };
        if let Some(existing) = merged
            .iter_mut()
            .find(|ticket| ticket.kind == kind && ticket.number == number)
        {
            existing.quantity = existing.quantity.saturating_add(quantity);
        } else {
            merged.push(Ticket {
                kind,
                number,
                quantity,
            });
        }
    }
    merged
}

/// 单个连写数字串：按位数自动拆成「号码 + 数量」。
fn parse_pasted_single(token: &str) -> Option<(TicketKind, String, u32)> {
    if !token.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let digits = token.len();
    match digits {
        2 => Some((TicketKind::TwoDigit, token.to_owned(), 1)),
        3 => {
            let quantity = token[2..].parse::<u32>().ok()?;
            (quantity > 0).then(|| (TicketKind::TwoDigit, token[..2].to_owned(), quantity))
        }
        4 => Some((TicketKind::FourDigit, token.to_owned(), 1)),
        _ if digits >= 5 => {
            // 优先按 4 位号码拆（42131 → 4213 × 1）；数量解析不出时退回 2 位号码。
            if let Ok(quantity) = token[4..].parse::<u32>() {
                if quantity > 0 {
                    return Some((TicketKind::FourDigit, token[..4].to_owned(), quantity));
                }
            }
            let quantity = token[2..].parse::<u32>().ok()?;
            (quantity > 0).then(|| (TicketKind::TwoDigit, token[..2].to_owned(), quantity))
        }
        _ => None,
    }
}

/// 显式 `号码 数量` 两个 token。
fn parse_pasted_pair(number: &str, qty: &str) -> Option<(TicketKind, String, u32)> {
    if !(number.len() == 2 || number.len() == 4) || !number.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if qty.is_empty() || !qty.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let quantity = qty.parse::<u32>().ok()?;
    if quantity == 0 {
        return None;
    }
    let kind = if number.len() == 2 {
        TicketKind::TwoDigit
    } else {
        TicketKind::FourDigit
    };
    Some((kind, number.to_owned(), quantity))
}

/// 把秒数渲染成 `HH:MM:SS`，负数按 0 处理。
fn seconds_clock_text(secs: i64) -> String {    let s = secs.max(0);
    format!("{:02}:{:02}:{:02}", s / 3_600, (s % 3_600) / 60, s % 60)
}

/// 落单页大倒计时用的「剩余可下单时间」：完全以管理员设置的锁单时刻为准。
/// 锁单时刻是唯一权威截止时间；未设置或非法（尚未开设新期）时返回 0。
fn order_countdown_seconds(rules: &Rules, now_secs: i64) -> i64 {
    match parse_lock_datetime(&rules.order_lock_at) {
        Some(deadline) => (deadline - now_secs).max(0),
        None => 0,
    }
}

/// 落单页顶部时钟文本：未设置合法锁单时刻（尚未开设新期）时显示「未设」，
/// 不再用 00:00:00 误导为「已锁单/已开奖」；已设置则照常显示剩余 HH:MM:SS。
fn order_countdown_text(rules: &Rules, now_secs: i64) -> String {
    if parse_lock_datetime(&rules.order_lock_at).is_none() {
        t("未设").to_owned()
    } else {
        seconds_clock_text(order_countdown_seconds(rules, now_secs))
    }
}

/// 落单页右上角常态显示的「本期锁单时间」徽标文字。管理员在中奖录入页设的
/// 锁单时间经云同步下发到员工端，员工虽进不了中奖页，也能在这里看到具体时点。
/// 只有设置了合法锁单时间才返回，例如「14:30 锁单」；未设置返回 None。
fn lock_time_badge(rules: &Rules) -> Option<String> {
    let _ = parse_lock_datetime(&rules.order_lock_at)?;
    rules
        .order_lock_at
        .split_once(' ')
        .map(|(_, time)| crate::tf!("{time} 锁单", time))
}

/// `--draft 12*3,33*3,5464*1` seeds the order canvas for screenshot checks.
/// Desktop-only convenience: Android has no such argument.
/// Optional `--remark <text>` prefill for screenshot harness runs.
fn remark_argument() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == "--remark")
        .map(|pair| pair[1].clone())
}

fn draft_argument() -> Vec<Ticket> {
    let args: Vec<String> = std::env::args().collect();
    let Some(spec) = args
        .windows(2)
        .find(|pair| pair[0] == "--draft")
        .map(|pair| pair[1].clone())
    else {
        return Vec::new();
    };
    spec.split(',')
        .filter_map(|part| {
            let mut fields = part.split('*').filter(|s| !s.is_empty());
            let number = fields.next()?.trim();
            let quantity: u32 = fields.next().unwrap_or("1").trim().parse().ok()?;
            if number.is_empty()
                || !number.chars().all(|c| c.is_ascii_digit())
                || !(number.len() == 2 || number.len() == 4)
                || quantity == 0
            {
                return None;
            }
            Some(Ticket {
                kind: if number.len() == 2 {
                    TicketKind::TwoDigit
                } else {
                    TicketKind::FourDigit
                },
                number: number.to_owned(),
                quantity,
            })
        })
        .collect()
}

/// 当前日期的星期名，按界面语言返回中 / 英 / 西三种写法。
/// 1970-01-01 是周四，所以索引需要 +4。
fn spanish_weekday() -> &'static str {
    const ZH: [&str; 7] = ["星期日", "星期一", "星期二", "星期三", "星期四", "星期五", "星期六"];
    const EN: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const ES: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
    let days = now_local_seconds().div_euclid(86_400);
    let index = (days + 4).rem_euclid(7) as usize;
    match i18n::current() {
        Language::Chinese => ZH[index],
        Language::English => EN[index],
        Language::Spanish => ES[index],
    }
}

/// `$ 0` for a whole amount, `$ 2.25` otherwise (matches the reference pad).
fn entry_amount(value: f64) -> String {
    let value = if value.abs() < 0.005 { 0.0 } else { value };
    if (value - value.round()).abs() < 0.005 {
        format!("$ {:.0}", value)
    } else {
        format!("$ {value:.2}")
    }
}

fn ticket_value(ticket: &Ticket, rules: &Rules) -> f64 {
    let unit = match ticket.kind {
        TicketKind::TwoDigit => rules.price_two,
        TicketKind::FourDigit => rules.price_four,
    };
    ticket.quantity as f64 * unit
}

fn paint_stopwatch(painter: &egui::Painter, c: Pos2, r: f32) {
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(c.x, c.y - r - 2.0), Vec2::new(r * 0.7, 4.0)),
        1.0,
        Color32::BLACK,
    );
    painter.circle_filled(c, r, Color32::BLACK);
    painter.line_segment(
        [c, Pos2::new(c.x, c.y - r * 0.65)],
        Stroke::new(2.0_f32, Color32::WHITE),
    );
    painter.line_segment(
        [c, Pos2::new(c.x + r * 0.45, c.y + r * 0.1)],
        Stroke::new(2.0_f32, Color32::WHITE),
    );
}

fn paint_tt(painter: &egui::Painter, c: Pos2) {
    painter.text(
        Pos2::new(c.x - 8.0, c.y),
        Align2::LEFT_CENTER,
        "T",
        FontId::proportional(24.0),
        Color32::BLACK,
    );
    painter.text(
        Pos2::new(c.x + 10.0, c.y + 6.0),
        Align2::LEFT_CENTER,
        "T",
        FontId::proportional(14.0),
        Color32::BLACK,
    );
}

/// 兑奖页的扫码角标：四角取景框 + 中间的小方块（参考图片样式）。
fn paint_scan_icon(painter: &egui::Painter, c: Pos2, color: Color32, s: f32) {
    let st = Stroke::new(2.0_f32, color);
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = Pos2::new(c.x + sx * s, c.y + sy * s);
        painter.line_segment(
            [corner, Pos2::new(corner.x - sx * s * 0.62, corner.y)],
            st,
        );
        painter.line_segment(
            [corner, Pos2::new(corner.x, corner.y - sy * s * 0.62)],
            st,
        );
    }
    painter.rect_filled(
        Rect::from_center_size(c, Vec2::splat(s * 0.42)),
        0.0,
        color,
    );
}

fn paint_qr(painter: &egui::Painter, c: Pos2) {
    let s = 10.0;
    let st = Stroke::new(2.2_f32, Color32::BLACK);
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let corner = Pos2::new(c.x + sx * s, c.y + sy * s);
        painter.line_segment([corner, Pos2::new(corner.x - sx * 7.0, corner.y)], st);
        painter.line_segment([corner, Pos2::new(corner.x, corner.y - sy * 7.0)], st);
    }
    painter.rect_filled(Rect::from_center_size(c, Vec2::splat(5.0)), 0.0, Color32::BLACK);
}

/// Faint LNB-style lottery mark in the middle of the ticket canvas.
///
/// `scale` shrinks the whole mark when the keyboard has squeezed the canvas:
/// a fixed 132pt box would otherwise spill over the header and the tool row.
fn paint_lnb_watermark(painter: &egui::Painter, c: Pos2, scale: f32) {
    let s = scale;
    let box_r = Rect::from_center_size(c, Vec2::splat(132.0 * s));
    painter.rect_filled(box_r, 0.0, Color32::from_rgb(230, 230, 230));
    painter.circle_stroke(
        Pos2::new(c.x - 22.0 * s, c.y + 6.0 * s),
        42.0 * s,
        Stroke::new(14.0 * s, Color32::from_rgb(205, 208, 222)),
    );
    painter.circle_stroke(
        Pos2::new(c.x + 4.0 * s, c.y + 6.0 * s),
        34.0 * s,
        Stroke::new(13.0 * s, Color32::from_rgb(236, 208, 208)),
    );
    painter.circle_filled(
        Pos2::new(c.x + 30.0 * s, c.y - 4.0 * s),
        33.0 * s,
        Color32::from_rgb(220, 220, 220),
    );
    painter.text(
        Pos2::new(c.x + 30.0 * s, c.y - 8.0 * s),
        Align2::CENTER_CENTER,
        "LNB",
        FontId::proportional(21.0 * s),
        Color32::from_rgb(160, 170, 200),
    );
    painter.text(
        Pos2::new(c.x + 30.0 * s, c.y + 20.0 * s),
        Align2::CENTER_CENTER,
        "1919",
        FontId::proportional(9.0 * s),
        Color32::from_rgb(180, 180, 180),
    );
    painter.text(
        Pos2::new(c.x - 52.0 * s, c.y + 36.0 * s),
        Align2::LEFT_CENTER,
        "PANAMA",
        FontId::proportional(9.0 * s),
        Color32::WHITE,
    );
}

/// Classic tilted pencil used by the 用户管理 rows: graphite tip at the
/// lower-left, eraser at the upper-right. (The old glyph had its triangle at
/// the upper-right, so it read as a pushpin rather than a pencil.)
fn paint_user_pencil(painter: &egui::Painter, c: Pos2, s: f32) {
    let u = Vec2::new(0.70710678, -0.70710678);
    let v = Vec2::new(0.70710678, 0.70710678);
    let p = |along: f32, across: f32| c + u * (along * s) + v * (across * s);
    let w = 2.8_f32;
    painter.add(egui::Shape::convex_polygon(
        vec![p(-11.0, 0.0), p(-5.0, -w), p(-5.0, w)],
        INK,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![p(-5.0, -w), p(6.0, -w), p(6.0, w), p(-5.0, w)],
        INK,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            p(6.0, -w),
            p(10.0, -w * 0.82),
            p(10.0, w * 0.82),
            p(6.0, w),
        ],
        MUTED,
        Stroke::NONE,
    ));
    painter.line_segment([p(6.0, -w), p(6.0, w)], Stroke::new(1.0 * s, SURFACE));
}

/// Numeric popup entries are free-form strings; an invalid value means zero.
fn parse_user_u32(value: &str) -> u32 {
    value.trim().parse::<u32>().unwrap_or(0)
}

fn paint_cross(painter: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(2.0_f32, color);
    painter.line_segment(
        [Pos2::new(c.x - r, c.y - r), Pos2::new(c.x + r, c.y + r)],
        st,
    );
    painter.line_segment(
        [Pos2::new(c.x + r, c.y - r), Pos2::new(c.x - r, c.y + r)],
        st,
    );
}

fn paint_clipboard(painter: &egui::Painter, c: Pos2) {
    let body = Rect::from_center_size(Pos2::new(c.x, c.y + 2.0), Vec2::new(16.0, 20.0));
    painter.rect(
        body,
        2.0,
        Color32::TRANSPARENT,
        Stroke::new(1.8_f32, Color32::WHITE),
        egui::StrokeKind::Inside,
    );
    painter.rect_filled(
        Rect::from_center_size(Pos2::new(c.x, c.y - 9.0), Vec2::new(7.0, 4.0)),
        1.0,
        Color32::WHITE,
    );
}

/// 备注框里的单行展示文本：空备注返回 `None`（继续显示占位「备注」），
/// 非空时把换行压成空格，供落单页与输入全单页的备注框显示。
fn remark_box_text(remark: &str) -> Option<String> {
    let collapsed: String = remark
        .chars()
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .collect();
    let trimmed = collapsed.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// 单行文本超宽时保留开头并追加省略号，避免备注长文本被硬切。
fn ellipsize_single_line(ui: &egui::Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let measure =
        |s: &str| ui.fonts(|f| f.layout_no_wrap(s.to_owned(), font.clone(), INK).size().x);
    if measure(text) <= max_width {
        return text.to_owned();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate = format!("{}…", chars.iter().collect::<String>());
        if measure(&candidate) <= max_width {
            return candidate;
        }
    }
    "…".to_owned()
}

fn paint_outline_button(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    stroke: Stroke,
    label: &str,
    size: f32,
    color: Color32,
) {
    painter.rect(
        rect,
        radius,
        Color32::WHITE,
        stroke,
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(size),
        color,
    );
}

#[cfg(test)]
mod deadline_tests;

#[cfg(test)]
mod persist_tests;

#[cfg(test)]
mod user_tests;

#[cfg(test)]
mod role_tests;

#[cfg(test)]
mod receipt_tests;

/* ─────────────────── 登录许可：日期解析与拦截口径 ─────────────────── */

#[cfg(test)]
mod license_tests;

#[cfg(test)]
mod linked_seller_tests;

#[cfg(test)]
mod order_lock_tests;

#[cfg(test)]
mod full_entry_tests;

#[cfg(test)]
mod paste_tests;

#[cfg(test)]
mod draw_archive_tests;

#[cfg(test)]
mod people_sales_tests;

#[cfg(test)]
mod voided_order_tests;

#[cfg(test)]
mod winning_tickets_tests;

#[cfg(test)]
mod restore_order_tests;

#[cfg(test)]
mod printer_tests;

#[cfg(test)]
mod redeem_detail_tests;

#[cfg(test)]
mod period_tests;

#[cfg(test)]
mod cjk_font_tests;

#[cfg(test)]
mod drawer_anim_tests;

#[cfg(test)]
mod login_session_tests;

#[cfg(test)]
mod ime_sync_tests;
