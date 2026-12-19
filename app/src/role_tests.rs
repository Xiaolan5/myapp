// 测试模块（自 lib.rs 拆出）：role_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn admin_sees_all_pages_employee_only_sales_pages() {
    let admin = Page::menu_for(AccountRole::Admin);
    let employee = Page::menu_for(AccountRole::Employee);
    assert_eq!(admin.len(), 12);
    assert_eq!(employee.len(), 9);
    assert!(employee.contains(&Page::FullEntry), "员工也能用输入全单");
    assert!(employee.contains(&Page::WinningTickets), "员工也能看自己名下的中奖单子");
    assert!(employee.contains(&Page::Bluetooth), "员工也能连接打印设备");
    assert!(!Page::FullEntry.admin_only());
    for page in [Page::UserManagement, Page::MonthlySummary, Page::Winners] {
        assert!(page.admin_only());
        assert!(page.allowed(AccountRole::Admin));
        assert!(!page.allowed(AccountRole::Employee));
        assert!(!employee.contains(&page));
    }
    assert!(employee.iter().all(|page| !page.admin_only()));
    assert_eq!(AccountRole::from_str("admin"), AccountRole::Admin);
    assert_eq!(AccountRole::from_str("employee"), AccountRole::Employee);
}

#[test]
fn every_managed_profile_has_an_employee_login_row() {
    let accounts = seed_accounts();
    assert_eq!(accounts.len(), 4);
    assert_eq!(accounts[0].role, AccountRole::Admin);
    assert!(accounts[1..].iter().all(|a| a.role == AccountRole::Employee));
    for user in seed_manage_users() {
        assert!(
            accounts
                .iter()
                .any(|a| a.username == user.account && a.role == AccountRole::Employee),
            "missing employee login for {}",
            user.account
        );
    }
}

#[test]
fn authentication_resolves_the_role() {
    let accounts = seed_accounts();
    assert_eq!(
        authenticate_accounts(&accounts, "admin", "123456").unwrap().role,
        AccountRole::Admin
    );
    assert_eq!(
        authenticate_accounts(&accounts, "c002", "123456").unwrap().role,
        AccountRole::Employee
    );
    assert!(authenticate_accounts(&accounts, "c002", "wrong").is_none());
}

#[test]
fn account_hierarchy_round_trips_and_cascades() {
    let connection = Connection::open_in_memory().unwrap();
    init_schema(&connection);
    for (index, account) in seed_accounts().iter().enumerate() {
        connection
            .execute(
                "INSERT INTO accounts(username, password, store, role, position)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    account.username,
                    account.password,
                    account.store,
                    account.role.as_str(),
                    index as i64
                ],
            )
            .unwrap();
    }
    for (index, user) in seed_manage_users().iter().enumerate() {
        connection
            .execute(
                "INSERT INTO manage_users(account, name, commission, license_start,
                 license_end, active, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    user.account,
                    user.name,
                    user.commission,
                    user.license_start,
                    user.license_end,
                    user.active as i64,
                    index as i64
                ],
            )
            .unwrap();
        for limit in &user.limits {
            connection
                .execute(
                    "INSERT INTO user_limits(account, digits, limit_value) VALUES (?1, ?2, ?3)",
                    params![user.account, limit.digits, limit.limit],
                )
                .unwrap();
        }
    }
    let accounts = load_accounts(Some(&connection));
    let users = load_manage_users(Some(&connection));
    assert_eq!(accounts.len(), 4);
    assert_eq!(users.len(), 3);
    assert_eq!(allocated_limit(&users, 2), 600);
    assert_eq!(allocated_limit(&users, 4), 30);

    // Deleting a parent login must cascade to its profile and quotas.
    connection
        .execute("DELETE FROM accounts WHERE username='c002'", [])
        .unwrap();
    let remaining = load_manage_users(Some(&connection));
    assert_eq!(remaining.len(), 2);
    assert_eq!(allocated_limit(&remaining, 2), 400);
    let orphan_limits: i64 = connection
        .query_row("SELECT COUNT(*) FROM user_limits", [], |row| row.get(0))
        .unwrap();
    assert_eq!(orphan_limits, 4, "only the two surviving profiles keep quotas");
}

#[test]
fn rule_settings_are_read_only_for_employees() {
    assert!(settings_editable(AccountRole::Admin), "管理员可以修改规则设置");
    assert!(!settings_editable(AccountRole::Employee), "员工账号只能查看规则设置");
}

#[test]
fn employee_summary_seller_is_the_logged_in_account() {
    // 员工：销售员固定为本人姓名，下拉里也只有本人一项。
    let (options, chosen) = summary_seller_choice(
        Some("红姐".to_owned()),
        vec!["红姐".to_owned(), "阿强".to_owned()],
        "全部销售员",
    );
    assert_eq!(chosen, "红姐");
    assert_eq!(options, vec!["红姐".to_owned()]);

    // 没有员工姓名时 visible_seller 已回退为登录账号，同样固定为账号。
    let (options, chosen) = summary_seller_choice(
        Some("c002".to_owned()),
        vec!["红姐".to_owned()],
        "全部销售员",
    );
    assert_eq!(chosen, "c002");
    assert_eq!(options, vec!["c002".to_owned()]);

    // 管理员：仍可选「全部销售员」或任意销售员。
    let (options, chosen) = summary_seller_choice(
        None,
        vec!["红姐".to_owned(), "阿强".to_owned()],
        "全部销售员",
    );
    assert_eq!(chosen, "全部销售员");
    assert_eq!(
        options,
        vec!["全部销售员".to_owned(), "红姐".to_owned(), "阿强".to_owned()]
    );
}

fn summary_test_order(
    id: &str,
    date: &str,
    seller: &str,
    kind: TicketKind,
    quantity: u32,
    voided: bool,
) -> Order {
    Order {
        id: id.to_owned(),
        date: date.to_owned(),
        seller: seller.to_owned(),
        customer: String::new(),
        tickets: vec![Ticket {
            kind,
            number: "12".to_owned(),
            quantity,
        }],
        total: 0.0,
        commission: 0.0,
        redeemed: false,
        qr_token: String::new(),
        ticket_no: id.to_owned(),
        voided,
        voided_at: String::new(),
        redeemed_at: String::new(),
        remark: String::new(),
    }
}

fn summary_test_user(account: &str, name: &str, commission: &str) -> ManagedUser {
    ManagedUser {
        name: name.to_owned(),
        account: account.to_owned(),
        commission: commission.to_owned(),
        license_start: String::new(),
        license_end: String::new(),
        active: true,
        limits: Vec::new(),
    }
}

#[test]
fn summary_roster_covers_admins_and_nameless_employees() {
    let accounts = vec![
        Account {
            username: "admin".to_owned(),
            password: String::new(),
            store: "中心店".to_owned(),
            role: AccountRole::Admin,
        },
        Account {
            username: "c003".to_owned(),
            password: String::new(),
            store: "中心店".to_owned(),
            role: AccountRole::Employee,
        },
        Account {
            username: "c009".to_owned(),
            password: String::new(),
            store: "中心店".to_owned(),
            role: AccountRole::Employee,
        },
        Account {
            username: "c005".to_owned(),
            password: String::new(),
            store: "老街店".to_owned(),
            role: AccountRole::Employee,
        },
    ];
    let users = vec![
        summary_test_user("c003", "红姐", "0.2"),
        summary_test_user("c009", "  ", "0.1"),
        summary_test_user("c005", "测试员工", "0.15"),
    ];
    let sellers = vec![Seller {
        name: "红姐".to_owned(),
        store: "中心店".to_owned(),
        commission_rate: 0.2,
        active: true,
    }];
    let roster = summary_roster(&accounts, &users, &sellers, 0.05);
    let names: Vec<&str> = roster.iter().map(|seller| seller.name.as_str()).collect();
    assert_eq!(names, vec!["红姐", "admin", "c009", "测试员工"]);
    assert_eq!(
        roster.iter().filter(|seller| seller.name == "红姐").count(),
        1,
        "已在员工列表里的销售员不重复"
    );
    assert_eq!(roster[1].store, "中心店");
    assert!((roster[1].commission_rate - 0.05).abs() < 1e-9, "管理员用全局默认佣金");
    assert_eq!(roster[2].name, "c009", "员工没有姓名时回退登录账号");
    assert!((roster[2].commission_rate - 0.1).abs() < 1e-9);
    assert_eq!(roster[3].store, "老街店");
    assert!((roster[3].commission_rate - 0.15).abs() < 1e-9);
}

#[test]
fn summary_store_filter_keeps_admin_orders_and_matches_seller_dropdown() {
    let roster = vec![
        Seller {
            name: "红姐".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.2,
            active: true,
        },
        Seller {
            name: "admin".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.05,
            active: true,
        },
        Seller {
            name: "测试员工".to_owned(),
            store: "老街店".to_owned(),
            commission_rate: 0.15,
            active: true,
        },
    ];
    let orders = vec![
        summary_test_order("a1", "2026-12-19 10:00", "admin", TicketKind::TwoDigit, 1, false),
        summary_test_order("a2", "2026-12-19 11:00", "红姐", TicketKind::TwoDigit, 1, false),
        summary_test_order("a3", "2026-12-19 12:00", "测试员工", TicketKind::FourDigit, 1, false),
        summary_test_order("a4", "2026-12-19 13:00", "红姐", TicketKind::TwoDigit, 1, true),
    ];
    let ids = |list: Vec<&Order>| list.into_iter().map(|order| order.id.clone()).collect::<Vec<_>>();
    assert_eq!(
        ids(summary_orders_for(&orders, &roster, "2026-12-19", "所有店铺", "全部销售员")),
        vec!["a1", "a2", "a3"],
        "作废单不计入"
    );
    assert_eq!(
        ids(summary_orders_for(&orders, &roster, "2026-12-19", "中心店", "全部销售员")),
        vec!["a1", "a2"],
        "切到具体门店后管理员自己的单不能消失"
    );
    assert_eq!(
        ids(summary_orders_for(&orders, &roster, "2026-12-19", "老街店", "全部销售员")),
        vec!["a3"]
    );
    assert_eq!(
        ids(summary_orders_for(&orders, &roster, "2026-12-19", "中心店", "admin")),
        vec!["a1"]
    );
    assert_eq!(
        ids(summary_orders_for(&orders, &roster, "2026-12-19", "所有店铺", "红姐")),
        vec!["a2"]
    );
}

#[test]
fn summary_store_change_resets_seller_from_other_store() {
    let roster = vec![
        Seller {
            name: "红姐".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.2,
            active: true,
        },
        Seller {
            name: "测试员工".to_owned(),
            store: "老街店".to_owned(),
            commission_rate: 0.15,
            active: true,
        },
    ];
    let mut seller = "红姐".to_owned();
    normalize_summary_seller(&roster, "所有店铺", &mut seller);
    assert_eq!(seller, "红姐", "所有店铺时保留选中的销售员");
    normalize_summary_seller(&roster, "中心店", &mut seller);
    assert_eq!(seller, "红姐", "销售员属于当前门店时保留");
    normalize_summary_seller(&roster, "老街店", &mut seller);
    assert_eq!(seller, "全部销售员", "换了门店后不属于该店的销售员回到全部销售员");
    seller = "测试员工".to_owned();
    normalize_summary_seller(&roster, "老街店", &mut seller);
    assert_eq!(seller, "测试员工");
}

#[test]
fn summary_store_switch_back_to_all_restores_every_seller() {
    let roster = vec![
        Seller {
            name: "红姐".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.2,
            active: true,
        },
        Seller {
            name: "测试员工".to_owned(),
            store: "老街店".to_owned(),
            commission_rate: 0.15,
            active: true,
        },
        Seller {
            name: "admin".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.05,
            active: true,
        },
    ];
    let names_for = |store: &str, seller: &str| -> (Vec<String>, String) {
        let mut current = seller.to_owned();
        normalize_summary_seller(&roster, store, &mut current);
        let all: Vec<String> = roster
            .iter()
            .filter(|entry| store == "所有店铺" || entry.store == store)
            .map(|entry| entry.name.clone())
            .collect();
        summary_seller_choice(None, all, &current)
    };
    // 先切到中心店并选中红姐。
    let mut seller = "红姐".to_owned();
    let mut store = "所有店铺".to_owned();
    reset_choice_on_store_change(&store, "中心店", &mut seller, "全部销售员");
    store = "中心店".to_owned();
    assert_eq!(seller, "全部销售员", "切店后销售员回到全部销售员");
    seller = "红姐".to_owned();
    let (options, chosen) = names_for(&store, &seller);
    assert_eq!(chosen, "红姐");
    assert_eq!(options, vec!["全部销售员", "红姐", "admin"]);
    // 再点回「所有店铺」：不能还停留在红姐身上，必须恢复全部销售员选项。
    reset_choice_on_store_change(&store, "所有店铺", &mut seller, "全部销售员");
    store = "所有店铺".to_owned();
    assert_eq!(seller, "全部销售员", "切回所有店铺必须回到全部销售员");
    let (options, chosen) = names_for(&store, &seller);
    assert_eq!(chosen, "全部销售员");
    assert_eq!(
        options,
        vec!["全部销售员", "红姐", "测试员工", "admin"],
        "所有店铺时销售员下拉必须列出全部销售员"
    );
    // 店铺没变时不会误重置用户已选的人。
    let mut seller = "红姐".to_owned();
    reset_choice_on_store_change("中心店", "中心店", &mut seller, "全部销售员");
    assert_eq!(seller, "红姐");
}

#[test]
fn summary_commissions_follow_each_sellers_rate() {
    let roster = vec![
        Seller {
            name: "红姐".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.2,
            active: true,
        },
        Seller {
            name: "admin".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.05,
            active: true,
        },
    ];
    let mut rules = Rules::default();
    rules.price_two = 10.0;
    rules.price_four = 100.0;
    rules.seller_commission = 0.5;
    let orders = vec![
        summary_test_order("a1", "2026-12-19 10:00", "admin", TicketKind::TwoDigit, 2, false),
        summary_test_order("a2", "2026-12-19 11:00", "红姐", TicketKind::FourDigit, 1, false),
        summary_test_order("a3", "2026-12-19 12:00", "未知销售员", TicketKind::TwoDigit, 1, false),
    ];
    let refs: Vec<&Order> = orders.iter().collect();
    let totals = summary_totals_for(&refs, &roster, &rules);
    assert_eq!(totals.two_qty, 3);
    assert!((totals.two_sales - 30.0).abs() < 1e-9);
    assert!(
        (totals.two_commission - 6.0).abs() < 1e-9,
        "admin 2*10*5% = 1，未知销售员回退全局 1*10*50% = 5"
    );
    assert!((totals.four_sales - 100.0).abs() < 1e-9);
    assert!((totals.four_commission - 20.0).abs() < 1e-9, "红姐 100*20% = 20");
}
