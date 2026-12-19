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
        remark: String::new(),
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

#[test]
fn remark_lines_wrap_at_32_and_keep_manual_breaks() {
    // 空备注不占版面。
    assert!(receipt_remark_lines("").is_empty());
    assert!(receipt_remark_lines("   \n  ").is_empty());
    // 手动换行被保留。
    let lines = receipt_remark_lines("第一行\n第二行");
    assert_eq!(lines, vec!["第一行", "第二行"]);
    // 超过 32 字符按 32 换行（按字符计数，中文也按 1 列估算上限）。
    let long = "a".repeat(70);
    let wrapped = receipt_remark_lines(&long);
    assert_eq!(wrapped.len(), 3);
    assert_eq!(wrapped[0].chars().count(), 32);
    assert_eq!(wrapped[1].chars().count(), 32);
    assert_eq!(wrapped[2].chars().count(), 6);
    assert_eq!(wrapped.concat(), long);
}

#[test]
fn receipt_text_places_remark_above_qr_marker() {
    let mut o = order("127-0187", "2026-12-18 01:04:12");
    o.remark = "放门口\n谢谢".to_owned();
    let rules = Rules::default();
    let lines = receipt_lines(&rules, &o);
    let remark_pos = lines.iter().position(|l| l.contains("放门口")).expect("备注行");
    let qr_pos = lines
        .iter()
        .position(|l| l == RECEIPT_QR_MARKER)
        .expect("二维码占位符");
    let aviso_pos = lines
        .iter()
        .position(|l| l == "AVISO IMPORTANTE")
        .expect("提示区");
    assert!(remark_pos < qr_pos, "备注必须位于二维码上方");
    assert!(qr_pos < aviso_pos, "二维码在提示区之前");

    // 无备注时不出现备注、二维码位置随之上移，但占位符仍在。
    o.remark.clear();
    let lines_no_remark = receipt_lines(&rules, &o);
    assert!(lines_no_remark.iter().all(|l| !l.contains("放门口")));
    let qr_no = lines_no_remark
        .iter()
        .position(|l| l == RECEIPT_QR_MARKER)
        .expect("二维码占位符");
    assert_eq!(qr_no, qr_pos - 2, "去掉两行备注后二维码上移两行");

    // 关闭二维码时不输出占位符，但备注仍在。
    let rules_no_qr = Rules { qr_enabled: false, ..Rules::default() };
    let lines_no_qr = receipt_lines(&rules_no_qr, &o);
    assert!(!lines_no_qr.iter().any(|l| l == RECEIPT_QR_MARKER));
}

#[test]
fn escpos_qr_raster_emits_bit_image_with_quiet_zone() {
    let payload = "SANBIAO:127-0187:abcdef0123456789";
    let bytes = escpos_qr_raster(payload).expect("二维码栅格生成成功");
    // GS v 0 位图指令：1B 61 01 (居中) + 1D 76 30 00 + 宽高小端。
    assert_eq!(&bytes[..7], &[0x1B, 0x61, 0x01, 0x1D, 0x76, 0x30, 0x00]);
    let row_bytes = u16::from_le_bytes([bytes[7], bytes[8]]) as usize;
    let height = u16::from_le_bytes([bytes[9], bytes[10]]) as usize;
    assert_eq!(row_bytes, height.div_ceil(8), "每行字节数=宽度向上取整到字节");
    assert!(row_bytes > 0 && height >= 200, "二维码要有足够分辨率");
    assert_eq!(bytes.len(), 11 + row_bytes * height + 1, "位图数据 + 结尾换行");
    // 静区：首行与末行应是全白（0x00），保证扫码器能定位。
    let first_row = &bytes[11..11 + row_bytes];
    assert!(first_row.iter().all(|b| *b == 0), "顶部静区应全白");
    let last_row_start = 11 + (height - 1) * row_bytes;
    assert!(
        bytes[last_row_start..last_row_start + row_bytes]
            .iter()
            .all(|b| *b == 0),
        "底部静区应全白"
    );
    // 同一 payload 输出稳定，不同 payload 位图不同。
    assert_eq!(bytes, escpos_qr_raster(payload).unwrap());
    assert_ne!(bytes, escpos_qr_raster("SANBIAO:127-0188:abcdef0123456789").unwrap());
}
