// 测试模块（自 lib.rs 拆出）：order_lock_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn parses_local_lock_datetime() {
    let secs = parse_lock_datetime("2026-12-15 15:00").unwrap();
    let expected = days_from_civil((2026, 12, 15)) * 86_400 + 15 * 3_600;
    assert_eq!(secs, expected);
    assert!(parse_lock_datetime("2026-12-15 24:00").is_none());
    assert!(parse_lock_datetime("2026-02-29 15:00").is_none(), "2026 不是闰年");
    assert!(parse_lock_datetime("2028-02-29 08:30").is_some());
    assert!(parse_lock_datetime("2026-1-15 15:00").is_none());
    assert!(parse_lock_datetime("2026-12-15T15:00").is_none());
}

#[test]
fn parses_lock_datetime_with_seconds_and_keeps_legacy_minutes() {
    let base = days_from_civil((2026, 12, 15)) * 86_400;
    // 带秒：精确解析到秒。
    assert_eq!(
        parse_lock_datetime("2026-12-15 15:00:30"),
        Some(base + 15 * 3_600 + 30)
    );
    // 旧的分钟格式仍可用，秒按 0 处理（历史同步数据兼容）。
    assert_eq!(
        parse_lock_datetime("2026-12-15 15:00"),
        Some(base + 15 * 3_600)
    );
    assert!(parse_lock_datetime("2026-12-15 15:00:60").is_none(), "秒越界");
    assert!(parse_lock_datetime("2026-12-15 15:00:3").is_none(), "秒必须两位");
    assert!(parse_lock_datetime("2026-12-15 15:00:30:00").is_none());
}

#[test]
fn local_time_secs_formats_to_seconds() {
    assert_eq!(local_time_secs_from_seconds(15 * 3_600 + 4 * 60 + 7), "15:04:07");
    assert_eq!(local_time_secs_from_seconds(9 * 3_600), "09:00:00");
}

#[test]
fn lock_reason_only_after_deadline() {
    let mut rules = Rules::default();
    let deadline = parse_lock_datetime("2026-12-15 15:00").unwrap();
    assert!(order_lock_reason(&rules, deadline + 60).is_none(), "未设置不锁");

    rules.order_lock_at = "2026-12-15 15:00".to_owned();
    assert!(order_lock_reason(&rules, deadline - 60).is_none());
    let reason = order_lock_reason(&rules, deadline).unwrap();
    assert!(reason.contains("2026-12-15 15:00"));

    rules.order_lock_at = "不是时间".to_owned();
    assert!(order_lock_reason(&rules, deadline + 100).is_none(), "坏数据不锁人");
}

#[test]
fn locked_number_blacklist_respects_digits() {
    let mut rules = Rules::default();
    rules.locked_numbers = parse_locked_numbers("12, 88,3456, 12,1,abc,12345");
    assert_eq!(rules.locked_numbers, vec!["12", "88", "3456"]);
    assert!(number_is_locked(&rules, TicketKind::TwoDigit, "12"));
    assert!(number_is_locked(&rules, TicketKind::FourDigit, "3456"));
    assert!(!number_is_locked(&rules, TicketKind::TwoDigit, "3456"));
    assert!(!number_is_locked(&rules, TicketKind::FourDigit, "0012"));
}

#[test]
fn locked_draft_ticket_is_rejected_at_save() {
    let mut rules = Rules::default();
    rules.locked_numbers = vec!["12".to_owned(), "3456".to_owned()];
    let tickets = vec![
        Ticket { kind: TicketKind::TwoDigit, number: "88".to_owned(), quantity: 1 },
        Ticket { kind: TicketKind::FourDigit, number: "3456".to_owned(), quantity: 2 },
    ];
    assert_eq!(first_locked_ticket(&rules, &tickets), Some("3456"));
    rules.locked_numbers.clear();
    assert_eq!(first_locked_ticket(&rules, &tickets), None);
}

#[test]
fn lock_settings_roundtrip_through_sqlite() {
    let connection = Connection::open_in_memory().unwrap();
    init_schema(&connection);
    let mut rules = Rules::default();
    rules.order_lock_at = "2026-12-20 16:30".to_owned();
    rules.locked_numbers = vec!["12".to_owned(), "3456".to_owned()];
    save_setting(&connection, "order_lock_at", &rules.order_lock_at);
    save_setting(&connection, "locked_numbers", &rules.locked_numbers.join(","));

    let mut loaded = Rules::default();
    load_rules(&connection, &mut loaded);
    assert_eq!(loaded.order_lock_at, rules.order_lock_at);
    assert_eq!(loaded.locked_numbers, rules.locked_numbers);

    save_setting(&connection, "order_lock_at", "bad time");
    let mut loaded = Rules::default();
    load_rules(&connection, &mut loaded);
    assert!(loaded.order_lock_at.is_empty(), "坏时间不能锁住落单");
}

#[test]
fn calendar_picker_math_matches_reference_dates() {
    // 2026-12-16 是周三，2026-12-01 是周二。
    assert_eq!(weekday_sunday0(2026, 12, 16), 3);
    assert_eq!(weekday_sunday0(2026, 12, 1), 2);
    // 2000-01-01 周六，1970-01-01 周四。
    assert_eq!(weekday_sunday0(2000, 1, 1), 6);
    assert_eq!(weekday_sunday0(1970, 1, 1), 4);
    assert_eq!(days_in_month(2026, 2), 28);
    assert_eq!(days_in_month(2028, 2), 29);
    assert_eq!(days_in_month(2026, 12), 31);
    assert!(leap_year(2000));
    assert!(!leap_year(1900));
}

#[test]
fn countdown_is_pure_lock_deadline() {
    let midnight = days_from_civil((2026, 12, 18)) * 86_400;
    let mut rules = Rules::default();

    // 未开设新期：没有权威截止时间，倒计时为 0。
    assert_eq!(order_countdown_seconds(&rules, midnight), 0);

    // 锁单设在 16:00（晚于旧 15:00 也照样生效）：距锁单 16 小时。
    rules.order_lock_at = "2026-12-18 16:00".to_owned();
    assert_eq!(order_countdown_seconds(&rules, midnight), 16 * 3_600);

    // 锁单设在 14:00：距锁单 14 小时，不再被任何固定开奖时刻截断。
    rules.order_lock_at = "2026-12-18 14:00".to_owned();
    assert_eq!(order_countdown_seconds(&rules, midnight), 14 * 3_600);

    // 已过锁单点返回 0；坏数据视为未开设新期返回 0。
    assert_eq!(order_countdown_seconds(&rules, midnight + 15 * 3_600), 0);
    rules.order_lock_at = "坏数据".to_owned();
    assert_eq!(order_countdown_seconds(&rules, midnight), 0);
}

#[test]
fn nav_display_name_shows_nickname_and_account() {
    // 员工有昵称：昵称（账号）。
    assert_eq!(App::nav_display_name("c003", "红姐"), "红姐（c003）");
    // 管理员无员工档案、昵称回退为账号：只显示一个，避免 admin（admin）。
    assert_eq!(App::nav_display_name("admin", "admin"), "admin");
    // 昵称为空 likewise 只显示账号。
    assert_eq!(App::nav_display_name("c004", ""), "c004");
}

#[test]
fn countdown_text_shows_unset_instead_of_zero() {
    let midnight = days_from_civil((2026, 12, 18)) * 86_400;
    let mut rules = Rules::default();
    // 未设锁单：时钟位置显示「未设」，不再误导成 00:00:00。
    assert_eq!(order_countdown_text(&rules, midnight), "未设");
    // 非法数据同样视为未设。
    rules.order_lock_at = "坏数据".to_owned();
    assert_eq!(order_countdown_text(&rules, midnight), "未设");
    // 设了合法锁单时刻：照常显示剩余 HH:MM:SS。
    rules.order_lock_at = "2026-12-18 16:00:00".to_owned();
    assert_eq!(order_countdown_text(&rules, midnight), "16:00:00");
    // 已过锁单点：显示 00:00:00，配合「已锁单」徽标。
    assert_eq!(
        order_countdown_text(&rules, midnight + 17 * 3_600),
        "00:00:00"
    );
}

#[test]
fn lock_action_resolves_value_and_message() {
    let noon = days_from_civil((2026, 12, 18)) * 86_400 + 12 * 3_600;
    let save = LockAction::Save("2026-12-18 14:30:45".to_owned());
    assert_eq!(save.resolved_value(noon), "2026-12-18 14:30:45");
    assert!(save.confirm_text().contains("14:30:45"));

    assert_eq!(LockAction::Unlock.resolved_value(noon), "");
    assert!(LockAction::Unlock.done_message("").contains("解除"));
}

#[test]
fn version_check_outcome_maps_to_dialog_result() {
    let info = sync::UpdateInfo {
        version_code: 94,
        version_name: "0.11.29".to_owned(),
        apk_url: "https://example.com/a.apk".to_owned(),
        sha256: String::new(),
        notes: "说明".to_owned(),
        min_version_code: 0,
        published_at: String::new(),
    };
    assert_eq!(
        version_outcome_result(sync::UpdateCheckOutcome::Available(info.clone())),
        Ok(Some(info))
    );
    assert_eq!(
        version_outcome_result(sync::UpdateCheckOutcome::UpToDate),
        Ok(None)
    );
    assert_eq!(
        version_outcome_result(sync::UpdateCheckOutcome::Error("超时".to_owned())),
        Err("超时".to_owned())
    );
}

#[test]
fn lock_badge_shows_time_only_for_valid_lock() {
    let mut rules = Rules::default();
    assert_eq!(lock_time_badge(&rules), None, "未设锁单不显示徽标");

    rules.order_lock_at = "2026-12-18 14:30".to_owned();
    assert_eq!(lock_time_badge(&rules).as_deref(), Some("14:30 锁单"));
    // 带秒的锁单时间徽标显示到秒。
    rules.order_lock_at = "2026-12-18 14:30:45".to_owned();
    assert_eq!(lock_time_badge(&rules).as_deref(), Some("14:30:45 锁单"));

    rules.order_lock_at = "坏数据".to_owned();
    assert_eq!(lock_time_badge(&rules), None, "非法时间不显示徽标");
}

#[test]
fn countdown_badge_distinguishes_locked_closed_and_open() {
    let midnight = days_from_civil((2026, 12, 18)) * 86_400;
    let mut rules = Rules::default();

    // 未开设新期：明确提示去设锁单时间，不再写「今日已开奖」。
    assert_eq!(countdown_badge(&rules, midnight).as_deref(), Some("未开设新期"));

    // 设了锁单时刻、尚未到点：显示锁单时点。
    rules.order_lock_at = "2026-12-18 14:30:45".to_owned();
    assert_eq!(
        countdown_badge(&rules, midnight).as_deref(),
        Some("14:30:45 锁单")
    );

    // 已过锁单点：优先显示已锁单。
    let after_lock = midnight + 16 * 3_600;
    assert_eq!(countdown_badge(&rules, after_lock).as_deref(), Some("已锁单"));
}
