use super::*;

#[test]
fn drawer_ease_starts_at_zero_ends_at_one_and_never_goes_back() {
    assert_eq!(drawer_ease(0.0), 0.0);
    assert_eq!(drawer_ease(1.0), 1.0);
    assert_eq!(drawer_ease(-0.5), 0.0);
    assert_eq!(drawer_ease(1.5), 1.0);
    let mut prev = 0.0;
    for step in 0..=200 {
        let value = drawer_ease(step as f32 / 200.0);
        assert!(value >= prev - 1e-5, "ease went backwards at {step}: {value} < {prev}");
        assert!((0.0..=1.0).contains(&value), "out of range: {value}");
        prev = value;
    }
}

#[test]
fn drawer_ease_has_soft_start_and_long_landing() {
    // 起步不会像旧 cubic_out 那样一帧冲出去：前 5% 时间只走一小段。
    let early = drawer_ease(0.05);
    assert!(early > 0.02 && early < 0.2, "early = {early}");
    // 中段已经走过大半，但仍然在动。
    let middle = drawer_ease(0.5);
    assert!(middle > 0.6 && middle < 0.9, "middle = {middle}");
    // 尾段缓慢停住：最后 10% 时间只剩一小段位移。
    let tail = 1.0 - drawer_ease(0.9);
    assert!(tail > 0.0 && tail < 0.06, "tail = {tail}");
}

#[test]
fn drawer_step_uses_real_time_and_clamps_to_target() {
    // 展开 0.15s 走完 0.30s 时长的一半。
    let half = drawer_step(0.0, 1.0, 0.15);
    assert!((half - 0.5).abs() < 1e-4, "half = {half}");
    // 一帧超过目标不会越过 1.0。
    assert_eq!(drawer_step(0.9, 1.0, 0.05), 1.0);
    // 收起 0.12s 走完 0.24s 时长的一半。
    let closing = drawer_step(1.0, 0.0, 0.12);
    assert!((closing - 0.5).abs() < 1e-4, "closing = {closing}");
    // 不会越过 0.0。
    assert_eq!(drawer_step(0.05, 0.0, 0.05), 0.0);
    // 负的 dt（时钟回拨）不倒退。
    assert_eq!(drawer_step(0.4, 1.0, -0.1), 0.4);
    // 一帧限幅 50ms 时展开只走 1/6，不会一步跳完。
    let capped = drawer_step(0.0, 1.0, 0.05);
    assert!((capped - 0.05 / DRAWER_OPEN_SECS).abs() < 1e-4, "capped = {capped}");
}
