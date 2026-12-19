// 测试模块（自 lib.rs 拆出）：paste_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn summary(tickets: &[Ticket]) -> Vec<(TicketKind, &str, u32)> {
    tickets
        .iter()
        .map(|ticket| (ticket.kind, ticket.number.as_str(), ticket.quantity))
        .collect()
}

#[test]
fn parses_number_quantity_and_quantity_number_modes() {
    let number_qty = parse_paste_tickets("00-1\n11-1\n05 15\n1111-1", PasteMode::NumberQty);
    assert_eq!(
        summary(&number_qty),
        vec![
            (TicketKind::TwoDigit, "00", 1),
            (TicketKind::TwoDigit, "11", 1),
            (TicketKind::TwoDigit, "05", 15),
            (TicketKind::FourDigit, "1111", 1),
        ]
    );
    let qty_number = parse_paste_tickets("10-05\n2 1111\n3，12", PasteMode::QtyNumber);
    assert_eq!(
        summary(&qty_number),
        vec![
            (TicketKind::TwoDigit, "05", 10),
            (TicketKind::FourDigit, "1111", 2),
            (TicketKind::TwoDigit, "12", 3),
        ]
    );
}

#[test]
fn splits_concatenated_digits_like_reference_screenshot() {
    // 参考图：123 / 464 / 443 / 42131 → 12×3、46×4、44×3、4213×1，共 4 个号码 11 张。
    let tickets = parse_paste_tickets("123\n464\n443\n42131", PasteMode::NumberQty);
    assert_eq!(
        summary(&tickets),
        vec![
            (TicketKind::TwoDigit, "12", 3),
            (TicketKind::TwoDigit, "46", 4),
            (TicketKind::TwoDigit, "44", 3),
            (TicketKind::FourDigit, "4213", 1),
        ]
    );
    assert_eq!(tickets.len(), 4);
    assert_eq!(tickets.iter().map(|ticket| ticket.quantity).sum::<u32>(), 11);
}

#[test]
fn merges_duplicates_and_ignores_invalid_lines() {
    let tickets = parse_paste_tickets(
        "05-10\n05-5\n*1111*|2\nabc\n12-0\n123-4\n05-\n\n",
        PasteMode::NumberQty,
    );
    assert_eq!(
        summary(&tickets),
        vec![
            (TicketKind::TwoDigit, "05", 15),
            (TicketKind::FourDigit, "1111", 2),
        ]
    );
}

#[test]
fn single_numbers_default_to_one_ticket() {
    let tickets = parse_paste_tickets("05\n4213", PasteMode::NumberQty);
    assert_eq!(
        summary(&tickets),
        vec![
            (TicketKind::TwoDigit, "05", 1),
            (TicketKind::FourDigit, "4213", 1),
        ]
    );
}
