// 测试模块（自 lib.rs 拆出）：winning_tickets_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn win_order(
    ticket_no: &str,
    date: &str,
    seller: &str,
    tickets: Vec<Ticket>,
    redeemed: bool,
) -> Order {
    Order {
        id: format!("test-{ticket_no}"),
        date: date.to_owned(),
        seller: seller.to_owned(),
        customer: "散客".to_owned(),
        tickets,
        total: 10.0,
        commission: 0.5,
        redeemed,
        qr_token: String::new(),
        ticket_no: ticket_no.to_owned(),
        voided: false,
        voided_at: String::new(),
        redeemed_at: String::new(),
        remark: String::new(),
    }
}

#[test]
fn demo_winning_rows_match_reference_prizes() {
    let rules = Rules::default();
    let rows = demo_winning_rows();
    let unredeemed: Vec<f64> = rows
        .iter()
        .filter(|order| !order.redeemed)
        .map(|order| order_winnings_for(&rules, order))
        .collect();
    assert_eq!(unredeemed, vec![700.0, 1.0, 2.0, 6.0, 5.0, 1.0]);
    assert!(rows
        .iter()
        .filter(|order| order.redeemed)
        .all(|order| order_winnings_for(&rules, order) > 0.0));
}

#[test]
fn winning_dates_only_include_dates_with_winners_newest_first() {
    let rules = Rules::default();
    let win = win_order(
        "a797448582785",
        "2026-12-16 10:00",
        "陈晨",
        vec![Ticket {
            kind: TicketKind::FourDigit,
            number: "1999".to_owned(),
            quantity: 1,
        }],
        false,
    );
    let lose = win_order(
        "b797448582786",
        "2026-12-17 10:00",
        "陈晨",
        vec![Ticket {
            kind: TicketKind::FourDigit,
            number: "7777".to_owned(),
            quantity: 1,
        }],
        false,
    );
    let old = win_order(
        "c797448582787",
        "2026-12-15 10:00",
        "陈晨",
        vec![Ticket {
            kind: TicketKind::FourDigit,
            number: "1999".to_owned(),
            quantity: 1,
        }],
        true,
    );
    let dates = winning_date_list([&lose, &win, &old].into_iter(), &rules);
    assert_eq!(
        dates,
        vec!["2026-12-16".to_owned(), "2026-12-15".to_owned()]
    );
}

#[test]
fn winning_rows_sort_by_numeric_part_ignoring_letter_case() {
    let mut orders = vec![
        win_order("q797450565951", "2026-12-16 18:12:30", "陈晨", vec![], true),
        win_order("K797449005978", "2026-12-16 17:48:10", "陈晨", vec![], true),
        win_order("p797448758111", "2026-12-16 17:33:27", "陈晨", vec![], true),
    ];
    orders.sort_by(|a, b| winning_sort_key(b).cmp(&winning_sort_key(a)));
    let sorted: Vec<&str> = orders.iter().map(|order| order.ticket_no.as_str()).collect();
    assert_eq!(
        sorted,
        vec!["q797450565951", "K797449005978", "p797448758111"]
    );
}

#[test]
fn store_filter_maps_seller_to_store() {
    let sellers = seed_sellers();
    let seller = &sellers[0];
    let order = win_order(
        "a797448582785",
        "2026-12-16 10:00",
        &seller.name,
        vec![],
        false,
    );
    assert!(store_matches_order(&sellers, &order, "所有店铺"));
    assert!(store_matches_order(&sellers, &order, &seller.store));
    assert!(!store_matches_order(&sellers, &order, "不存在的店"));
}

#[test]
fn detail_rows_match_reference_orders() {
    let mut rules = Rules::default();
    rules.drawn_first = "7124".to_owned();
    rules.drawn_second = "3577".to_owned();
    rules.drawn_third = "4935".to_owned();
    rules.chance_first = 14.0;
    rules.chance_third = 2.0;
    let two = |number: &str, quantity: u32| Ticket {
        kind: TicketKind::TwoDigit,
        number: number.to_owned(),
        quantity,
    };
    let unredeemed = win_order(
        "L797449780187",
        "2026-12-16 18:05:11",
        "主号",
        vec![two("24", 2), two("22", 1)],
        false,
    );
    let detail = order_winning_detail(&rules, &unredeemed);
    assert_eq!(detail.two_rows[0].quantity, 2);
    assert!((detail.two_rows[0].amount - 28.0).abs() < 1e-9);
    assert_eq!(detail.two_rows[1].quantity, 0);
    assert_eq!(detail.two_rows[2].quantity, 0);
    assert!((detail.two_total - 28.0).abs() < 1e-9);
    assert!((detail.four_total - 0.0).abs() < 1e-9);
    assert!((order_winnings_for(&rules, &unredeemed) - 28.0).abs() < 1e-9);

    let redeemed = win_order(
        "X797441975844",
        "2026-12-16 17:42:03",
        "主号",
        vec![two("15", 10), two("35", 6)],
        true,
    );
    let detail = order_winning_detail(&rules, &redeemed);
    assert_eq!(detail.two_rows[2].quantity, 6);
    assert!((detail.two_rows[2].amount - 12.0).abs() < 1e-9);
    assert!((detail.two_total - 12.0).abs() < 1e-9);
    assert!((order_winnings_for(&rules, &redeemed) - 12.0).abs() < 1e-9);
}

#[test]
fn detail_four_digit_levels_follow_reference_columns() {
    let rules = Rules::default(); // 1024 / 8308 / 2451
    let order = win_order(
        "a797448582785",
        "2026-12-16 10:00",
        "陈晨",
        vec![
            Ticket {
                kind: TicketKind::FourDigit,
                number: "1024".to_owned(),
                quantity: 1,
            },
            Ticket {
                kind: TicketKind::FourDigit,
                number: "1025".to_owned(),
                quantity: 2,
            },
        ],
        false,
    );
    let detail = order_winning_detail(&rules, &order);
    // levels 下标：0 中1位 / 1 中2位 / 2 中3位 / 3 中4位
    assert_eq!(detail.four_rows[0].levels[3], Some((1, 2000.0)));
    assert_eq!(detail.four_rows[0].levels[2], Some((2, 100.0)));
    assert_eq!(detail.four_rows[0].levels[1], Some((0, 0.0)));
    assert_eq!(detail.four_rows[0].levels[0], Some((0, 0.0)));
    // 二标/三标没有中1位这一列（参考图里该格留空）。
    assert_eq!(detail.four_rows[1].levels[0], None);
    assert_eq!(detail.four_rows[2].levels[0], None);
    assert!((detail.four_total - 2100.0).abs() < 1e-9);
    assert!((order_winnings_for(&rules, &order) - 2100.0).abs() < 1e-9);
}

#[test]
fn redeem_timestamp_uses_reference_format_and_marks_order() {
    // UTC 2026-12-16 20:52:40 = 本地(UTC+8) 2026-12-17 04:52:40；
    // 函数入参与 now_local_seconds() 一致，已是本地秒（+8h）。
    assert_eq!(
        local_full_timestamp_from(1_797_483_160, 824),
        "2026-12-17 04:52:40.824"
    );
    let mut order = win_order(
        "L797449780187",
        "2026-12-16 18:05:11",
        "主号",
        vec![],
        false,
    );
    mark_order_redeemed(&mut order, "2026-12-17 04:52:40.824".to_owned());
    assert!(order.redeemed);
    assert_eq!(order.redeemed_at, "2026-12-17 04:52:40.824");
}

#[test]
fn detail_number_keeps_one_decimal_like_reference() {
    assert_eq!(detail_number(0.75), "0.75");
    assert_eq!(detail_number(4.0), "4.0");
    assert_eq!(detail_number(37.5), "37.5");
    assert_eq!(detail_number(0.0), "0.0");
}

fn test_roster() -> Vec<Seller> {
    vec![
        Seller {
            name: "红姐".to_owned(),
            store: "中心店".to_owned(),
            commission_rate: 0.1,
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
            commission_rate: 0.1,
            active: true,
        },
    ]
}

#[test]
fn winning_scope_choice_follows_store_and_resets_outsider() {
    let roster = test_roster();
    let (all, chosen) = winning_scope_choice(&roster, "所有店铺", "红姐");
    assert_eq!(all, vec!["团体汇总", "红姐", "测试员工", "admin"]);
    assert_eq!(chosen, "红姐");
    // 切到中心店后只列本店人员，不属于该店的人员回到「团体汇总」。
    let (center, chosen) = winning_scope_choice(&roster, "中心店", "测试员工");
    assert_eq!(center, vec!["团体汇总", "红姐", "admin"]);
    assert_eq!(chosen, "团体汇总");
    let (center, chosen) = winning_scope_choice(&roster, "中心店", "红姐");
    assert_eq!(center, vec!["团体汇总", "红姐", "admin"]);
    assert_eq!(chosen, "红姐");
}

#[test]
fn winning_store_follows_selected_person() {
    let mut roster = test_roster();
    roster.push(Seller {
        name: "无店".to_owned(),
        store: String::new(),
        commission_rate: 0.1,
        active: true,
    });
    assert_eq!(winning_store_for_scope(&roster, "红姐", "所有店铺"), "中心店");
    assert_eq!(winning_store_for_scope(&roster, "测试员工", "中心店"), "老街店");
    // 团体汇总保持当前店铺；没有门店归属的人回到「所有店铺」。
    assert_eq!(winning_store_for_scope(&roster, "团体汇总", "中心店"), "中心店");
    assert_eq!(winning_store_for_scope(&roster, "无店", "中心店"), "所有店铺");
}

#[test]
fn winning_store_switch_back_to_all_resets_scope_to_group() {
    let roster = test_roster();
    let mut store = "所有店铺".to_owned();
    // 选人后店铺自动跟随到其门店。
    let mut scope = "红姐".to_owned();
    store = winning_store_for_scope(&roster, &scope, &store);
    assert_eq!(store, "中心店");
    // 再点回「所有店铺」：人员必须回到团体汇总，下拉恢复全部销售员。
    reset_choice_on_store_change(&store, "所有店铺", &mut scope, "团体汇总");
    store = "所有店铺".to_owned();
    assert_eq!(scope, "团体汇总", "切回所有店铺后人员回到团体汇总");
    let (options, chosen) = winning_scope_choice(&roster, &store, &scope);
    assert_eq!(options, vec!["团体汇总", "红姐", "测试员工", "admin"]);
    assert_eq!(chosen, "团体汇总");
    // 店铺没变时保留已选人员。
    let mut scope = "红姐".to_owned();
    reset_choice_on_store_change("中心店", "中心店", &mut scope, "团体汇总");
    assert_eq!(scope, "红姐");
}

#[test]
fn winning_list_follows_store_and_seller_filters() {
    let rules = Rules::default();
    let roster = test_roster();
    let winning = |ticket_no: &str, seller: &str| {
        win_order(
            ticket_no,
            "2026-12-19 10:00",
            seller,
            vec![Ticket {
                kind: TicketKind::FourDigit,
                number: "1024".to_owned(),
                quantity: 1,
            }],
            false,
        )
    };
    let orders = vec![
        winning("K000000000001", "admin"),
        winning("K000000000002", "红姐"),
        win_order(
            "K000000000003",
            "2026-12-19 12:00",
            "测试员工",
            vec![Ticket {
                kind: TicketKind::FourDigit,
                number: "7777".to_owned(),
                quantity: 1,
            }],
            false,
        ),
    ];
    let ids = |indices: Vec<usize>| -> Vec<String> {
        indices.into_iter().map(|index| orders[index].id.clone()).collect()
    };
    // 所有店铺 + 团体汇总：全部中奖单（测试员工那张不中奖不出现）。
    assert_eq!(
        ids(winning_ticket_indices(
            &orders, &roster, &rules, "2026-12-19", "所有店铺", "团体汇总", false, None
        )),
        vec!["test-K000000000001".to_owned(), "test-K000000000002".to_owned()]
    );
    // 中心店 + 团体汇总：只含中心店的红姐与 admin。
    assert_eq!(
        ids(winning_ticket_indices(
            &orders, &roster, &rules, "2026-12-19", "中心店", "团体汇总", false, None
        )),
        vec!["test-K000000000001".to_owned(), "test-K000000000002".to_owned()]
    );
    // 老街店 + 团体汇总：测试员工没有中奖单。
    assert!(winning_ticket_indices(
        &orders, &roster, &rules, "2026-12-19", "老街店", "团体汇总", false, None
    )
    .is_empty());
    // 中心店 + 红姐：只显示红姐的中奖单。
    assert_eq!(
        ids(winning_ticket_indices(
            &orders, &roster, &rules, "2026-12-19", "中心店", "红姐", false, None
        )),
        vec!["test-K000000000002".to_owned()]
    );
    // 员工只能看到自己名下的订单。
    assert!(winning_ticket_indices(
        &orders,
        &roster,
        &rules,
        "2026-12-19",
        "所有店铺",
        "团体汇总",
        false,
        Some("测试员工")
    )
    .is_empty());
}
