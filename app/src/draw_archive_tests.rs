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
