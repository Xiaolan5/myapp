// 测试模块（自 lib.rs 拆出）：voided_order_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn mem_db() -> Connection {
    let connection = Connection::open_in_memory().expect("内存库");
    init_schema(&connection);
    connection
}

fn order(id: &str, total: f64, voided: bool) -> Order {
    Order {
        id: id.to_owned(),
        date: "2026-12-18 01:04:12".to_owned(),
        seller: "tommy".to_owned(),
        customer: "现场客户".to_owned(),
        tickets: vec![Ticket {
            kind: TicketKind::TwoDigit,
            number: "21".to_owned(),
            quantity: 2,
        }],
        total,
        commission: total * 0.1,
        redeemed: false,
        qr_token: String::new(),
        ticket_no: String::new(),
        voided,
        voided_at: String::new(),
        redeemed_at: String::new(),
        remark: String::new(),
    }
}

#[test]
fn voided_orders_are_excluded_from_counted_totals() {
    let orders = vec![
        order("127-0193", 2.5, false),
        order("127-0192", 3.75, true),
    ];
    // 与 counted_orders() 同一套口径：作废单不算钱，但仍留在完整列表里。
    let counted: Vec<&Order> = orders.iter().filter(|order| !order.voided).collect();
    assert_eq!(counted.len(), 1);
    let sales: f64 = counted.iter().map(|order| order.total).sum();
    let commission: f64 = counted.iter().map(|order| order.commission).sum();
    assert!((sales - 2.5).abs() < 1e-9);
    assert!((commission - 0.25).abs() < 1e-9);
    assert_eq!(orders.len(), 2, "作废单仍留在完整订单列表里");
}

#[test]
fn voided_flag_round_trips_through_sqlite() {
    let connection = mem_db();
    connection
        .execute(
            "INSERT INTO orders(id, date, seller, customer, total, commission, redeemed, voided)
             VALUES ('127-1','2026-12-18 01:04:12','tommy','现场客户',2.5,0.25,0,1)",
            [],
        )
        .unwrap();
    let mut loaded = Vec::new();
    load_orders(&connection, &mut loaded);
    assert_eq!(loaded.len(), 1);
    assert!(loaded[0].voided, "作废标记要能从本地库读回来");
}

#[test]
fn voided_at_and_ticket_no_round_trip_through_sqlite() {
    let connection = mem_db();
    connection
        .execute(
            "INSERT INTO orders(id, date, seller, customer, total, commission, redeemed, voided, qr_token, ticket_no, voided_at)
             VALUES ('127-2','2026-12-18 15:35:32','主号 管理员三标','散客',0.75,0.04,0,1,'tok','Y797579333034','12/18 15:35')",
            [],
        )
        .unwrap();
    let mut loaded = Vec::new();
    load_orders(&connection, &mut loaded);
    assert_eq!(loaded.len(), 1);
    assert!(loaded[0].voided);
    assert_eq!(loaded[0].voided_at, "12/18 15:35");
    assert_eq!(loaded[0].ticket_no, "Y797579333034");
    assert_eq!(loaded[0].qr_token, "tok");
}

#[test]
fn redeemed_at_round_trips_through_sqlite() {
    let connection = mem_db();
    connection
        .execute(
            "INSERT INTO orders(id, date, seller, customer, total, commission, redeemed, voided, qr_token, ticket_no, voided_at, redeemed_at)
             VALUES ('127-3','2026-12-16 17:42:03','主号 管理员三标','散客',4.0,0.2,1,0,'','X797441975844','','2026-12-17 04:52:40.824')",
            [],
        )
        .unwrap();
    let mut loaded = Vec::new();
    load_orders(&connection, &mut loaded);
    assert_eq!(loaded.len(), 1);
    assert!(loaded[0].redeemed);
    assert_eq!(loaded[0].redeemed_at, "2026-12-17 04:52:40.824");
}

#[test]
fn local_month_day_time_formats_like_reference() {
    // 2026-12-18 15:35:00（UTC+8，函数入参为本地秒）
    assert_eq!(local_month_day_time(1_797_608_100), "12/18 15:35");
    // 2026-12-18 01:03:00（UTC+8）
    assert_eq!(local_month_day_time(1_797_555_780), "12/18 01:03");
}

#[test]
fn marking_an_order_voided_records_the_delete_stamp() {
    let mut order = order("127-0193", 2.5, false);
    mark_order_voided(&mut order, 1_797_608_100);
    assert!(order.voided);
    assert_eq!(order.voided_at, "12/18 15:35");
    // 再次标记会刷新时间，但始终保持 MM/DD HH:MM 格式。
    mark_order_voided(&mut order, 1_797_555_780);
    assert_eq!(order.voided_at, "12/18 01:03");
}

#[test]
fn voided_defaults_to_zero_on_legacy_column() {
    // 老库没有 voided 列时 load_orders 仍能读，且一律当正常单。
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE TABLE orders(id TEXT PRIMARY KEY, date TEXT NOT NULL, seller TEXT NOT NULL,
                customer TEXT NOT NULL, total REAL NOT NULL, commission REAL NOT NULL,
                redeemed INTEGER NOT NULL);
             CREATE TABLE tickets(id INTEGER PRIMARY KEY AUTOINCREMENT, order_id TEXT NOT NULL,
                kind TEXT NOT NULL, number TEXT NOT NULL, quantity INTEGER NOT NULL);
             INSERT INTO orders VALUES ('127-1','2026-12-18 01:04:12','tommy','现场客户',2.5,0.25,0);",
        )
        .unwrap();
    let mut loaded = Vec::new();
    load_orders(&connection, &mut loaded);
    assert_eq!(loaded.len(), 1);
    assert!(!loaded[0].voided);
}


#[test]
fn qr_enabled_survives_rules_json_round_trip() {
    let mut rules = Rules::default();
    assert!(rules.qr_enabled, "默认应显示二维码");

    // 关闭后序列化进 rules_json，再经同步白名单解析回 setting，再 load 回 Rules。
    rules.qr_enabled = false;
    let json = rules_json(&rules);
    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed["qr_enabled"], false);

    // 模拟 sync::apply_rules 白名单逻辑：bool -> "1"/"0" 落 settings。
    let bool_as_setting = match parsed["qr_enabled"] {
        serde_json::Value::Bool(true) => "1",
        serde_json::Value::Bool(false) => "0",
        _ => panic!("qr_enabled 应为 bool"),
    };
    assert_eq!(bool_as_setting, "0");

    let connection = Connection::open_in_memory().unwrap();
    connection.execute_batch(
        "CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);",
    ).unwrap();
    save_setting(&connection, "qr_enabled", bool_as_setting);
    let mut loaded = Rules::default();
    load_rules(&connection, &mut loaded);
    assert!(!loaded.qr_enabled, "load_rules 应把 0 解析回关闭");
}

#[test]
fn store_draft_round_trips_rules() {
    let mut rules = Rules::default();
    rules.store_name = "中心店".to_owned();
    rules.lottery_name = "nacional".to_owned();
    rules.license_count = 5.0;
    rules.license_amount = 250.5;
    rules.limit_two = 20000;
    rules.price_two = 0.25;
    let draft = StoreDraft::from_rules(&rules);
    let mut target = Rules::default();
    assert!(draft.apply_to(&mut target).is_ok());
    assert_eq!(target.store_name, "中心店");
    assert_eq!(target.lottery_name, "nacional");
    assert_eq!(target.license_count, 5.0);
    assert_eq!(target.license_amount, 250.5);
    assert_eq!(target.limit_two, 20000);
    assert_eq!(target.price_two, 0.25);
    assert_eq!(target, rules);
}

#[test]
fn store_draft_rejects_bad_number_without_writing() {
    let rules = Rules::default();
    let mut draft = StoreDraft::from_rules(&rules);
    draft.price_two = "abc".to_owned();
    let mut target = Rules::default();
    let before = target.clone();
    assert!(draft.apply_to(&mut target).is_err());
    assert_eq!(target, before);
}

#[test]
fn store_draft_clamps_nonpositive_limits() {
    let rules = Rules::default();
    let mut draft = StoreDraft::from_rules(&rules);
    draft.limit_two = "-3".to_owned();
    let mut target = Rules::default();
    assert!(draft.apply_to(&mut target).is_ok());
    assert_eq!(target.limit_two, 1);
}

#[test]
fn next_sunday_date_lands_on_the_upcoming_sunday() {
    // 2026-12-18（周五）的下一个开奖日是 2026-12-20（周日）。
    let friday_local = 1_797_595_200 + 8 * 3_600;
    assert_eq!(next_sunday_date_from_seconds(friday_local), "2026-12-20");
    // 周日当天就显示当天。
    let sunday_local = 1_797_768_000 + 8 * 3_600;
    assert_eq!(next_sunday_date_from_seconds(sunday_local), "2026-12-20");
}

#[test]
fn crop_color_image_clips_to_receipt_rect() {
    let pixels: Vec<Color32> = (0..16)
        .map(|i| Color32::from_rgb(i as u8, 0, 0))
        .collect();
    let image = egui::ColorImage {
        size: [4, 4],
        pixels,
    };
    let rect = Rect::from_min_size(Pos2::new(1.0, 1.0), Vec2::new(2.0, 2.0));
    let cropped = crop_color_image(&image, rect, 1.0).expect("crop");
    assert_eq!(cropped.size, [2, 2]);
    assert_eq!(cropped.pixels[0], Color32::from_rgb(5, 0, 0));
    assert_eq!(cropped.pixels[3], Color32::from_rgb(10, 0, 0));
    // 超出边界的区域被裁到图像内，不会 panic。
    let huge = Rect::from_min_size(Pos2::new(-10.0, -10.0), Vec2::new(100.0, 100.0));
    assert_eq!(crop_color_image(&image, huge, 1.0).unwrap().size, [4, 4]);
}
