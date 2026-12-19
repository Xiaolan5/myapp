// 测试模块（自 lib.rs 拆出）：restore_order_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn order(ticket_no: &str, id: &str, voided: bool, tickets: Vec<Ticket>) -> Order {
    Order {
        id: id.to_owned(),
        date: "2026-12-17 03:55:02".to_owned(),
        seller: "鸿哥".to_owned(),
        customer: "散客".to_owned(),
        tickets,
        total: 37.5,
        commission: 0.0,
        redeemed: false,
        qr_token: String::new(),
        ticket_no: ticket_no.to_owned(),
        voided,
        voided_at: if voided {
            "12/18 15:35".to_owned()
        } else {
            String::new()
        },
        redeemed_at: String::new(),
        remark: String::new(),
    }
}

#[test]
fn query_normalization_ignores_case_and_separators() {
    assert_eq!(normalize_order_query(" s3015 6090-8336 "), "S301560908336");
    assert_eq!(normalize_order_query("127-0186"), "1270186");
    assert_eq!(normalize_order_query("   "), "");
}

#[test]
fn restore_matches_ticket_no_id_and_digits() {
    let orders = vec![order("S301560908336", "127-0186", false, vec![])];
    assert!(find_restorable_order(&orders, "S301560908336").is_some());
    assert!(find_restorable_order(&orders, "s301560908336").is_some());
    assert!(find_restorable_order(&orders, " s3015 6090 8336 ").is_some());
    assert!(find_restorable_order(&orders, "301560908336").is_some());
    assert!(find_restorable_order(&orders, "127-0186").is_some());
    assert!(find_restorable_order(&orders, "").is_none());
    assert!(find_restorable_order(&orders, "S000000000000").is_none());
}

#[test]
fn deleted_orders_cannot_be_restored() {
    let orders = vec![
        order("S301560908336", "127-0186", true, vec![]),
        order("K301560908337", "127-0187", false, vec![]),
    ];
    assert!(find_restorable_order(&orders, "S301560908336").is_none());
    let found = find_restorable_order(&orders, "k301560908337").unwrap();
    assert_eq!(order_no(found), "K301560908337");
}

#[test]
fn restored_demo_tickets_add_up_to_reference_total() {
    let rules = Rules::default();
    let orders = demo_order_rows();
    let found = find_restorable_order(&orders, "z797450903327").unwrap();
    let total: f64 = found
        .tickets
        .iter()
        .map(|ticket| match ticket.kind {
            TicketKind::TwoDigit => ticket.quantity as f64 * rules.price_two,
            TicketKind::FourDigit => ticket.quantity as f64 * rules.price_four,
        })
        .sum();
    assert!((total - 37.5).abs() < 1e-9);
    assert_eq!(found.tickets.len(), 2);
}

#[test]
fn scanned_qr_payload_restores_tickets_without_touching_orders() {
    let order = order(
        "S301560908336",
        "127-0196",
        false,
        vec![
            Ticket {
                kind: TicketKind::TwoDigit,
                number: "37".to_owned(),
                quantity: 100,
            },
            Ticket {
                kind: TicketKind::TwoDigit,
                number: "17".to_owned(),
                quantity: 50,
            },
        ],
    );
    let orders = vec![order];
    let payload = order_qr_payload(&orders[0]);
    let scanned = parse_order_scan(&payload).expect("payload parses");
    assert_eq!(scanned, "127-0196");
    let found = find_restorable_order(&orders, &scanned).expect("order found by scanned id");
    assert_eq!(order_no(found), "S301560908336");
    assert_eq!(found.tickets.len(), 2);
    // 恢复只读取订单，落单记录本身（订单列表）保持不变。
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].tickets.len(), 2);
    assert!(!orders[0].voided);
}
