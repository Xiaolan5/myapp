// 测试模块（自 lib.rs 拆出）：login_session_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn settings_db() -> Connection {
    let connection = Connection::open_in_memory().expect("memory db");
    connection
        .execute(
            "CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)",
            [],
        )
        .expect("settings table");
    connection
}

#[test]
fn last_login_user_round_trips_and_survives_session_clear() {
    let db = settings_db();
    assert_eq!(load_last_login_user(Some(&db)), "");
    save_last_login_user(Some(&db), "  Admin ");
    assert_eq!(load_last_login_user(Some(&db)), "Admin");

    save_remembered_session(Some(&db), "Admin", "中心店", AccountRole::Admin);
    assert_eq!(
        load_remembered_session(Some(&db)),
        Some(("Admin".to_owned(), "中心店".to_owned(), AccountRole::Admin))
    );

    // 退出登录清掉会话，但保留上次登录账号用于回填登录页。
    clear_remembered_session(Some(&db));
    assert_eq!(load_remembered_session(Some(&db)), None);
    assert_eq!(load_last_login_user(Some(&db)), "Admin");

    // 空账号不能把已记住的账号覆盖掉。
    save_last_login_user(Some(&db), "   ");
    assert_eq!(load_last_login_user(Some(&db)), "Admin");
}

#[test]
fn remembered_session_ignores_blank_user_and_handles_missing_db() {
    let db = settings_db();
    save_remembered_session(Some(&db), "   ", "中心店", AccountRole::Employee);
    assert_eq!(load_remembered_session(Some(&db)), None);

    // 没有本地数据库时读写都不应 panic。
    assert_eq!(load_last_login_user(None), "");
    save_last_login_user(None, "Admin");
    save_remembered_session(None, "Admin", "中心店", AccountRole::Admin);
    clear_remembered_session(None);
    assert_eq!(load_remembered_session(None), None);
}

#[test]
fn remembered_session_defaults_role_to_employee_when_missing() {
    let db = settings_db();
    save_setting(&db, SESSION_USER_KEY, "staff");
    save_setting(&db, SESSION_STORE_KEY, "老街店");
    assert_eq!(
        load_remembered_session(Some(&db)),
        Some((
            "staff".to_owned(),
            "老街店".to_owned(),
            AccountRole::Employee
        ))
    );
}
