// 测试模块（自 lib.rs 拆出）：deadline_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn lock_time_is_the_only_cutoff() {
    let midnight = days_from_civil((2026, 12, 18)) * 86_400;
    let mut rules = Rules::default();

    // 未开设新期：无窗口、倒计时为 0，任何时刻都禁止落单。
    assert!(!ordering_open(&rules, midnight));
    assert_eq!(order_countdown_seconds(&rules, midnight), 0);
    assert!(ordering_block_reason(&rules, midnight).unwrap().contains("尚未开设新期"));

    // 保存锁单时刻到次日 16:00（晚于旧 15:00 也照样生效）：开设新期。
    rules.order_lock_at = "2026-12-18 16:00".to_owned();
    let deadline = parse_lock_datetime(&rules.order_lock_at).unwrap();
    assert!(ordering_open(&rules, deadline - 60), "锁单前可落单");
    assert_eq!(order_countdown_seconds(&rules, deadline - 60), 60);
    // 过了旧的 15:00 但仍未到锁单时刻：依然开放、倒计时继续。
    let after_1500 = midnight + 15 * 3_600 + 1;
    assert!(ordering_open(&rules, after_1500), "15:00 之后、锁单之前仍可落单");
    assert_eq!(order_countdown_seconds(&rules, after_1500), 60 * 60 - 1);

    // 到点即锁单：不可落单、倒计时归零。
    assert!(!ordering_open(&rules, deadline));
    assert_eq!(order_countdown_seconds(&rules, deadline), 0);
    assert!(ordering_block_reason(&rules, deadline).unwrap().contains("锁单"));
}
