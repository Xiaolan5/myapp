// 测试模块（自 lib.rs 拆出）：people_sales_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn demo_order(id: &str, date: &str, seller: &str, total: f64, quantity: u32) -> Order {
    Order {
        id: id.to_owned(),
        date: date.to_owned(),
        seller: seller.to_owned(),
        customer: "现场客户".to_owned(),
        tickets: vec![Ticket {
            kind: TicketKind::TwoDigit,
            number: "13".to_owned(),
            quantity,
        }],
        total,
        commission: total * 0.05,
        redeemed: false,
        qr_token: String::new(),
        ticket_no: String::new(),
        voided: false,
        voided_at: String::new(),
        redeemed_at: String::new(),
        remark: String::new(),
    }
}

#[test]
fn short_order_time_drops_the_year() {
    assert_eq!(short_order_time("2026-12-17 03:28"), "12-17 03:28");
    assert_eq!(short_order_time("2026-12-17 03:28:45"), "12-17 03:28:45");
    assert_eq!(short_order_time("bad"), "bad");
}

#[test]
fn people_rows_filter_by_date_and_seller_newest_first() {
    let rules = Rules::default();
    let orders = vec![
        demo_order("127-0901", "2026-12-16 01:20", "Yesica", 2.5, 10),
        demo_order("127-0902", "2026-12-16 03:28", "Yesica", 3.75, 15),
        demo_order("127-0903", "2026-12-16 02:00", "红姐", 9.0, 36),
        demo_order("127-0904", "2026-12-15 23:00", "Yesica", 1.0, 4),
    ];
    let rows = people_rows_for(&rules, &orders, "2026-12-16", "Yesica");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].time, "12-16 03:28");
    assert_eq!(rows[1].time, "12-16 01:20");
    assert_eq!(rows[0].total, "3.75");
    assert_eq!(rows[0].redeemed, "未中奖");
    assert!(rows[0].remark.is_empty());
    assert!(rows[0].order_no.starts_with('g'));
    assert_eq!(rows[0].order_no.len(), 13);
    // 没有选日期或销售员时不出行。
    assert!(people_rows_for(&rules, &orders, "", "Yesica").is_empty());
    assert!(people_rows_for(&rules, &orders, "2026-12-16", "").is_empty());
}

#[test]
fn people_rows_show_zero_winnings_as_plain_zero() {
    let rules = Rules::default();
    // 默认开奖号是 1024 / 8308 / 2451，13 不会中奖。
    let orders = vec![demo_order("127-0905", "2026-12-16 01:20", "Yesica", 2.5, 10)];
    let rows = people_rows_for(&rules, &orders, "2026-12-16", "Yesica");
    assert_eq!(rows[0].winnings, "0");
}

#[test]
fn order_visible_admin_sees_all_employee_only_self() {
    let mine = demo_order("127-1001", "2026-12-17 10:00", "Yesica", 5.0, 20);
    let other = demo_order("127-1002", "2026-12-17 11:00", "红姐", 9.0, 36);
    let admin = demo_order("127-1003", "2026-12-17 12:00", "admin", 2.5, 10);

    // 管理员 None：三笔全可见（自己 + 员工）。
    let admin_scope: Option<String> = None;
    assert!(order_visible(&admin_scope, &mine));
    assert!(order_visible(&admin_scope, &other));
    assert!(order_visible(&admin_scope, &admin));

    // 员工 Some(自己姓名)：只看自己，看不到同事和管理员。
    let employee_scope = Some("Yesica".to_owned());
    assert!(order_visible(&employee_scope, &mine));
    assert!(!order_visible(&employee_scope, &other));
    assert!(!order_visible(&employee_scope, &admin));

    // 空姓名不会误放行所有记录。
    let empty_scope = Some(String::new());
    assert!(!order_visible(&empty_scope, &mine));
}

#[test]
fn people_rows_locked_to_self_excludes_other_sellers() {
    let rules = Rules::default();
    let orders = vec![
        demo_order("127-1010", "2026-12-17 01:20", "Yesica", 2.5, 10),
        demo_order("127-1011", "2026-12-17 03:28", "红姐", 3.75, 15),
        demo_order("127-1012", "2026-12-17 02:00", "admin", 9.0, 36),
    ];
    // 员工页面把销售员锁定为自己，明细只剩本人记录。
    let rows = people_rows_for(&rules, &orders, "2026-12-17", "Yesica");
    assert_eq!(rows.len(), 1);
    assert!(rows[0].order_no.len() > 3);
    // 管理员选其他销售员时仍可查看对应明细。
    assert_eq!(people_rows_for(&rules, &orders, "2026-12-17", "红姐").len(), 1);
    assert_eq!(people_rows_for(&rules, &orders, "2026-12-17", "admin").len(), 1);
}

#[test]
fn printer_ready_requires_a_named_device() {
    assert!(!printer_ready(""));
    assert!(!printer_ready("   "));
    assert!(printer_ready("POS-58 蓝牙打印机"));
}
