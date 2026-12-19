// 测试模块（自 lib.rs 拆出）：license_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn row(start: &str, end: &str) -> LicenseRow {
    LicenseRow {
        license_start: start.to_owned(),
        license_end: end.to_owned(),
        active: true,
    }
}

fn disabled(start: &str, end: &str) -> LicenseRow {
    LicenseRow {
        active: false,
        ..row(start, end)
    }
}

#[test]
fn parses_both_date_spellings() {
    assert_eq!(parse_license_date("2/6/2027"), Some((2027, 2, 6)));
    assert_eq!(parse_license_date("12/31/2026"), Some((2026, 12, 31)));
    assert_eq!(parse_license_date("2027-02-06"), Some((2027, 2, 6)));
    assert_eq!(parse_license_date(" 2026-12-14 "), Some((2026, 12, 14)));
    assert_eq!(parse_license_date(""), None);
    assert_eq!(parse_license_date("待设置"), None);
    assert_eq!(parse_license_date("13/1/2027"), None);
    assert_eq!(parse_license_date("2027/2/6/x"), None);
}

#[test]
fn day_arithmetic_crosses_years() {
    assert_eq!(days_from_civil((1970, 1, 1)), 0);
    assert_eq!(days_from_civil((2026, 12, 14)) - days_from_civil((2026, 12, 13)), 1);
    assert_eq!(days_from_civil((2027, 1, 1)) - days_from_civil((2026, 12, 31)), 1);
}

#[test]
fn expiry_day_itself_is_still_allowed() {
    let valid = row("2/6/2026", "2/6/2027");
    assert_eq!(license_block_reason(Some(&valid), "2027-02-06"), None);
    assert!(license_block_reason(Some(&valid), "2027-02-07").is_some());
    assert_eq!(license_block_reason(Some(&valid), "2026-12-14"), None);
}

#[test]
fn not_yet_valid_and_missing_licence() {
    let future = row("2027-01-01", "2027-12-31");
    let reason = license_block_reason(Some(&future), "2026-12-14").unwrap_or_default();
    assert!(reason.contains("未生效"), "got {reason}");
    assert_eq!(license_block_reason(None, "2026-12-14"), None);
}

#[test]
fn broken_dates_never_lock_anyone_out() {
    let junk = row("待设置", "");
    assert_eq!(license_block_reason(Some(&junk), "2026-12-14"), None);
}

/// 停用不看日期：有效期还有大半年，只要后台按了停用就进不去。
#[test]
fn disabled_account_is_blocked_even_inside_its_date_range() {
    let stopped = disabled("2026-01-01", "2027-12-31");
    let reason = license_block_reason(Some(&stopped), "2026-12-14").unwrap_or_default();
    assert!(reason.contains("停用"), "got {reason}");

    // 日期全是脏数据也照拦：停用的判定排在解析日期之前。
    let stopped_junk = disabled("待设置", "");
    assert!(license_block_reason(Some(&stopped_junk), "2026-12-14").is_some());
}

/// 走一遍真实的 SQL：`licenses` 是同步下来的镜像，列名/类型必须和 pull 对齐。
#[test]
fn reads_licence_row_from_the_sync_mirror() {
    let connection = Connection::open_in_memory().expect("内存库");
    connection
        .execute_batch(
            "CREATE TABLE licenses(
                account TEXT PRIMARY KEY,
                license_start TEXT NOT NULL,
                license_end TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE manage_users(
                account TEXT PRIMARY KEY, name TEXT NOT NULL, commission TEXT NOT NULL,
                license_start TEXT NOT NULL, license_end TEXT NOT NULL,
                active INTEGER NOT NULL, position INTEGER NOT NULL
            );
            INSERT INTO licenses VALUES ('boss','2026-01-01','2026-03-01',1);
            INSERT INTO manage_users VALUES ('c009','Nine','0.1','2026-01-01','3/1/2026',1,0);",
        )
        .expect("建表");

    let boss = load_license(&connection, "boss").expect("管理员许可");
    let reason = license_block_reason(Some(&boss), "2026-12-14").unwrap_or_default();
    assert!(reason.contains("到期"), "got {reason}");

    // 没有 licenses 行时退回员工档案行（新增账号还没来得及下发就是这样）。
    assert!(load_license(&connection, "c009").is_none());
    let staff = load_manage_license(&connection, "c009").expect("员工档案期限");
    assert!(license_block_reason(Some(&staff), "2026-12-14").is_some());
    assert_eq!(license_block_reason(Some(&staff), "2026-02-01"), None);
}

/// 管理员只是后台给的身份：到期不拦登录，改成只读；员工到期仍禁登。
#[test]
fn expired_admin_is_read_only_but_expired_employee_is_blocked() {
    let connection = Connection::open_in_memory().expect("内存库");
    connection
        .execute_batch(
            "CREATE TABLE licenses(account TEXT PRIMARY KEY, license_start TEXT NOT NULL,
                license_end TEXT NOT NULL, active INTEGER NOT NULL DEFAULT 1);
             CREATE TABLE manage_users(account TEXT PRIMARY KEY, name TEXT NOT NULL,
                commission TEXT NOT NULL, license_start TEXT NOT NULL,
                license_end TEXT NOT NULL, active INTEGER NOT NULL, position INTEGER NOT NULL);
             INSERT INTO licenses VALUES
                ('boss','2026-01-01','2026-12-01',1),
                ('staff','2026-01-01','2026-12-01',1),
                ('stopped','2026-01-01','2027-12-01',0),
                ('fresh','2026-12-01','2027-12-01',1);",
        )
        .expect("建表");
    let today = "2026-12-14";

    let (admin_login, admin_readonly) =
        license_decision(Some(&connection), "boss", AccountRole::Admin, today);
    assert_eq!(admin_login, None, "管理员到期仍要能进页面");
    assert!(
        admin_readonly.unwrap_or_default().contains("到期"),
        "管理员到期应进入只读模式"
    );

    let (staff_login, staff_readonly) =
        license_decision(Some(&connection), "staff", AccountRole::Employee, today);
    assert!(staff_login.unwrap_or_default().contains("到期"));
    assert_eq!(staff_readonly, None, "员工被拦在登录页，用不到只读模式");

    // 停用是硬闸门，管理员同样进不去。
    let (stopped_login, _) =
        license_decision(Some(&connection), "stopped", AccountRole::Admin, today);
    assert!(stopped_login.unwrap_or_default().contains("停用"));

    // 仍在有效期内的管理员什么限制都没有。
    let (fresh_login, fresh_readonly) =
        license_decision(Some(&connection), "fresh", AccountRole::Admin, today);
    assert_eq!((fresh_login, fresh_readonly), (None, None));
}

/// 管理员「未生效」也按软处理：能看，不能写。
#[test]
fn not_yet_valid_admin_is_read_only() {
    let connection = Connection::open_in_memory().expect("内存库");
    connection
        .execute_batch(
            "CREATE TABLE licenses(account TEXT PRIMARY KEY, license_start TEXT NOT NULL,
                license_end TEXT NOT NULL, active INTEGER NOT NULL DEFAULT 1);
             INSERT INTO licenses VALUES ('boss','2027-01-01','2027-12-01',1);",
        )
        .expect("建表");
    let (login, readonly) =
        license_decision(Some(&connection), "boss", AccountRole::Admin, "2026-12-14");
    assert_eq!(login, None);
    assert!(readonly.unwrap_or_default().contains("未生效"));
}

/// 完整走一遍登录闸门：真实建表 → 凭据通过 → 许可拦截。
#[test]
fn expired_account_is_rejected_at_login() {
    let dir = std::env::temp_dir().join(format!("sb-license-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("sanbiao.db");
    let _ = std::fs::remove_file(&path);
    let connection = Connection::open(&path).expect("建库");
    init_schema(&connection);
    connection
        .execute_batch(
            "INSERT INTO accounts(username, password, store, role, position)
             VALUES ('c900','pw','中心店','employee',0);
             INSERT INTO licenses(account, license_start, license_end, active)
             VALUES ('c900','1/1/2026','12/1/2026',1);
             INSERT INTO accounts(username, password, store, role, position)
             VALUES ('c901','pw','中心店','employee',1);",
        )
        .expect("写入");

    let accounts = load_accounts(Some(&connection));
    let expired = authenticate_accounts(&accounts, "c900", "pw").expect("凭据本身是对的");
    let row = load_license(&connection, &expired.username);
    assert!(license_block_reason(row.as_ref(), "2026-12-14").is_some());

    // 没有许可行（从没下发过）的账号照常放行，别把老板锁在门外。
    let plain = authenticate_accounts(&accounts, "c901", "pw").expect("凭据通过");
    let none = load_license(&connection, &plain.username);
    assert_eq!(license_block_reason(none.as_ref(), "2026-12-14"), None);

    let _ = std::fs::remove_file(&path);
}
