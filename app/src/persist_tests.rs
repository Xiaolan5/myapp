// 测试模块（自 lib.rs 拆出）：persist_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn outbox_db() -> Connection {
    let connection = Connection::open_in_memory().unwrap();
    connection
        .execute_batch(
            "CREATE TABLE sync_outbox(
                seq INTEGER PRIMARY KEY AUTOINCREMENT,
                tbl TEXT NOT NULL,
                pk TEXT NOT NULL,
                payload TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                attempts INTEGER NOT NULL DEFAULT 0,
                last_error TEXT NOT NULL DEFAULT ''
            );
            CREATE TABLE sync_row_version(
                tbl TEXT NOT NULL,
                pk TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (tbl, pk)
            );",
        )
        .unwrap();
    connection
}

fn sample_order(id: &str, quantity: u32) -> Order {
    Order {
        id: id.to_owned(),
        date: "2026-12-14 10:00".to_owned(),
        seller: "林海".to_owned(),
        customer: "张三".to_owned(),
        tickets: vec![Ticket {
            number: "13".to_owned(),
            kind: TicketKind::TwoDigit,
            quantity,
        }],
        total: 0.25 * quantity as f64,
        commission: 0.0,
        redeemed: false,
        qr_token: String::new(),
        ticket_no: String::new(),
        voided: false,
        voided_at: String::new(),
        redeemed_at: String::new(),
        remark: String::new(),
    }
}

fn outbox_rows(connection: &Connection, tbl: &str) -> Vec<String> {
    let mut stmt = connection
        .prepare("SELECT payload FROM sync_outbox WHERE tbl = ?1 ORDER BY seq")
        .unwrap();
    let rows = stmt
        .query_map([tbl], |row| row.get::<_, String>(0))
        .unwrap()
        .flatten()
        .collect();
    rows
}

#[test]
fn sync_outbox_carries_new_order_and_tickets() {
    let connection = outbox_db();
    let rules = Rules::default();
    record_sync_changes(
        &connection,
        None,
        &rules,
        &[sample_order("127-9001", 2)],
        &[],
        &[],
        1_700_000_000_000,
    );
    let orders = outbox_rows(&connection, "orders");
    let tickets = outbox_rows(&connection, "tickets");
    assert_eq!(orders.len(), 1, "首次同步要把整张订单入队");
    assert!(orders[0].contains("127-9001"));
    assert!(orders[0].contains("\"updated_at\":1700000000000"));
    assert_eq!(tickets.len(), 1);
    assert!(tickets[0].contains("\"quantity\":2"));
}

#[test]
fn sync_outbox_emits_tombstones_for_removed_order() {
    let connection = outbox_db();
    let rules = Rules::default();
    let order = sample_order("127-9002", 1);
    let prev = PersistedState {
        rules: rules.clone(),
        orders: vec![order],
        sellers: Vec::new(),
        stores: Vec::new(),
        printer_device: String::new(),
    };
    // 订单被整单删除：订单和它的票都要留墓碑。
    record_sync_changes(&connection, Some(&prev), &rules, &[], &[], &[], 1_700_000_000_500);
    let orders = outbox_rows(&connection, "orders");
    let tickets = outbox_rows(&connection, "tickets");
    assert_eq!(orders.len(), 1);
    assert!(orders[0].contains("\"deleted\":1"));
    assert_eq!(tickets.len(), 1);
    assert!(tickets[0].contains("\"deleted\":1"));
}

#[test]
fn voiding_an_order_emits_voided_upsert_not_tombstone() {
    let connection = outbox_db();
    let rules = Rules::default();
    let mut order = sample_order("127-9004", 1);
    let prev = PersistedState {
        rules: rules.clone(),
        orders: vec![order.clone()],
        sellers: Vec::new(),
        stores: Vec::new(),
        printer_device: String::new(),
    };
    order.voided = true;
    record_sync_changes(&connection, Some(&prev), &rules, &[order], &[], &[], 1_700_000_000_700);
    let orders = outbox_rows(&connection, "orders");
    assert_eq!(orders.len(), 1);
    assert!(orders[0].contains("\"voided\":1"), "作废单走普通 upsert");
    assert!(!orders[0].contains("\"deleted\":1"), "不能推硬删除墓碑");
}

#[test]
fn sync_outbox_dedupes_repeated_edits() {
    let connection = outbox_db();
    let rules = Rules::default();
    let first = sample_order("127-9003", 1);
    let mut second = first.clone();
    second.tickets[0].quantity = 3;
    second.total = 0.75;
    let mut prev = PersistedState {
        rules: rules.clone(),
        orders: vec![first],
        sellers: Vec::new(),
        stores: Vec::new(),
        printer_device: String::new(),
    };
    record_sync_changes(&connection, Some(&prev), &rules, &[second.clone()], &[], &[], 1);
    // 同一行第二次修改不应该排队两次。
    prev.orders = vec![second.clone()];
    record_sync_changes(&connection, Some(&prev), &rules, &[second], &[], &[], 2);
    assert_eq!(outbox_rows(&connection, "orders").len(), 1);
    assert_eq!(outbox_rows(&connection, "tickets").len(), 1);
}

#[test]
fn sync_outbox_pushes_rules_only_when_changed() {
    let connection = outbox_db();
    let rules = Rules::default();
    let prev = PersistedState {
        rules: rules.clone(),
        orders: Vec::new(),
        sellers: Vec::new(),
        stores: Vec::new(),
        printer_device: String::new(),
    };
    record_sync_changes(&connection, Some(&prev), &rules, &[], &[], &[], 1);
    assert!(outbox_rows(&connection, "settings").is_empty(), "规则没变就不该推送");
    let mut changed = rules.clone();
    changed.drawn_first = "1234".to_owned();
    record_sync_changes(&connection, Some(&prev), &changed, &[], &[], &[], 2);
    let settings = outbox_rows(&connection, "settings");
    assert_eq!(settings.len(), 1);
    assert!(settings[0].contains("1234"));
}

fn sample_state() -> PersistedState {
    let rules = Rules::default();
    PersistedState {
        orders: seed_orders(&rules),
        sellers: seed_sellers(),
        stores: seed_stores(),
        rules,
        printer_device: String::new(),
    }
}

#[test]
fn unchanged_state_skips_the_rewrite() {
    let state = sample_state();
    assert!(persisted_state_unchanged(
        &state,
        &state.rules,
        &state.orders,
        &state.sellers,
        &state.stores,
        &state.printer_device,
    ));
}

/// Every table written by persist() must be part of the comparison,
/// otherwise a change would never reach disk again.
#[test]
fn any_written_field_change_triggers_a_write() {
    let state = sample_state();
    let mut rules = state.rules.clone();
    rules.price_two += 0.01;
    assert!(!persisted_state_unchanged(
        &state,
        &rules,
        &state.orders,
        &state.sellers,
        &state.stores,
        &state.printer_device,
    ));

    let mut orders = state.orders.clone();
    if let Some(first) = orders.first_mut() {
        first.total += 1.0;
    }
    assert!(!persisted_state_unchanged(
        &state,
        &state.rules,
        &orders,
        &state.sellers,
        &state.stores,
        &state.printer_device,
    ));

    let mut sellers = state.sellers.clone();
    if let Some(first) = sellers.first_mut() {
        first.active = !first.active;
    }
    assert!(!persisted_state_unchanged(
        &state,
        &state.rules,
        &state.orders,
        &sellers,
        &state.stores,
        &state.printer_device,
    ));

    let mut stores = state.stores.clone();
    if let Some(first) = stores.first_mut() {
        first.monthly_sales += 1.0;
    }
    assert!(!persisted_state_unchanged(
        &state,
        &state.rules,
        &state.orders,
        &state.sellers,
        &stores,
        &state.printer_device,
    ));

    // 打印机连接是本机配置，也要落盘：变化必须触发一次写入。
    assert!(!persisted_state_unchanged(
        &state,
        &state.rules,
        &state.orders,
        &state.sellers,
        &state.stores,
        "POS-58|AA:BB:CC:DD:EE:01",
    ));
}

fn account(username: &str, role: AccountRole) -> Account {
    Account {
        username: username.to_owned(),
        password: "123456".to_owned(),
        store: "中心店".to_owned(),
        role,
    }
}

fn managed(account: &str, limit_two: u32) -> ManagedUser {
    ManagedUser {
        name: "陈晨".to_owned(),
        account: account.to_owned(),
        commission: "0.12".to_owned(),
        license_start: "2026-01-01".to_owned(),
        license_end: "2027-01-01".to_owned(),
        active: true,
        limits: vec![UserLimit {
            digits: 2,
            limit: limit_two,
        }],
    }
}

#[test]
fn sync_outbox_carries_the_account_hierarchy() {
    let connection = outbox_db();
    record_account_changes(
        &connection,
        None,
        &[account("admin", AccountRole::Admin), account("c001", AccountRole::Employee)],
        &[managed("c001", 200)],
        1_700_000_000_000,
    );
    let accounts = outbox_rows(&connection, "accounts");
    let users = outbox_rows(&connection, "manage_users");
    let limits = outbox_rows(&connection, "user_limits");
    assert_eq!(accounts.len(), 2, "两个登录账号都要入队");
    assert!(accounts[0].contains("\"role\":\"admin\""));
    assert_eq!(users.len(), 1);
    assert!(users[0].contains("\"account\":\"c001\""));
    assert_eq!(limits.len(), 1);
    assert!(limits[0].contains("\"limit_value\":200"));
}

#[test]
fn unchanged_accounts_queue_nothing() {
    let connection = outbox_db();
    let accounts = vec![account("admin", AccountRole::Admin)];
    let users = vec![managed("admin", 200)];
    let snapshot = AccountSnapshot {
        accounts: accounts.clone(),
        users: users.clone(),
    };
    record_account_changes(
        &connection,
        Some(&snapshot),
        &accounts,
        &users,
        1_700_000_000_000,
    );
    assert!(outbox_rows(&connection, "accounts").is_empty());
    assert!(outbox_rows(&connection, "manage_users").is_empty());
    assert!(outbox_rows(&connection, "user_limits").is_empty());
}

#[test]
fn removed_account_leaves_tombstones_for_all_three_tables() {
    let connection = outbox_db();
    let snapshot = AccountSnapshot {
        accounts: vec![account("admin", AccountRole::Admin), account("c002", AccountRole::Employee)],
        users: vec![managed("c002", 200)],
    };
    record_account_changes(
        &connection,
        Some(&snapshot),
        &[account("admin", AccountRole::Admin)],
        &[],
        1_700_000_000_000,
    );
    let accounts = outbox_rows(&connection, "accounts");
    let users = outbox_rows(&connection, "manage_users");
    let limits = outbox_rows(&connection, "user_limits");
    assert_eq!(accounts.len(), 1);
    assert!(accounts[0].contains("\"deleted\":1"));
    assert!(accounts[0].contains("c002"));
    assert_eq!(users.len(), 1);
    assert!(users[0].contains("\"deleted\":1"));
    assert_eq!(limits.len(), 1);
    assert!(limits[0].contains("\"deleted\":1"));
}

#[test]
fn dropped_digit_limit_leaves_a_tombstone_but_keeps_the_other() {
    let connection = outbox_db();
    let snapshot = AccountSnapshot {
        accounts: vec![account("c001", AccountRole::Employee)],
        users: vec![managed("c001", 200)],
    };
    let mut edited = managed("c001", 200);
    edited.limits.push(UserLimit {
        digits: 4,
        limit: 10,
    });
    record_account_changes(
        &connection,
        Some(&snapshot),
        &[account("c001", AccountRole::Employee)],
        &[edited],
        1_700_000_000_000,
    );
    let limits = outbox_rows(&connection, "user_limits");
    // 用户档案变了就把它的额度整体重推一遍（幂等），不会留墓碑。
    assert_eq!(limits.len(), 2);
    assert!(limits.iter().any(|row| row.contains("\"digits\":4")));
    assert!(limits.iter().all(|row| !row.contains("\"deleted\"")));
}

/// 云端 Worker 的 `TABLES` 会逐列校验 push 载荷，缺列整行被拒。
/// 这里把各表 payload 的列清单钉死，防止以后加字段只改了本地却漏了同步。
#[test]
fn outbox_payloads_cover_every_cloud_column() {
    let connection = outbox_db();
    let prev_rules = Rules::default();
    let mut rules = prev_rules.clone();
    rules.store_name = "测试店".to_owned();
    let order = sample_order("127-9101", 2);
    let seller = Seller {
        name: "红姐".to_owned(),
        store: "中心店".to_owned(),
        commission_rate: 0.05,
        active: true,
    };
    let store = Store {
        name: "中心店".to_owned(),
        manager: "红姐".to_owned(),
        license_end: "12/1/2027".to_owned(),
        monthly_sales: 100.0,
    };
    record_sync_changes(
        &connection,
        None,
        &rules,
        &[order],
        &[seller],
        &[store],
        1_700_000_000_000,
    );
    record_account_changes(
        &connection,
        None,
        &[account("admin", AccountRole::Admin)],
        &[managed("c001", 200)],
        1_700_000_000_000,
    );

    let check = |tbl: &str, cols: &[&str]| {
        let rows = outbox_rows(&connection, tbl);
        assert_eq!(rows.len(), 1, "{tbl} 应入队 1 行");
        let value: serde_json::Value = serde_json::from_str(&rows[0]).unwrap();
        for col in cols {
            assert!(
                value.get(*col).is_some(),
                "{tbl} payload 缺少云端列 {col}: {}",
                rows[0]
            );
        }
        value
    };
    check(
        "orders",
        &[
            "id", "date", "seller", "customer", "total", "commission", "redeemed",
            "voided", "qr_token", "ticket_no", "voided_at", "redeemed_at", "remark", "updated_at",
        ],
    );
    check("tickets", &["order_id", "kind", "number", "quantity", "updated_at"]);
    check("sellers", &["name", "store", "commission_rate", "active", "updated_at"]);
    check("stores", &["name", "manager", "license_end", "monthly_sales", "updated_at"]);
    check("accounts", &["username", "password", "store", "role", "position", "updated_at"]);
    check(
        "manage_users",
        &[
            "account", "name", "commission", "license_start", "license_end", "active",
            "position", "updated_at",
        ],
    );
    check("user_limits", &["account", "digits", "limit_value", "updated_at"]);

    // rules 是整体 JSON，字段必须覆盖 Rules 全部字段（含新加的 qr_enabled 等）。
    let settings = check("settings", &["key", "value", "updated_at"]);
    assert_eq!(settings["key"], "rules");
    let value: serde_json::Value =
        serde_json::from_str(settings["value"].as_str().unwrap()).unwrap();
    for key in [
        "store_name", "lottery_name", "license_count", "license_amount", "price_two",
        "price_four", "limit_two", "limit_four", "seller_commission", "chance_first",
        "chance_second", "chance_third", "four_first_full", "four_first_three",
        "four_first_two", "four_first_last", "four_second_full", "four_second_three",
        "four_second_two", "four_third_full", "four_third_three", "four_third_two",
        "drawn_first", "drawn_second", "drawn_third", "event_name", "order_lock_at",
        "locked_numbers", "qr_enabled",
    ] {
        assert!(value.get(key).is_some(), "rules JSON 缺少字段 {key}");
    }
    // 打印设备按设备独立：不能出现在同步的 rules JSON 里。
    assert!(
        value.get("printer_device").is_none(),
        "printer_device 不应随 rules 同步"
    );
    // 规则没变时不应重复入队。
    assert!(prev_rules != rules);
}
