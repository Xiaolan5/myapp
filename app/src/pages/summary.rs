// 页面模块：summary（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
pub(crate) fn summary_page(&mut self, ui: &mut egui::Ui) {
    self.summary_filters(ui);
    ui.add_space(10.0);

    let picked = self
        .summary_orders()
        .into_iter()
        .cloned()
        .collect::<Vec<_>>();
    let orders: Vec<&Order> = picked.iter().collect();
    let roster = self.summary_roster();
    let SummaryTotals {
        two_qty,
        two_sales,
        two_commission,
        four_qty,
        four_sales,
        four_commission,
        winnings,
    } = summary_totals_for(&orders, &roster, &self.rules);
    let turnover = two_sales + four_sales;
    let commission = two_commission + four_commission;
    // 「佣金 X%」：选定具体销售员显示他的费率；「全部销售员」可能是混合费率，
    // 显示按营业额加权的实际佣金比例。
    let rate = if self.summary_seller == "全部销售员" && turnover > 0.0 {
        commission / turnover
    } else {
        self.summary_rate()
    };
    let income = turnover - commission;
    let profit = income - winnings;
    let redeemed: f64 = orders
        .iter()
        .filter(|order| order.redeemed)
        .map(|order| self.order_winnings(order))
        .sum();
    let unredeemed = winnings - redeemed;

    Frame::new()
        .fill(CARD_GREY)
        .corner_radius(14.0)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            draw_table(
                ui,
                &[TRow::wide(vec![
                    TCell::label(t("日期")),
                    TCell::figure(self.summary_date.clone()),
                    TCell::label(t("期数")),
                    TCell::figure(period_number(&self.rules.event_name)),
                ])],
            );
            ui.add_space(10.0);

            // ── 两位数 ────────────────────────────────────────────────
            let mut rows = Vec::new();
            rows.push(TRow::band(t("两位数中奖情况"), 4.0));
            rows.push(TRow::head(&[t("落单节数"), t("落单金额"), t("佣金"), t("兑奖前收入")]));
            rows.push(TRow::body(vec![
                TCell::plain(two_qty),
                TCell::figure(plain(two_sales)),
                TCell::figure(plain(two_commission)),
                TCell::figure(plain(two_sales - two_commission)),
            ]));
            rows.push(TRow::band(t("中奖情况"), 4.0));
            rows.push(TRow::head(&[t("等级"), t("号码"), t("节数"), t("金额")]));
            let mut two_prize_total = 0.0_f64;
            for (place, label) in [t("一标"), t("二标"), t("三标")].iter().enumerate() {
                let drawn = match place {
                    0 => &self.rules.drawn_first,
                    1 => &self.rules.drawn_second,
                    _ => &self.rules.drawn_third,
                };
                let number = if drawn.trim().is_empty() {
                    "null".to_owned()
                } else {
                    suffix(drawn, 2)
                };
                let mut quantity = 0_u32;
                let mut amount = 0.0_f64;
                for order in &orders {
                    for ticket in &order.tickets {
                        if ticket.kind != TicketKind::TwoDigit {
                            continue;
                        }
                        if ticket.number.trim() == number {
                            let prize = chance_place_prize(
                                &self.rules,
                                ticket.number.trim(),
                                ticket.quantity,
                                place,
                            );
                            if prize > 0.0 {
                                quantity += ticket.quantity;
                                amount += prize;
                            }
                        }
                    }
                }
                two_prize_total += amount;
                rows.push(TRow::body(vec![
                    TCell::plain_text(label.to_string()),
                    TCell::figure(number).red(),
                    TCell::plain(quantity),
                    TCell::figure(num(amount)),
                ]));
            }
            rows.push(TRow::half(t("中奖金额合计"), num(two_prize_total), None));
            let two_profit = two_sales - two_commission - two_prize_total;
            rows.push(TRow::half(
                t("两位数盈亏"),
                plain(two_profit),
                Some(if two_profit >= 0.0 { CELL_GREEN } else { CELL_SALMON }),
            ));
            draw_table(ui, &rows);
            ui.add_space(10.0);

            // ── 四位数 ────────────────────────────────────────────────
            draw_table(
                ui,
                &[
                    TRow::band(t("四位数中奖情况"), 4.0),
                    TRow::head(&[t("落单节数"), t("落单金额"), t("佣金"), t("兑奖前收入")]),
                    TRow::body(vec![
                        TCell::plain(four_qty),
                        TCell::figure(plain(four_sales)),
                        TCell::figure(plain(four_commission)),
                        TCell::figure(plain(four_sales - four_commission)),
                    ]),
                ],
            );
            ui.add_space(10.0);

            let mut rows = Vec::new();
            rows.push(TRow::band(t("中奖情况"), 5.0));
            rows.push(TRow::head(&[t("号码"), t("中4位"), t("中3位"), t("中2位"), t("中1位")]));
            let mut four_prize_total = 0.0_f64;
            for place in 0..3 {
                let drawn = match place {
                    0 => self.rules.drawn_first.clone(),
                    1 => self.rules.drawn_second.clone(),
                    _ => self.rules.drawn_third.clone(),
                };
                let shown = if drawn.trim().is_empty() {
                    "null".to_owned()
                } else {
                    drawn.clone()
                };
                let mut cells = vec![TCell::figure(shown).red()];
                for level in 1..=4 {
                    let mut quantity = 0_u32;
                    let mut amount = 0.0_f64;
                    for order in &orders {
                        for ticket in &order.tickets {
                            if ticket.kind != TicketKind::FourDigit {
                                continue;
                            }
                            if billete_level(&ticket.number, &drawn, place) == Some(level) {
                                quantity += ticket.quantity;
                                amount += billete_place_prize_for(
                                    &self.rules,
                                    &ticket.number,
                                    &drawn,
                                    place,
                                );
                            }
                        }
                    }
                    four_prize_total += amount;
                    cells.push(TCell::figure(format!("{quantity}|{}", num(amount))));
                }
                rows.push(TRow::body(cells));
            }
            rows.push(TRow::half(t("中奖金额合计"), num(four_prize_total), None));
            let four_profit = four_sales - four_commission - four_prize_total;
            rows.push(TRow::half(
                t("四位数盈亏"),
                plain(four_profit),
                Some(if four_profit >= 0.0 { CELL_GREEN } else { CELL_SALMON }),
            ));
            draw_table(ui, &rows);
            ui.add_space(10.0);

            // ── 本期合计 ──────────────────────────────────────────────
            let tone = if profit >= 0.0 { CELL_GREEN } else { CELL_SALMON };
            let mut summary_rows = vec![
                TRow::pair(
                    TCell::label(t("本期合计盈亏")).tint(CELL_SALMON),
                    TCell::figure(money(profit)).tint(tone),
                ),
                TRow::pair(
                    TCell::label(t("已兑奖金额")).tint(CELL_SALMON),
                    TCell::figure(money(redeemed)).tint(CELL_SALMON),
                ),
                TRow::pair(
                    TCell::label(t("未兑奖金额")).tint(CELL_SALMON),
                    TCell::figure(money(unredeemed)).tint(CELL_SALMON),
                ),
            ];
            // This link opens the draw-number page; employees must not see
            // an entry that their role would refuse to navigate to.
            if self.is_admin() {
                summary_rows.push(TRow::wide(vec![TCell::link(t("点击查看中奖信息")).tint(CELL_SALMON)]));
            }
            let rects = draw_table(ui, &summary_rows);
            if self.is_admin() {
                if let Some(link) = rects.last() {
                    if ui
                        .interact(*link, ui.id().with("summary_winners"), Sense::click())
                        .clicked()
                    {
                        self.set_page(Page::Winners);
                    }
                }
            }
            ui.add_space(10.0);

            // ── 当前销售员 ────────────────────────────────────────────
            // 管理员页面底部已有每位销售员的蓝色卡片，这里不再重复显示；
            // 员工看不到底部卡片区，保留本人的汇总表格。
            if !self.is_admin() {
                draw_table(
                    ui,
                    &[
                        TRow::pair_blue(t("日期:"), self.summary_date.clone()),
                        TRow::pair_blue(t("销售员:"), self.summary_seller.clone()),
                        TRow::new(
                            vec![
                                TCell::label(t("总销量")).tint(CARD_BLUE),
                                TCell::label(crate::tf!("佣金 {}%", (rate * 100.0).round() as i64))
                                    .tint(CARD_BLUE),
                                TCell::label(t("中奖金额合计")).tint(CARD_BLUE),
                                TCell::label(t("收入")).tint(CARD_BLUE),
                            ],
                            40.0,
                        ),
                        TRow::new(
                            vec![
                                TCell::figure(plain(turnover)).tint(CARD_BLUE),
                                TCell::figure(plain(commission)).tint(CARD_BLUE),
                                TCell::figure(plain(winnings)).tint(CARD_BLUE),
                                TCell::figure(plain(income)).tint(CARD_BLUE),
                            ],
                            40.0,
                        ),
                    ],
                );
                ui.add_space(14.0);
            }

            // ── 号码排序 / 打印 ───────────────────────────────────────
            ui.horizontal(|ui| {
                let label = if self.summary_sort_by_number {
                    t("按号码排序›")
                } else {
                    t("按销量排序›")
                };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(label).size(12.5).color(LINK_BLUE),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    self.summary_sort_by_number = !self.summary_sort_by_number;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if printer_icon_button(ui).clicked() {
                        self.set_page(Page::Bluetooth);
                    }
                });
            });
            ui.add_space(8.0);

            let mut chips: Vec<(u8, String, u32, bool)> = Vec::new();
            for order in &orders {
                for ticket in &order.tickets {
                    let kind = match ticket.kind {
                        TicketKind::TwoDigit => 0_u8,
                        TicketKind::FourDigit => 1_u8,
                    };
                    let win = self.ticket_winnings(ticket) > 0.0;
                    match chips
                        .iter_mut()
                        .find(|(k, n, _, _)| *k == kind && n == &ticket.number)
                    {
                        Some(slot) => {
                            slot.2 += ticket.quantity;
                            slot.3 |= win;
                        }
                        None => chips.push((kind, ticket.number.clone(), ticket.quantity, win)),
                    }
                }
            }
            if self.summary_sort_by_number {
                chips.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            } else {
                chips.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
            }
            if chips.is_empty() {
                ui.label(
                    RichText::new(t("当日没有落单号码"))
                        .size(12.0)
                        .color(MUTED),
                );
            } else {
                draw_chips(ui, &chips);
            }
        });
    ui.add_space(18.0);

    // 管理员汇总页底部：每个销售员一张蓝色销量卡片，员工看不到这一区。
    if self.is_admin() {
        self.seller_sales_cards(ui);
    }
}

/// One compact blue card per seller with orders in the current summary
/// filter. Mirrors the reference screenshot: 日期 / 销售员 / 总销量 /
/// 佣金 X% / 中奖金额合计 / 收入, each seller using their own rate.
pub(crate) fn seller_sales_cards(&self, ui: &mut egui::Ui) {
    let picked = self.summary_orders();
    // Keep first-seen order, so cards follow the natural entry order.
    let mut groups: Vec<(String, Vec<&Order>)> = Vec::new();
    for order in &picked {
        match groups.iter_mut().find(|(name, _)| name == &order.seller) {
            Some((_, rows)) => rows.push(*order),
            None => groups.push((order.seller.clone(), vec![*order])),
        }
    }
    if groups.is_empty() {
        return;
    }
    let roster = self.summary_roster();
    for (name, rows) in groups {
        let rate = seller_rate_for(&roster, &name, self.rules.seller_commission);
        let mut sales = 0.0_f64;
        let mut winnings = 0.0_f64;
        for order in &rows {
            for ticket in &order.tickets {
                let quantity = ticket.quantity as f64;
                sales += match ticket.kind {
                    TicketKind::TwoDigit => quantity * self.rules.price_two,
                    TicketKind::FourDigit => quantity * self.rules.price_four,
                };
                winnings += self.ticket_winnings(ticket);
            }
        }
        let commission = sales * rate;
        let income = sales - commission;
        draw_table(
            ui,
            &[
                TRow::pair_blue(t("日期:"), self.summary_date.clone()),
                TRow::pair_blue(t("销售员:"), name.clone()),
                TRow::new(
                    vec![
                        TCell::label(t("总销量")).tint(CARD_BLUE),
                        TCell::label(crate::tf!("佣金 {}%", (rate * 100.0).round() as i64))
                            .tint(CARD_BLUE),
                        TCell::label(t("中奖金额合计")).tint(CARD_BLUE),
                        TCell::label(t("收入")).tint(CARD_BLUE),
                    ],
                    40.0,
                ),
                TRow::new(
                    vec![
                        TCell::figure(plain(sales)).tint(CARD_BLUE),
                        TCell::figure(plain(commission)).tint(CARD_BLUE),
                        TCell::figure(plain(winnings)).tint(CARD_BLUE),
                        TCell::figure(plain(income)).tint(CARD_BLUE),
                    ],
                    40.0,
                ),
            ],
        );
        ui.add_space(8.0);
    }
}

/// Date / store / seller filters, laid out like the reference: one wide date
/// field with the round re-query button, then two half-width pickers.
pub(crate) fn summary_filters(&mut self, ui: &mut egui::Ui) {
    let dates = self.available_dates();
    if self.summary_date.is_empty() {
        if let Some(latest) = dates.last() {
            self.summary_date = latest.clone();
        }
    }
    let mut date_options: Vec<String> = dates.iter().rev().cloned().collect();
    date_options.retain(|date| !date.is_empty());

    let roster = self.summary_roster();
    let mut stores = vec!["所有店铺".to_owned()];
    for store in self
        .stores
        .iter()
        .map(|store| store.name.trim())
        .chain(roster.iter().map(|seller| seller.store.as_str()))
    {
        if !store.is_empty() && !stores.iter().any(|existing| existing == store) {
            stores.push(store.to_owned());
        }
    }

    // 店铺与销售员联动：换了店铺后，不属于该店铺的销售员回到「全部销售员」。
    normalize_summary_seller(&roster, &self.summary_store, &mut self.summary_seller);

    // 员工账号的销售员固定为登录账号本人（姓名，无姓名回退账号），
    // 汇总数据也只统计本人名下的订单；管理员照常可选全部销售员。
    let all_sellers: Vec<String> = roster
        .iter()
        .filter(|seller| self.summary_store == "所有店铺" || seller.store == self.summary_store)
        .map(|seller| seller.name.clone())
        .collect();
    let (sellers, chosen_seller) =
        summary_seller_choice(self.visible_seller(), all_sellers, &self.summary_seller);
    self.summary_seller = chosen_seller;

    let gap = 10.0;
    // A full-width date field looks stretched on a wide window, so the filter
    // block keeps a comfortable max width and stays left aligned.
    let full = ui.available_width().min(560.0);
    let button = 44.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        select_field(
            ui,
            "summary_date",
            full - button - gap,
            &mut self.summary_date,
            &date_options,
            false,
        );
        if round_query_button(ui).clicked() {
            self.toast = Some(t("数据已刷新").to_owned());
        }
    });
    ui.add_space(8.0);
    let half = (full - gap) * 0.5;
    let store_dim = self.summary_store == "所有店铺";
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let store_before = self.summary_store.clone();
        select_field(
            ui,
            "summary_store",
            half,
            &mut self.summary_store,
            &stores,
            store_dim,
        );
        // 切店（含切回「所有店铺」）后销售员回到「全部销售员」，避免停留在
        // 某个人身上导致切回所有店铺时只剩一个销售员。
        reset_choice_on_store_change(
            &store_before,
            &self.summary_store,
            &mut self.summary_seller,
            "全部销售员",
        );
        let seller_dim = self.summary_seller == "全部销售员";
        select_field(
            ui,
            "summary_seller",
            half,
            &mut self.summary_seller,
            &sellers,
            seller_dim,
        );
    });
}

pub(crate) fn available_dates(&self) -> Vec<String> {
    let mut dates: Vec<String> = self
        .orders
        .iter()
        .map(order_day)
        .filter(|day| !day.is_empty())
        .collect();
    dates.sort();
    dates.dedup();
    dates
}

pub(crate) fn summary_orders(&self) -> Vec<&Order> {
    let roster = self.summary_roster();
    summary_orders_for(
        &self.orders,
        &roster,
        &self.summary_date,
        &self.summary_store,
        &self.summary_seller,
    )
}

/// Commission rate shown everywhere on the summary page: the picked seller's
/// own rate, or the global rule when the whole team is selected.
pub(crate) fn summary_rate(&self) -> f64 {
    if self.summary_seller == "全部销售员" {
        return self.rules.seller_commission;
    }
    seller_rate_for(&self.summary_roster(), &self.summary_seller, self.rules.seller_commission)
}

/// 当前账号表 + 员工档案 + 已联动销售员合成的汇总页名册。
pub(crate) fn summary_roster(&self) -> Vec<Seller> {
    summary_roster(
        &self.accounts,
        &self.users,
        &self.sellers,
        self.rules.seller_commission,
    )
}
}
