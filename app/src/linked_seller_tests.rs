// 测试模块（自 lib.rs 拆出）：linked_seller_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn memory_db() -> Connection {
    let connection = Connection::open_in_memory().expect("内存库");
    init_schema(&connection);
    connection
}

fn add_account(
    connection: &Connection,
    account: &str,
    name: &str,
    store: &str,
    role: &str,
    commission: &str,
    active: i64,
    position: i64,
) {
    connection
        .execute(
            "INSERT INTO accounts(username, password, store, role, position)
             VALUES (?1, 'pw', ?2, ?3, ?4)",
            params![account, store, role, position],
        )
        .unwrap();
    if role == "employee" {
        connection
            .execute(
                "INSERT INTO manage_users(account, name, commission, license_start, license_end, active, position)
                 VALUES (?1, ?2, ?3, '2026-01-01', '2027-01-01', ?4, ?5)",
                params![account, name, commission, active, position],
            )
            .unwrap();
    }
}

#[test]
fn linked_sellers_follow_backend_employees() {
    let connection = memory_db();
    add_account(&connection, "admin", "老板", "中心店", "admin", "0.5", 1, 0);
    add_account(&connection, "c003", "红姐", "中心店", "employee", "0.2", 1, 1);
    add_account(&connection, "c004", "Yesica", "东区店", "employee", "abc", 0, 2);
    add_account(&connection, "c005", "红姐", "北区店", "employee", "0.3", 1, 3);

    let sellers = load_linked_sellers(&connection, 0.05).expect("有 accounts 行就以后台为准");
    assert_eq!(sellers.len(), 2, "管理员不算员工，同名只保留第一条");
    assert_eq!(sellers[0].name, "红姐");
    assert_eq!(sellers[0].store, "中心店");
    assert!((sellers[0].commission_rate - 0.2).abs() < 1e-9);
    assert!(sellers[0].active);
    assert_eq!(sellers[1].name, "Yesica");
    assert_eq!(sellers[1].store, "东区店");
    assert!((sellers[1].commission_rate - 0.05).abs() < 1e-9, "脏佣金退回默认比例");
    assert!(!sellers[1].active, "后台停用的员工仍然列出，状态显示停用");
}

#[test]
fn linked_sellers_track_backend_edits_and_deletes() {
    let connection = memory_db();
    add_account(&connection, "c003", "红姐", "中心店", "employee", "0.2", 1, 0);

    // 后台改姓名 / 调门店 / 改佣金 / 停用。
    connection
        .execute_batch(
            "UPDATE manage_users SET name = 'HONG', commission = '0.25', active = 0 WHERE account = 'c003';
             UPDATE accounts SET store = '北区店' WHERE username = 'c003';",
        )
        .unwrap();
    let sellers = load_linked_sellers(&connection, 0.05).unwrap();
    assert_eq!(sellers.len(), 1);
    assert_eq!(sellers[0].name, "HONG");
    assert_eq!(sellers[0].store, "北区店");
    assert!((sellers[0].commission_rate - 0.25).abs() < 1e-9);
    assert!(!sellers[0].active);

    // 后台删掉员工：档案行被墓碑删掉后销售员列表里也要消失。
    connection
        .execute("DELETE FROM manage_users WHERE account = 'c003'", [])
        .unwrap();
    let sellers = load_linked_sellers(&connection, 0.05).unwrap();
    assert!(sellers.is_empty(), "后台没有员工时列表就是空的，不退回旧的种子销售员");
}

#[test]
fn linked_sellers_fall_back_when_no_accounts_synced() {
    let connection = memory_db();
    assert!(load_linked_sellers(&connection, 0.05).is_none());
    connection
        .execute(
            "INSERT INTO sellers(name, store, commission_rate, active)
             VALUES ('陈晨', '中心店', 0.05, 1)",
            [],
        )
        .unwrap();
    assert!(load_linked_sellers(&connection, 0.05).is_none(), "新装未同步仍用本机旧表");
}

#[test]
fn commission_string_parsing() {
    assert!((parse_commission_rate("0.12", 0.5) - 0.12).abs() < 1e-9);
    assert!((parse_commission_rate(" 15% ", 0.5) - 0.15).abs() < 1e-9);
    assert!((parse_commission_rate("", 0.5) - 0.5).abs() < 1e-9);
    assert!((parse_commission_rate("-1", 0.5) - 0.5).abs() < 1e-9);
    assert!((parse_commission_rate("NaN", 0.5) - 0.5).abs() < 1e-9);
}

#[test]
fn linked_stores_follow_backend_member_stores() {
    let connection = memory_db();
    add_account(&connection, "admin", "老板", "中心店", "admin", "0.5", 1, 0);
    add_account(&connection, "c003", "红姐", "中心店", "employee", "0.2", 1, 1);
    add_account(&connection, "c005", "小妹", "小街店", "employee", "0.2", 1, 2);
    add_account(&connection, "c006", "阿杰", "老街店", "employee", "0.2", 1, 3);

    // 本地还留着旧的种子店铺，联动后不能被它们带偏。
    connection
        .execute(
            "INSERT INTO stores(name, manager, license_end, monthly_sales)
             VALUES ('东区店', '林海', '2027-01-01', 100)",
            [],
        )
        .unwrap();

    let stores = load_linked_stores(&connection).expect("有 accounts 行就以后台门店为准");
    let names: Vec<&str> = stores.iter().map(|store| store.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["中心店", "小街店", "老街店"],
        "门店来自后台会员去重，本地种子店不再出现"
    );
}

#[test]
fn linked_stores_track_backend_edits_and_ignore_empty() {
    let connection = memory_db();
    add_account(&connection, "c003", "红姐", "中心店", "employee", "0.2", 1, 0);
    add_account(&connection, "c005", "小妹", "  ", "employee", "0.2", 1, 1);

    // 空门店被忽略，只剩中心店。
    let stores = load_linked_stores(&connection).unwrap();
    assert_eq!(stores.len(), 1);
    assert_eq!(stores[0].name, "中心店");

    // 后台改门店：老门店消失，新门店出现。
    connection
        .execute("UPDATE accounts SET store = '老街店' WHERE username = 'c003'", [])
        .unwrap();
    let stores = load_linked_stores(&connection).unwrap();
    assert_eq!(stores.len(), 1);
    assert_eq!(stores[0].name, "老街店");
}

#[test]
fn linked_stores_inherit_local_display_fields() {
    let connection = memory_db();
    add_account(&connection, "c003", "红姐", "中心店", "employee", "0.2", 1, 0);
    connection
        .execute(
            "INSERT INTO stores(name, manager, license_end, monthly_sales)
             VALUES ('中心店', '陈晨', '2028-08-08', 888)",
            [],
        )
        .unwrap();

    let stores = load_linked_stores(&connection).unwrap();
    assert_eq!(stores[0].manager, "陈晨", "同名门店沿用本地店长展示字段");
    assert_eq!(stores[0].license_end, "2028-08-08");
    assert!((stores[0].monthly_sales - 888.0).abs() < 1e-9);
}

#[test]
fn linked_stores_fall_back_when_no_accounts_synced() {
    let connection = memory_db();
    assert!(load_linked_stores(&connection).is_none());
    connection
        .execute(
            "INSERT INTO stores(name, manager, license_end, monthly_sales)
             VALUES ('东区店', '林海', '2027-01-01', 100)",
            [],
        )
        .unwrap();
    assert!(
        load_linked_stores(&connection).is_none(),
        "新装未同步仍用本机旧店铺表"
    );
}
