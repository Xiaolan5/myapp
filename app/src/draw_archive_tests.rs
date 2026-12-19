// 测试模块（自 lib.rs 拆出）：draw_archive_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn archive_snapshot_copies_current_rules() {
    let mut rules = Rules::default();
    rules.event_name = "第 100 期".to_owned();
    rules.limit_two = 2000;
    rules.limit_four = 20;
    rules.order_lock_at = "2026-12-16 15:00".to_owned();
    rules.drawn_first = "7124".to_owned();
    rules.drawn_second = "3577".to_owned();
    rules.drawn_third = "4935".to_owned();
    rules.locked_numbers = vec!["12".to_owned(), "3456".to_owned()];
    let draw = DrawRecord::from_rules(&rules, "2026-12-16".to_owned());
    assert_eq!(draw.id, "100");
    assert_eq!(draw.period_label(), "第100期");
    assert_eq!(draw.draw_date, "2026-12-16");
    assert_eq!(draw.limit_two, 2000);
    assert_eq!(draw.limit_four, 20);
    assert_eq!(draw.lock_at, "2026-12-16 15:00");
    assert_eq!([draw.first.as_str(), draw.second.as_str(), draw.third.as_str()], ["7124", "3577", "4935"]);
    assert_eq!(draw.locked, vec!["12", "3456"]);
}

#[test]
fn upsert_draw_replaces_same_period_and_sorts_newest_first() {
    let mut draws = vec![
        DrawRecord { id: "98".into(), draw_date: "2026-12-10".into(), limit_two: 2000, limit_four: 20, lock_at: String::new(), first: "1".into(), second: "2".into(), third: "3".into(), locked: vec![] },
        DrawRecord { id: "99".into(), draw_date: "2026-12-13".into(), limit_two: 2000, limit_four: 20, lock_at: String::new(), first: "4".into(), second: "5".into(), third: "6".into(), locked: vec![] },
    ];
    // 同期号覆盖，不新增
    upsert_draw(&mut draws, DrawRecord { id: "98".into(), draw_date: "2026-12-10".into(), limit_two: 9, limit_four: 9, lock_at: String::new(), first: "x".into(), second: "y".into(), third: "z".into(), locked: vec![] });
    assert_eq!(draws.len(), 2);
    assert_eq!(draws.iter().find(|d| d.id == "98").unwrap().first, "x");
    // 新一期排到最前
    upsert_draw(&mut draws, DrawRecord { id: "100".into(), draw_date: "2026-12-16".into(), limit_two: 2000, limit_four: 20, lock_at: String::new(), first: "7".into(), second: "8".into(), third: "9".into(), locked: vec![] });
    assert_eq!(draws.len(), 3);
    assert_eq!(draws[0].id, "100");
    assert_eq!(draws[2].id, "98");
}

#[test]
fn lock_draw_date_uses_selected_date() {
    assert_eq!(draw_date_for_lock("2026-12-21 15:00"), "2026-12-21");
    assert_eq!(draw_date_for_lock("2026-12-21 15:00:45"), "2026-12-21");
    let fallback = draw_date_for_lock("不是时间");
    assert_eq!(fallback.len(), 10);
    assert_eq!(fallback.chars().filter(|c| *c == '-').count(), 2);
}

#[test]
fn previous_period_number_decrements_keeping_width() {
    assert_eq!(previous_period_number("第 127 期").as_deref(), Some("126"));
    assert_eq!(previous_period_number("第 100 期").as_deref(), Some("099"));
    assert_eq!(previous_period_number("第 0 期"), None);
    assert_eq!(previous_period_number("无数字"), None);
}

#[test]
fn save_draw_record_updates_edited_history_and_outbox() {
    use rusqlite::Connection;
    let connection = Connection::open_in_memory().unwrap();
    crate::init_schema(&connection);
    let mut rules = Rules::default();
    rules.event_name = "第 101 期".to_owned();
    rules.order_lock_at = "2026-12-21 15:00".to_owned();
    let mut record =
        archive_draw_with_date(&connection, &rules, "2026-12-21".to_owned()).unwrap();
    assert_eq!(record.draw_date, "2026-12-21");
    assert_eq!(record.lock_at, "2026-12-21 15:00");
    // 在「查看」弹窗里键入开奖号码并锁定特别号码后再保存。
    record.first = "1024".to_owned();
    record.second = "8308".to_owned();
    record.third = "2451".to_owned();
    record.locked = vec!["12".to_owned(), "3456".to_owned()];
    assert!(save_draw_record(&connection, &record));
    let count: i64 = connection
        .query_row("SELECT COUNT(*) FROM draws WHERE id = '101'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1);
    let (first, locked): (String, String) = connection
        .query_row(
            "SELECT first, locked FROM draws WHERE id = '101'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(first, "1024");
    assert_eq!(locked, "12,3456");
    let payload: String = connection
        .query_row(
            "SELECT payload FROM sync_outbox WHERE tbl = 'draws' AND pk = '101'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(payload.contains("\"first\":\"1024\""), "payload={payload}");
    assert!(payload.contains("\"locked\":\"12,3456\""), "payload={payload}");
}

#[test]
fn archive_draw_writes_local_and_outbox() {
    use rusqlite::Connection;
    let connection = Connection::open_in_memory().unwrap();
    crate::init_schema(&connection);
    let mut rules = Rules::default();
    rules.event_name = "第 77 期".to_owned();
    let record = archive_draw(&connection, &rules).unwrap();
    assert_eq!(record.id, "77");
    let count: i64 = connection.query_row("SELECT COUNT(*) FROM draws", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 1);
    let outbox: i64 = connection
        .query_row("SELECT COUNT(*) FROM sync_outbox WHERE tbl = 'draws' AND pk = '77'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(outbox, 1);
    // 时间戳必须用服务端校准过的时钟（stamp_ms），不能直接用本机 now_ms。
    let before = sync::stamp_ms(&connection);
    let _ = archive_draw(&connection, &rules).unwrap();
    let after = sync::stamp_ms(&connection);
    let created: i64 = connection
        .query_row(
            "SELECT created_at FROM sync_outbox WHERE tbl = 'draws' AND pk = '77'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(created >= before && created <= after, "draws 入队时间戳未走校准时钟");
}
