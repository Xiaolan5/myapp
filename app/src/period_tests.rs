// 测试模块（自 lib.rs 拆出）：period_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn next_period_name_increments_first_digit_group() {
    assert_eq!(next_period_name("第 127 期"), "第 128 期");
    assert_eq!(next_period_name("第127期"), "第128期");
    assert_eq!(next_period_name("第 099 期"), "第 100 期");
    assert_eq!(next_period_name("Sorteo 9"), "Sorteo 10");
    assert_eq!(next_period_name("没有数字"), "没有数字");
}

#[test]
fn advance_period_starts_new_period_with_blank_numbers() {
    let mut rules = Rules {
        event_name: "第 127 期".to_owned(),
        drawn_first: "7124".to_owned(),
        drawn_second: "3577".to_owned(),
        drawn_third: "4935".to_owned(),
        ..Rules::default()
    };
    assert_eq!(current_period_label(&rules), "第127期");
    advance_period(&mut rules);
    assert_eq!(rules.event_name, "第 128 期");
    assert_eq!(current_period_label(&rules), "第128期");
    assert!(rules.drawn_first.is_empty());
    assert!(rules.drawn_second.is_empty());
    assert!(rules.drawn_third.is_empty());
}

#[test]
fn lock_starts_new_period_when_saving_lock_time_or_unlocking() {
    let schedule = LockAction::Save("2026-12-19 15:00:00".to_owned());
    // 保存新的锁单时间无论当前是否已锁单，都开始新的一期。
    assert!(lock_starts_new_period(&schedule));
    // 解除锁单不换期。
    assert!(!lock_starts_new_period(&LockAction::Unlock));
}
