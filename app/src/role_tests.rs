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
