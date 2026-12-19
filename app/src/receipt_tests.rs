// 测试模块（自 lib.rs 拆出）：receipt_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn order(id: &str, date: &str) -> Order {
    Order {
        id: id.to_owned(),
        date: date.to_owned(),
        seller: "陈晨".to_owned(),
        customer: "现场客户".to_owned(),
        tickets: vec![Ticket {
            kind: TicketKind::TwoDigit,
            number: "13".to_owned(),
            quantity: 3,
        }],
        total: 0.75,
        commission: 0.375,
        redeemed: false,
        qr_token: String::new(),
        ticket_no: String::new(),
        voided: false,
        voided_at: String::new(),
        redeemed_at: String::new(),
    }
}

#[test]
fn order_no_is_stable_and_shaped_like_the_reference() {
    let a = order_no(&order("127-0187", "2026-12-11 20:33:51"));
    assert_eq!(a.len(), 13);
    assert!(a.starts_with('g'));
    assert!(a[1..].chars().all(|c| c.is_ascii_digit()));
    assert_eq!(a, order_no(&order("127-0187", "2026-12-11 20:33:51")));
    assert_ne!(a, order_no(&order("127-0188", "2026-12-11 20:33:51")));
}

#[test]
fn ticket_no_is_random_alphanumeric_and_preferred() {
    // 新编号：1 个大写字母 + 12 位数字。
    let no = new_ticket_no();
    assert_eq!(no.len(), 13);
    assert!(no.as_bytes()[0].is_ascii_uppercase());
    assert!(no[1..].chars().all(|c| c.is_ascii_digit()));
    // 连开多单编号不同（随机性）。
    assert_ne!(new_ticket_no(), new_ticket_no());

    // 有 ticket_no 时 order_no 优先返回它，而不是派生的 g 开头值。
    let mut o = order("127-0187", "2026-12-11 20:33:51");
    o.ticket_no = no.clone();
    assert_eq!(order_no(&o), no);
}

#[test]
fn migrate_adds_ticket_no_to_old_order_tables() {
    let connection = Connection::open_in_memory().unwrap();
    connection.execute_batch(
        "CREATE TABLE orders(id TEXT PRIMARY KEY, date TEXT NOT NULL, seller TEXT NOT NULL,
         customer TEXT NOT NULL, total REAL NOT NULL, commission REAL NOT NULL,
         redeemed INTEGER NOT NULL, voided INTEGER NOT NULL DEFAULT 0,
         qr_token TEXT NOT NULL DEFAULT '');
         PRAGMA user_version = 4;",
    ).unwrap();
    migrate(&connection);
    assert!(table_has_column(&connection, "orders", "ticket_no"));
    let version: i64 = connection.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(version, SCHEMA_VERSION);
}

#[test]
fn next_order_id_takes_max_plus_one_instead_of_list_length() {
    // 列表 9 笔、最大单号 0196：旧算法 9 + 187 = 196 会撞上已有 0196。
    let orders = vec![
        order("127-0196", "2026-12-16 01:31"),
        order("127-0195", "2026-12-15 07:54"),
        order("127-0194", "2026-12-15 00:32"),
        order("127-0192", "2026-12-14 14:43"),
    ];
    assert_eq!(next_order_id(&orders), "127-0197");
    // 删过单留下的空号不回填，永远接在最大单号后面。
    let with_gap = vec![order("127-0188", "x"), order("127-0192", "y")];
    assert_eq!(next_order_id(&with_gap), "127-0193");
    // 空库沿用原来的起始号 0187。
    assert_eq!(next_order_id(&[]), "127-0187");
}

#[test]
fn qr_matrix_has_three_finder_patterns_and_is_deterministic() {
    let m = qr_matrix(12345);
    assert_eq!(m.len(), 25);
    assert!(m.iter().all(|row| row.len() == 25));
    for (ox, oy) in [(0, 0), (18, 0), (0, 18)] {
        for dy in 0..7 {
            for dx in 0..7 {
                let edge = dx == 0 || dx == 6 || dy == 0 || dy == 6;
                let core = dx >= 2 && dx <= 4 && dy >= 2 && dy <= 4;
                assert_eq!(m[oy + dy][ox + dx], edge || core, "finder at {ox},{oy}");
            }
        }
    }
    assert_eq!(m, qr_matrix(12345));
    assert_ne!(m, qr_matrix(54321));
}

#[test]
fn order_qr_payload_round_trips_and_has_finder_patterns() {
    let mut o = order("127-0187", "2026-12-18 01:04:12");
    o.qr_token = new_qr_token(&o.id);
    assert_eq!(o.qr_token.len(), 16);
    assert!(o.qr_token.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(new_qr_token(&o.id), o.qr_token, "每单必须随机生成不同的令牌");

    let payload = order_qr_payload(&o);
    assert_eq!(parse_order_scan(&payload).as_deref(), Some("127-0187"));
    assert_eq!(parse_order_scan(" 127-0192 ").as_deref(), Some("127-0192"));
    assert_eq!(parse_order_scan("not-a-qr"), None);

    let matrix = qr_payload_matrix(&payload).expect("payload must fit a QR code");
    let n = matrix.len();
    assert!(n >= 21);
    assert!(matrix.iter().all(|row| row.len() == n));
    for (ox, oy) in [(0, 0), (n - 7, 0), (0, n - 7)] {
        for dy in 0..7 {
            for dx in 0..7 {
                let edge = dx == 0 || dx == 6 || dy == 0 || dy == 6;
                let core = dx >= 2 && dx <= 4 && dy >= 2 && dy <= 4;
                assert_eq!(
                    matrix[oy + dy][ox + dx], edge || core,
                    "finder pattern at {ox},{oy}"
                );
            }
        }
    }
}

#[test]
fn migrate_adds_qr_token_to_old_order_tables() {
    let connection = Connection::open_in_memory().unwrap();
    connection.execute_batch(
        "CREATE TABLE orders(id TEXT PRIMARY KEY, date TEXT NOT NULL, seller TEXT NOT NULL,
         customer TEXT NOT NULL, total REAL NOT NULL, commission REAL NOT NULL,
         redeemed INTEGER NOT NULL, voided INTEGER NOT NULL DEFAULT 0);
         PRAGMA user_version = 3;",
    ).unwrap();
    migrate(&connection);
    assert!(table_has_column(&connection, "orders", "qr_token"));
    let version: i64 = connection.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
    assert_eq!(version, SCHEMA_VERSION);
}

#[test]
fn aviso_text_matches_the_reference() {
    assert_eq!(AVISO_LINES.len(), 10);
    assert_eq!(AVISO_LINES[0], "Revise su comprobante al ser");
    assert_eq!(AVISO_LINES[6], "reclamar y querer cobrar.");
    assert_eq!(AVISO_LINES[9], "NO SERA PAGADO");
}
