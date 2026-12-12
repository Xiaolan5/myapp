#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::{
    self, Align, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, Grid,
    Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};

const NAV: Color32 = Color32::from_rgb(12, 43, 53);
const NAV_ACTIVE: Color32 = Color32::from_rgb(25, 66, 77);
const NAV_TEXT: Color32 = Color32::from_rgb(218, 229, 230);
const NAV_MUTED: Color32 = Color32::from_rgb(151, 177, 182);
const BG: Color32 = Color32::from_rgb(245, 242, 234);
const SURFACE: Color32 = Color32::from_rgb(255, 255, 252);
const INK: Color32 = Color32::from_rgb(21, 39, 47);
const MUTED: Color32 = Color32::from_rgb(105, 122, 128);
const BORDER: Color32 = Color32::from_rgb(224, 223, 215);
const TEAL: Color32 = Color32::from_rgb(29, 121, 105);
const TEAL_SOFT: Color32 = Color32::from_rgb(226, 242, 237);
const GOLD: Color32 = Color32::from_rgb(211, 151, 54);
const GOLD_SOFT: Color32 = Color32::from_rgb(249, 237, 213);
const CORAL: Color32 = Color32::from_rgb(190, 82, 64);
const CORAL_SOFT: Color32 = Color32::from_rgb(249, 229, 224);
const BLUE: Color32 = Color32::from_rgb(61, 111, 145);
const BLUE_SOFT: Color32 = Color32::from_rgb(228, 237, 244);

fn main() -> eframe::Result<()> {
    let screenshot_path = screenshot_argument();
    let initial_page = page_argument();
    let autologin = autologin_argument();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("三标捞多D · 简洁版")
        .with_inner_size([430.0, 860.0])
        .with_min_inner_size([360.0, 640.0])
        .with_resizable(true);

    if screenshot_path.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        vsync: true,
        ..Default::default()
    };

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
            Self::NewOrder => "新增落单",
            Self::Orders => "落单记录",
            Self::Redeem => "兑奖中心",
            Self::Winners => "中奖号码",
            Self::People => "用户与门店",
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

    fn index(self) -> &'static str {
        match self {
            Self::Summary => "01",
            Self::NewOrder => "02",
            Self::Orders => "03",
            Self::Redeem => "04",
            Self::Winners => "05",
            Self::People => "06",
            Self::Settings => "07",
        }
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
            price_two: 1.0,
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
    auth_username: String,
    auth_password: String,
    auth_error: Option<String>,
    screenshot_path: Option<PathBuf>,
    frame_count: u64,
    screenshot_requested: bool,
    screenshot_saved: bool,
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

        let (rules, sellers, stores, orders) = Self::open_state();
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
            draft_tickets: Vec::new(),
            entry_kind: TicketKind::TwoDigit,
            entry_number: String::new(),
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
            auth_username: String::new(),
            auth_password: String::new(),
            auth_error: None,
            screenshot_path,
            frame_count: 0,
            screenshot_requested: false,
            screenshot_saved: false,
        }
    }

    fn open_state() -> (Rules, Vec<Seller>, Vec<Store>, Vec<Order>) {
        let rules = Rules::default();
        let sellers = seed_sellers();
        let stores = seed_stores();
        let orders = seed_orders(&rules);

        (rules, sellers, stores, orders)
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
        let number = ticket.number.trim();
        let payout = if number == suffix(&self.rules.drawn_first, 2) {
            self.rules.chance_first
        } else if number == suffix(&self.rules.drawn_second, 2) {
            self.rules.chance_second
        } else if number == suffix(&self.rules.drawn_third, 2) {
            self.rules.chance_third
        } else {
            0.0
        };
        ticket.quantity as f64 * self.rules.price_two * payout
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

    fn billete_place_prize(&self, number: &str, drawn: &str, place: usize) -> f64 {
        if number == drawn {
            return match place {
                0 => self.rules.four_first_full,
                1 => self.rules.four_second_full,
                _ => self.rules.four_third_full,
            };
        }

        let front3 = prefix(number, 3) == prefix(drawn, 3);
        let back3 = suffix(number, 3) == suffix(drawn, 3);
        if front3 || back3 {
            return match place {
                0 => self.rules.four_first_three,
                1 => self.rules.four_second_three,
                _ => self.rules.four_third_three,
            };
        }

        let back2 = suffix(number, 2) == suffix(drawn, 2);
        let front2 = prefix(number, 2) == prefix(drawn, 2);
        if place == 0 && (front2 || back2) {
            return self.rules.four_first_two;
        }
        if place != 0 && back2 {
            return match place {
                1 => self.rules.four_second_two,
                _ => self.rules.four_third_two,
            };
        }

        if place == 0 && suffix(number, 1) == suffix(drawn, 1) {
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

    fn set_page(&mut self, page: Page) {
        self.page = page;
        self.selected_order = None;
        self.toast = None;
    }

    fn auth_screen(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(52.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 32.0, GOLD);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "三",
                FontId::proportional(28.0),
                NAV,
            );
            ui.add_space(10.0);
            ui.label(RichText::new("三标捞多D").size(24.0).strong().color(INK));
            ui.label(RichText::new("简洁经营台").size(12.0).color(MUTED));
            ui.add_space(22.0);

            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(8.0)
                .inner_margin(Margin::same(20))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width().min(340.0));
                    ui.label(RichText::new("登录").size(17.0).strong().color(INK));
                    ui.add_space(8.0);

                    auth_field_label(ui, "用户名");
                    ui.add_sized(
                        [ui.available_width(), 44.0],
                        egui::TextEdit::singleline(&mut self.auth_username)
                            .hint_text("用户名")
                            .font(FontId::proportional(16.0))
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(10.0);

                    auth_field_label(ui, "密码");
                    ui.add_sized(
                        [ui.available_width(), 44.0],
                        egui::TextEdit::singleline(&mut self.auth_password)
                            .password(true)
                            .font(FontId::proportional(16.0))
                            .desired_width(f32::INFINITY),
                    );

                    if let Some(error) = &self.auth_error {
                        ui.add_space(8.0);
                        ui.label(RichText::new(error).size(11.0).color(CORAL));
                    }

                    ui.add_space(14.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 38.0],
                            egui::Button::new(
                                RichText::new("登录")
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(TEAL)
                            .corner_radius(7.0),
                        )
                        .clicked()
                    {
                        self.submit_auth();
                    }

                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("默认账号 admin · 密码 123456")
                            .size(10.5)
                            .color(MUTED),
                    );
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

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 21.0, GOLD);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                "三",
                FontId::proportional(22.0),
                NAV,
            );
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("三标捞多D")
                        .size(17.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(RichText::new("简洁经营台").size(11.5).color(NAV_MUTED));
            });
        });

        ui.add_space(28.0);
        ui.label(RichText::new("工作台").size(11.0).color(NAV_MUTED));
        ui.add_space(7.0);
        self.nav_item(ui, Page::Summary, "⌂");
        self.nav_item(ui, Page::NewOrder, "+");
        self.nav_item(ui, Page::Orders, "≡");
        self.nav_item(ui, Page::Redeem, "√");
        self.nav_item(ui, Page::Winners, "★");

        ui.add_space(18.0);
        ui.label(RichText::new("管理").size(11.0).color(NAV_MUTED));
        ui.add_space(7.0);
        self.nav_item(ui, Page::People, "◎");
        self.nav_item(ui, Page::Settings, "⚙");

        let current_user = self
            .current_user
            .clone()
            .unwrap_or_else(|| "未登录".to_owned());
        let current_store = self.current_store.clone();
        let current_initial = current_user.chars().next().unwrap_or('?');
        let current_role = if current_user == "admin" {
            "管理员"
        } else {
            "门店用户"
        };
        ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
            Frame::new()
                .fill(Color32::from_rgb(18, 54, 64))
                .corner_radius(8.0)
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                        ui.painter().circle_filled(
                            rect.center(),
                            17.0,
                            Color32::from_rgb(70, 117, 128),
                        );
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            current_initial,
                            FontId::proportional(14.0),
                            Color32::WHITE,
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(&current_user)
                                    .size(13.0)
                                    .color(Color32::WHITE),
                            );
                            ui.label(
                                RichText::new(format!("{current_store} · {current_role}"))
                                    .size(10.5)
                                    .color(NAV_MUTED),
                            );
                        });
                    });
                });
            ui.add_space(4.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("退出登录").size(10.5).color(NAV_MUTED))
                        .frame(false),
                )
                .clicked()
            {
                self.logout();
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new("内存数据 · 本会话有效")
                    .size(10.5)
                    .color(NAV_MUTED),
            );
            ui.add_space(8.0);
        });
    }

    fn nav_item(&mut self, ui: &mut egui::Ui, page: Page, symbol: &str) {
        let selected = self.page == page;
        let height = 42.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::click());
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, 7.0, NAV_ACTIVE);
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rect.min.x, rect.min.y + 8.0),
                    Vec2::new(3.0, rect.height() - 16.0),
                ),
                2.0,
                GOLD,
            );
        } else if response.hovered() {
            painter.rect_filled(rect, 7.0, Color32::from_rgb(18, 54, 64));
        }
        painter.text(
            Pos2::new(rect.min.x + 18.0, rect.center().y),
            Align2::CENTER_CENTER,
            symbol,
            FontId::proportional(15.0),
            if selected { GOLD } else { NAV_MUTED },
        );
        painter.text(
            Pos2::new(rect.min.x + 38.0, rect.center().y),
            Align2::LEFT_CENTER,
            page.title(),
            FontId::proportional(14.0),
            if selected { Color32::WHITE } else { NAV_TEXT },
        );
        painter.text(
            Pos2::new(rect.max.x - 16.0, rect.center().y),
            Align2::RIGHT_CENTER,
            page.index(),
            FontId::monospace(9.5),
            if selected {
                Color32::from_rgb(210, 179, 119)
            } else {
                Color32::from_rgb(96, 127, 134)
            },
        );
        if response.clicked() {
            self.set_page(page);
        }
    }

    fn mobile_nav(&mut self, ui: &mut egui::Ui) {
        let pages = [
            (Page::Summary, "⌂", "总览"),
            (Page::NewOrder, "+", "落单"),
            (Page::Orders, "≡", "记录"),
            (Page::Redeem, "√", "兑奖"),
            (Page::Winners, "★", "开奖"),
            (Page::People, "◎", "用户"),
            (Page::Settings, "⚙", "设置"),
        ];
        ui.columns(7, |columns| {
            for (column, (page, symbol, label)) in columns.iter_mut().zip(pages) {
                let selected = self.page == page;
                let (rect, response) = column
                    .allocate_exact_size(Vec2::new(column.available_width(), 52.0), Sense::click());
                let painter = column.painter();
                if selected {
                    painter.rect_filled(rect, 7.0, NAV_ACTIVE);
                } else if response.hovered() {
                    painter.rect_filled(rect, 7.0, Color32::from_rgb(18, 54, 64));
                }
                painter.text(
                    Pos2::new(rect.center().x, rect.top() + 15.0),
                    Align2::CENTER_CENTER,
                    symbol,
                    FontId::proportional(17.0),
                    if selected { GOLD } else { NAV_MUTED },
                );
                painter.text(
                    Pos2::new(rect.center().x, rect.bottom() - 14.0),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(10.5),
                    if selected { Color32::WHITE } else { NAV_TEXT },
                );
                if response.clicked() {
                    self.set_page(page);
                }
            }
        });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let compact = ui.available_width() < 560.0;
        let title = self.page.title();
        let subtitle = self.page.subtitle();
        let event_name = self.rules.event_name.clone();
        if compact {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).size(21.0).strong().color(INK));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("+ 落单")
                                        .size(12.0)
                                        .strong()
                                        .color(Color32::WHITE),
                                )
                                .fill(TEAL)
                                .corner_radius(7.0)
                                .min_size(Vec2::new(74.0, 32.0)),
                            )
                            .clicked()
                        {
                            self.set_page(Page::NewOrder);
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(RichText::new(subtitle).size(11.5).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.page == Page::Summary && bluetooth_icon_button(ui).clicked() {
                            self.bluetooth_window = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("退出").size(10.5).color(MUTED))
                                    .frame(false),
                            )
                            .clicked()
                        {
                            self.logout();
                        }
                        ui.label(
                            RichText::new(format!("{event_name} · 今日"))
                                .size(10.5)
                                .color(MUTED),
                        );
                    });
                });
            });
        } else {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).size(23.0).strong().color(INK));
                    ui.label(RichText::new(subtitle).size(12.5).color(MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.page == Page::Summary && bluetooth_icon_button(ui).clicked() {
                        self.bluetooth_window = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("退出").size(10.5).color(MUTED))
                                .frame(false),
                        )
                        .clicked()
                    {
                        self.logout();
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("+ 新增落单")
                                    .size(13.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(TEAL)
                            .corner_radius(8.0)
                            .min_size(Vec2::new(112.0, 36.0)),
                        )
                        .clicked()
                    {
                        self.set_page(Page::NewOrder);
                    }
                    Frame::new()
                        .fill(SURFACE)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .corner_radius(18.0)
                        .inner_margin(Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{event_name} · 今日"))
                                    .size(11.5)
                                    .color(MUTED),
                            );
                        });
                });
            });
        }
        ui.add_space(12.0);
    }

    fn summary_page(&mut self, ui: &mut egui::Ui) {
        let dates = self.available_dates();
        if self.summary_date.is_empty() {
            if let Some(latest) = dates.last() {
                self.summary_date = latest.clone();
            }
        }

        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("日期").size(11.0).strong().color(MUTED));
                    egui::ComboBox::from_id_salt("summary_date")
                        .selected_text(&self.summary_date)
                        .show_ui(ui, |ui| {
                            for date in dates.iter().rev() {
                                ui.selectable_value(&mut self.summary_date, date.clone(), date);
                            }
                        });
                    ui.add_space(10.0);
                    ui.label(RichText::new("店铺").size(11.0).strong().color(MUTED));
                    egui::ComboBox::from_id_salt("summary_store")
                        .selected_text(&self.summary_store)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.summary_store,
                                "所有店铺".to_owned(),
                                "所有店铺",
                            );
                            for store in &self.stores {
                                ui.selectable_value(
                                    &mut self.summary_store,
                                    store.name.clone(),
                                    &store.name,
                                );
                            }
                        });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("期数 {}", self.rules.event_name))
                                .size(11.5)
                                .strong()
                                .color(INK),
                        );
                    });
                });
            });
        ui.add_space(12.0);

        let selected_orders = self
            .summary_orders()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let orders: Vec<&Order> = selected_orders.iter().collect();
        let sales: f64 = orders.iter().map(|order| order.total).sum();
        let commission: f64 = orders.iter().map(|order| order.commission).sum();
        let income = sales - commission;
        let winnings: f64 = orders.iter().map(|order| self.order_winnings(order)).sum();
        let redeemed: f64 = orders
            .iter()
            .filter(|order| order.redeemed)
            .map(|order| self.order_winnings(order))
            .sum();
        let unredeemed = winnings - redeemed;
        let profit = income - winnings;

        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                section_heading(
                    ui,
                    "汇总",
                    &format!("{} · {}", self.summary_date, self.summary_store),
                );
                ui.add_space(8.0);
                ui.columns(3, |columns| {
                    summary_stat(&mut columns[0], "落单金额", &money(sales), TEAL);
                    summary_stat(&mut columns[1], "佣金", &money(commission), GOLD);
                    summary_stat(&mut columns[2], "兑奖前收入", &money(income), BLUE);
                });
                ui.add_space(8.0);
                ui.columns(3, |columns| {
                    summary_stat(&mut columns[0], "中奖金额合计", &money(winnings), CORAL);
                    summary_stat(&mut columns[1], "已兑奖金额", &money(redeemed), TEAL);
                    summary_stat(&mut columns[2], "未兑奖金额", &money(unredeemed), GOLD);
                });
                ui.add_space(8.0);
                Frame::new()
                    .fill(TEAL_SOFT)
                    .corner_radius(7.0)
                    .inner_margin(Margin::same(11))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("本期合计盈亏")
                                    .size(11.0)
                                    .strong()
                                    .color(TEAL),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(money(profit)).size(17.0).strong().color(INK),
                                );
                            });
                        });
                    });
            });
        ui.add_space(12.0);

        if self.summary_winning_panel(ui, &orders) {
            self.set_page(Page::Winners);
        }
        ui.add_space(12.0);
        self.summary_table(ui, &orders);
        ui.add_space(18.0);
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
            .collect()
    }

    fn summary_winning_panel(&self, ui: &mut egui::Ui, orders: &[&Order]) -> bool {
        let mut clicked = false;
        self.winning_kind_table(ui, "两位数中奖情况", TicketKind::TwoDigit, orders);
        ui.add_space(12.0);
        self.chance_detail_table(ui, orders);
        ui.add_space(12.0);
        self.winning_kind_table(ui, "四位数中奖情况", TicketKind::FourDigit, orders);
        ui.add_space(12.0);
        self.four_digit_detail_table(ui, orders);
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("点击查看中奖信息")
                            .size(11.0)
                            .strong()
                            .color(TEAL),
                    )
                    .frame(false),
                )
                .clicked()
            {
                clicked = true;
            }
        });
        clicked
    }

    fn winning_kind_table(
        &self,
        ui: &mut egui::Ui,
        title: &str,
        kind: TicketKind,
        orders: &[&Order],
    ) {
        let drawn_numbers: Vec<String> = match kind {
            TicketKind::TwoDigit => [
                suffix(&self.rules.drawn_first, 2),
                suffix(&self.rules.drawn_second, 2),
                suffix(&self.rules.drawn_third, 2),
            ]
            .to_vec(),
            TicketKind::FourDigit => [
                self.rules.drawn_first.clone(),
                self.rules.drawn_second.clone(),
                self.rules.drawn_third.clone(),
            ]
            .to_vec(),
        };

        let unit_price = match kind {
            TicketKind::TwoDigit => self.rules.price_two,
            TicketKind::FourDigit => self.rules.price_four,
        };
        let mut quantity = 0_u32;
        let mut sales = 0.0_f64;
        let mut prize_total = 0.0_f64;
        for order in orders {
            for ticket in &order.tickets {
                if ticket.kind != kind {
                    continue;
                }
                quantity += ticket.quantity;
                sales += ticket.quantity as f64 * unit_price;
                prize_total += self.ticket_winnings(ticket);
            }
        }
        let commission = sales * self.rules.seller_commission;
        let income = sales - commission;

        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                section_heading(ui, title, kind.label());
                ui.add_space(8.0);
                Grid::new(format!("{:?}_table", kind))
                    .num_columns(4)
                    .spacing([0.0, 0.0])
                    .show(ui, |ui| {
                        bordered_cell(ui, "落单节数", true, 82.0);
                        bordered_cell(ui, "落单金额", true, 82.0);
                        bordered_cell(ui, "佣金", true, 82.0);
                        bordered_cell(ui, "兑奖前收入", true, 82.0);
                        ui.end_row();
                        bordered_cell(ui, &quantity.to_string(), false, 82.0);
                        bordered_cell(ui, &money(sales), false, 82.0);
                        bordered_cell(ui, &money(commission), false, 82.0);
                        bordered_cell(ui, &money(income), false, 82.0);
                        ui.end_row();
                    });
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "中奖号码 {}  ·  中奖金额合计 {}",
                        drawn_numbers.join("  "),
                        money(prize_total)
                    ))
                    .size(10.5)
                    .color(CORAL),
                );
            });
    }

    fn chance_detail_table(&self, ui: &mut egui::Ui, orders: &[&Order]) {
        let drawn = [
            suffix(&self.rules.drawn_first, 2),
            suffix(&self.rules.drawn_second, 2),
            suffix(&self.rules.drawn_third, 2),
        ];
        let labels = ["一标", "二标", "三标"];
        let mut rows = Vec::new();
        let mut total_amount = 0.0_f64;
        for (index, label) in labels.iter().enumerate() {
            let number = &drawn[index];
            let mut quantity = 0_u32;
            let mut amount = 0.0_f64;
            for order in orders {
                for ticket in &order.tickets {
                    if ticket.kind == TicketKind::TwoDigit && &ticket.number == number {
                        let winnings = self.ticket_winnings(ticket);
                        if winnings > 0.0 {
                            quantity += ticket.quantity;
                            amount += winnings;
                        }
                    }
                }
            }
            total_amount += amount;
            rows.push((label, number, quantity, amount));
        }

        let sales: f64 = orders
            .iter()
            .flat_map(|order| order.tickets.iter())
            .filter(|ticket| ticket.kind == TicketKind::TwoDigit)
            .map(|ticket| ticket.quantity as f64 * self.rules.price_two)
            .sum();
        let income = sales - sales * self.rules.seller_commission;
        let profit = income - total_amount;

        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                section_heading(ui, "中奖情况", "两位数");
                ui.add_space(8.0);
                Grid::new("chance_detail_table")
                    .num_columns(4)
                    .spacing([0.0, 0.0])
                    .show(ui, |ui| {
                        bordered_cell(ui, "等级", true, 82.0);
                        bordered_cell(ui, "号码", true, 82.0);
                        bordered_cell(ui, "节数", true, 82.0);
                        bordered_cell(ui, "金额", true, 82.0);
                        ui.end_row();
                        for (label, number, quantity, amount) in &rows {
                            bordered_cell(ui, label, false, 82.0);
                            bordered_cell(ui, number, false, 82.0);
                            bordered_cell(ui, &quantity.to_string(), false, 82.0);
                            bordered_cell(ui, &money(*amount), false, 82.0);
                            ui.end_row();
                        }
                    });
                ui.add_space(4.0);
                Grid::new("chance_detail_totals")
                    .num_columns(2)
                    .spacing([0.0, 0.0])
                    .show(ui, |ui| {
                        bordered_cell(ui, "中奖金额合计", true, 164.0);
                        bordered_cell(ui, &money(total_amount), false, 164.0);
                        ui.end_row();
                        bordered_cell(ui, "两位数盈亏", true, 164.0);
                        bordered_cell(ui, &money(profit), false, 164.0);
                        ui.end_row();
                    });
            });
    }

    fn four_digit_detail_table(&self, ui: &mut egui::Ui, orders: &[&Order]) {
        let drawn = [
            self.rules.drawn_first.as_str(),
            self.rules.drawn_second.as_str(),
            self.rules.drawn_third.as_str(),
        ];
        let mut rows = Vec::new();
        for (place, drawn) in drawn.iter().enumerate() {
            let mut amounts = [0.0_f64; 4];
            for order in orders {
                for ticket in &order.tickets {
                    if ticket.kind != TicketKind::FourDigit {
                        continue;
                    }
                    if let Some(level) = billete_level(&ticket.number, drawn, place) {
                        amounts[level - 1] +=
                            self.billete_place_prize(&ticket.number, drawn, place);
                    }
                }
            }
            rows.push((drawn.to_string(), amounts));
        }

        let actual_total: f64 = orders
            .iter()
            .flat_map(|order| order.tickets.iter())
            .filter(|ticket| ticket.kind == TicketKind::FourDigit)
            .map(|ticket| self.ticket_winnings(ticket))
            .sum();
        let sales: f64 = orders
            .iter()
            .flat_map(|order| order.tickets.iter())
            .filter(|ticket| ticket.kind == TicketKind::FourDigit)
            .map(|ticket| ticket.quantity as f64 * self.rules.price_four)
            .sum();
        let income = sales - sales * self.rules.seller_commission;
        let profit = income - actual_total;

        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                section_heading(ui, "中奖情况", "四位数");
                ui.add_space(8.0);
                Grid::new("four_digit_detail_table")
                    .num_columns(5)
                    .spacing([0.0, 0.0])
                    .show(ui, |ui| {
                        bordered_cell(ui, "号码", true, 62.0);
                        bordered_cell(ui, "中4位", true, 62.0);
                        bordered_cell(ui, "中3位", true, 62.0);
                        bordered_cell(ui, "中2位", true, 62.0);
                        bordered_cell(ui, "中1位", true, 62.0);
                        ui.end_row();
                        for (number, amounts) in &rows {
                            bordered_cell(ui, number, false, 62.0);
                            for amount in amounts {
                                bordered_cell(ui, &money(*amount), false, 62.0);
                            }
                            ui.end_row();
                        }
                    });
                ui.add_space(4.0);
                Grid::new("four_digit_detail_totals")
                    .num_columns(2)
                    .spacing([0.0, 0.0])
                    .show(ui, |ui| {
                        bordered_cell(ui, "中奖金额合计", true, 124.0);
                        bordered_cell(ui, &money(actual_total), false, 186.0);
                        ui.end_row();
                        bordered_cell(ui, "四位数盈亏", true, 124.0);
                        bordered_cell(ui, &money(profit), false, 186.0);
                        ui.end_row();
                    });
            });
    }

    fn summary_table(&self, ui: &mut egui::Ui, orders: &[&Order]) {
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                section_heading(ui, "每日表格数据", "按销售人员汇总");
                ui.add_space(8.0);
                Grid::new("summary_daily_table")
                    .num_columns(6)
                    .spacing([0.0, 0.0])
                    .show(ui, |ui| {
                        bordered_cell(ui, "日期", true, 62.0);
                        bordered_cell(ui, "销售人员", true, 62.0);
                        bordered_cell(ui, "落单金额", true, 62.0);
                        bordered_cell(ui, "佣金", true, 62.0);
                        bordered_cell(ui, "中奖金额", true, 62.0);
                        bordered_cell(ui, "收入", true, 62.0);
                        ui.end_row();

                        let mut rows: Vec<(String, String, f64, f64, f64)> = Vec::new();
                        for seller in &self.sellers {
                            let seller_orders: Vec<&Order> = orders
                                .iter()
                                .copied()
                                .filter(|order| order.seller == seller.name)
                                .collect();
                            if seller_orders.is_empty() {
                                continue;
                            }
                            let sales: f64 = seller_orders.iter().map(|order| order.total).sum();
                            let commission: f64 =
                                seller_orders.iter().map(|order| order.commission).sum();
                            let winnings: f64 = seller_orders
                                .iter()
                                .map(|order| self.order_winnings(order))
                                .sum();
                            rows.push((
                                self.summary_date.clone(),
                                seller.name.clone(),
                                sales,
                                commission,
                                winnings,
                            ));
                        }
                        for (date, seller, sales, commission, winnings) in rows {
                            bordered_cell(ui, &date, false, 62.0);
                            bordered_cell(ui, &seller, false, 62.0);
                            bordered_cell(ui, &money(sales), false, 62.0);
                            bordered_cell(ui, &money(commission), false, 62.0);
                            bordered_cell(ui, &money(winnings), false, 62.0);
                            bordered_cell(ui, &money(sales - commission), false, 62.0);
                            ui.end_row();
                        }
                    });
            });
    }

    fn metric_cards(&self, ui: &mut egui::Ui) {
        let metrics = [
            (
                "今日营业额",
                money(self.total_sales()),
                "较昨日 +12.4%".to_owned(),
                TEAL,
                TEAL_SOFT,
            ),
            (
                "落单数量",
                format!("{} 单", self.orders.len()),
                "平均每单 3 个号码".to_owned(),
                BLUE,
                BLUE_SOFT,
            ),
            (
                "待兑奖金额",
                money(self.total_unredeemed()),
                format!(
                    "{} 笔订单",
                    self.orders.iter().filter(|o| !o.redeemed).count()
                ),
                CORAL,
                CORAL_SOFT,
            ),
            (
                "门店佣金",
                money(self.total_commission()),
                "按各销售人员比例计算".to_owned(),
                GOLD,
                GOLD_SOFT,
            ),
        ];
        let draw = |ui: &mut egui::Ui, index: usize| {
            let (label, value, detail, accent, soft) = &metrics[index];
            let value = value.as_str();
            let detail = detail.as_str();
            metric_card(ui, label, value, detail, *accent, *soft);
        };
        if ui.available_width() >= 760.0 {
            ui.columns(4, |columns| {
                for (index, column) in columns.iter_mut().enumerate() {
                    draw(column, index);
                }
            });
        } else {
            ui.columns(2, |columns| {
                for index in 0..2 {
                    draw(&mut columns[index], index);
                }
            });
            ui.add_space(12.0);
            ui.columns(2, |columns| {
                for index in 0..2 {
                    draw(&mut columns[index], index + 2);
                }
            });
        }
    }

    fn quick_actions(&mut self, ui: &mut egui::Ui) {
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                section_heading(ui, "快捷操作", "常用任务");
                ui.add_space(10.0);
                let gap = 10.0;
                let width = (ui.available_width() - gap) / 2.0;
                ui.horizontal(|ui| {
                    if quick_tile(ui, width, "+", "新增落单", "录入号码", GOLD_SOFT, GOLD).clicked()
                    {
                        self.set_page(Page::NewOrder);
                    }
                    if quick_tile(ui, width, "√", "处理兑奖", "确认中奖", TEAL_SOFT, TEAL).clicked()
                    {
                        self.set_page(Page::Redeem);
                    }
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if quick_tile(
                        ui,
                        width,
                        "★",
                        "录入开奖号码",
                        &self.rules.event_name,
                        CORAL_SOFT,
                        CORAL,
                    )
                    .clicked()
                    {
                        self.set_page(Page::Winners);
                    }
                    if quick_tile(
                        ui,
                        width,
                        "◎",
                        "用户与门店",
                        &format!("{} 位用户", self.sellers.len()),
                        BLUE_SOFT,
                        BLUE,
                    )
                    .clicked()
                    {
                        self.set_page(Page::People);
                    }
                });
            });
    }

    fn new_order_page(&mut self, ui: &mut egui::Ui) {
        two_app_columns(ui, self, App::order_entry_card, App::order_cart_card);
        ui.add_space(20.0);
    }

    fn order_entry_card(&mut self, ui: &mut egui::Ui) {
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                section_heading(ui, "录入号码", "逐项加入当前订单");
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            self.entry_kind == TicketKind::TwoDigit,
                            RichText::new("2 位数").size(12.5),
                        )
                        .clicked()
                    {
                        self.entry_kind = TicketKind::TwoDigit;
                        self.entry_number.clear();
                    }
                    if ui
                        .selectable_label(
                            self.entry_kind == TicketKind::FourDigit,
                            RichText::new("4 位数").size(12.5),
                        )
                        .clicked()
                    {
                        self.entry_kind = TicketKind::FourDigit;
                        self.entry_number.clear();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let price = match self.entry_kind {
                            TicketKind::TwoDigit => self.rules.price_two,
                            TicketKind::FourDigit => self.rules.price_four,
                        };
                        ui.label(
                            RichText::new(format!("单价 {}", money(price)))
                                .size(11.5)
                                .color(MUTED),
                        );
                    });
                });
                ui.add_space(14.0);
                field_label(ui, "号码");
                ui.add(
                    egui::TextEdit::singleline(&mut self.entry_number)
                        .hint_text(if self.entry_kind == TicketKind::TwoDigit {
                            "例如 273 表示 27 号 3 份"
                        } else {
                            "例如 10245 表示 1024 号 5 份"
                        })
                        .desired_width(f32::INFINITY)
                        .font(FontId::monospace(18.0)),
                );
                ui.add_space(16.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 38.0],
                        egui::Button::new(
                            RichText::new("+ 加入当前订单")
                                .size(13.0)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(TEAL)
                        .corner_radius(7.0),
                    )
                    .clicked()
                {
                    self.add_draft_ticket();
                }
                ui.add_space(15.0);
                Frame::new()
                    .fill(GOLD_SOFT)
                    .corner_radius(7.0)
                    .inner_margin(Margin::same(11))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("今日锁定号码")
                                .size(11.0)
                                .strong()
                                .color(Color32::from_rgb(120, 82, 22)),
                        );
                        ui.label(
                            RichText::new("13 · 44 · 1949")
                                .size(13.0)
                                .monospace()
                                .color(Color32::from_rgb(120, 82, 22)),
                        );
                    });
            });
    }

    fn order_cart_card(&mut self, ui: &mut egui::Ui) {
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                section_heading(ui, "当前订单", "确认号码与金额");
                ui.add_space(8.0);
                if self.draft_tickets.is_empty() {
                    ui.add_space(36.0);
                    ui.vertical_centered(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                        ui.painter().circle_filled(rect.center(), 22.0, TEAL_SOFT);
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            "+",
                            FontId::proportional(24.0),
                            TEAL,
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new("还没有号码").size(13.0).color(INK));
                        ui.label(
                            RichText::new("从左侧录入后加入订单")
                                .size(11.0)
                                .color(MUTED),
                        );
                    });
                    ui.add_space(34.0);
                } else {
                    let mut remove = None;
                    for (index, ticket) in self.draft_tickets.iter().enumerate() {
                        Frame::new()
                            .fill(Color32::from_rgb(250, 249, 244))
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .corner_radius(7.0)
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&ticket.number)
                                            .size(18.0)
                                            .monospace()
                                            .strong()
                                            .color(INK),
                                    );
                                    ui.label(
                                        RichText::new(ticket.kind.label()).size(10.5).color(MUTED),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("移除").size(10.5).color(CORAL),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            remove = Some(index);
                                        }
                                        let unit = match ticket.kind {
                                            TicketKind::TwoDigit => self.rules.price_two,
                                            TicketKind::FourDigit => self.rules.price_four,
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "× {}   {}",
                                                ticket.quantity,
                                                money(ticket.quantity as f64 * unit)
                                            ))
                                            .size(11.5)
                                            .color(INK),
                                        );
                                    });
                                });
                            });
                        ui.add_space(7.0);
                    }
                    if let Some(index) = remove {
                        self.draft_tickets.remove(index);
                    }
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("订单合计").size(12.5).color(MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(money(self.draft_total()))
                                .size(21.0)
                                .strong()
                                .color(INK),
                        );
                    });
                });
                ui.add_space(12.0);
                let can_save = !self.draft_tickets.is_empty();
                let button = egui::Button::new(
                    RichText::new("保存落单")
                        .size(13.0)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(if can_save {
                    GOLD
                } else {
                    Color32::from_gray(176)
                })
                .corner_radius(7.0);
                if ui.add_sized([ui.available_width(), 38.0], button).clicked() && can_save {
                    self.save_order();
                }
            });
    }

    fn add_draft_ticket(&mut self) {
        let input = self.entry_number.trim();
        let expected = self.entry_kind.digits();
        if input.len() < expected || !input.chars().all(|char| char.is_ascii_digit()) {
            self.toast = Some(format!(
                "请输入至少 {expected} 位数字，例如 273 表示 27 号 3 份"
            ));
            return;
        }
        let (number, quantity) = if input.len() == expected {
            (input.to_owned(), 1)
        } else {
            let (number, quantity) = input.split_at(expected);
            match quantity.parse::<u32>() {
                Ok(quantity) if quantity > 0 => (number.to_owned(), quantity),
                _ => {
                    self.toast = Some("号码后的数量无效".to_owned());
                    return;
                }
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
                    ui.add(
                        egui::TextEdit::singleline(&mut self.order_search)
                            .hint_text("搜索单号、销售人员或号码")
                            .desired_width(f32::INFINITY),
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
                        ui.add(
                            egui::TextEdit::singleline(&mut self.order_search)
                                .hint_text("搜索单号、销售人员或号码")
                                .desired_width(320.0),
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
                ui.add_space(14.0);
                let indices = self.filtered_order_indices();
                let mut edit_index = None;
                let mut delete_index = None;
                if ui.available_width() < 620.0 {
                    for index in indices {
                        let order = &self.orders[index];
                        Frame::new()
                            .fill(Color32::from_rgb(250, 249, 244))
                            .stroke(Stroke::new(1.0_f32, BORDER))
                            .corner_radius(7.0)
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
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
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("删除").size(10.5).color(CORAL),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            delete_index = Some(index);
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
                        ui.add_space(8.0);
                    }
                } else {
                    Grid::new("orders_table")
                        .num_columns(6)
                        .spacing([18.0, 12.0])
                        .striped(true)
                        .show(ui, |ui| {
                            table_header(ui, "单号");
                            table_header(ui, "销售人员");
                            table_header(ui, "号码");
                            table_header(ui, "金额");
                            table_header(ui, "状态");
                            table_header(ui, "操作");
                            ui.end_row();
                            for index in indices {
                                let order = &self.orders[index];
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
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("删除").size(10.5).color(CORAL),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    delete_index = Some(index);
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
                if let Some(index) = delete_index {
                    if index < self.orders.len() {
                        self.orders.remove(index);
                        self.toast = Some("落单已删除".to_owned());
                        if self.selected_order == Some(index) {
                            self.selected_order = None;
                        }
                    }
                }
                if self.filtered_orders().is_empty() {
                    ui.add_space(30.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("没有找到符合条件的订单").color(MUTED));
                    });
                }
            });
        ui.add_space(20.0);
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
                ui.add(
                    egui::TextEdit::singleline(&mut self.redeem_search)
                        .hint_text("输入单号搜索")
                        .desired_width(f32::INFINITY),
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
                    ui.add(
                        egui::TextEdit::singleline(&mut self.redeem_search)
                            .hint_text("输入单号搜索")
                            .desired_width(220.0),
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
                                ui.label(
                                    RichText::new(
                                        order
                                            .tickets
                                            .iter()
                                            .map(|ticket| {
                                                format!("{} ×{}", ticket.number, ticket.quantity)
                                            })
                                            .collect::<Vec<_>>()
                                            .join("  "),
                                    )
                                    .size(11.0)
                                    .monospace()
                                    .color(MUTED),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if order.redeemed {
                                        ui.label(RichText::new("已兑奖").size(11.0).color(TEAL));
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
                                        RichText::new(money(winnings))
                                            .size(17.0)
                                            .strong()
                                            .color(if order.redeemed { MUTED } else { CORAL }),
                                    );
                                });
                            });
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
        let mut drawn_first = self.rules.drawn_first.clone();
        let mut drawn_second = self.rules.drawn_second.clone();
        let mut drawn_third = self.rules.drawn_third.clone();
        let display_first = drawn_first.clone();
        let display_second = drawn_second.clone();
        let display_third = drawn_third.clone();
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
                            ("第一名", &display_first, GOLD, GOLD_SOFT),
                            ("第二名", &display_second, TEAL, TEAL_SOFT),
                            ("第三名", &display_third, BLUE, BLUE_SOFT),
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
                                        "Chance 比三组号码的最后两位；Billete 按第一名、第二名、第三名分别派奖",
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
                        field_label(ui, "第一名");
                        ui.add(
                            egui::TextEdit::singleline(&mut drawn_first)
                                .font(FontId::monospace(18.0))
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(12.0);
                        field_label(ui, "第二名");
                        ui.add(
                            egui::TextEdit::singleline(&mut drawn_second)
                                .font(FontId::monospace(18.0))
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(12.0);
                        field_label(ui, "第三名");
                        ui.add(
                            egui::TextEdit::singleline(&mut drawn_third)
                                .font(FontId::monospace(18.0))
                                .desired_width(f32::INFINITY),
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
                            let valid_len = drawn_first.len() == 4
                                && drawn_second.len() == 4
                                && drawn_third.len() == 4;
                            let all_digits = [&drawn_first, &drawn_second, &drawn_third]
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
        if save_valid {
            self.rules.drawn_first = drawn_first;
            self.rules.drawn_second = drawn_second;
            self.rules.drawn_third = drawn_third;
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
                            ui.add(
                                egui::TextEdit::singleline(&mut new_user_name)
                                    .hint_text("姓名")
                                    .desired_width(110.0),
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
                            ui.add(
                                egui::TextEdit::singleline(&mut new_store_name)
                                    .hint_text("门店名称")
                                    .desired_width(120.0),
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut new_store_manager)
                                    .hint_text("管理员")
                                    .desired_width(100.0),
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
                        settings_number_row(ui, "第一名后两位", &mut chance_first, "$", 1.0);
                        settings_number_row(ui, "第二名后两位", &mut chance_second, "$", 1.0);
                        settings_number_row(ui, "第三名后两位", &mut chance_third, "$", 1.0);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Billete · 4 位数第一名")
                                .size(11.5)
                                .strong()
                                .color(GOLD),
                        );
                        settings_number_row(ui, "4 位全中", &mut four_first_full, "$", 5.0);
                        settings_number_row(
                            ui,
                            "前 3 位或后 3 位",
                            &mut four_first_three,
                            "$",
                            1.0,
                        );
                        settings_number_row(ui, "前 2 位或后 2 位", &mut four_first_two, "$", 1.0);
                        settings_number_row(ui, "仅最后 1 位", &mut four_first_last, "$", 1.0);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Billete · 4 位数第二名")
                                .size(11.5)
                                .strong()
                                .color(TEAL),
                        );
                        settings_number_row(ui, "4 位全中", &mut four_second_full, "$", 5.0);
                        settings_number_row(
                            ui,
                            "前 3 位或后 3 位",
                            &mut four_second_three,
                            "$",
                            1.0,
                        );
                        settings_number_row(ui, "后 2 位", &mut four_second_two, "$", 1.0);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Billete · 4 位数第三名")
                                .size(11.5)
                                .strong()
                                .color(BLUE),
                        );
                        settings_number_row(ui, "4 位全中", &mut four_third_full, "$", 5.0);
                        settings_number_row(
                            ui,
                            "前 3 位或后 3 位",
                            &mut four_third_three,
                            "$",
                            1.0,
                        );
                        settings_number_row(ui, "后 2 位", &mut four_third_two, "$", 1.0);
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
                        for ticket in &mut tickets {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(ticket.kind.label()).size(10.5).color(MUTED),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut ticket.number)
                                        .desired_width(120.0)
                                        .font(FontId::monospace(14.0)),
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
        if self.current_user.is_some() {
            let mobile = ctx.screen_rect().width() < 900.0;
            if mobile {
                egui::TopBottomPanel::bottom("mobile_navigation")
                    .exact_height(64.0)
                    .resizable(false)
                    .frame(Frame::new().fill(NAV).inner_margin(Margin::symmetric(6, 7)))
                    .show(ctx, |ui| self.mobile_nav(ui));
            } else {
                egui::SidePanel::left("navigation")
                    .exact_width(222.0)
                    .resizable(false)
                    .frame(
                        Frame::new()
                            .fill(NAV)
                            .inner_margin(Margin::symmetric(14, 10)),
                    )
                    .show(ctx, |ui| self.sidebar(ui));
            }

            egui::CentralPanel::default()
                .frame(Frame::new().fill(BG).inner_margin(if mobile {
                    Margin::symmetric(12, 12)
                } else {
                    Margin::symmetric(22, 18)
                }))
                .show(ctx, |ui| {
                    self.top_bar(ui);
                    self.toast(ui);
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| match self.page {
                            Page::Summary => self.summary_page(ui),
                            Page::NewOrder => self.new_order_page(ui),
                            Page::Orders => self.orders_page(ui),
                            Page::Redeem => self.redeem_page(ui),
                            Page::Winners => self.winners_page(ui),
                            Page::People => self.people_page(ui),
                            Page::Settings => self.settings_page(ui),
                        });
                });
            self.order_details_window(ctx);
            self.print_preview_window(ctx);
            self.bluetooth_window(ctx);
            self.edit_order_window(ctx);
        } else {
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

fn bluetooth_icon_button(ui: &mut egui::Ui) -> egui::Response {
    ui.add(egui::Button::new(RichText::new("蓝牙").size(10.5).color(BLUE)).frame(false))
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

fn billete_level(number: &str, drawn: &str, place: usize) -> Option<usize> {
    if number == drawn {
        return Some(4);
    }
    if prefix(number, 3) == prefix(drawn, 3) || suffix(number, 3) == suffix(drawn, 3) {
        return Some(3);
    }
    if place == 0
        && (prefix(number, 2) == prefix(drawn, 2) || suffix(number, 2) == suffix(drawn, 2))
    {
        return Some(2);
    }
    if place != 0 && suffix(number, 2) == suffix(drawn, 2) {
        return Some(2);
    }
    if place == 0 && suffix(number, 1) == suffix(drawn, 1) {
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
    format!("${value:.2}")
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
