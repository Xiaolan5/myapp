// 测试模块（自 lib.rs 拆出）：redeem_detail_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn redeem_detail_layout_matches_reference_rhythm() {
    let layout = redeem_detail_layout(3);
    assert!((layout.t1_top - 42.0).abs() < 0.01);
    assert!((layout.divider_y - 256.85).abs() < 0.01);
    // 3 个号码排成一行胶囊，总高与参考图 360 宽屏幕下的排版一致（约 890）。
    assert!((layout.pills_top - 268.0).abs() < 0.01);
    assert!((layout.total_cy - 323.3).abs() < 0.05);
    assert!((layout.t2_top - 366.8).abs() < 0.05);
    assert!((layout.t3_top - 596.0).abs() < 0.05);
    assert!((layout.prize_cy - 799.0).abs() < 0.05);
    assert!((layout.content_h - 890.0).abs() < 0.05);
}

#[test]
fn redeem_detail_pills_wrap_every_three_tickets() {
    let three = redeem_detail_layout(3).content_h;
    let four = redeem_detail_layout(4).content_h;
    let six = redeem_detail_layout(6).content_h;
    let seven = redeem_detail_layout(7).content_h;
    assert!((four - three - 36.0).abs() < 0.01);
    assert!((six - three - 36.0).abs() < 0.01);
    assert!((seven - three - 72.0).abs() < 0.01);
}

#[test]
fn demo_redeem_ref_order_matches_reference() {
    let rules = Rules {
        drawn_first: "7124".to_owned(),
        drawn_second: "3577".to_owned(),
        drawn_third: "4935".to_owned(),
        chance_first: 14.0,
        chance_third: 2.0,
        ..Rules::default()
    };
    let rows = demo_redeem_ref_rows();
    assert_eq!(rows.len(), 1);
    let order = &rows[0];
    assert_eq!(order_no(order), "1797449328382");
    assert_eq!(detail_number(order.total), "3.75");
    let tickets: Vec<String> = order
        .tickets
        .iter()
        .map(|ticket| format!("*{}*|{}", ticket.number, ticket.quantity))
        .collect();
    assert_eq!(tickets, vec!["*20*|5", "*16*|5", "*81*|5"]);
    // 20 / 16 / 81 都不在开奖尾号 24 / 77 / 35 之列：未中奖。
    assert_eq!(order_winnings_for(&rules, order), 0.0);
}
