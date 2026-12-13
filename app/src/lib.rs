// Library root of the app. The desktop binary (src/main.rs) and the Android
// cdylib (NativeActivity) both enter through this module.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, Grid,
    Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use rusqlite::{params, Connection};

// Palette lifted from the reference screenshots: a warm near-white page, pure
// white chrome, flat grey tables with a wide sand-yellow band as the section
// header, and only four accent fills (green = gain, salmon = loss block, light
// blue = seller card, blue/red = number chips).
const NAV: Color32 = Color32::WHITE;
const NAV_ACTIVE: Color32 = Color32::from_rgb(253, 246, 168);
const NAV_TEXT: Color32 = Color32::from_rgb(26, 26, 26);
const NAV_MUTED: Color32 = Color32::from_rgb(120, 120, 120);
const BG: Color32 = Color32::from_rgb(254, 250, 249);
const SURFACE: Color32 = Color32::WHITE;
const INK: Color32 = Color32::from_rgb(20, 20, 20);
const MUTED: Color32 = Color32::from_rgb(110, 110, 110);
const BORDER: Color32 = Color32::from_rgb(216, 214, 211);
const TEAL: Color32 = Color32::from_rgb(47, 123, 196);
const TEAL_SOFT: Color32 = Color32::from_rgb(232, 240, 250);
const GOLD: Color32 = Color32::from_rgb(214, 164, 46);
const GOLD_SOFT: Color32 = Color32::from_rgb(253, 246, 168);
const CORAL: Color32 = Color32::from_rgb(194, 63, 55);
const CORAL_SOFT: Color32 = Color32::from_rgb(251, 234, 232);
const BLUE: Color32 = Color32::from_rgb(56, 116, 204);
const BLUE_SOFT: Color32 = Color32::from_rgb(230, 238, 250);

/// Flat table container of the summary page.
const CARD_GREY: Color32 = Color32::from_rgb(238, 238, 238);
/// Hairline between table cells.
const TBL_LINE: Color32 = Color32::from_rgb(197, 197, 197);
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
        Text(String, usize),
        Enter,
    }

    fn queue() -> &'static Mutex<Vec<Msg>> {
        static QUEUE: OnceLock<Mutex<Vec<Msg>>> = OnceLock::new();
        QUEUE.get_or_init(|| Mutex::new(Vec::new()))
    }

    fn push(msg: Msg) {
        if let Ok(mut q) = queue().lock() {
            q.push(msg);
        }
    }

    pub fn take() -> Vec<Msg> {
        queue()
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default()
    }

    static WANT: AtomicBool = AtomicBool::new(false);
    static SHOWN: AtomicBool = AtomicBool::new(false);
    static FOCUS_ID: AtomicU64 = AtomicU64::new(0);
    /// Consecutive frames without a focused field, so a one-frame blur while the
    /// user taps around does not slam the keyboard shut.
    static MISSES: AtomicU32 = AtomicU32::new(0);
    const HIDE_AFTER_FRAMES: u32 = 12;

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
    fn call_void(method: &str) {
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

    /// `MainActivity.show(String text, int cursor)` — seed the IME host and raise it.
    fn call_show(text: &str, caret: usize) {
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
        let signature = c"(Ljava/lang/String;I)V";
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
            ];
            call_a(env, class, mid, args.as_ptr());
            describe_exception(env, "show");
        }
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

    /// A text field is focused this frame: make sure the keyboard is up and its
    /// hidden EditText mirrors what Rust draws. Re-seeded whenever a different
    /// field takes over, otherwise the stale host text would be replayed.
    pub fn want(id: u64, text: &str, caret: usize) {
        WANT.store(true, Ordering::Relaxed);
        let same_field = FOCUS_ID.load(Ordering::Relaxed) == id;
        let was_shown = SHOWN.swap(true, Ordering::Relaxed);
        if !was_shown || !same_field {
            FOCUS_ID.store(id, Ordering::Relaxed);
            call_show(text, caret);
        }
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
            call_void("hide");
        }
    }

    /// True while the keyboard is up but no field wants it any more.
    pub fn waiting_to_hide() -> bool {
        SHOWN.load(Ordering::Relaxed) && !WANT.load(Ordering::Relaxed)
    }

    /// Immediate hide, used when the page changes under an open keyboard.
    pub fn force_hide() {
        MISSES.store(0, Ordering::Relaxed);
        if SHOWN.swap(false, Ordering::Relaxed) {
            FOCUS_ID.store(0, Ordering::Relaxed);
            call_void("hide");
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
        push(Msg::Text(value, cursor.max(0) as usize));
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
    let autologin = autologin_argument();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("三标捞多D · 简洁版")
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
                autologin,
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
    match args
        .windows(2)
        .find(|pair| pair[0] == "--page")
        .map(|pair| pair[1].as_str())
    {
        Some("new-order") => Page::NewOrder,
        Some("orders") => Page::Orders,
        Some("redeem") => Page::Redeem,
        Some("winners") => Page::Winners,
        Some("people") => Page::People,
        Some("settings") => Page::Settings,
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

fn autologin_argument() -> bool {
    std::env::args().any(|arg| arg == "--autologin")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Summary,
    NewOrder,
    Orders,
    Redeem,
    Winners,
    People,
    Settings,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Summary => "汇总",
            Self::NewOrder => "落单",
            Self::Orders => "落单记录",
            Self::Redeem => "兑奖",
            Self::Winners => "中奖号码",
            Self::People => "个人销售",
            Self::Settings => "规则设置",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Summary => "按日期查看每日经营数据",
            Self::NewOrder => "录入号码并快速完成一张订单",
            Self::Orders => "搜索、核对与管理已保存的订单",
            Self::Redeem => "处理中奖订单的兑奖状态",
            Self::Winners => "录入开奖号码并查看当前中奖结果",
            Self::People => "维护销售人员和门店资料",
            Self::Settings => "集中调整价格、限量、赔率与佣金",
        }
    }

    /// Menu order inside the corner drawer, mirroring the reference screenshot.
    fn menu() -> [Page; 7] {
        [
            Self::Summary,
            Self::NewOrder,
            Self::Orders,
            Self::Redeem,
            Self::Winners,
            Self::People,
            Self::Settings,
        ]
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
            Self::TwoDigit => "2 位数",
            Self::FourDigit => "4 位数",
        }
    }
}

#[derive(Clone)]
struct Ticket {
    kind: TicketKind,
    number: String,
    quantity: u32,
}

#[derive(Clone)]
struct Order {
    id: String,
    date: String,
    seller: String,
    customer: String,
    tickets: Vec<Ticket>,
    total: f64,
    commission: f64,
    redeemed: bool,
}

struct Seller {
    name: String,
    store: String,
    commission_rate: f64,
    active: bool,
}

#[derive(Clone)]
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

struct Rules {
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
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            price_two: 0.25,
            price_four: 1.0,
            limit_two: 4000,
            limit_four: 40,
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
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OrderFilter {
    All,
    Open,
    Redeemed,
}

#[derive(Clone)]
struct Account {
    username: String,
    password: String,
    store: String,
}

struct App {
    page: Page,
    rules: Rules,
    orders: Vec<Order>,
    sellers: Vec<Seller>,
    stores: Vec<Store>,
    draft_tickets: Vec<Ticket>,
    entry_kind: TicketKind,
    entry_number: String,
    /// 备注 / 电子单小窗口与备注内容（落单页）。
    order_remark: String,
    remark_open: bool,
    draft_slip_open: bool,
    order_search: String,
    order_filter: OrderFilter,
    redeem_search: String,
    selected_order: Option<usize>,
    print_order: Option<usize>,
    bluetooth_window: bool,
    editing_order: Option<usize>,
    edit_tickets: Vec<Ticket>,
    toast: Option<String>,
    new_user_name: String,
    new_user_store: String,
    new_user_commission: f64,
    new_store_name: String,
    new_store_manager: String,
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
    auth_username: String,
    auth_password: String,
    auth_error: Option<String>,
    db: Option<Connection>,
    screenshot_path: Option<PathBuf>,
    frame_count: u64,
    screenshot_requested: bool,
    screenshot_saved: bool,
    /// Batch-delete mode for the orders page: every row grows a checkbox and the
    /// per-row trash button is gone, so a mis-tap can no longer wipe an order.
    batch_mode: bool,
    /// Ticked order indices while `batch_mode` is on. Indices stay valid because
    /// the list is not mutated until the batch is confirmed.
    batch_selected: std::collections::BTreeSet<usize>,
    /// Set when the user asks to delete the ticked rows.
    batch_confirm: bool,
    /// Bumped on every page change: text fields compare it against the epoch
    /// they were focused in, so changing tabs never re-opens the keyboard.
    focus_epoch: u64,
    /// Set by `set_page`; applied at the start of the next frame.
    pending_focus_reset: bool,
    /// Inertia for the main scroll area (touch fling).
    fling: Fling,
    /// `--scroll <px>`: pins the scroll offset so a tall page can be captured
    /// in several screenshots. Only set by the dev screenshot path.
    initial_scroll: Option<f32>,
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

impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot_path: Option<PathBuf>,
        initial_page: Page,
        autologin: bool,
    ) -> Self {
        configure_fonts(&cc.egui_ctx);
        configure_style(&cc.egui_ctx);

        let (db, rules, sellers, stores, orders) = Self::open_state();
        let summary_date = orders
            .iter()
            .map(order_day)
            .filter(|day| day != "今天")
            .max()
            .unwrap_or_default();

        Self {
            page: initial_page,
            rules,
            orders,
            sellers,
            stores,
            draft_tickets: draft_argument(),
            entry_kind: TicketKind::TwoDigit,
            entry_number: String::new(),
            order_remark: String::new(),
            remark_open: false,
            draft_slip_open: false,
            order_search: String::new(),
            order_filter: OrderFilter::All,
            redeem_search: String::new(),
            selected_order: None,
            print_order: None,
            bluetooth_window: false,
            editing_order: None,
            edit_tickets: Vec::new(),
            toast: None,
            new_user_name: String::new(),
            new_user_store: "中心店".to_owned(),
            new_user_commission: 0.05,
            new_store_name: String::new(),
            new_store_manager: String::new(),
            accounts: seed_accounts(),
            current_user: if autologin {
                Some("admin".to_owned())
            } else {
                None
            },
            current_store: if autologin {
                "中心店".to_owned()
            } else {
                String::new()
            },
            summary_date,
            summary_store: "所有店铺".to_owned(),
            summary_seller: "全部销售员".to_owned(),
            summary_sort_by_number: true,
            drawer_open: std::env::args().any(|arg| arg == "--drawer"),
            auth_username: String::new(),
            auth_password: String::new(),
            auth_error: None,
            db,
            screenshot_path,
            frame_count: 0,
            screenshot_requested: false,
            screenshot_saved: false,
            batch_mode: false,
            batch_selected: std::collections::BTreeSet::new(),
            batch_confirm: false,
            focus_epoch: 0,
            pending_focus_reset: false,
            fling: Fling::default(),
            initial_scroll: scroll_argument(),
        }
    }

    fn open_state() -> (Option<Connection>, Rules, Vec<Seller>, Vec<Store>, Vec<Order>) {
        let mut rules = Rules::default();
        let mut sellers = seed_sellers();
        let mut stores = seed_stores();
        let mut orders = seed_orders(&rules);
        let db = Connection::open(database_path()).ok();
        if let Some(connection) = &db {
            init_schema(connection);
            load_rules(connection, &mut rules);
            load_orders(connection, &mut orders);
            load_sellers(connection, &mut sellers);
            load_stores(connection, &mut stores);
        }

        (db, rules, sellers, stores, orders)
    }

    fn total_sales(&self) -> f64 {
        self.orders.iter().map(|order| order.total).sum()
    }

    fn total_commission(&self) -> f64 {
        self.orders.iter().map(|order| order.commission).sum()
    }

    fn order_winnings(&self, order: &Order) -> f64 {
        order
            .tickets
            .iter()
            .map(|ticket| self.ticket_winnings(ticket))
            .sum()
    }

    fn ticket_winnings(&self, ticket: &Ticket) -> f64 {
        match ticket.kind {
            TicketKind::TwoDigit => self.chance_ticket_winnings(ticket),
            TicketKind::FourDigit => self.billete_ticket_winnings(ticket),
        }
    }

    fn chance_ticket_winnings(&self, ticket: &Ticket) -> f64 {
        chance_prize(&self.rules, ticket.number.trim(), ticket.quantity)
    }

    fn billete_ticket_winnings(&self, ticket: &Ticket) -> f64 {
        let number = ticket.number.trim();
        let drawn = [
            self.rules.drawn_first.as_str(),
            self.rules.drawn_second.as_str(),
            self.rules.drawn_third.as_str(),
        ];
        let best = drawn
            .iter()
            .enumerate()
            .map(|(place, drawn)| self.billete_place_prize(number, drawn, place))
            .fold(0.0_f64, f64::max);
        ticket.quantity as f64 * best
    }

    /// Billete is compared strictly from the first digit: a ticket only wins
    /// when its leading digits match the draw, so a four-digit number is never
    /// split into a tail match ("last 2 digits") to produce a prize.
    fn billete_place_prize(&self, number: &str, drawn: &str, place: usize) -> f64 {
        if number == drawn {
            return match place {
                0 => self.rules.four_first_full,
                1 => self.rules.four_second_full,
                _ => self.rules.four_third_full,
            };
        }

        if prefix(number, 3) == prefix(drawn, 3) {
            return match place {
                0 => self.rules.four_first_three,
                1 => self.rules.four_second_three,
                _ => self.rules.four_third_three,
            };
        }

        if prefix(number, 2) == prefix(drawn, 2) {
            return match place {
                0 => self.rules.four_first_two,
                1 => self.rules.four_second_two,
                _ => self.rules.four_third_two,
            };
        }

        if place == 0 && prefix(number, 1) == prefix(drawn, 1) {
            self.rules.four_first_last
        } else {
            0.0
        }
    }

    fn total_unredeemed(&self) -> f64 {
        self.orders
            .iter()
            .filter(|order| !order.redeemed)
            .map(|order| self.order_winnings(order))
            .sum()
    }

    fn total_redeemed(&self) -> f64 {
        self.orders
            .iter()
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
        #[cfg(target_os = "android")]
        {
            let height = ime::keyboard_height();
            if height > 4.0 {
                egui::TopBottomPanel::bottom("keyboard_gap")
                    .exact_height(height)
                    .resizable(false)
                    .frame(Frame::new().fill(BG))
                    .show(ctx, |_| {});
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = ctx;
        }
    }

    fn set_page(&mut self, page: Page) {
        if self.page != page {
            // Leaving a page must drop the text focus: otherwise the old field
            // keeps "sticky" focus on Android and the soft keyboard pops right
            // back up over the new page.
            self.pending_focus_reset = true;
            self.focus_epoch = self.focus_epoch.wrapping_add(1);
        }
        self.page = page;
        self.selected_order = None;
        self.toast = None;
        self.drawer_open = false;
        self.remark_open = false;
        self.draft_slip_open = false;
        // Batch ticks are tied to a visible list, so they must not survive a page
        // change — stale indices could delete the wrong rows.
        self.batch_mode = false;
        self.batch_selected.clear();
        self.batch_confirm = false;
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
            ui.label(RichText::new("三标捞多D").size(22.0).strong().color(INK));
            ui.add_space(1.0);
            ui.label(RichText::new("简洁经营台").size(11.5).color(MUTED));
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
                        ui.label(RichText::new("登录").size(17.0).strong().color(INK));
                        ui.add_space(2.0);
                        ui.label(RichText::new("用门店账号进入经营台").size(11.0).color(MUTED));
                        ui.add_space(18.0);

                        auth_field_label(ui, "用户名");
                        ui.add_space(6.0);
                        let user_field = soft_text_field(
                            ui,
                            user_id,
                            &mut self.auth_username,
                            "请输入用户名",
                            false,
                            46.0,
                        );
                        if user_field.changed {
                            self.auth_error = None;
                        }
                        ui.add_space(14.0);

                        auth_field_label(ui, "密码");
                        ui.add_space(6.0);
                        let pass_field = soft_text_field(
                            ui,
                            pass_id,
                            &mut self.auth_password,
                            "请输入密码",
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
                            && !self.auth_password.is_empty();
                        let button = egui::Button::new(
                            RichText::new("登录").size(14.0).strong().color(Color32::WHITE),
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
                        if pressed || user_field.submitted || pass_field.submitted {
                            self.submit_auth();
                        }
                    });
                });
        });
    }

    fn submit_auth(&mut self) {
        let username = self.auth_username.trim().to_owned();
        let password = self.auth_password.clone();
        if let Some(account) = self
            .accounts
            .iter()
            .find(|account| account.username == username && account.password == password)
            .cloned()
        {
            self.current_user = Some(account.username.clone());
            self.current_store = account.store;
            self.auth_error = None;
            self.clear_auth_fields();
            self.set_page(Page::Summary);
            // The login page is gone, so the keyboard must go with it: `set_page`
            // only resets focus when the page actually changed, which it did not
            // here (summary is the default page).
            #[cfg(target_os = "android")]
            ime::force_hide();
        } else {
            self.auth_error = Some("用户名或密码不正确".to_owned());
        }
    }

    fn clear_auth_fields(&mut self) {
        self.auth_username.clear();
        self.auth_password.clear();
    }

    fn logout(&mut self) {
        self.current_user = None;
        self.current_store.clear();
        self.clear_auth_fields();
        self.auth_error = None;
        self.page = Page::Summary;
    }

    /// Wide-screen rail: the same panel as the phone drawer, minus the slide.
    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let height = ui.available_height();
        self.drawer_body(ui, width, height, true, false);
    }

    /// Phone drawer: scrim plus a sliding panel anchored to the left edge.
    ///
    /// The drawer is painted into the foreground layer so it covers the top bar
    /// exactly like the reference screenshot, and the scrim swallows taps that
    /// would otherwise reach the page underneath.
    fn drawer_overlay(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let anim = ctx.animate_bool_with_time(egui::Id::new("drawer_slide"), self.drawer_open, 0.15);
        if anim <= 0.002 {
            return;
        }
        let width = (screen.width() * 0.68).min(320.0);
        let offset = -width * (1.0 - anim);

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
            egui::Area::new(egui::Id::new("drawer_scrim"))
                .order(egui::Order::Foreground)
                .fixed_pos(scrim_min)
                .show(ctx, |ui| {
                    let response = ui.allocate_rect(scrim_rect, Sense::click());
                    ui.painter().rect_filled(
                        scrim_rect,
                        0.0,
                        Color32::from_black_alpha((132.0 * anim) as u8),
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
            .show(ctx, |ui| {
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
            for step in 0..7 {
                let alpha = (30 - step * 4).max(0) as u8;
                painter.line_segment(
                    [
                        Pos2::new(whole.right() + step as f32, whole.top()),
                        Pos2::new(whole.right() + step as f32, whole.bottom()),
                    ],
                    Stroke::new(1.0_f32, Color32::from_black_alpha(alpha)),
                );
            }
        }
        let pad = if rail { 14.0 } else { 26.0 };
        let mut y = whole.top() + if rail { 20.0 } else { 30.0 };

        let avatar = Rect::from_min_size(
            Pos2::new(whole.left() + pad, y),
            Vec2::splat(if rail { 46.0 } else { 70.0 }),
        );
        paint_money_tree(&painter, avatar);
        let text_x = avatar.right() + if rail { 12.0 } else { 16.0 };
        painter.text(
            Pos2::new(text_x, avatar.top() + if rail { 12.0 } else { 18.0 }),
            Align2::LEFT_CENTER,
            self.nav_name(),
            FontId::proportional(if rail { 16.0 } else { 18.5 }),
            INK,
        );
        let role_y = avatar.top() + if rail { 32.0 } else { 48.0 };
        painter.text(
            Pos2::new(text_x, role_y),
            Align2::LEFT_CENTER,
            self.nav_role(),
            FontId::proportional(if rail { 12.0 } else { 13.5 }),
            MUTED,
        );
        let rule_y = role_y + if rail { 14.0 } else { 18.0 };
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

        let item_h = if rail { 42.0 } else { 46.0 };
        for page in Page::menu() {
            let row = Rect::from_min_size(Pos2::new(whole.left(), y), Vec2::new(width, item_h));
            let response = ui.interact(row, ui.id().with(("menu", page.title())), Sense::click());
            if self.page == page {
                painter.rect_filled(row, 0.0, NAV_ACTIVE);
            } else if response.hovered() {
                painter.rect_filled(row, 0.0, Color32::from_rgb(247, 246, 244));
            }
            painter.text(
                Pos2::new(row.left() + pad, row.center().y),
                Align2::LEFT_CENTER,
                page.title(),
                FontId::proportional(16.0),
                INK,
            );
            if response.clicked() {
                self.set_page(page);
            }
            y += item_h;
        }

        let logout = Rect::from_min_size(
            Pos2::new(whole.left(), whole.bottom() - 50.0),
            Vec2::new(width, 44.0),
        );
        let response = ui.interact(logout, ui.id().with("logout"), Sense::click());
        painter.text(
            Pos2::new(logout.left() + pad, logout.center().y),
            Align2::LEFT_CENTER,
            "退出登录",
            FontId::proportional(15.0),
            RED_FIG,
        );
        if response.clicked() {
            self.logout();
        }
    }

    fn nav_name(&self) -> String {
        self.current_user
            .clone()
            .unwrap_or_else(|| "未登录".to_owned())
    }

    fn nav_role(&self) -> String {
        if self.nav_name() == "admin" {
            "管理员".to_owned()
        } else {
            "销售员".to_owned()
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let mobile = ui.available_width() < 620.0;
        Frame::new()
            .fill(SURFACE)
            .inner_margin(Margin {
                left: 0,
                right: 0,
                top: 4,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if mobile {
                        if menu_button(ui).clicked() {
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
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("退出登录").size(12.5).color(RED_FIG),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            self.logout();
                        }
                        ui.add_space(10.0);
                        if bluetooth_icon_button(ui).clicked() {
                            self.bluetooth_window = true;
                        }
                    });
                });
            });
        ui.add_space(if mobile { 8.0 } else { 14.0 });
    }

    fn summary_page(&mut self, ui: &mut egui::Ui) {
        self.summary_filters(ui);
        ui.add_space(10.0);

        let picked = self
            .summary_orders()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let orders: Vec<&Order> = picked.iter().collect();
        let rate = self.summary_rate();

        let mut two_qty = 0_u32;
        let mut two_sales = 0.0_f64;
        let mut four_qty = 0_u32;
        let mut four_sales = 0.0_f64;
        let mut winnings = 0.0_f64;
        for order in &orders {
            for ticket in &order.tickets {
                let quantity = ticket.quantity as f64;
                match ticket.kind {
                    TicketKind::TwoDigit => {
                        two_qty += ticket.quantity;
                        two_sales += quantity * self.rules.price_two;
                    }
                    TicketKind::FourDigit => {
                        four_qty += ticket.quantity;
                        four_sales += quantity * self.rules.price_four;
                    }
                }
                winnings += self.ticket_winnings(ticket);
            }
        }
        let two_commission = two_sales * rate;
        let four_commission = four_sales * rate;
        let turnover = two_sales + four_sales;
        let commission = two_commission + four_commission;
        let income = turnover - commission;
        let profit = income - winnings;
        let redeemed: f64 = orders
            .iter()
            .filter(|order| order.redeemed)
            .map(|order| self.order_winnings(order))
            .sum();
        let unredeemed = winnings - redeemed;

        Frame::new()
            .fill(CARD_GREY)
            .corner_radius(14.0)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                draw_table(
                    ui,
                    &[TRow::wide(vec![
                        TCell::label("日期"),
                        TCell::figure(self.summary_date.clone()),
                        TCell::label("期数"),
                        TCell::figure(period_number(&self.rules.event_name)),
                    ])],
                );
                ui.add_space(10.0);

                // ── 两位数 ────────────────────────────────────────────────
                let mut rows = Vec::new();
                rows.push(TRow::band("两位数中奖情况", 4.0));
                rows.push(TRow::head(&["落单节数", "落单金额", "佣金", "兑奖前收入"]));
                rows.push(TRow::body(vec![
                    TCell::plain(two_qty),
                    TCell::figure(plain(two_sales)),
                    TCell::figure(plain(two_commission)),
                    TCell::figure(plain(two_sales - two_commission)),
                ]));
                rows.push(TRow::band("中奖情况", 4.0));
                rows.push(TRow::head(&["等级", "号码", "节数", "金额"]));
                let mut two_prize_total = 0.0_f64;
                for (place, label) in ["一标", "二标", "三标"].iter().enumerate() {
                    let drawn = match place {
                        0 => &self.rules.drawn_first,
                        1 => &self.rules.drawn_second,
                        _ => &self.rules.drawn_third,
                    };
                    let number = if drawn.trim().is_empty() {
                        "null".to_owned()
                    } else {
                        suffix(drawn, 2)
                    };
                    let mut quantity = 0_u32;
                    let mut amount = 0.0_f64;
                    for order in &orders {
                        for ticket in &order.tickets {
                            if ticket.kind != TicketKind::TwoDigit {
                                continue;
                            }
                            if ticket.number.trim() == number {
                                let prize = chance_place_prize(
                                    &self.rules,
                                    ticket.number.trim(),
                                    ticket.quantity,
                                    place,
                                );
                                if prize > 0.0 {
                                    quantity += ticket.quantity;
                                    amount += prize;
                                }
                            }
                        }
                    }
                    two_prize_total += amount;
                    rows.push(TRow::body(vec![
                        TCell::plain_text(label.to_string()),
                        TCell::figure(number).red(),
                        TCell::plain(quantity),
                        TCell::figure(num(amount)),
                    ]));
                }
                rows.push(TRow::half("中奖金额合计", num(two_prize_total), None));
                let two_profit = two_sales - two_commission - two_prize_total;
                rows.push(TRow::half(
                    "两位数盈亏",
                    plain(two_profit),
                    Some(if two_profit >= 0.0 { CELL_GREEN } else { CELL_SALMON }),
                ));
                draw_table(ui, &rows);
                ui.add_space(10.0);

                // ── 四位数 ────────────────────────────────────────────────
                draw_table(
                    ui,
                    &[
                        TRow::band("四位数中奖情况", 4.0),
                        TRow::head(&["落单节数", "落单金额", "佣金", "兑奖前收入"]),
                        TRow::body(vec![
                            TCell::plain(four_qty),
                            TCell::figure(plain(four_sales)),
                            TCell::figure(plain(four_commission)),
                            TCell::figure(plain(four_sales - four_commission)),
                        ]),
                    ],
                );
                ui.add_space(10.0);

                let mut rows = Vec::new();
                rows.push(TRow::band("中奖情况", 5.0));
                rows.push(TRow::head(&["号码", "中4位", "中3位", "中2位", "中1位"]));
                let mut four_prize_total = 0.0_f64;
                for place in 0..3 {
                    let drawn = match place {
                        0 => self.rules.drawn_first.clone(),
                        1 => self.rules.drawn_second.clone(),
                        _ => self.rules.drawn_third.clone(),
                    };
                    let shown = if drawn.trim().is_empty() {
                        "null".to_owned()
                    } else {
                        drawn.clone()
                    };
                    let mut cells = vec![TCell::figure(shown).red()];
                    for level in 1..=4 {
                        let mut quantity = 0_u32;
                        let mut amount = 0.0_f64;
                        for order in &orders {
                            for ticket in &order.tickets {
                                if ticket.kind != TicketKind::FourDigit {
                                    continue;
                                }
                                if billete_level(&ticket.number, &drawn, place) == Some(level) {
                                    quantity += ticket.quantity;
                                    amount +=
                                        self.billete_place_prize(&ticket.number, &drawn, place);
                                }
                            }
                        }
                        four_prize_total += amount;
                        cells.push(TCell::figure(format!("{quantity}|{}", num(amount))));
                    }
                    rows.push(TRow::body(cells));
                }
                rows.push(TRow::half("中奖金额合计", num(four_prize_total), None));
                let four_profit = four_sales - four_commission - four_prize_total;
                rows.push(TRow::half(
                    "四位数盈亏",
                    plain(four_profit),
                    Some(if four_profit >= 0.0 { CELL_GREEN } else { CELL_SALMON }),
                ));
                draw_table(ui, &rows);
                ui.add_space(10.0);

                // ── 本期合计 ──────────────────────────────────────────────
                let tone = if profit >= 0.0 { CELL_GREEN } else { CELL_SALMON };
                let rects = draw_table(
                    ui,
                    &[
                        TRow::pair(
                            TCell::label("本期合计盈亏").tint(CELL_SALMON),
                            TCell::figure(money(profit)).tint(tone),
                        ),
                        TRow::pair(
                            TCell::label("已兑奖金额").tint(CELL_SALMON),
                            TCell::figure(money(redeemed)).tint(CELL_SALMON),
                        ),
                        TRow::pair(
                            TCell::label("未兑奖金额").tint(CELL_SALMON),
                            TCell::figure(money(unredeemed)).tint(CELL_SALMON),
                        ),
                        TRow::wide(vec![TCell::link("点击查看中奖信息").tint(CELL_SALMON)]),
                    ],
                );
                if let Some(link) = rects.last() {
                    if ui
                        .interact(*link, ui.id().with("summary_winners"), Sense::click())
                        .clicked()
                    {
                        self.set_page(Page::Winners);
                    }
                }
                ui.add_space(10.0);

                // ── 当前销售员 ────────────────────────────────────────────
                draw_table(
                    ui,
                    &[
                        TRow::pair_blue("日期:", self.summary_date.clone()),
                        TRow::pair_blue("销售员:", self.summary_seller.clone()),
                        TRow::new(
                            vec![
                                TCell::label("总销量").tint(CARD_BLUE),
                                TCell::label(format!("佣金 {}%", (rate * 100.0).round() as i64))
                                    .tint(CARD_BLUE),
                                TCell::label("中奖金额合计").tint(CARD_BLUE),
                                TCell::label("收入").tint(CARD_BLUE),
                            ],
                            40.0,
                        ),
                        TRow::new(
                            vec![
                                TCell::figure(plain(turnover)).tint(CARD_BLUE),
                                TCell::figure(plain(commission)).tint(CARD_BLUE),
                                TCell::figure(plain(winnings)).tint(CARD_BLUE),
                                TCell::figure(plain(income)).tint(CARD_BLUE),
                            ],
                            40.0,
                        ),
                    ],
                );
                ui.add_space(14.0);

                // ── 号码排序 / 打印 ───────────────────────────────────────
                ui.horizontal(|ui| {
                    let label = if self.summary_sort_by_number {
                        "按号码排序›"
                    } else {
                        "按销量排序›"
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(label).size(12.5).color(LINK_BLUE),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        self.summary_sort_by_number = !self.summary_sort_by_number;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if printer_icon_button(ui).clicked() {
                            self.bluetooth_window = true;
                        }
                    });
                });
                ui.add_space(8.0);

                let mut chips: Vec<(u8, String, u32, bool)> = Vec::new();
                for order in &orders {
                    for ticket in &order.tickets {
                        let kind = match ticket.kind {
                            TicketKind::TwoDigit => 0_u8,
                            TicketKind::FourDigit => 1_u8,
                        };
                        let win = self.ticket_winnings(ticket) > 0.0;
                        match chips
                            .iter_mut()
                            .find(|(k, n, _, _)| *k == kind && n == &ticket.number)
                        {
                            Some(slot) => {
                                slot.2 += ticket.quantity;
                                slot.3 |= win;
                            }
                            None => chips.push((kind, ticket.number.clone(), ticket.quantity, win)),
                        }
                    }
                }
                if self.summary_sort_by_number {
                    chips.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                } else {
                    chips.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
                }
                if chips.is_empty() {
                    ui.label(
                        RichText::new("当日没有落单号码")
                            .size(12.0)
                            .color(MUTED),
                    );
                } else {
                    draw_chips(ui, &chips);
                }
            });
        ui.add_space(18.0);
    }

    /// Date / store / seller filters, laid out like the reference: one wide date
    /// field with the round re-query button, then two half-width pickers.
    fn summary_filters(&mut self, ui: &mut egui::Ui) {
        let dates = self.available_dates();
        if self.summary_date.is_empty() {
            if let Some(latest) = dates.last() {
                self.summary_date = latest.clone();
            }
        }
        let mut date_options: Vec<String> = dates.iter().rev().cloned().collect();
        date_options.retain(|date| !date.is_empty());

        let mut stores = vec!["所有店铺".to_owned()];
        stores.extend(self.stores.iter().map(|store| store.name.clone()));

        let mut sellers = vec!["全部销售员".to_owned()];
        sellers.extend(
            self.sellers
                .iter()
                .filter(|seller| {
                    self.summary_store == "所有店铺" || seller.store == self.summary_store
                })
                .map(|seller| seller.name.clone()),
        );
        if !sellers.iter().any(|name| name == &self.summary_seller) {
            self.summary_seller = "全部销售员".to_owned();
        }

        let gap = 10.0;
        // A full-width date field looks stretched on a wide window, so the filter
        // block keeps a comfortable max width and stays left aligned.
        let full = ui.available_width().min(560.0);
        let button = 44.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            select_field(
                ui,
                "summary_date",
                full - button - gap,
                &mut self.summary_date,
                &date_options,
                false,
            );
            if round_query_button(ui).clicked() {
                self.toast = Some("数据已刷新".to_owned());
            }
        });
        ui.add_space(8.0);
        let half = (full - gap) * 0.5;
        let store_dim = self.summary_store == "所有店铺";
        let seller_dim = self.summary_seller == "全部销售员";
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            select_field(
                ui,
                "summary_store",
                half,
                &mut self.summary_store,
                &stores,
                store_dim,
            );
            select_field(
                ui,
                "summary_seller",
                half,
                &mut self.summary_seller,
                &sellers,
                seller_dim,
            );
        });
    }

    fn available_dates(&self) -> Vec<String> {
        let mut dates: Vec<String> = self
            .orders
            .iter()
            .map(order_day)
            .filter(|day| !day.is_empty())
            .collect();
        dates.sort();
        dates.dedup();
        dates
    }

    fn summary_orders(&self) -> Vec<&Order> {
        self.orders
            .iter()
            .filter(|order| order_day(order) == self.summary_date)
            .filter(|order| {
                self.summary_store == "所有店铺"
                    || self.sellers.iter().any(|seller| {
                        seller.name == order.seller && seller.store == self.summary_store
                    })
            })
            .filter(|order| {
                self.summary_seller == "全部销售员" || order.seller == self.summary_seller
            })
            .collect()
    }

    /// Commission rate shown everywhere on the summary page: the picked seller's
    /// own rate, or the global rule when the whole team is selected.
    fn summary_rate(&self) -> f64 {
        if self.summary_seller == "全部销售员" {
            return self.rules.seller_commission;
        }
        self.sellers
            .iter()
            .find(|seller| seller.name == self.summary_seller)
            .map(|seller| seller.commission_rate)
            .unwrap_or(self.rules.seller_commission)
    }

    /// Phone "落单" screen, rebuilt to match the reference screenshot: a live
    /// countdown to the 15:00 draw, a grey ticket canvas holding removable
    /// number chips, and the two-row action pad. All geometry is hand-painted so
    /// the layout stays identical on a 400pt phone and on a wide desktop window.
    fn new_order_page(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width().min(400.0);
        let count_h = 56.0;
        let gap_card = 16.0;
        let tools_h = 46.0;
        let gap_pad = 10.0;
        let row_h = 46.0;
        let row_gap = 6.0;
        // Everything but the ticket canvas has a fixed height. When the soft
        // keyboard takes the lower part of the screen the canvas shrinks, so
        // the countdown, header, chips and action pad all stay visible - the
        // reference screenshots do exactly this instead of scrolling away.
        let fixed_h = count_h + gap_card + tools_h + gap_pad + row_h + row_gap + row_h + 12.0;
        let viewport_h = ui.clip_rect().height();
        let card_h = (viewport_h - fixed_h).clamp(180.0, 500.0);
        let total_h = fixed_h + card_h;
        let (area, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width().max(w), total_h), Sense::hover());
        let left = area.left() + (area.width() - w) * 0.5;
        let top = area.top();
        let painter = ui.painter().clone();
        let open = draw_countdown_seconds() > 0;

        // ---- countdown to today's 15:00 draw -------------------------------
        let count_rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(w, count_h));
        let clock = countdown_text();
        let count_font = FontId::proportional(26.0);
        let galley = ui
            .fonts(|f| f.layout_no_wrap(clock.clone(), count_font, Color32::BLACK));
        let icon_w = 30.0;
        let start = left + (w - (icon_w + 6.0 + galley.size().x)) * 0.5;
        let cy = top + count_h * 0.5;
        paint_stopwatch(&painter, Pos2::new(start + icon_w * 0.5, cy), 13.0);
        // The reference uses a heavy black face; our font has no bold cut, so
        // the glyphs are stamped a few times with sub-pixel offsets.
        for (dx, dy) in [(0.0, 0.0), (0.7, 0.0), (0.0, 0.7)] {
            painter.galley(
                Pos2::new(start + icon_w + 6.0 + dx, cy - galley.size().y * 0.5 + dy),
                galley.clone(),
                Color32::BLACK,
            );
        }
        if !open {
            painter.text(
                Pos2::new(count_rect.right() - 4.0, cy),
                Align2::RIGHT_CENTER,
                "已截止",
                FontId::proportional(12.0),
                ENTRY_ORDER_RED,
            );
        }

        // ---- grey ticket canvas --------------------------------------------
        let card = Rect::from_min_size(Pos2::new(left, top + count_h), Vec2::new(w, card_h));
        painter.rect_filled(card, 0.0, ENTRY_CARD);
        let head_h = 72.0;
        let head = Rect::from_min_size(card.min, Vec2::new(w, head_h));
        let cx = left + w * 0.5;
        paint_tt(&painter, Pos2::new(left + 20.0, head.center().y));
        paint_qr(&painter, Pos2::new(left + w - 34.0, head.center().y));

        let title_font = FontId::proportional(17.0);
        let weekday = spanish_weekday();
        let g1 = ui.fonts(|f| f.layout_no_wrap(weekday.to_owned(), title_font.clone(), ENTRY_RED));
        let g2 = ui.fonts(|f| {
            f.layout_no_wrap(" (Nacional)".to_owned(), title_font.clone(), ENTRY_GREEN)
        });
        let g1w = g1.size().x;
        let line1_w = g1w + g2.size().x;
        painter.galley(Pos2::new(cx - line1_w * 0.5, head.top() + 8.0), g1, ENTRY_RED);
        painter.galley(
            Pos2::new(cx - line1_w * 0.5 + g1w, head.top() + 8.0),
            g2,
            ENTRY_GREEN,
        );
        let date_g = ui.fonts(|f| {
            f.layout_no_wrap(local_date_string(), title_font.clone(), ENTRY_RED)
        });
        painter.galley(
            Pos2::new(cx - date_g.size().x * 0.5, head.top() + 33.0),
            date_g,
            ENTRY_RED,
        );
        painter.line_segment(
            [
                Pos2::new(card.left(), head.bottom()),
                Pos2::new(card.right(), head.bottom()),
            ],
            Stroke::new(1.0_f32, Color32::from_rgb(210, 210, 210)),
        );

        // Faint lottery watermark sits behind the chips, centered in the space
        // below the header (anchoring it to the whole card would let it cover
        // the date once the canvas shrinks for the keyboard).
        let canvas = Rect::from_min_max(Pos2::new(card.left(), head.bottom()), card.max);
        paint_lnb_watermark(&painter, canvas.center());

        // ---- number chips (3 per row, × removes one ticket) -----------------
        let chip_pad = 14.0;
        let chip_gap = 8.0;
        let chip_h = 38.0;
        let chip_w = (w - chip_pad * 2.0 - chip_gap * 2.0) / 3.0;
        let mut remove_index = None;
        for (index, ticket) in self.draft_tickets.iter().enumerate() {
            let col = index % 3;
            let row = index / 3;
            let chip = Rect::from_min_size(
                Pos2::new(
                    left + chip_pad + col as f32 * (chip_w + chip_gap),
                    head.bottom() + 14.0 + row as f32 * (chip_h + 10.0),
                ),
                Vec2::new(chip_w, chip_h),
            );
            painter.rect_filled(chip, 5.0, Color32::WHITE);
            painter.text(
                Pos2::new(chip.left() + 10.0, chip.center().y),
                Align2::LEFT_CENTER,
                format!("*{}*|{}", ticket.number, ticket.quantity),
                FontId::proportional(16.0),
                ENTRY_PURPLE,
            );
            let cross = Pos2::new(chip.right() - 15.0, chip.center().y);
            paint_cross(&painter, cross, 6.0, ENTRY_ORDER_RED);
            if ui
                .interact(
                    Rect::from_center_size(cross, Vec2::splat(28.0)),
                    ui.id().with(("chip_remove", index)),
                    Sense::click(),
                )
                .clicked()
            {
                remove_index = Some(index);
            }
        }
        if let Some(index) = remove_index {
            self.draft_tickets.remove(index);
        }

        // ---- 备注 / clipboard / 电子单 --------------------------------------
        let tools_y = card.bottom() + gap_card;
        let tool_gap = 8.0;
        let clip_w = 64.0;
        let side_w = (w - clip_w - tool_gap * 2.0) * 0.5;
        let r_note = Rect::from_min_size(Pos2::new(left, tools_y), Vec2::new(side_w, tools_h));
        let r_clip = Rect::from_min_size(
            Pos2::new(r_note.right() + tool_gap, tools_y),
            Vec2::new(clip_w, tools_h),
        );
        let r_slip = Rect::from_min_size(
            Pos2::new(r_clip.right() + tool_gap, tools_y),
            Vec2::new(side_w, tools_h),
        );
        paint_outline_button(
            &painter,
            r_note,
            23.0,
            Stroke::new(1.0_f32, Color32::from_rgb(150, 150, 150)),
            "备注",
            16.0,
            Color32::from_rgb(90, 90, 90),
        );
        painter.rect_filled(r_clip, 12.0, ENTRY_BLUE_DARK);
        paint_clipboard(&painter, r_clip.center());
        paint_outline_button(
            &painter,
            r_slip,
            23.0,
            Stroke::new(1.6_f32, Color32::BLACK),
            "电子单",
            16.0,
            Color32::BLACK,
        );
        if ui
            .interact(r_note, ui.id().with("note_btn"), Sense::click())
            .clicked()
        {
            self.remark_open = true;
        }
        if ui
            .interact(r_clip, ui.id().with("clip_btn"), Sense::click())
            .clicked()
        {
            let mut text = format!("{} {}\n", spanish_weekday(), local_date_string());
            for ticket in &self.draft_tickets {
                text.push_str(&format!(
                    "*{}*|{}\n",
                    ticket.number, ticket.quantity
                ));
            }
            text.push_str(&format!("合计 {}", money(self.draft_total())));
            ui.ctx().copy_text(text);
            self.toast = Some("本单已复制到剪贴板".to_owned());
        }
        if ui
            .interact(r_slip, ui.id().with("slip_btn"), Sense::click())
            .clicked()
        {
            self.draft_slip_open = true;
        }

        // ---- action pad -----------------------------------------------------
        let pad_y = tools_y + tools_h + gap_pad;
        let left_col = 84.0;
        let right_col = 90.0;
        let col_gap = 7.0;
        let mid_x = left + left_col + col_gap;
        let mid_w = w - left_col - right_col - col_gap * 2.0;
        let right_x = mid_x + mid_w + col_gap;

        let r_amount = Rect::from_min_size(Pos2::new(left, pad_y), Vec2::new(left_col, row_h));
        painter.text(
            Pos2::new(left + 20.0, r_amount.center().y),
            Align2::LEFT_CENTER,
            entry_amount(self.draft_total()),
            FontId::proportional(18.0),
            ENTRY_AMOUNT_RED,
        );
        let r_kind = Rect::from_min_size(
            Pos2::new(left, pad_y + row_h + row_gap),
            Vec2::new(left_col, row_h),
        );
        painter.text(
            Pos2::new(left + 20.0, r_kind.center().y),
            Align2::LEFT_CENTER,
            format!("{}>", self.entry_kind.label().replace(' ', "")),
            FontId::proportional(16.0),
            CHIP_BLUE,
        );
        if ui
            .interact(r_kind, ui.id().with("kind_toggle"), Sense::click())
            .clicked()
        {
            self.entry_kind = match self.entry_kind {
                TicketKind::TwoDigit => TicketKind::FourDigit,
                TicketKind::FourDigit => TicketKind::TwoDigit,
            };
            self.entry_number.clear();
        }

        let half = (mid_w - 4.0) * 0.5;
        let r_order = Rect::from_min_size(Pos2::new(mid_x, pad_y), Vec2::new(half, row_h));
        let r_delete = Rect::from_min_size(
            Pos2::new(mid_x + half + 4.0, pad_y),
            Vec2::new(half, row_h),
        );
        painter.rect_filled(r_order, 5.0, ENTRY_ORDER_RED);
        painter.text(
            r_order.center(),
            Align2::CENTER_CENTER,
            "落单",
            FontId::proportional(15.0),
            Color32::WHITE,
        );
        painter.rect_filled(r_delete, 5.0, ENTRY_GREY);
        painter.text(
            r_delete.center(),
            Align2::CENTER_CENTER,
            "删除",
            FontId::proportional(15.0),
            Color32::BLACK,
        );
        if ui
            .interact(r_order, ui.id().with("order_btn"), Sense::click())
            .clicked()
        {
            if !open {
                self.toast = Some("今日 15:00 已开奖，不能继续落单".to_owned());
            } else if self.draft_tickets.is_empty() {
                self.toast = Some("请先添加号码".to_owned());
            } else {
                self.save_order();
            }
        }
        if ui
            .interact(r_delete, ui.id().with("delete_btn"), Sense::click())
            .clicked()
            && !self.draft_tickets.is_empty()
        {
            self.draft_tickets.clear();
            self.toast = Some("已清空本单号码".to_owned());
        }

        let r_confirm = Rect::from_min_size(
            Pos2::new(right_x, pad_y),
            Vec2::new(right_col, row_h * 2.0 + row_gap),
        );
        painter.rect_filled(
            r_confirm,
            5.0,
            if open { ENTRY_BLUE } else { Color32::from_rgb(176, 186, 199) },
        );
        painter.text(
            r_confirm.center(),
            Align2::CENTER_CENTER,
            "确定",
            FontId::proportional(15.0),
            Color32::WHITE,
        );
        if ui
            .interact(r_confirm, ui.id().with("confirm_btn"), Sense::click())
            .clicked()
        {
            if !open {
                self.toast = Some("今日 15:00 已开奖，不能继续落单".to_owned());
            } else if !self.entry_number.trim().is_empty() {
                self.add_draft_ticket();
            }
        }

        let r_input = Rect::from_min_size(
            Pos2::new(mid_x, pad_y + row_h + row_gap),
            Vec2::new(mid_w, row_h),
        );
        let mut submitted = false;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(r_input), |ui| {
            let out = soft_text_field_styled(
                ui,
                egui::Id::new("order_number"),
                &mut self.entry_number,
                "",
                false,
                FieldStyle::new()
                    .height(row_h)
                    .width(mid_w)
                    .text_size(17.0)
                    .radius(5.0)
                    .focus_color(CHIP_BLUE)
                    .border_color(CHIP_BLUE),
            );
            submitted = out.submitted;
        });
        if submitted {
            if !open {
                self.toast = Some("今日 15:00 已开奖，不能继续落单".to_owned());
            } else if !self.entry_number.trim().is_empty() {
                self.add_draft_ticket();
            }
        }

        // Small helper windows live on their own layers, so they can be opened
        // from inside the scrolling page without disturbing its layout.
        let ctx = ui.ctx().clone();
        if self.remark_open {
            let mut visible = self.remark_open;
            let mut remark = self.order_remark.clone();
            egui::Window::new("备注")
                .open(&mut visible)
                .collapsible(false)
                .resizable(false)
                .default_width(300.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    soft_text_field_styled(
                        ui,
                        egui::Id::new("order_remark"),
                        &mut remark,
                        "输入本单备注",
                        false,
                        FieldStyle::new(),
                    );
                });
            self.order_remark = remark;
            self.remark_open = visible;
        }
        if self.draft_slip_open {
            let mut visible = self.draft_slip_open;
            let tickets = self.draft_tickets.clone();
            let total = self.draft_total();
            egui::Window::new("电子单")
                .open(&mut visible)
                .collapsible(false)
                .resizable(false)
                .default_width(300.0)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    ui.label(
                        RichText::new(format!("{}  {}", spanish_weekday(), local_date_string()))
                            .size(14.0)
                            .color(ENTRY_RED),
                    );
                    ui.separator();
                    if tickets.is_empty() {
                        ui.label(RichText::new("本单还没有号码").size(12.5).color(MUTED));
                    } else {
                        for ticket in &tickets {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "*{}*|{}",
                                        ticket.number, ticket.quantity
                                    ))
                                    .size(14.0)
                                    .color(ENTRY_PURPLE),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(money(ticket_value(ticket, &self.rules)))
                                            .size(12.5)
                                            .color(MUTED),
                                    );
                                });
                            });
                        }
                    }
                    ui.separator();
                    ui.label(
                        RichText::new(format!("合计 {}", money(total)))
                            .size(16.0)
                            .color(ENTRY_AMOUNT_RED),
                    );
                });
            self.draft_slip_open = visible;
        }
    }

    fn add_draft_ticket(&mut self) {
        let input = self.entry_number.trim();
        let expected = self.entry_kind.digits();
        // The reference screen writes a ticket as `*12*|3` (number * | 节数).
        // Accept that form plus the older "123" shorthand: strip the stars,
        // then either split on `|` or take the trailing digits as the count.
        let normalized: String = input
            .chars()
            .filter(|c| *c != '*' && !c.is_whitespace())
            .collect();
        let parts: Vec<&str> = normalized.split('|').collect();
        let bad = || {
            format!(
                "请输入 {expected} 位号码与节数，例如 {}",
                if expected == 2 { "12*3" } else { "5464*1" }
            )
        };
        let (number, quantity) = match parts.as_slice() {
            [number, count]
                if number.len() == expected
                    && number.chars().all(|c| c.is_ascii_digit())
                    && !count.is_empty()
                    && count.chars().all(|c| c.is_ascii_digit()) =>
            {
                match count.parse::<u32>() {
                    Ok(quantity) if quantity > 0 => (number.to_string(), quantity),
                    _ => {
                        self.toast = Some("号码后的节数无效".to_owned());
                        return;
                    }
                }
            }
            [text] if text.len() >= expected && text.chars().all(|c| c.is_ascii_digit()) => {
                if text.len() == expected {
                    (text.to_string(), 1)
                } else {
                    let (number, count) = text.split_at(expected);
                    match count.parse::<u32>() {
                        Ok(quantity) if quantity > 0 => (number.to_owned(), quantity),
                        _ => {
                            self.toast = Some("号码后的节数无效".to_owned());
                            return;
                        }
                    }
                }
            }
            _ => {
                self.toast = Some(bad());
                return;
            }
        };
        if number == "13" || number == "44" || number == "1949" {
            self.toast = Some("此号码已锁定".to_owned());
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
            self.toast = Some(format!("超过本店限购数量：{limit}"));
        } else {
            self.toast = Some("号码已加入订单".to_owned());
        }
        self.entry_number.clear();
    }

    fn save_order(&mut self) {
        // The 15:00 draw is a hard cutoff: never persist an order afterwards.
        if draw_countdown_seconds() <= 0 {
            self.toast = Some("今日 15:00 已开奖，不能继续落单".to_owned());
            return;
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
            self.toast = Some("订单数量超过设置中的限购数量".to_owned());
            return;
        }
        let total = self.draft_total();
        let next = self.orders.len() + 187;
        let order = Order {
            id: format!("127-{next:04}"),
            date: format!("{} {}", local_date_string(), local_time_string()),
            seller: "陈晨".to_owned(),
            customer: "现场客户".to_owned(),
            tickets: std::mem::take(&mut self.draft_tickets),
            total,
            commission: total * self.rules.seller_commission,
            redeemed: false,
        };
        self.orders.insert(0, order);
        self.toast = Some("落单已保存".to_owned());
    }

    fn orders_page(&mut self, ui: &mut egui::Ui) {
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                if ui.available_width() < 620.0 {
                    soft_text_field_styled(
                        ui,
                        egui::Id::new("order_search"),
                        &mut self.order_search,
                        "搜索单号、销售人员或号码",
                        false,
                        FieldStyle::new(),
                    );
                    ui.horizontal(|ui| {
                        filter_button(ui, &mut self.order_filter, OrderFilter::All, "全部");
                        filter_button(ui, &mut self.order_filter, OrderFilter::Open, "未兑奖");
                        filter_button(ui, &mut self.order_filter, OrderFilter::Redeemed, "已兑奖");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("共 {} 笔", self.filtered_orders().len()))
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        soft_text_field_styled(
                            ui,
                            egui::Id::new("order_search"),
                            &mut self.order_search,
                            "搜索单号、销售人员或号码",
                            false,
                            FieldStyle::new().width(320.0),
                        );
                        ui.add_space(4.0);
                        filter_button(ui, &mut self.order_filter, OrderFilter::All, "全部");
                        filter_button(ui, &mut self.order_filter, OrderFilter::Open, "未兑奖");
                        filter_button(ui, &mut self.order_filter, OrderFilter::Redeemed, "已兑奖");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("共 {} 笔", self.filtered_orders().len()))
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        });
                    });
                }
                ui.add_space(12.0);
                let indices = self.filtered_order_indices();
                // Snapshot the batch state: the row widgets below need it while
                // the surrounding closure already holds `&mut self`.
                let batch_mode = self.batch_mode;
                let batch_selected = self.batch_selected.clone();
                let mut toggle_all = false;
                let mut leave_batch = false;
                let mut ask_delete = false;
                let mut enter_batch = false;
                let mut all_ticked = false;
                if batch_mode {
                    let total = indices.len();
                    let ticked_any = indices
                        .iter()
                        .filter(|index| batch_selected.contains(*index))
                        .count();
                    all_ticked = total > 0 && ticked_any == total;
                    ui.horizontal(|ui| {
                        if batch_check(ui, all_ticked) {
                            toggle_all = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(if all_ticked { "取消全选" } else { "全选" })
                                        .size(11.5)
                                        .strong()
                                        .color(INK),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            toggle_all = true;
                        }
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!("已选 {ticked_any} 笔"))
                                .size(11.0)
                                .color(MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let ready = ticked_any > 0;
                            let delete_button = ui.add(
                                egui::Button::new(
                                    RichText::new(format!("删除 {ticked_any} 笔"))
                                        .size(11.5)
                                        .strong()
                                        .color(if ready { Color32::WHITE } else { MUTED }),
                                )
                                .fill(if ready {
                                    CORAL
                                } else {
                                    Color32::from_rgb(238, 236, 230)
                                })
                                .corner_radius(7.0)
                                .min_size(Vec2::new(88.0, 30.0)),
                            );
                            if ready && delete_button.clicked() {
                                ask_delete = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("取消").size(11.5).color(INK))
                                        .fill(Color32::from_rgb(240, 239, 233))
                                        .corner_radius(7.0)
                                        .min_size(Vec2::new(58.0, 30.0)),
                                )
                                .clicked()
                            {
                                leave_batch = true;
                            }
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("删除订单").size(11.0).color(CORAL),
                                    )
                                    .fill(SURFACE)
                                    .stroke(Stroke::new(1.0_f32, CORAL.gamma_multiply(0.45)))
                                    .corner_radius(7.0)
                                    .min_size(Vec2::new(74.0, 28.0)),
                                )
                                .clicked()
                            {
                                enter_batch = true;
                            }
                        });
                    });
                }
                if toggle_all {
                    for index in &indices {
                        if all_ticked {
                            self.batch_selected.remove(index);
                        } else {
                            self.batch_selected.insert(*index);
                        }
                    }
                }
                if enter_batch {
                    self.batch_mode = true;
                    self.batch_selected.clear();
                }
                if leave_batch {
                    self.batch_mode = false;
                    self.batch_selected.clear();
                }
                if ask_delete {
                    self.batch_confirm = true;
                }
                ui.add_space(10.0);
                let mut edit_index = None;
                if ui.available_width() < 620.0 {
                    for index in indices {
                        let order = &self.orders[index];
                        let mut tick = false;
                        let ticked_row = batch_mode && batch_selected.contains(&index);
                        Frame::new()
                            .fill(if ticked_row {
                                Color32::from_rgb(252, 241, 236)
                            } else {
                                Color32::from_rgb(250, 249, 244)
                            })
                            .stroke(if ticked_row {
                                Stroke::new(1.0_f32, CORAL.gamma_multiply(0.45))
                            } else {
                                Stroke::new(1.0_f32, BORDER)
                            })
                            .corner_radius(7.0)
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if batch_mode {
                                        if batch_check(ui, batch_selected.contains(&index)) {
                                            tick = true;
                                        }
                                    }
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&order.id).size(12.5).strong().color(INK),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {}",
                                                order.seller, order.date
                                            ))
                                            .size(10.5)
                                            .color(MUTED),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if !batch_mode {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("查看").size(10.5).color(BLUE),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                self.selected_order = Some(index);
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("修改").size(10.5).color(TEAL),
                                                    )
                                                    .frame(false),
                                                )
                                                .clicked()
                                            {
                                                edit_index = Some(index);
                                            }
                                        }
                                        status_pill(ui, order.redeemed);
                                        ui.label(
                                            RichText::new(money(order.total))
                                                .size(12.0)
                                                .strong()
                                                .color(INK),
                                        );
                                    });
                                });
                                ui.label(
                                    RichText::new(
                                        order
                                            .tickets
                                            .iter()
                                            .map(|ticket| ticket.number.as_str())
                                            .collect::<Vec<_>>()
                                            .join(" · "),
                                    )
                                    .size(11.0)
                                    .monospace()
                                    .color(MUTED),
                                );
                            });
                        if tick {
                            if batch_selected.contains(&index) {
                                self.batch_selected.remove(&index);
                            } else {
                                self.batch_selected.insert(index);
                            }
                        }
                        ui.add_space(8.0);
                    }
                } else {
                    // The checkbox column only exists in batch mode, and a grid's
                    // column widths are cached under its id — hence the two ids.
                    Grid::new(if batch_mode {
                        "orders_table_batch"
                    } else {
                        "orders_table"
                    })
                        .num_columns(if batch_mode { 7 } else { 6 })
                        .spacing([18.0, 12.0])
                        .striped(true)
                        .show(ui, |ui| {
                            if batch_mode {
                                table_header(ui, "");
                            }
                            table_header(ui, "单号");
                            table_header(ui, "销售人员");
                            table_header(ui, "号码");
                            table_header(ui, "金额");
                            table_header(ui, "状态");
                            table_header(ui, "操作");
                            ui.end_row();
                            for index in indices {
                                let order = &self.orders[index];
                                if batch_mode {
                                    if batch_check(ui, batch_selected.contains(&index)) {
                                        if batch_selected.contains(&index) {
                                            self.batch_selected.remove(&index);
                                        } else {
                                            self.batch_selected.insert(index);
                                        }
                                    }
                                }
                                ui.label(RichText::new(&order.id).size(12.0).strong().color(INK));
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&order.seller).size(11.5).color(INK));
                                    ui.label(RichText::new(&order.date).size(10.0).color(MUTED));
                                });
                                ui.label(
                                    RichText::new(
                                        order
                                            .tickets
                                            .iter()
                                            .map(|ticket| ticket.number.as_str())
                                            .collect::<Vec<_>>()
                                            .join(" · "),
                                    )
                                    .size(11.0)
                                    .monospace(),
                                );
                                ui.label(RichText::new(money(order.total)).size(11.5).color(INK));
                                status_pill(ui, order.redeemed);
                                if batch_mode {
                                    if batch_selected.contains(&index) {
                                        ui.label(
                                            RichText::new("已选中")
                                                .size(10.0)
                                                .strong()
                                                .color(CORAL),
                                        );
                                    } else {
                                        // Empty cell keeps the column width stable.
                                        ui.label(RichText::new(" ").size(10.0));
                                    }
                                } else {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("查看").size(10.5).color(BLUE),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        self.selected_order = Some(index);
                                    }
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("修改").size(10.5).color(TEAL),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        edit_index = Some(index);
                                    }
                                }
                                ui.end_row();
                            }
                        });
                }
                if let Some(index) = edit_index {
                    if let Some(order) = self.orders.get(index) {
                        self.edit_tickets = order.tickets.clone();
                        self.editing_order = Some(index);
                    }
                }
                if self.filtered_orders().is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("没有找到符合条件的订单").color(MUTED));
                    });
                }
            });
        self.batch_delete_window(ui.ctx());
        ui.add_space(20.0);
    }

    /// Guarded batch delete: the toolbar only opens this dialog, and nothing is
    /// removed until the user confirms. Only rows visible under the current
    /// filter are counted, so ticks made before a filter change cannot sneak in.
    fn batch_delete_window(&mut self, ctx: &egui::Context) {
        if !self.batch_confirm {
            return;
        }
        let mut picked: Vec<usize> = self
            .filtered_order_indices()
            .into_iter()
            .filter(|index| self.batch_selected.contains(index))
            .collect();
        if picked.is_empty() {
            self.batch_confirm = false;
            return;
        }
        picked.sort_unstable();
        let count = picked.len();
        let amount: f64 = picked.iter().map(|index| self.orders[*index].total).sum();
        let preview: Vec<String> = picked
            .iter()
            .take(3)
            .map(|index| {
                let order = &self.orders[*index];
                format!(
                    "{} · {} 项 · {}",
                    order.id,
                    order.tickets.len(),
                    money(order.total)
                )
            })
            .collect();
        let rest = count.saturating_sub(preview.len());

        let mut open = true;
        let mut confirmed = false;
        let mut cancelled = false;
        egui::Window::new("删除落单")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui.label(
                    RichText::new(format!("确定删除选中的 {count} 笔落单？"))
                        .size(14.5)
                        .strong()
                        .color(INK),
                );
                ui.add_space(8.0);
                Frame::new()
                    .fill(Color32::from_rgb(248, 247, 241))
                    .corner_radius(7.0)
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        for line in &preview {
                            ui.label(RichText::new(line).size(11.5).monospace().color(INK));
                        }
                        if rest > 0 {
                            ui.label(
                                RichText::new(format!("… 等共 {count} 笔"))
                                    .size(11.0)
                                    .color(MUTED),
                            );
                        }
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("合计金额 {}", money(amount)))
                                .size(11.5)
                                .strong()
                                .color(INK),
                        );
                    });
                ui.add_space(8.0);
                ui.label(
                    RichText::new("删除后无法恢复，请确认不是误触。")
                        .size(11.0)
                        .color(CORAL),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let button_width = ((ui.available_width() - 8.0) / 2.0).max(96.0);
                    if ui
                        .add_sized(
                            [button_width, 34.0],
                            egui::Button::new(RichText::new("取消").size(12.5).color(INK))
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
                                RichText::new(format!("确认删除 {count} 笔"))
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
            // Remove from the back so the earlier indices stay valid.
            for index in picked.iter().rev() {
                if *index < self.orders.len() {
                    self.orders.remove(*index);
                }
            }
            self.toast = Some(format!("已删除 {count} 笔落单"));
            self.selected_order = None;
            self.editing_order = None;
            self.batch_selected.clear();
            self.batch_mode = false;
            self.batch_confirm = false;
        } else if cancelled || !open {
            self.batch_confirm = false;
        }
    }

    fn filtered_orders(&self) -> Vec<&Order> {
        self.orders
            .iter()
            .filter(|order| match self.order_filter {
                OrderFilter::All => true,
                OrderFilter::Open => !order.redeemed,
                OrderFilter::Redeemed => order.redeemed,
            })
            .filter(|order| order_matches(order, &self.order_search))
            .collect()
    }

    fn filtered_order_indices(&self) -> Vec<usize> {
        self.orders
            .iter()
            .enumerate()
            .filter(|(_, order)| match self.order_filter {
                OrderFilter::All => true,
                OrderFilter::Open => !order.redeemed,
                OrderFilter::Redeemed => order.redeemed,
            })
            .filter(|(_, order)| order_matches(order, &self.order_search))
            .map(|(index, _)| index)
            .collect()
    }

    fn redeem_page(&mut self, ui: &mut egui::Ui) {
        if ui.available_width() < 620.0 {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    Frame::new()
                        .fill(TEAL_SOFT)
                        .corner_radius(8.0)
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("待兑奖").size(10.5).color(TEAL));
                                ui.label(
                                    RichText::new(money(self.total_unredeemed()))
                                        .size(18.0)
                                        .strong()
                                        .color(INK),
                                );
                            });
                        });
                    Frame::new()
                        .fill(GOLD_SOFT)
                        .corner_radius(8.0)
                        .inner_margin(Margin::symmetric(14, 10))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("已完成兑奖").size(10.5).color(GOLD));
                                ui.label(
                                    RichText::new(money(self.total_redeemed()))
                                        .size(18.0)
                                        .strong()
                                        .color(INK),
                                );
                            });
                        });
                });
                soft_text_field_styled(
                    ui,
                    egui::Id::new("redeem_search"),
                    &mut self.redeem_search,
                    "输入单号搜索",
                    false,
                    FieldStyle::new(),
                );
            });
        } else {
            ui.horizontal(|ui| {
                Frame::new()
                    .fill(TEAL_SOFT)
                    .corner_radius(8.0)
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("待兑奖").size(10.5).color(TEAL));
                            ui.label(
                                RichText::new(money(self.total_unredeemed()))
                                    .size(18.0)
                                    .strong()
                                    .color(INK),
                            );
                        });
                    });
                Frame::new()
                    .fill(GOLD_SOFT)
                    .corner_radius(8.0)
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("已完成兑奖").size(10.5).color(GOLD));
                            ui.label(
                                RichText::new(money(self.total_redeemed()))
                                    .size(18.0)
                                    .strong()
                                    .color(INK),
                            );
                        });
                    });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    soft_text_field_styled(
                        ui,
                        egui::Id::new("redeem_search"),
                        &mut self.redeem_search,
                        "输入单号搜索",
                        false,
                        FieldStyle::new().width(220.0),
                    );
                });
            });
        }
        ui.add_space(16.0);
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                section_heading(ui, "中奖订单", &self.rules.event_name);
                ui.add_space(10.0);
                let mut redeem_index = None;
                let mut winners = 0usize;
                for (index, order) in self.orders.iter().enumerate() {
                    let winnings = self.order_winnings(order);
                    if winnings <= 0.0
                        || (!self.redeem_search.is_empty()
                            && !order
                                .id
                                .to_lowercase()
                                .contains(&self.redeem_search.to_lowercase()))
                    {
                        continue;
                    }
                    winners += 1;
                    Frame::new()
                        .fill(Color32::from_rgb(250, 249, 244))
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(7.0)
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            let tickets_text = order
                                .tickets
                                .iter()
                                .map(|ticket| format!("{} ×{}", ticket.number, ticket.quantity))
                                .collect::<Vec<_>>()
                                .join("  ");
                            let amount_text = money(winnings);
                            let amount_color = if order.redeemed { MUTED } else { CORAL };
                            let compact = ui.available_width() < 460.0;

                            if compact {
                                // Narrow: amount and action share the first row with the order
                                // info; the ticket list gets a full-width row of its own so it
                                // can wrap instead of being cut off or shoving the amount under
                                // the button.
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&order.id).size(12.5).strong().color(INK),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {}",
                                                order.seller, order.customer
                                            ))
                                            .size(10.5)
                                            .color(MUTED),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if order.redeemed {
                                            ui.label(
                                                RichText::new("已兑奖").size(11.0).color(TEAL),
                                            );
                                        } else if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("确认兑奖")
                                                        .size(11.0)
                                                        .strong()
                                                        .color(Color32::WHITE),
                                                )
                                                .fill(TEAL)
                                                .corner_radius(6.0),
                                            )
                                            .clicked()
                                        {
                                            redeem_index = Some(index);
                                        }
                                        ui.add_space(2.0);
                                        ui.label(
                                            RichText::new(&amount_text)
                                                .size(16.0)
                                                .strong()
                                                .color(amount_color),
                                        );
                                    });
                                });
                                ui.add_space(4.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&tickets_text)
                                            .size(11.0)
                                            .monospace()
                                            .color(MUTED),
                                    )
                                    .wrap(),
                                );
                            } else {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(&order.id).size(12.5).strong().color(INK),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {}",
                                                order.seller, order.customer
                                            ))
                                            .size(10.5)
                                            .color(MUTED),
                                        );
                                    });
                                    ui.add_space(16.0);
                                    let action_w = 176.0;
                                    let text_w =
                                        (ui.available_width() - action_w - 10.0).max(80.0);
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(text_w, 24.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&tickets_text)
                                                        .size(11.0)
                                                        .monospace()
                                                        .color(MUTED),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        Vec2::new(action_w, 24.0),
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if order.redeemed {
                                                ui.label(
                                                    RichText::new("已兑奖")
                                                        .size(11.0)
                                                        .color(TEAL),
                                                );
                                            } else if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new("确认兑奖")
                                                            .size(11.0)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(TEAL)
                                                    .corner_radius(6.0),
                                                )
                                                .clicked()
                                            {
                                                redeem_index = Some(index);
                                            }
                                            ui.label(
                                                RichText::new(&amount_text)
                                                    .size(17.0)
                                                    .strong()
                                                    .color(amount_color),
                                            );
                                        },
                                    );
                                });
                            }
                        });
                    ui.add_space(8.0);
                }
                if winners == 0 {
                    ui.add_space(36.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("当前没有待处理的中奖订单").color(MUTED));
                    });
                    ui.add_space(36.0);
                }
                if let Some(index) = redeem_index {
                    if let Some(order) = self.orders.get_mut(index) {
                        order.redeemed = true;
                        self.toast = Some(format!("订单 {} 已完成兑奖", order.id));
                    }
                }
            });
        ui.add_space(20.0);
    }

    fn winners_page(&mut self, ui: &mut egui::Ui) {
        let event_name = self.rules.event_name.clone();
        // Only reading the saved numbers here. The editable fields below write
        // into a draft buffer, because a plain local `String` gets rebuilt from
        // `self.rules` on every frame — any keystroke landed in that throwaway
        // copy and disappeared before the next repaint, which is exactly why
        // typing into "更新开奖号码" did nothing.
        let display_first = self.rules.drawn_first.clone();
        let display_second = self.rules.drawn_second.clone();
        let display_third = self.rules.drawn_third.clone();
        let draft_id = egui::Id::new("winners_drawn_draft");
        let mut draft: [String; 3] = ui.data(|d| d.get_temp(draft_id)).unwrap_or_else(|| {
            [
                display_first.clone(),
                display_second.clone(),
                display_third.clone(),
            ]
        });
        let mut save_valid = false;
        let mut save_result = None;
        two_panels(
            ui,
            |ui| {
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(8.0)
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        section_heading(ui, "当前开奖号码", &event_name);
                        ui.add_space(12.0);
                        for (label, value, color, soft) in [
                            ("一标", &display_first, GOLD, GOLD_SOFT),
                            ("二标", &display_second, TEAL, TEAL_SOFT),
                            ("三标", &display_third, BLUE, BLUE_SOFT),
                        ] {
                            Frame::new()
                                .fill(soft)
                                .corner_radius(8.0)
                                .inner_margin(Margin::same(13))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(label)
                                                    .size(10.5)
                                                    .color(MUTED),
                                            );
                                            ui.label(
                                                RichText::new(value)
                                                    .size(27.0)
                                                    .monospace()
                                                    .strong()
                                                    .color(color),
                                            );
                                        });
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "Chance 后两位 {}",
                                                        suffix(value, 2)
                                                    ))
                                                    .size(11.0)
                                                    .strong()
                                                    .color(color),
                                                );
                                            },
                                        );
                                    });
                                });
                            ui.add_space(8.0);
                        }
                        ui.add_space(8.0);
                        Frame::new()
                            .fill(BLUE_SOFT)
                            .corner_radius(7.0)
                            .inner_margin(Margin::same(12))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(
                                        "Chance 比三组号码的最后两位；Billete 从第一位起按顺序比一标、二标、三标，尾数不派奖",
                                    )
                                        .size(11.0)
                                        .color(Color32::from_rgb(47, 82, 106)),
                                );
                            });
                    });
            },
            |ui| {
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(8.0)
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        section_heading(ui, "更新开奖号码", "保存后自动重算");
                        ui.add_space(14.0);
                        field_label(ui, "一标");
                        soft_text_field_styled(
                            ui,
                            egui::Id::new("drawn_first"),
                            &mut draft[0],
                            "",
                            false,
                            FieldStyle::new().height(40.0).mono_size(18.0),
                        );
                        ui.add_space(12.0);
                        field_label(ui, "二标");
                        soft_text_field_styled(
                            ui,
                            egui::Id::new("drawn_second"),
                            &mut draft[1],
                            "",
                            false,
                            FieldStyle::new().height(40.0).mono_size(18.0),
                        );
                        ui.add_space(12.0);
                        field_label(ui, "三标");
                        soft_text_field_styled(
                            ui,
                            egui::Id::new("drawn_third"),
                            &mut draft[2],
                            "",
                            false,
                            FieldStyle::new().height(40.0).mono_size(18.0),
                        );
                        ui.add_space(16.0);
                        if ui
                            .add_sized(
                                [ui.available_width(), 38.0],
                                egui::Button::new(
                                    RichText::new("保存并重新计算")
                                        .size(13.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(TEAL)
                                .corner_radius(7.0),
                            )
                            .clicked()
                        {
                            let valid_len = draft.iter().all(|value| value.chars().count() == 4);
                            let all_digits = draft
                                .iter()
                                .all(|value| value.chars().all(|char| char.is_ascii_digit()));
                            save_valid = valid_len && all_digits;
                            save_result = Some(if save_valid {
                                "开奖号码已更新，兑奖金额同步重算".to_owned()
                            } else {
                                "三组开奖号码需各为 4 位数字".to_owned()
                            });
                        }
                    });
            },
        );
        // Keep whatever is in the fields for the next frame; only an explicit
        // save promotes the draft into the saved rules.
        ui.data_mut(|d| d.insert_temp(draft_id, draft.clone()));
        if save_valid {
            self.rules.drawn_first = draft[0].clone();
            self.rules.drawn_second = draft[1].clone();
            self.rules.drawn_third = draft[2].clone();
        }
        if let Some(message) = save_result {
            self.toast = Some(message);
        }

        ui.add_space(16.0);
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                section_heading(ui, "中奖明细", "按当前订单实时计算");
                ui.add_space(10.0);
                let mut found = false;
                for order in &self.orders {
                    for ticket in &order.tickets {
                        let winnings = self.ticket_winnings(ticket);
                        if winnings <= 0.0 {
                            continue;
                        }
                        found = true;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&ticket.number)
                                    .size(14.0)
                                    .monospace()
                                    .strong()
                                    .color(INK),
                            );
                            ui.label(RichText::new(ticket.kind.label()).size(10.5).color(MUTED));
                            ui.label(
                                RichText::new(format!("{} ×{}", order.id, ticket.quantity))
                                    .size(10.5)
                                    .color(MUTED),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(money(winnings))
                                        .size(12.0)
                                        .strong()
                                        .color(TEAL),
                                );
                            });
                        });
                        ui.separator();
                    }
                }
                if !found {
                    ui.add_space(28.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("当前号码没有产生中奖").color(MUTED));
                    });
                    ui.add_space(28.0);
                }
            });
        ui.add_space(20.0);
    }

    fn people_page(&mut self, ui: &mut egui::Ui) {
        let mut sellers = std::mem::take(&mut self.sellers);
        let mut stores = std::mem::take(&mut self.stores);
        let stores_for_picker = stores.clone();
        let mut new_user_name = std::mem::take(&mut self.new_user_name);
        let mut new_user_store = std::mem::take(&mut self.new_user_store);
        let mut new_store_name = std::mem::take(&mut self.new_store_name);
        let mut new_store_manager = std::mem::take(&mut self.new_store_manager);
        let new_user_commission = self.new_user_commission;
        let mut added_user = false;
        let mut added_store = false;
        two_panels(
            ui,
            |ui| {
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(8.0)
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        section_heading(ui, "销售人员", &format!("{} 位", sellers.len()));
                        ui.add_space(10.0);
                        Grid::new("people_table")
                            .num_columns(3)
                            .spacing([14.0, 10.0])
                            .show(ui, |ui| {
                                table_header(ui, "姓名");
                                table_header(ui, "门店");
                                table_header(ui, "状态");
                                ui.end_row();
                                for seller in &sellers {
                                    ui.horizontal(|ui| {
                                        avatar(ui, &seller.name, BLUE);
                                        ui.label(RichText::new(&seller.name).size(11.5).color(INK));
                                    });
                                    ui.label(RichText::new(&seller.store).size(11.0).color(MUTED));
                                    ui.label(
                                        RichText::new(if seller.active {
                                            "启用"
                                        } else {
                                            "停用"
                                        })
                                        .size(10.5)
                                        .color(if seller.active { TEAL } else { MUTED }),
                                    );
                                    ui.end_row();
                                }
                            });
                        ui.add_space(14.0);
                        ui.separator();
                        ui.add_space(12.0);
                        field_label(ui, "添加用户");
                        ui.horizontal(|ui| {
                            soft_text_field_styled(
                                ui,
                                egui::Id::new("new_user_name"),
                                &mut new_user_name,
                                "姓名",
                                false,
                                FieldStyle::new().width(110.0).height(30.0).text_size(14.0),
                            );
                            egui::ComboBox::from_id_salt("new_user_store")
                                .selected_text(&new_user_store)
                                .show_ui(ui, |ui| {
                                    for store in &stores_for_picker {
                                        ui.selectable_value(
                                            &mut new_user_store,
                                            store.name.clone(),
                                            &store.name,
                                        );
                                    }
                                });
                            if ui.small_button("添加").clicked() && !new_user_name.trim().is_empty()
                            {
                                sellers.push(Seller {
                                    name: new_user_name.trim().to_owned(),
                                    store: new_user_store.clone(),
                                    commission_rate: new_user_commission,
                                    active: true,
                                });
                                new_user_name.clear();
                                added_user = true;
                            }
                        });
                    });
            },
            |ui| {
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(8.0)
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        section_heading(ui, "门店", &format!("{} 家", stores.len()));
                        ui.add_space(10.0);
                        for store in &stores {
                            Frame::new()
                                .fill(Color32::from_rgb(250, 249, 244))
                                .stroke(Stroke::new(1.0_f32, BORDER))
                                .corner_radius(7.0)
                                .inner_margin(Margin::same(11))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(
                                                RichText::new(&store.name)
                                                    .size(12.0)
                                                    .strong()
                                                    .color(INK),
                                            );
                                            ui.label(
                                                RichText::new(format!(
                                                    "管理员 {} · 许可至 {}",
                                                    store.manager, store.license_end
                                                ))
                                                .size(10.5)
                                                .color(MUTED),
                                            );
                                        });
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(money(store.monthly_sales))
                                                        .size(12.0)
                                                        .color(TEAL),
                                                );
                                            },
                                        );
                                    });
                                });
                            ui.add_space(8.0);
                        }
                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(10.0);
                        field_label(ui, "新增门店");
                        ui.horizontal(|ui| {
                            soft_text_field_styled(
                                ui,
                                egui::Id::new("new_store_name"),
                                &mut new_store_name,
                                "门店名称",
                                false,
                                FieldStyle::new().width(120.0).height(30.0).text_size(14.0),
                            );
                            soft_text_field_styled(
                                ui,
                                egui::Id::new("new_store_manager"),
                                &mut new_store_manager,
                                "管理员",
                                false,
                                FieldStyle::new().width(100.0).height(30.0).text_size(14.0),
                            );
                            if ui.small_button("新增").clicked()
                                && !new_store_name.trim().is_empty()
                            {
                                stores.push(Store {
                                    name: new_store_name.trim().to_owned(),
                                    manager: if new_store_manager.trim().is_empty() {
                                        "未分配".to_owned()
                                    } else {
                                        new_store_manager.trim().to_owned()
                                    },
                                    license_end: "待设置".to_owned(),
                                    monthly_sales: 0.0,
                                });
                                new_store_name.clear();
                                new_store_manager.clear();
                                added_store = true;
                            }
                        });
                    });
            },
        );
        self.sellers = sellers;
        self.stores = stores;
        self.new_user_name = new_user_name;
        self.new_user_store = new_user_store;
        self.new_store_name = new_store_name;
        self.new_store_manager = new_store_manager;
        if added_user {
            self.toast = Some("已添加用户".to_owned());
        }
        if added_store {
            self.toast = Some("已新增门店".to_owned());
        }
        ui.add_space(20.0);
    }

    fn settings_page(&mut self, ui: &mut egui::Ui) {
        let event_name = self.rules.event_name.clone();
        let mut price_two = self.rules.price_two;
        let mut price_four = self.rules.price_four;
        let mut limit_two = self.rules.limit_two;
        let mut limit_four = self.rules.limit_four;
        let mut seller_commission = self.rules.seller_commission;
        let mut chance_first = self.rules.chance_first;
        let mut chance_second = self.rules.chance_second;
        let mut chance_third = self.rules.chance_third;
        let mut four_first_full = self.rules.four_first_full;
        let mut four_first_three = self.rules.four_first_three;
        let mut four_first_two = self.rules.four_first_two;
        let mut four_first_last = self.rules.four_first_last;
        let mut four_second_full = self.rules.four_second_full;
        let mut four_second_three = self.rules.four_second_three;
        let mut four_second_two = self.rules.four_second_two;
        let mut four_third_full = self.rules.four_third_full;
        let mut four_third_three = self.rules.four_third_three;
        let mut four_third_two = self.rules.four_third_two;
        two_panels(
            ui,
            |ui| {
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(8.0)
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        section_heading(ui, "价格与限购", "用于当前会话");
                        ui.add_space(12.0);
                        settings_number_row(ui, "2 位数单价", &mut price_two, "$", 0.5);
                        settings_number_row(ui, "4 位数单价", &mut price_four, "$", 0.5);
                        settings_u32_row(ui, "2 位数限购", &mut limit_two, "张");
                        settings_u32_row(ui, "4 位数限购", &mut limit_four, "张");
                        settings_percent_row(ui, "门店佣金", &mut seller_commission);
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new(format!("当前事件：{}", event_name))
                                .size(11.0)
                                .color(MUTED),
                        );
                    });
            },
            |ui| {
                Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .corner_radius(8.0)
                    .inner_margin(Margin::same(18))
                    .show(ui, |ui| {
                        section_heading(ui, "奖项奖金", "普通场基础规则");
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Chance · 2 位数")
                                .size(11.5)
                                .strong()
                                .color(TEAL),
                        );
                        settings_number_row(ui, "一标后两位", &mut chance_first, "$", 1.0);
                        settings_number_row(ui, "二标后两位", &mut chance_second, "$", 1.0);
                        settings_number_row(ui, "三标后两位", &mut chance_third, "$", 1.0);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Billete · 4 位数一标")
                                .size(11.5)
                                .strong()
                                .color(GOLD),
                        );
                        settings_number_row(ui, "4 位全中", &mut four_first_full, "$", 5.0);
                        settings_number_row(
                            ui,
                            "前 3 位",
                            &mut four_first_three,
                            "$",
                            1.0,
                        );
                        settings_number_row(ui, "前 2 位", &mut four_first_two, "$", 1.0);
                        settings_number_row(ui, "前 1 位", &mut four_first_last, "$", 1.0);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Billete · 4 位数二标")
                                .size(11.5)
                                .strong()
                                .color(TEAL),
                        );
                        settings_number_row(ui, "4 位全中", &mut four_second_full, "$", 5.0);
                        settings_number_row(
                            ui,
                            "前 3 位",
                            &mut four_second_three,
                            "$",
                            1.0,
                        );
                        settings_number_row(ui, "前 2 位", &mut four_second_two, "$", 1.0);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Billete · 4 位数三标")
                                .size(11.5)
                                .strong()
                                .color(BLUE),
                        );
                        settings_number_row(ui, "4 位全中", &mut four_third_full, "$", 5.0);
                        settings_number_row(
                            ui,
                            "前 3 位",
                            &mut four_third_three,
                            "$",
                            1.0,
                        );
                        settings_number_row(ui, "前 2 位", &mut four_third_two, "$", 1.0);
                    });
            },
        );
        self.rules.price_two = price_two;
        self.rules.price_four = price_four;
        self.rules.limit_two = limit_two;
        self.rules.limit_four = limit_four;
        self.rules.seller_commission = seller_commission;
        self.rules.chance_first = chance_first;
        self.rules.chance_second = chance_second;
        self.rules.chance_third = chance_third;
        self.rules.four_first_full = four_first_full;
        self.rules.four_first_three = four_first_three;
        self.rules.four_first_two = four_first_two;
        self.rules.four_first_last = four_first_last;
        self.rules.four_second_full = four_second_full;
        self.rules.four_second_three = four_second_three;
        self.rules.four_second_two = four_second_two;
        self.rules.four_third_full = four_third_full;
        self.rules.four_third_three = four_third_three;
        self.rules.four_third_two = four_third_two;

        ui.add_space(16.0);
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("数据与连接").size(14.0).strong().color(INK));
                        ui.label(
                            RichText::new("内存数据 · 本会话有效")
                                .size(11.0)
                                .color(MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("● 内存").size(11.0).color(TEAL));
                    });
                });
            });
        ui.add_space(20.0);
    }

    fn order_details_window(&mut self, ctx: &egui::Context) {
        let Some(index) = self.selected_order else {
            return;
        };
        if index >= self.orders.len() {
            self.selected_order = None;
            return;
        }
        let mut open = true;
        let order = self.orders[index].clone();
        let winnings = self.order_winnings(&order);
        egui::Window::new("订单详情")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&order.id).size(20.0).strong().color(INK));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        status_pill(ui, order.redeemed);
                    });
                });
                ui.label(
                    RichText::new(format!(
                        "{} · {} · {}",
                        order.seller, order.customer, order.date
                    ))
                    .size(11.0)
                    .color(MUTED),
                );
                ui.add_space(12.0);
                for ticket in &order.tickets {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&ticket.number)
                                .monospace()
                                .size(16.0)
                                .strong()
                                .color(INK),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} · ×{}",
                                ticket.kind.label(),
                                ticket.quantity
                            ))
                            .size(10.5)
                            .color(MUTED),
                        );
                        let prize = self.ticket_winnings(ticket);
                        if prize > 0.0 {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(money(prize)).size(11.5).strong().color(CORAL),
                                );
                            });
                        }
                    });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("订单金额").color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(money(order.total))
                                .size(16.0)
                                .strong()
                                .color(INK),
                        );
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new("中奖金额").color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(money(winnings))
                                .size(16.0)
                                .strong()
                                .color(CORAL),
                        );
                    });
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new("打印小票")).clicked() {
                        self.print_order = Some(index);
                        self.selected_order = None;
                    }
                });
                ui.add_space(6.0);
                if !order.redeemed && winnings > 0.0 && ui.button("确认兑奖").clicked() {
                    if let Some(order) = self.orders.get_mut(index) {
                        order.redeemed = true;
                        let id = order.id.clone();
                        self.toast = Some(format!("订单 {id} 已完成兑奖"));
                    }
                    self.selected_order = None;
                }
            });
        if !open {
            self.selected_order = None;
        }
    }

    fn print_preview_window(&mut self, ctx: &egui::Context) {
        let Some(index) = self.print_order else {
            return;
        };
        if index >= self.orders.len() {
            self.print_order = None;
            return;
        }
        let order = self.orders[index].clone();
        let mut open = true;
        let mut print_clicked = false;
        egui::Window::new("打印小票")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        self.render_receipt(ui, &order);
                    });
                ui.add_space(8.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 36.0],
                        egui::Button::new(
                            RichText::new("打印")
                                .size(13.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(TEAL)
                        .corner_radius(7.0),
                    )
                    .clicked()
                {
                    print_clicked = true;
                }
            });
        if print_clicked {
            self.print_order_ticket(&order);
            self.print_order = None;
        }
        if !open {
            self.print_order = None;
        }
    }

    fn edit_order_window(&mut self, ctx: &egui::Context) {
        let Some(index) = self.editing_order else {
            return;
        };
        if index >= self.orders.len() {
            self.editing_order = None;
            return;
        }
        let order_id = self.orders[index].id.clone();
        let mut open = true;
        let mut save = false;
        let mut tickets = self.edit_tickets.clone();
        egui::Window::new(format!("修改落单 {order_id}"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(360.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("修改号码和数量")
                        .size(15.0)
                        .strong()
                        .color(INK),
                );
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(280.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (ticket_index, ticket) in tickets.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(ticket.kind.label()).size(10.5).color(MUTED),
                                );
                                soft_text_field_styled(
                                    ui,
                                    egui::Id::new(("ticket_number", ticket_index)),
                                    &mut ticket.number,
                                    "",
                                    false,
                                    FieldStyle::new().width(120.0).height(30.0).mono_size(14.0),
                                );
                                ui.label(RichText::new("数量").size(10.5).color(MUTED));
                                ui.add(
                                    egui::DragValue::new(&mut ticket.quantity)
                                        .range(1..=999)
                                        .speed(1.0),
                                );
                            });
                        }
                    });
                ui.add_space(10.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 36.0],
                        egui::Button::new(
                            RichText::new("保存修改")
                                .size(13.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(TEAL)
                        .corner_radius(7.0),
                    )
                    .clicked()
                {
                    save = true;
                }
            });
        // The window rebuilds `tickets` from `self.edit_tickets` on every
        // frame; without this write-back each keystroke was thrown away on the
        // next repaint.
        self.edit_tickets = tickets.clone();
        if save {
            if let Some(order) = self.orders.get_mut(index) {
                order.tickets = tickets;
                order.total = order
                    .tickets
                    .iter()
                    .map(|ticket| {
                        let price = match ticket.kind {
                            TicketKind::TwoDigit => self.rules.price_two,
                            TicketKind::FourDigit => self.rules.price_four,
                        };
                        ticket.quantity as f64 * price
                    })
                    .sum();
                order.commission = order.total * self.rules.seller_commission;
            }
            self.toast = Some("落单已修改".to_owned());
            self.editing_order = None;
        }
        if !open {
            self.editing_order = None;
        }
    }

    fn bluetooth_window(&mut self, ctx: &egui::Context) {
        if !self.bluetooth_window {
            return;
        }
        let mut open = true;
        egui::Window::new("连接打印设备")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(320.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("连接蓝牙打印设备")
                        .size(15.0)
                        .strong()
                        .color(INK),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("请先在系统中完成蓝牙打印机的配对，再点击连接。")
                        .size(11.5)
                        .color(MUTED),
                );
                ui.add_space(10.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 36.0],
                        egui::Button::new(
                            RichText::new("打开系统蓝牙设置")
                                .size(12.5)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(BLUE)
                        .corner_radius(7.0),
                    )
                    .clicked()
                {
                    self.open_bluetooth_settings();
                }
                ui.add_space(8.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 36.0],
                        egui::Button::new("刷新设备").corner_radius(7.0),
                    )
                    .clicked()
                {
                    self.toast = Some("未发现新的打印设备，请先在系统蓝牙中配对".to_owned());
                }
            });
        if !open {
            self.bluetooth_window = false;
        }
    }

    fn open_bluetooth_settings(&self) {
        let _ = std::process::Command::new("explorer.exe")
            .arg("ms-settings:bluetooth")
            .spawn();
    }

    fn persist(&mut self) {
        let Some(connection) = self.db.as_ref() else {
            return;
        };
        let _ = connection.execute_batch(
            "DELETE FROM tickets;
             DELETE FROM orders;
             DELETE FROM sellers;
             DELETE FROM stores;
             DELETE FROM settings;",
        );
        for order in &self.orders {
            let _ = connection.execute(
                "INSERT INTO orders(id, date, seller, customer, total, commission, redeemed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    order.id,
                    order.date,
                    order.seller,
                    order.customer,
                    order.total,
                    order.commission,
                    order.redeemed as i64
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
    }

    fn render_receipt(&self, ui: &mut egui::Ui, order: &Order) {
        let receipt = self.receipt_text(order);
        ui.label(RichText::new(receipt).monospace().size(12.0).color(INK));
    }

    fn receipt_text(&self, order: &Order) -> String {
        let (date, time) = order
            .date
            .split_once(' ')
            .map(|(date, time)| (date.to_owned(), time.to_owned()))
            .unwrap_or_else(|| (order.date.clone(), String::new()));
        let mut lines = vec![
            "buenas suerte".to_owned(),
            format!("{date} {time}"),
            format!("FacturaID: {}", order.id),
            format!("Tiempo: {time}"),
            format!("VendedorID: {}", order.seller),
            "Efectivo: $0.00".to_owned(),
            "Precio: $0.25".to_owned(),
            "--------------------------------".to_owned(),
            "Numero  Cantidad  Subtotal".to_owned(),
        ];
        for ticket in &order.tickets {
            let price = match ticket.kind {
                TicketKind::TwoDigit => self.rules.price_two,
                TicketKind::FourDigit => self.rules.price_four,
            };
            let subtotal = ticket.quantity as f64 * price;
            lines.push(format!(
                "{:<7} {:<8} {:>8}",
                ticket.number,
                ticket.quantity,
                money(subtotal)
            ));
        }
        lines.push("--------------------------------".to_owned());
        lines.push(format!("Precio Total: {}", money(order.total)));
        lines.push(format!("Total: {}", money(order.total)));
        lines.push("Firma: __________________".to_owned());
        lines.push("Confirmed".to_owned());
        lines.push("Guarde su recibo para el canje".to_owned());
        lines.join("\n")
    }

    fn print_order_ticket(&mut self, order: &Order) {
        let path = std::env::temp_dir().join(format!("sanbiao_receipt_{}.txt", order.id));
        if std::fs::write(&path, self.receipt_text(order)).is_ok() {
            let _ = std::process::Command::new("notepad")
                .arg("/p")
                .arg(&path)
                .spawn();
            self.toast = Some("小票已发送到系统默认打印机".to_owned());
        } else {
            self.toast = Some("打印内容生成失败".to_owned());
        }
    }

    fn toast(&mut self, ui: &mut egui::Ui) {
        if let Some(message) = self.toast.clone() {
            Frame::new()
                .fill(Color32::from_rgb(26, 55, 64))
                .corner_radius(7.0)
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("√").size(12.0).strong().color(GOLD));
                        ui.label(RichText::new(message).size(11.5).color(Color32::WHITE));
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
        if self.frame_count >= 120 && !self.screenshot_requested {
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

fn seed_accounts() -> Vec<Account> {
    vec![Account {
        username: "admin".to_owned(),
        password: "123456".to_owned(),
        store: "中心店".to_owned(),
    }]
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

fn init_schema(connection: &Connection) {
    let _ = connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS orders(
            id TEXT PRIMARY KEY,
            date TEXT NOT NULL,
            seller TEXT NOT NULL,
            customer TEXT NOT NULL,
            total REAL NOT NULL,
            commission REAL NOT NULL,
            redeemed INTEGER NOT NULL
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
        );",
    );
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

fn load_rules(connection: &Connection, rules: &mut Rules) {
    let get_f64 = |key: &str| setting_value(connection, key).and_then(|value| value.parse().ok());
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
}

fn load_orders(connection: &Connection, orders: &mut Vec<Order>) {
    let mut statement = connection
        .prepare(
            "SELECT id, date, seller, customer, total, commission, redeemed
             FROM orders ORDER BY rowid DESC",
        )
        .ok();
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
            ))
        })
        .ok();
    let Some(rows) = rows else { return };
    let mut loaded = Vec::new();
    for row in rows.flatten() {
        let (id, date, seller, customer, total, commission, redeemed) = row;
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

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Text coming back from the Android IME is queued by JNI callbacks and
        // turned into ordinary egui events here, before anything is drawn.
        #[cfg(target_os = "android")]
        {
            ime::start_frame();
            // The hidden EditText owns the real text while the keyboard is up,
            // so it is the source of truth: keep only the final state of the
            // frame and hand it to whichever field has focus.
            let mut host_text: Option<(String, usize)> = None;
            let mut submitted_by_ime = false;
            for message in ime::take() {
                match message {
                    ime::Msg::Text(text, cursor) => host_text = Some((text, cursor)),
                    ime::Msg::Enter => submitted_by_ime = true,
                }
            }
            ctx.data_mut(|d| d.remove::<(String, usize)>(ime_text_id()));
            if submitted_by_ime {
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
            if !mobile {
                egui::SidePanel::left("navigation")
                    .exact_width(226.0)
                    .resizable(false)
                    .frame(Frame::new().fill(NAV).inner_margin(Margin::same(0)))
                    .show(ctx, |ui| self.sidebar(ui));
            }

            egui::CentralPanel::default()
                .frame(Frame::new().fill(BG).inner_margin(if mobile {
                    Margin::symmetric(14, 10)
                } else {
                    Margin::symmetric(22, 18)
                }))
                .show(ctx, |ui| {
                    self.top_bar(ui);
                    self.toast(ui);
                    let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
                    if let Some(offset) = self.initial_scroll {
                        scroll = scroll.vertical_scroll_offset(offset);
                    }
                    scroll.show(ui, |ui| {
                            self.apply_fling(ui);
                            match self.page {
                                Page::Summary => self.summary_page(ui),
                                Page::NewOrder => self.new_order_page(ui),
                                Page::Orders => self.orders_page(ui),
                                Page::Redeem => self.redeem_page(ui),
                                Page::Winners => self.winners_page(ui),
                                Page::People => self.people_page(ui),
                                Page::Settings => self.settings_page(ui),
                            }
                        });
                });
            if mobile {
                self.drawer_overlay(ctx);
            }
            self.order_details_window(ctx);
            self.print_preview_window(ctx);
            self.bluetooth_window(ctx);
            self.edit_order_window(ctx);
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

        self.handle_screenshot(ctx);

        #[cfg(target_os = "android")]
        {
            ime::end_frame();
            // Frames stop coming once nothing is animating, so keep ticking while
            // the keyboard is up but unwanted, otherwise it would never close.
            if ime::waiting_to_hide() {
                ctx.request_repaint_after(Duration::from_millis(70));
            }
        }
    }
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
        });
    }
    orders
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for path in [
        r"C:\Windows\Fonts\Deng.ttf",
        r"C:\Windows\Fonts\simhei.ttf",
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/system/fonts/NotoSansCJK-Regular.ttc",
        "/system/fonts/NotoSansSC-Regular.otf",
        "/product/fonts/NotoSansCJK-Regular.ttc",
        "/system/fonts/DroidSansFallback.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk".to_owned(), FontData::from_owned(bytes).into());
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

fn configure_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.override_text_color = Some(INK);
    visuals.selection.bg_fill = TEAL_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, TEAL);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(250, 249, 244);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(245, 244, 237);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(194, 194, 184));
    visuals.widgets.active.bg_fill = TEAL_SOFT;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, TEAL);
    visuals.window_corner_radius = 9.0.into();
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(10.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.interact_size.y = 32.0;
    style.text_styles.insert(
        egui::TextStyle::Body,
        FontId::new(12.5, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        FontId::new(12.0, FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        FontId::new(10.5, FontFamily::Proportional),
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
            section_heading(ui, "今日销售汇总", "按销售人员");
            ui.add_space(10.0);
            Grid::new("seller_summary")
                .num_columns(3)
                .spacing([16.0, 9.0])
                .striped(true)
                .show(ui, |ui| {
                    table_header(ui, "销售人员");
                    table_header(ui, "落单");
                    table_header(ui, "佣金");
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
                                RichText::new(format!("{} 单", row.count))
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
            section_heading(ui, "最近落单", "最新 5 笔");
            ui.add_space(8.0);
            for (index, order) in orders.iter().take(5).enumerate() {
                let response = ui
                    .horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&order.id).size(12.0).strong().color(INK));
                            ui.label(
                                RichText::new(format!(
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
            section_heading(ui, "近 7 天走势", "每日销售额");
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
            let labels = ["四", "五", "六", "日", "一", "二", "今"];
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

/// A 17 pt square tick box with a 30 pt hit area, drawn by hand: the stock
/// `Checkbox` is too small to hit reliably on a phone.
fn batch_check(ui: &mut egui::Ui, checked: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let box_rect = Rect::from_center_size(rect.center(), Vec2::splat(17.0));
    let fill = if checked { CORAL } else { Color32::WHITE };
    let stroke = if checked {
        Stroke::new(1.4_f32, CORAL)
    } else {
        Stroke::new(1.2_f32, BORDER.gamma_multiply(1.15))
    };
    ui.painter()
        .rect(box_rect, 4.0, fill, stroke, egui::StrokeKind::Inside);
    if checked {
        let painter = ui.painter();
        let center = box_rect.center();
        painter.line_segment(
            [
                center + Vec2::new(-4.2, 0.2),
                center + Vec2::new(-1.2, 3.2),
            ],
            Stroke::new(1.9_f32, Color32::WHITE),
        );
        painter.line_segment(
            [
                center + Vec2::new(-1.2, 3.2),
                center + Vec2::new(4.4, -3.2),
            ],
            Stroke::new(1.9_f32, Color32::WHITE),
        );
    }
    response.clicked()
}

fn status_pill(ui: &mut egui::Ui, redeemed: bool) {
    let (text, color, background) = if redeemed {
        ("已兑奖", TEAL, TEAL_SOFT)
    } else {
        ("未兑奖", CORAL, CORAL_SOFT)
    };
    Frame::new()
        .fill(background)
        .corner_radius(10.0)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(9.5).strong().color(color));
        });
}

fn filter_button(ui: &mut egui::Ui, current: &mut OrderFilter, value: OrderFilter, label: &str) {
    if ui
        .selectable_label(*current == value, RichText::new(label).size(11.0))
        .clicked()
    {
        *current = value;
    }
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
    let pad = 13.0;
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
    let accept_input = focused_now || sticky;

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
    let focused = focused_now || sticky;
    let bg = if focused || style.border_color.is_some() {
        SURFACE
    } else {
        Color32::from_rgb(248, 247, 241)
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

    let clip = Rect::from_min_max(
        Pos2::new(rect.left() + 7.0, rect.top() + 3.0),
        Pos2::new(rect.right() - 7.0, rect.bottom() - 3.0),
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
            ime::want(id.value(), text, caret);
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
        value.as_str(),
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
                            .selectable_label(value == option, RichText::new(option).size(13.0))
                            .clicked()
                        {
                            *value = option.clone();
                        }
                    }
                });
        },
    );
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

/// Three-bar menu glyph that opens the drawer.
fn menu_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let painter = ui.painter().clone();
    let center = rect.center();
    for offset in [-6.0_f32, 0.0, 6.0] {
        painter.line_segment(
            [
                Pos2::new(center.x - 9.0, center.y + offset),
                Pos2::new(center.x + 9.0, center.y + offset),
            ],
            Stroke::new(1.8_f32, INK),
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

fn bluetooth_icon_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let painter = ui.painter().clone();
    let center = rect.center();
    let stroke = Stroke::new(1.7_f32, INK);
    let top = Pos2::new(center.x, center.y - 9.0);
    let bottom = Pos2::new(center.x, center.y + 9.0);
    let right_up = Pos2::new(center.x + 5.5, center.y - 4.5);
    let right_down = Pos2::new(center.x + 5.5, center.y + 4.5);
    let left_up = Pos2::new(center.x - 5.5, center.y - 4.5);
    let left_down = Pos2::new(center.x - 5.5, center.y + 4.5);
    for (from, to) in [
        (top, right_up),
        (right_up, left_down),
        (left_down, bottom),
        (bottom, left_up),
        (left_up, right_down),
        (right_down, top),
        (top, bottom),
    ] {
        painter.line_segment([from, to], stroke);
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
mod prize_tests {
    use super::*;

    /// A four-digit ticket is only paid when its leading digits match the draw.
    /// Matching the tail ("last two digits") must not produce a prize.
    #[test]
    fn billete_matches_only_from_the_first_digit() {
        assert_eq!(billete_level("1024", "1024", 0), Some(4));
        assert_eq!(billete_level("1025", "1024", 0), Some(3));
        assert_eq!(billete_level("1035", "1024", 0), Some(2));
        assert_eq!(billete_level("1999", "1024", 0), Some(1));
        assert_eq!(billete_level("9924", "1024", 0), None, "tail 24 must not pay");
        assert_eq!(billete_level("9824", "1024", 0), None, "tail 24 must not pay");
        assert_eq!(billete_level("8324", "1024", 0), None, "tail 24 must not pay");
    }

    /// A two-digit hit pays the fixed prize, independent of the ticket price.
    #[test]
    fn chance_pays_fixed_prize_not_scaled_by_price() {
        let mut rules = Rules::default();
        rules.price_two = 0.25;
        assert_eq!(chance_prize(&rules, "24", 1), 56.0);
        assert_eq!(chance_prize(&rules, "24", 3), 168.0);
        assert_eq!(chance_prize(&rules, "08", 2), 24.0);
        assert_eq!(chance_prize(&rules, "51", 1), 8.0);
        assert_eq!(chance_prize(&rules, "99", 1), 0.0);
    }

    /// One two-digit line collects the prize from every draw it matches: with
    /// draws 3321 / 2121 / 4421 all ending in 21, a single ticket on 21 pays
    /// 56 + 12 + 8 = 76, and each breakdown row keeps its own amount.
    #[test]
    fn chance_collects_every_matching_draw() {
        let mut rules = Rules::default();
        rules.drawn_first = "3321".to_owned();
        rules.drawn_second = "2121".to_owned();
        rules.drawn_third = "4421".to_owned();

        assert_eq!(chance_prize(&rules, "21", 1), 76.0);
        assert_eq!(chance_prize(&rules, "21", 3), 228.0);

        assert_eq!(chance_place_prize(&rules, "21", 1, 0), 56.0);
        assert_eq!(chance_place_prize(&rules, "21", 1, 1), 12.0);
        assert_eq!(chance_place_prize(&rules, "21", 1, 2), 8.0);

        assert_eq!(chance_prize(&rules, "99", 1), 0.0);
        assert_eq!(chance_prize(&rules, "33", 1), 0.0, "leading digits must not pay");
    }
}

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
    let seconds = now_local_seconds();
    let days = seconds.div_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn local_time_string() -> String {
    let seconds = now_local_seconds().rem_euclid(86_400);
    let hour = seconds / 3_600;
    let minute = (seconds % 3_600) / 60;
    format!("{hour:02}:{minute:02}")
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
mod field_tests {
    use super::*;

    fn frame(ctx: &egui::Context, text: &mut String, events: Vec<egui::Event>) {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)));
        raw.events = events;
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                soft_text_field(ui, egui::Id::new("field"), text, "hint", false, 40.0);
            });
        });
    }

    fn click_events() -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(Pos2::new(40.0, 20.0)),
            egui::Event::PointerButton {
                pos: Pos2::new(40.0, 20.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerButton {
                pos: Pos2::new(40.0, 20.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            },
        ]
    }

    /// egui hit-tests against the previous frame's widget rects, so the field
    /// needs one warm-up pass before the click can land on it.
    fn focus_field(ctx: &egui::Context, text: &mut String) {
        frame(ctx, text, vec![]);
        frame(ctx, text, click_events());
        frame(ctx, text, vec![]);
    }

    fn text_event(s: &str) -> egui::Event {
        egui::Event::Text(s.to_owned())
    }

    /// A whole word arriving as a single burst must land in full.
    #[test]
    fn burst_of_text_is_not_truncated() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        focus_field(&ctx, &mut text);
        frame(&ctx, &mut text, vec![text_event("admin")]);
        assert_eq!(text, "admin", "one burst should append every character");
    }

    /// Characters arriving one per frame must accumulate, not replace.
    #[test]
    fn per_character_events_accumulate() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        focus_field(&ctx, &mut text);
        for ch in ["a", "d", "m", "i", "n"] {
            frame(&ctx, &mut text, vec![text_event(ch)]);
        }
        assert_eq!(text, "admin", "each keystroke should append to the buffer");
    }

    /// Typing across several frames with idle frames in between must keep
    /// appending (nothing resets the buffer between passes).
    #[test]
    fn text_accumulates_across_idle_frames() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        focus_field(&ctx, &mut text);
        frame(&ctx, &mut text, vec![text_event("ad")]);
        frame(&ctx, &mut text, vec![]);
        frame(&ctx, &mut text, vec![text_event("min")]);
        assert_eq!(text, "admin", "idle frames must not drop already typed text");
    }

    /// Backspace removes exactly one character.
    #[test]
    fn backspace_deletes_one_char() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        focus_field(&ctx, &mut text);
        frame(&ctx, &mut text, vec![text_event("admin")]);
        frame(
            &ctx,
            &mut text,
            vec![egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
        assert_eq!(text, "admi");
    }

    /// Enter is reported as a submit instead of inserted into the buffer.
    #[test]
    fn enter_submits_without_inserting() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        focus_field(&ctx, &mut text);
        frame(&ctx, &mut text, vec![text_event("admin")]);

        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)));
        raw.events = vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }];
        let mut submitted = false;
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let out = soft_text_field(ui, egui::Id::new("field"), &mut text, "hint", false, 40.0);
                submitted |= out.submitted;
            });
        });
        assert!(submitted, "Enter should be reported as submitted");
        assert_eq!(text, "admin");
    }

    /// Two styled fields stacked in one panel keep independent ids, buffers and
    /// carets: typing a burst into the lower field must land only there, and the
    /// upper field must keep its own text afterwards.
    #[test]
    fn stacked_styled_fields_keep_separate_buffers() {
        let ctx = egui::Context::default();
        let mut user = String::new();
        let mut pass = String::new();

        let mut run = |events: Vec<egui::Event>, user: &mut String, pass: &mut String| {
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)));
            raw.events = events;
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    soft_text_field_styled(
                        ui,
                        egui::Id::new("user"),
                        user,
                        "用户名",
                        false,
                        FieldStyle::new().height(40.0),
                    );
                    ui.add_space(8.0);
                    soft_text_field_styled(
                        ui,
                        egui::Id::new("pass"),
                        pass,
                        "密码",
                        true,
                        FieldStyle::new().width(200.0).height(34.0),
                    );
                });
            });
        };

        fn click_at(x: f32, y: f32) -> Vec<egui::Event> {
            let pos = Pos2::new(x, y);
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                },
            ]
        }

        run(vec![], &mut user, &mut pass);
        run(click_at(40.0, 70.0), &mut user, &mut pass);
        run(vec![], &mut user, &mut pass);
        run(vec![text_event("123456")], &mut user, &mut pass);
        assert_eq!(pass, "123456", "burst should land in the lower field");
        assert_eq!(user, "", "the upper field must stay untouched");

        run(click_at(40.0, 28.0), &mut user, &mut pass);
        run(vec![], &mut user, &mut pass);
        run(vec![text_event("admin")], &mut user, &mut pass);
        assert_eq!(user, "admin", "upper field receives the second burst");
        assert_eq!(pass, "123456", "lower field keeps what was typed before");
    }

    /// The winners page rebuilds its edit buffer every pass, so the buffer must
    /// live in egui's temp storage: otherwise keystrokes vanish on the next
    /// frame and the saved rules stay untouched. This mirrors winners_page.
    #[test]
    fn page_draft_survives_rebuild_and_leaves_saved_value_alone() {
        let ctx = egui::Context::default();
        let saved = "1024".to_owned();
        let draft_id = egui::Id::new("winners_draft");
        let mut draft_seen = String::new();

        fn click_at_end() -> Vec<egui::Event> {
            let pos = Pos2::new(300.0, 20.0);
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::default(),
                },
            ]
        }

        let mut run = |events: Vec<egui::Event>| {
            let mut draft: String = ctx
                .data(|d| d.get_temp(draft_id))
                .unwrap_or_else(|| saved.clone());
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)));
            raw.events = events;
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    soft_text_field_styled(
                        ui,
                        egui::Id::new("drawn"),
                        &mut draft,
                        "",
                        false,
                        FieldStyle::new().height(40.0).mono_size(18.0),
                    );
                });
            });
            ctx.data_mut(|d| d.insert_temp(draft_id, draft.clone()));
            draft_seen = draft;
        };

        run(vec![]);
        run(click_at_end());
        run(vec![]);
        run(vec![text_event("5678")]);

        assert_eq!(draft_seen, "10245678", "typed digits must survive repaint");
        assert_eq!(saved, "1024", "saved rules stay untouched until a save");
    }
}

// ---- 落单页参考图复刻：倒计时、票面手绘与输入解析 -------------------------

/// Seconds left until today's 15:00 draw. Negative once the draw has passed.
/// `now_local_seconds()` already carries the local UTC offset, so "15:00" is
/// the same wall-clock time the user sees on the phone.
fn draw_countdown_seconds() -> i64 {
    deadline_delta(now_local_seconds())
}

/// Pure helper so the 15:00 cutoff can be unit-tested without waiting for the
/// wall clock. `secs` is already local (UTC offset applied).
fn deadline_delta(secs: i64) -> i64 {
    secs.div_euclid(86_400) * 86_400 + 15 * 3_600 - secs
}

fn countdown_text() -> String {
    let s = draw_countdown_seconds().max(0);
    format!("{:02}:{:02}:{:02}", s / 3_600, (s % 3_600) / 60, s % 60)
}

/// `--draft 12*3,33*3,5464*1` seeds the order canvas for screenshot checks.
/// Desktop-only convenience: Android has no such argument.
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

/// Spanish weekday name for the current local date (1970-01-01 was a Thursday).
fn spanish_weekday() -> &'static str {
    const DAYS: [&str; 7] = [
        "domingo",
        "lunes",
        "martes",
        "miércoles",
        "jueves",
        "viernes",
        "sábado",
    ];
    let days = now_local_seconds().div_euclid(86_400);
    DAYS[(days + 4).rem_euclid(7) as usize]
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
fn paint_lnb_watermark(painter: &egui::Painter, c: Pos2) {
    let box_r = Rect::from_center_size(c, Vec2::splat(132.0));
    painter.rect_filled(box_r, 0.0, Color32::from_rgb(230, 230, 230));
    painter.circle_stroke(
        Pos2::new(c.x - 22.0, c.y + 6.0),
        42.0,
        Stroke::new(14.0_f32, Color32::from_rgb(205, 208, 222)),
    );
    painter.circle_stroke(
        Pos2::new(c.x + 4.0, c.y + 6.0),
        34.0,
        Stroke::new(13.0_f32, Color32::from_rgb(236, 208, 208)),
    );
    painter.circle_filled(
        Pos2::new(c.x + 30.0, c.y - 4.0),
        33.0,
        Color32::from_rgb(220, 220, 220),
    );
    painter.text(
        Pos2::new(c.x + 30.0, c.y - 8.0),
        Align2::CENTER_CENTER,
        "LNB",
        FontId::proportional(21.0),
        Color32::from_rgb(160, 170, 200),
    );
    painter.text(
        Pos2::new(c.x + 30.0, c.y + 20.0),
        Align2::CENTER_CENTER,
        "1919",
        FontId::proportional(9.0),
        Color32::from_rgb(180, 180, 180),
    );
    painter.text(
        Pos2::new(c.x - 52.0, c.y + 36.0),
        Align2::LEFT_CENTER,
        "PANAMA",
        FontId::proportional(9.0),
        Color32::WHITE,
    );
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
    #[test]
    fn draw_cutoff_is_15_00_local() {
        assert_eq!(deadline_delta(0), 15 * 3_600, "midnight -> 15 hours left");
        assert_eq!(deadline_delta(8 * 3_600 + 50 * 60 + 19), 6 * 3_600 + 9 * 60 + 41);
        assert_eq!(deadline_delta(15 * 3_600 - 1), 1);
        assert_eq!(deadline_delta(15 * 3_600), 0);
        assert_eq!(deadline_delta(15 * 3_600 + 1), -1, "after the draw it is closed");
    }

}
