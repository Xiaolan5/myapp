// 测试模块（自 lib.rs 拆出）：full_entry_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn parses_full_entry_and_draft_inputs() {
    assert_eq!(
        parse_ticket_entry("12*3", TicketKind::TwoDigit),
        Ok(("12".to_owned(), 3))
    );
    assert_eq!(
        parse_ticket_entry("*2135*|6", TicketKind::FourDigit),
        Ok(("2135".to_owned(), 6))
    );
    assert_eq!(
        parse_ticket_entry("5654|2", TicketKind::FourDigit),
        Ok(("5654".to_owned(), 2))
    );
    assert_eq!(
        parse_ticket_entry("123", TicketKind::TwoDigit),
        Ok(("12".to_owned(), 3))
    );
    assert_eq!(
        parse_ticket_entry("54641", TicketKind::FourDigit),
        Ok(("5464".to_owned(), 1))
    );
    assert_eq!(
        parse_ticket_entry("12*0", TicketKind::TwoDigit),
        Err("号码后的节数无效".to_owned())
    );
    assert_eq!(
        parse_ticket_entry("12", TicketKind::FourDigit),
        Err("请输入 4 位号码与节数，例如 5464*1".to_owned())
    );
    assert_eq!(
        parse_ticket_entry("1|2", TicketKind::TwoDigit),
        Err("请输入 2 位号码与节数，例如 12*3".to_owned())
    );
}
