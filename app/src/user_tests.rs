// 测试模块（自 lib.rs 拆出）：user_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn seeded_accounts_match_the_reference_header() {
    let users = seed_manage_users();
    assert_eq!(users.len(), 3);
    assert_eq!(allocated_limit(&users, 2), 600);
    assert_eq!(allocated_limit(&users, 4), 30);
    assert_eq!(USER_LIMIT_CAP_TWO, 20_000);
    assert_eq!(USER_LIMIT_CAP_FOUR, 100);
    assert!(!users[0].active, "YAJAYRA is the red-dot account");
    assert!(users[1].active);
}

#[test]
fn setting_a_quota_updates_or_appends() {
    let mut users = seed_manage_users();
    users[0].set_limit(2, 350);
    assert_eq!(users[0].limit_for(2), 350);
    assert_eq!(allocated_limit(&users, 2), 750);
    users[0].set_limit(3, 50);
    assert_eq!(users[0].limit_for(3), 50);
    assert_eq!(users[0].limits.iter().map(|l| l.digits).collect::<Vec<_>>(), vec![2, 3, 4]);
}

#[test]
fn popup_numbers_tolerate_bad_input() {
    assert_eq!(parse_user_u32(" 200 "), 200);
    assert_eq!(parse_user_u32(""), 0);
    assert_eq!(parse_user_u32("abc"), 0);
}

#[test]
fn user_management_is_in_the_drawer() {
    let menu = Page::menu();
    assert_eq!(menu.len(), 12);
    // 抽屉顺序按需求固定：汇总 → 中奖单子 → 月度总结 → 落单 → 输入全单 →
    // 落单记录 → 兑奖 → 中奖信息录入 → 个人销售 → 用户管理，其余入口排后。
    let labels: Vec<&str> = menu.iter().map(|page| page.menu_label()).collect();
    assert_eq!(
        labels,
        vec![
            "汇总",
            "中奖单子",
            "月度总结",
            "落单",
            "输入全单",
            "落单记录",
            "兑奖",
            "中奖信息录入",
            "个人销售",
            "用户管理",
            "蓝牙打印",
            "规则设置",
        ]
    );
    assert!(menu.contains(&Page::FullEntry));
    assert!(menu.contains(&Page::Bluetooth));
    assert!(menu.contains(&Page::WinningTickets));
    assert!(menu.contains(&Page::UserManagement));
    assert_eq!(Page::WinningTickets.menu_label(), "中奖单子");
    assert_eq!(Page::UserManagement.menu_label(), "用户管理");
    assert_eq!(Page::Winners.menu_label(), "中奖信息录入");
    let defaults = Rules::default();
    assert_eq!(defaults.limit_two, 2000);
    assert_eq!(defaults.limit_four, 20);
}
