// 测试模块（自 lib.rs 拆出）：printer_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn escpos_receipt_has_init_center_bold_and_cut() {
    let receipt = "buenas suerte\n2026-12-18 10:00:00\nTotal: $37.50";
    let bytes = escpos_receipt(receipt);
    // 初始化
    assert_eq!(&bytes[..2], &[0x1B, 0x40]);
    // 首行居中 + 加粗 + 倍宽倍高
    assert_eq!(&bytes[2..5], &[0x1B, 0x61, 0x01]);
    assert_eq!(&bytes[5..8], &[0x1B, 0x45, 0x01]);
    assert_eq!(&bytes[8..11], &[0x1D, 0x21, 0x11]);
    // 首行文字 + 换行，之后恢复普通字号、取消加粗、左对齐
    let header = b"buenas suerte\n";
    assert_eq!(&bytes[11..11 + header.len()], header);
    let rest = 11 + header.len();
    assert_eq!(&bytes[rest..rest + 3], &[0x1D, 0x21, 0x00]);
    assert_eq!(&bytes[rest + 3..rest + 6], &[0x1B, 0x45, 0x00]);
    assert_eq!(&bytes[rest + 6..rest + 9], &[0x1B, 0x61, 0x00]);
    // 正文按行输出
    assert!(bytes
        .windows(b"Total: $37.50\n".len())
        .any(|w| w == b"Total: $37.50\n"));
    // 走纸 + 切纸
    assert_eq!(
        &bytes[bytes.len() - 6..],
        &[0x1B, 0x64, 0x04, 0x1D, 0x56, 0x00]
    );
}

#[test]
fn cp850_encodes_spanish_and_replaces_unknown() {
    // á=0xA0 í=0xA1 ó=0xA2 ú=0xA3 ñ=0xA4 ü=0x81 ¿=0xA8 ¡=0xAD
    assert_eq!(cp850_encode("canción"), b"canci\xA2n".to_vec());
    assert_eq!(cp850_encode("niño"), b"ni\xA4o".to_vec());
    assert_eq!(cp850_encode("¿Qué?"), b"\xA8Qu\x82?".to_vec());
    assert_eq!(cp850_encode("¡Sí!"), b"\xADS\xA1!".to_vec());
    // ASCII 直通；无法表示的字符（中文）替换为 ?
    assert_eq!(cp850_encode("A-1 $0.25"), b"A-1 $0.25".to_vec());
    assert_eq!(cp850_encode("中心店"), b"???".to_vec());
}

#[test]
fn printer_device_is_local_setting_not_in_rules_json() {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);")
        .unwrap();
    save_setting(&connection, "printer_device", "POS-58|11:22:33:44:55:66");
    let mut rules = Rules::default();
    load_rules(&connection, &mut rules);
    // 打印设备只留在本机 settings，不进 rules JSON（也就不会入同步队列）。
    assert!(!rules_json(&rules).contains("printer_device"));
    assert_eq!(
        setting_value(&connection, "printer_device").as_deref(),
        Some("POS-58|11:22:33:44:55:66")
    );
}

#[test]
fn printer_device_name_and_addr_parse_both_formats() {
    assert_eq!(printer_device_name("POS-58|11:22:33:44:55:66"), "POS-58");
    assert_eq!(
        printer_device_addr("POS-58|11:22:33:44:55:66"),
        Some("11:22:33:44:55:66")
    );
    // 旧版/桌面演示只有名称
    assert_eq!(printer_device_name("POS-58 蓝牙打印机"), "POS-58 蓝牙打印机");
    assert_eq!(printer_device_addr("POS-58 蓝牙打印机"), None);
    assert_eq!(printer_device_addr("POS-58|"), None);
    assert!(printer_ready("POS-58|11:22:33:44:55:66"));
}

#[test]
fn reset_printer_link_clears_device_and_reports_whether_linked() {
    // 已连接：清空设备/连接标记/待打印字节，并返回 true。
    let mut device = "POS-58|11:22:33:44:55:66".to_owned();
    let mut connected = true;
    let mut connecting = Some("POS-58".to_owned());
    let mut pending = Some(vec![0x1B, 0x40]);
    assert!(reset_printer_link(
        &mut device,
        &mut connected,
        &mut connecting,
        &mut pending
    ));
    assert!(device.is_empty());
    assert!(!connected);
    assert_eq!(connecting, None);
    assert_eq!(pending, None);

    // 未连接：状态保持为空，返回 false。
    let mut device = String::new();
    let mut connected = false;
    let mut connecting = None;
    let mut pending = None;
    assert!(!reset_printer_link(
        &mut device,
        &mut connected,
        &mut connecting,
        &mut pending
    ));
    assert!(device.is_empty() && !connected);

    // 仅剩连接中（socket 尚未回调）也算已连接，需要断开。
    let mut device = String::new();
    let mut connected = false;
    let mut connecting = Some("POS-58".to_owned());
    let mut pending = None;
    assert!(reset_printer_link(
        &mut device,
        &mut connected,
        &mut connecting,
        &mut pending
    ));
    assert_eq!(connecting, None);
}

#[test]
fn escpos_receipt_matches_32_column_receipt_text() {
    // 与 App::receipt_text 输出同构的 58mm 小票文本：每行不超过 32 列。
    let receipt = [
        "buenas suerte",
        "2026-12-18 10:00:00",
        "FacturaID: S301560908336",
        "Tiempo: 10:00:00",
        "VendedorID: 红姐",
        "Efectivo: $0.00",
        "Precio: $0.25",
        "--------------------------------",
        "Numero  Cantidad  Subtotal",
        "37      100        $25.00",
        "--------------------------------",
        "Precio Total: $25.00",
        "Total: $25.00",
        "Firma: __________________",
        "Confirmed",
        "Guarde su recibo para el canje",
    ]
    .join("\n");
    for line in receipt.lines() {
        assert!(line.chars().count() <= 32, "line too wide: {line}");
    }
    let bytes = escpos_receipt(&receipt);
    // 初始化 → 居中 → 加粗 → 倍宽倍高 → 首行文字
    assert!(bytes.starts_with(&[0x1B, 0x40, 0x1B, 0x61, 0x01, 0x1B, 0x45, 0x01, 0x1D, 0x21, 0x11]));
    // 中文“红姐”按 CP850 替换为 ??，不产生非法字节
    assert!(bytes.windows(2).any(|w| w == b"??"));
}
