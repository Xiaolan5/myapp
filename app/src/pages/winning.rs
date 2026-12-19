// 页面模块：winning（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
/// 中奖单子页：按参考图手绘。顶部淡粉筛选卡（日期 + 刷新圆钮、所有店铺、
/// 团体汇总），右上蓝色页签按钮切换未兑奖/已兑奖，灰色汇总条显示日期与
/// 奖金合计，下方是中奖单子列表（未兑奖行带红色奖金与蓝色「赎回」）。
pub(crate) fn winning_tickets_page(&mut self, ui: &mut egui::Ui) {
    let date_options = self.winning_date_options();
    if !date_options.contains(&self.winning_date) {
        self.winning_date = date_options[0].clone();
    }
    let roster = self.summary_roster();
    // 「所有店铺」合并门店表与名册里的门店，保证店铺与右侧人员同一口径。
    let mut store_options = vec!["所有店铺".to_owned()];
    for store in self
        .stores
        .iter()
        .map(|store| store.name.trim())
        .chain(roster.iter().map(|seller| seller.store.as_str()))
    {
        if !store.is_empty() && !store_options.iter().any(|existing| existing == store) {
            store_options.push(store.to_owned());
        }
    }
    if !store_options.contains(&self.winning_store) {
        self.winning_store = "所有店铺".to_owned();
    }
    // 人员下拉只列当前店铺范围内的人；当前选中的人不属于该店铺时回到「团体汇总」。
    let (_, chosen_scope) =
        winning_scope_choice(&roster, &self.winning_store, &self.winning_scope);
    self.winning_scope = chosen_scope;

    let date = self.winning_date.clone();
    let store = self.winning_store.clone();
    let scope = self.winning_scope.clone();
    let redeemed_tab = self.winning_redeemed;
    let visible = self.visible_seller();
    let mut indices = winning_ticket_indices(
        &self.orders,
        &roster,
        &self.rules,
        &date,
        &store,
        &scope,
        redeemed_tab,
        visible.as_deref(),
    );
    // 与参考图一致：新单在上（按单号里的数字部分降序，与字母大小写无关）。
    indices.sort_by(|&a, &b| {
        winning_sort_key(&self.orders[b]).cmp(&winning_sort_key(&self.orders[a]))
    });
    let total: f64 = indices
        .iter()
        .map(|&index| self.order_winnings(&self.orders[index]))
        .sum();

    let width = ui.available_width().min(460.0);
    let s = width / 400.0;
    let px = |value: f32| value * s;
    let rows = indices.len();
    let rows_top = 320.0_f32;
    let row_h = 73.0_f32;
    let page_h = rows_top + rows as f32 * row_h + 18.0;
    let (whole, _) = ui.allocate_exact_size(Vec2::new(width, px(page_h)), Sense::hover());
    let painter = ui.painter().clone();
    let x0 = whole.left();
    let y0 = whole.top();
    let at = |x: f32, y: f32| Pos2::new(x0 + px(x), y0 + px(y));
    let rect_at = |x: f32, y: f32, ww: f32, hh: f32| {
        Rect::from_min_size(at(x, y), Vec2::new(px(ww), px(hh)))
    };
    let font = |size: f32| FontId::proportional(size * s);

    // ---- 顶部筛选卡片（淡粉底） ------------------------------------
    let card = rect_at(16.0, 16.0, 368.0, 168.0);
    painter.rect_filled(card, px(10.0), WIN_CARD_BG);

    winning_select(
        ui,
        "date",
        rect_at(33.0, 32.0, 276.0, 60.0),
        &mut self.winning_date,
        &date_options,
        s,
    );
    // 圆形刷新按钮：黑色圆环 + 实心三角。
    let play_center = at(341.0, 62.0);
    let play_rect = Rect::from_center_size(play_center, Vec2::splat(px(36.0)));
    let play_resp = ui.interact(play_rect, ui.id().with("winning_play"), Sense::click());
    if play_resp.hovered() {
        painter.circle_filled(play_center, px(17.0), Color32::from_rgb(244, 234, 234));
    }
    painter.circle_stroke(play_center, px(13.0), Stroke::new(px(2.2), Color32::BLACK));
    painter.add(egui::Shape::convex_polygon(
        vec![
            play_center + Vec2::new(-px(3.5), -px(6.0)),
            play_center + Vec2::new(-px(3.5), px(6.0)),
            play_center + Vec2::new(px(6.0), 0.0),
        ],
        Color32::BLACK,
        Stroke::NONE,
    ));
    if play_resp.clicked() {
        self.toast = Some(t("数据已刷新").to_owned());
    }

    // 店铺下拉：切换门店后，不属于该店的人员自动回到「团体汇总」。
    let store_before = self.winning_store.clone();
    winning_select(
        ui,
        "store",
        rect_at(33.0, 108.0, 160.0, 60.0),
        &mut self.winning_store,
        &store_options,
        s,
    );
    if self.winning_store != store_before {
        // 切店（含切回「所有店铺」）后人员回到「团体汇总」，避免停留在某位
        // 销售员身上导致切回所有店铺时只显示一个人的中奖单。
        reset_choice_on_store_change(
            &store_before,
            &self.winning_store,
            &mut self.winning_scope,
            "团体汇总",
        );
    }
    // 人员下拉：只列当前店铺的销售员；选中具体人员时左侧店铺跟随到其门店。
    let (scope_options, chosen_scope) =
        winning_scope_choice(&roster, &self.winning_store, &self.winning_scope);
    self.winning_scope = chosen_scope;
    let scope_before = self.winning_scope.clone();
    winning_select(
        ui,
        "scope",
        rect_at(207.0, 108.0, 160.0, 60.0),
        &mut self.winning_scope,
        &scope_options,
        s,
    );
    if self.winning_scope != scope_before {
        self.winning_store =
            winning_store_for_scope(&roster, &self.winning_scope, &self.winning_store);
    }

    // ---- 未兑奖 / 已兑奖 切换按钮（蓝底白字，显示当前页签） ---------
    let tab_label = if redeemed_tab { t("已兑奖") } else { t("未兑奖") };
    let tab_rect = rect_at(310.0, 208.0, 74.0, 36.0);
    let tab_resp = ui.interact(tab_rect, ui.id().with("winning_tab"), Sense::click());
    painter.rect_filled(
        Rect::from_min_size(tab_rect.min + Vec2::new(0.0, px(1.5)), tab_rect.size()),
        px(6.0),
        Color32::from_rgba_unmultiplied(0, 0, 0, 30),
    );
    painter.rect_filled(
        tab_rect,
        px(6.0),
        if tab_resp.hovered() {
            Color32::from_rgb(22, 136, 228)
        } else {
            WIN_BLUE
        },
    );
    painter.text(
        tab_rect.center(),
        Align2::CENTER_CENTER,
        tab_label,
        font(15.5),
        Color32::WHITE,
    );
    if tab_resp.clicked() {
        self.winning_redeemed = !self.winning_redeemed;
    }

    // ---- 日期 + total 汇总条 --------------------------------------
    let band = rect_at(16.0, 266.0, 368.0, 56.0);
    painter.rect_filled(band, 0.0, WIN_BAND);
    painter.text(
        at(30.0, 294.0),
        Align2::LEFT_CENTER,
        &self.winning_date,
        font(17.0),
        Color32::BLACK,
    );
    painter.text(
        at(370.0, 294.0),
        Align2::RIGHT_CENTER,
        &format!("total: {}", money(total)),
        font(17.0),
        Color32::BLACK,
    );

    // ---- 中奖单子列表 ----------------------------------------------
    let mut redeem_target: Option<usize> = None;
    let mut detail_target: Option<String> = None;
    for (row, &index) in indices.iter().enumerate() {
        let order = &self.orders[index];
        let row_top = rows_top + row as f32 * row_h;
        let center_y = row_top + row_h * 0.5;
        // 整行可点开中奖详情；未兑奖页避开右侧「赎回」按钮区域，免得点按钮也弹详情。
        let row_w = if redeemed_tab { 368.0 } else { 294.0 };
        let row_rect = rect_at(16.0, row_top, row_w, row_h);
        let row_resp = ui.interact(
            row_rect,
            ui.id().with(("winning_row", index)),
            Sense::click(),
        );
        if row_resp.hovered() {
            painter.rect_filled(row_rect, 0.0, Color32::from_rgb(248, 248, 248));
        }
        if row_resp.clicked() {
            detail_target = Some(order.id.clone());
        }
        painter.text(
            at(30.0, row_top + 24.0),
            Align2::LEFT_CENTER,
            &order_no(order),
            font(17.0),
            Color32::BLACK,
        );
        painter.text(
            at(30.0, row_top + 49.0),
            Align2::LEFT_CENTER,
            &money(order.total),
            font(13.5),
            WIN_MUTED,
        );
        if !redeemed_tab {
            let prize = self.order_winnings(order);
            painter.text(
                at(246.0, center_y),
                Align2::RIGHT_CENTER,
                &money(prize),
                font(16.5),
                WIN_RED,
            );
            let btn = rect_at(310.0, row_top + 18.5, 74.0, 36.0);
            let btn_resp =
                ui.interact(btn, ui.id().with(("winning_redeem", index)), Sense::click());
            painter.rect_filled(
                Rect::from_min_size(btn.min + Vec2::new(0.0, px(1.5)), btn.size()),
                px(6.0),
                Color32::from_rgba_unmultiplied(0, 0, 0, 30),
            );
            painter.rect_filled(
                btn,
                px(6.0),
                if btn_resp.hovered() {
                    Color32::from_rgb(22, 136, 228)
                } else {
                    WIN_BLUE
                },
            );
            painter.text(
                btn.center(),
                Align2::CENTER_CENTER,
                t("赎回"),
                font(15.5),
                Color32::WHITE,
            );
            if btn_resp.clicked() {
                redeem_target = Some(index);
            }
        }
        let line_y = row_top + row_h;
        painter.hline(
            (x0 + px(16.0))..=(x0 + px(384.0)),
            y0 + px(line_y),
            Stroke::new(1.0_f32, WIN_ROW_LINE),
        );
    }
    if rows == 0 {
        painter.text(
            at(200.0, rows_top + 46.0),
            Align2::CENTER_CENTER,
            if redeemed_tab {
                t("没有找到符合条件的订单")
            } else {
                t("当前没有待处理的中奖订单")
            },
            font(13.0),
            WIN_MUTED,
        );
    }
    if let Some(index) = redeem_target {
        if let Some(order) = self.orders.get_mut(index) {
            let timestamp = now_local_timestamp();
            mark_order_redeemed(order, timestamp);
            let label = order_no(order);
            self.toast = Some(crate::tf!("订单 {} 已完成兑奖", label));
        }
    }
    if let Some(id) = detail_target {
        self.winning_detail = Some(id);
    }
}

/// 中奖单子页可选的日期：有中奖订单（未作废）的落单日期，从新到旧；
/// 一笔中奖单都没有时退回今天，保证下拉框始终有可选项。
pub(crate) fn winning_date_options(&self) -> Vec<String> {
    winning_date_list(
        self.counted_orders()
            .filter(|order| self.order_visible_to_self(order)),
        &self.rules,
    )
}

/// 中奖单子详情弹窗：点未兑奖/已兑奖列表的任意一行打开，按参考图显示
/// 中奖号码、日期、订单号、落单号码、四位数与两位数中奖明细、得奖金额、
/// 是否兑奖与兑奖时间。点遮罩或按 Esc 关闭。
pub(crate) fn winning_detail_window(&mut self, ctx: &egui::Context) {
    let Some(id) = self.winning_detail.clone() else {
        return;
    };
    let Some(order) = self.orders.iter().find(|order| order.id == id).cloned() else {
        self.winning_detail = None;
        return;
    };
    let detail = order_winning_detail(&self.rules, &order);
    let ticket_wins: Vec<bool> = order
        .tickets
        .iter()
        .map(|ticket| self.ticket_winnings(ticket) > 0.0)
        .collect();
    let winning_amount = self.order_winnings(&order);

    let screen = ctx.screen_rect();
    let dlg_w = (screen.width() - 78.0).clamp(270.0, 400.0);
    let pad = 17.0_f32;
    let inner_w = dlg_w - pad * 2.0;
    let s = inner_w / 300.0;

    // 落单号码胶囊每行两个（与参考图一致），多出来的自动换行。
    let pill_rows = order.tickets.len().div_ceil(2);
    let pills_h = if pill_rows == 0 {
        0.0_f32
    } else {
        pill_rows as f32 * 28.0 + (pill_rows as f32 - 1.0) * 8.0
    };

    // 设计稿坐标（内容宽 300）逐行排布，先算出总高再决定弹窗高度。
    // 顶部留白比左右略大（参考图标题上方约 33dp）。
    let mut y = 12.0_f32;
    let title_cy = y + 11.0;
    y += 22.0 + 8.0;
    let t1_top = y;
    y += 117.0;
    y += 20.0;
    let date_cy = y + 11.0;
    y += 22.0;
    y += 14.0;
    let no_cy = y + 11.0;
    y += 22.0;
    y += 14.0;
    let tickets_cy = y + 11.0;
    y += 22.0;
    y += 6.0;
    let divider_y = y;
    y += 1.0;
    y += 18.0;
    let pills_top = y;
    y += pills_h;
    y += 20.0;
    let total_cy = y + 11.0;
    y += 22.0;
    y += 14.0;
    let label_cy = y + 11.0;
    y += 22.0;
    y += 10.0;
    let t2_top = y;
    y += 240.0;
    y += 16.0;
    let t3_top = y;
    y += 200.0;
    y += 22.0;
    let prize_cy = y + 11.0;
    y += 22.0;
    y += 14.0;
    let redeemed_cy = y + 11.0;
    y += 22.0;
    y += 14.0;
    let time_cy = y + 11.0;
    y += 22.0;
    let content_h_design = y + 4.0;
    let content_h = content_h_design * s;
    let dlg_h = (content_h + pad * 2.0).min(screen.height() - 36.0);

    // 半透明遮罩：压暗底下的列表并吞掉点击，点空白处关闭弹窗。
    let mut scrim_clicked = false;
    egui::Area::new(egui::Id::new("winning_detail_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(140));
            scrim_clicked = response.clicked();
        });

    egui::Window::new("winning_detail")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        // fixed_size 约束的是 Frame 内的内容区，外边距由 inner_margin 另加，
        // 所以这里传去掉左右内边距后的宽度，弹窗外宽才正好是 dlg_w。
        .fixed_size(Vec2::new(inner_w, (dlg_h - pad * 2.0).max(40.0)))
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Debug)
        .frame(
            egui::Frame::new()
                .fill(Color32::WHITE)
                .corner_radius(6.0)
                .inner_margin(Margin::same(pad as i8))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 4],
                    blur: 18,
                    spread: 0,
                    color: Color32::from_black_alpha(70),
                }),
        )
        .show(ctx, |ui| {
            let inner_h = (dlg_h - pad * 2.0).max(40.0);
            egui::ScrollArea::vertical()
                .max_height(inner_h)
                .auto_shrink([false, false])
                .scroll_bar_visibility(
                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                )
                .show(ui, |ui| {
                    let (canvas, _) =
                        ui.allocate_exact_size(Vec2::new(inner_w, content_h), Sense::hover());
                    let painter = ui.painter().clone();
                    let x0 = canvas.left();
                    let y0 = canvas.top();
                    let at = |x: f32, y: f32| Pos2::new(x0 + x * s, y0 + y * s);

                    // ---- 中奖号码 ------------------------------------
                    paint_detail_line(
                        ui,
                        &painter,
                        at(0.0, title_cy),
                        s,
                        15.0,
                        t("中奖号码:"),
                        "",
                        false,
                    );
                    let mut t1_rows: Vec<(f32, Vec<DetailCell>)> = Vec::new();
                    t1_rows.push((
                        39.0,
                        [t("一标"), t("二标"), t("三标")]
                            .iter()
                            .map(|label| DetailCell::new(*label, Color32::BLACK))
                            .collect(),
                    ));
                    let short: Vec<DetailCell> = detail
                        .four_rows
                        .iter()
                        .map(|row| {
                            let shown = if row.drawn.trim().is_empty() {
                                "null".to_owned()
                            } else {
                                suffix(&row.drawn, 2)
                            };
                            DetailCell::new(shown, WD_RED)
                        })
                        .collect();
                    t1_rows.push((39.0, short));
                    let full: Vec<DetailCell> = detail
                        .four_rows
                        .iter()
                        .map(|row| {
                            let shown = if row.drawn.trim().is_empty() {
                                "null".to_owned()
                            } else {
                                row.drawn.clone()
                            };
                            DetailCell::new(shown, WD_RED)
                        })
                        .collect();
                    t1_rows.push((39.0, full));
                    paint_detail_table(
                        ui,
                        &painter,
                        at(0.0, t1_top),
                        s,
                        15.0,
                        WD_BORDER,
                        &[100.0, 100.0, 100.0],
                        &t1_rows,
                    );

                    // ---- 日期 / 订单号 / 落单号码 --------------------
                    paint_detail_line(
                        ui,
                        &painter,
                        at(0.0, date_cy),
                        s,
                        15.0,
                        &format!("{} ", t("日期:")),
                        order.date.get(..10).unwrap_or(&order.date),
                        false,
                    );
                    paint_detail_line(
                        ui,
                        &painter,
                        at(0.0, no_cy),
                        s,
                        15.0,
                        t("订单号: :"),
                        &order_no(&order),
                        false,
                    );
                    paint_detail_line(
                        ui,
                        &painter,
                        at(0.0, tickets_cy),
                        s,
                        15.0,
                        t("落单号码:"),
                        "",
                        false,
                    );
                    painter.hline(
                        x0..=(x0 + inner_w),
                        y0 + divider_y * s,
                        Stroke::new(1.0_f32, WD_DIVIDER),
                    );
                    for (index, ticket) in order.tickets.iter().enumerate() {
                        let row = index / 2;
                        let col = index % 2;
                        let pill_x = 10.0 + col as f32 * 119.0;
                        let pill_y = pills_top + row as f32 * 36.0;
                        let pill = Rect::from_min_size(
                            at(pill_x, pill_y),
                            Vec2::new(100.0 * s, 28.0 * s),
                        );
                        if ticket_wins.get(index).copied().unwrap_or(false) {
                            painter.rect_filled(pill, 2.0 * s, WD_PINK);
                        }
                        let text = format!("*{}*|{}", ticket.number, ticket.quantity);
                        let font = FontId::proportional(15.0 * s);
                        let galley =
                            ui.fonts(|f| f.layout_no_wrap(text, font, WD_PURPLE));
                        let pos = Pos2::new(
                            pill.center().x - galley.size().x * 0.5,
                            pill.center().y - galley.size().y * 0.5,
                        );
                        painter.galley(pos, galley.clone(), WD_PURPLE);
                        painter.galley(pos + Vec2::new(0.6 * s, 0.0), galley, WD_PURPLE);
                    }
                    paint_detail_line(
                        ui,
                        &painter,
                        at(0.0, total_cy),
                        s,
                        15.0,
                        &format!("{}  ", t("合计:")),
                        &detail_number(order.total),
                        false,
                    );
                    paint_detail_line(
                        ui,
                        &painter,
                        at(0.0, label_cy),
                        s,
                        15.0,
                        t("落款金额:"),
                        "",
                        false,
                    );

                    // ---- 中奖情况（4 位数逐级） ----------------------
                    let mut t2_rows: Vec<(f32, Vec<DetailCell>)> = Vec::new();
                    t2_rows.push((
                        40.0,
                        vec![DetailCell::new(t("中奖情况"), Color32::BLACK)
                            .span(5)
                            .bg(WD_PEACH)],
                    ));
                    t2_rows.push((
                        40.0,
                        [t("号码"), t("中4位"), t("中3位"), t("中2位"), t("中1位")]
                            .iter()
                            .map(|label| DetailCell::new(*label, Color32::BLACK))
                            .collect(),
                    ));
                    for row in &detail.four_rows {
                        let shown = if row.drawn.trim().is_empty() {
                            "null".to_owned()
                        } else {
                            row.drawn.clone()
                        };
                        let mut cells = vec![DetailCell::new(shown, WD_RED)];
                        // levels 下标 0..3 对应中1位..中4位，表格从左到右是中4位..中1位。
                        for level in row.levels.iter().rev() {
                            match level {
                                Some((qty, amount)) => cells.push(DetailCell::new(
                                    format!("{qty}|{}", num(*amount)),
                                    Color32::BLACK,
                                )),
                                None => cells.push(DetailCell::new("", Color32::BLACK)),
                            }
                        }
                        t2_rows.push((40.0, cells));
                    }
                    t2_rows.push((
                        40.0,
                        vec![
                            DetailCell::new(t("中奖金额合计"), Color32::BLACK)
                                .span(4)
                                .bg(WD_GREEN),
                            DetailCell::new(num(detail.four_total), Color32::BLACK)
                                .bg(WD_GREEN),
                        ],
                    ));
                    paint_detail_table(
                        ui,
                        &painter,
                        at(0.0, t2_top),
                        s,
                        15.0,
                        WD_BORDER,
                        &[60.0, 60.0, 60.0, 60.0, 60.0],
                        &t2_rows,
                    );

                    // ---- 2位数中奖情况 ------------------------------
                    let mut t3_rows: Vec<(f32, Vec<DetailCell>)> = Vec::new();
                    t3_rows.push((
                        40.0,
                        vec![
                            DetailCell::new(t("2位数中奖情况"), Color32::BLACK),
                            DetailCell::new(t("中奖节数"), Color32::BLACK),
                            DetailCell::new(t("得奖金额"), Color32::BLACK),
                        ],
                    ));
                    for (place, row) in detail.two_rows.iter().enumerate() {
                        let label = [t("一标"), t("二标"), t("三标")][place];
                        t3_rows.push((
                            40.0,
                            vec![
                                DetailCell::new(label, Color32::BLACK),
                                DetailCell::new(row.quantity.to_string(), Color32::BLACK),
                                DetailCell::new(num(row.amount), Color32::BLACK),
                            ],
                        ));
                    }
                    t3_rows.push((
                        40.0,
                        vec![
                            DetailCell::new(t("合计"), Color32::BLACK).span(2).bg(WD_GREEN),
                            DetailCell::new(num(detail.two_total), Color32::BLACK)
                                .bg(WD_GREEN),
                        ],
                    ));
                    paint_detail_table(
                        ui,
                        &painter,
                        at(0.0, t3_top),
                        s,
                        15.0,
                        WD_BORDER,
                        &[128.0, 85.0, 87.0],
                        &t3_rows,
                    );

                    // ---- 得奖金额 / 是否兑奖 / 兑奖时间 --------------
                    paint_detail_line(
                        ui,
                        &painter,
                        at(0.0, prize_cy),
                        s,
                        15.0,
                        &format!("{} ", t("得奖金额:")),
                        &format!("${}", num(winning_amount)),
                        true,
                    );
                    let redeemed_text = if order.redeemed {
                        t("已兑奖")
                    } else {
                        t("未兑奖")
                    };
                    paint_detail_line(
                        ui,
                        &painter,
                        at(0.0, redeemed_cy),
                        s,
                        15.0,
                        &format!("{} ", t("是否兑奖:")),
                        redeemed_text,
                        true,
                    );
                    paint_detail_line(
                        ui,
                        &painter,
                        at(0.0, time_cy),
                        s,
                        15.0,
                        &format!("{} ", t("兑奖时间:")),
                        &order.redeemed_at,
                        true,
                    );
                });
        });

    if scrim_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        self.winning_detail = None;
    }
}
}
