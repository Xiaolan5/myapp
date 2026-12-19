// 页面模块：monthly（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
/// 月度总结: hand-painted so the year picker, the summary card with its two
/// bars, the 12-month ledger and the yearly P/L block keep the exact
/// proportions of the reference screenshot at any window width.
pub(crate) fn monthly_summary_page(&mut self, ui: &mut egui::Ui) {
    let w = ui.available_width().min(498.0);
    let s = w / 498.0;
    let px = |v: f32| v * s;
    let (whole, _) = ui.allocate_exact_size(Vec2::new(w, px(844.0)), Sense::hover());
    let painter = ui.painter().clone();
    let x0 = whole.left();
    let y0 = whole.top();
    let at = |x: f32, y: f32| Pos2::new(x0 + px(x), y0 + px(y));
    let rect_at = |x: f32, y: f32, ww: f32, hh: f32| {
        Rect::from_min_size(at(x, y), Vec2::new(px(ww), px(hh)))
    };
    let font = |size: f32| FontId::proportional(size * s);
    let line = |y: f32, text: &str, size: f32, color: Color32, right: bool| {
        painter.text(
            if right { at(444.0, y) } else { at(193.0, y) },
            if right {
                Align2::RIGHT_CENTER
            } else {
                Align2::LEFT_CENTER
            },
            text,
            font(size),
            color,
        );
    };

    let years = self.monthly_year_options();
    let months: Vec<String> = MONTH_NAMES.iter().map(|m| (*m).to_owned()).collect();
    let scopes = self.monthly_scope_options();
    monthly_select(
        ui,
        "year",
        rect_at(20.0, 8.0, 228.0, 46.0),
        &mut self.monthly_year,
        &years,
        s,
    );

    // ── main card ─────────────────────────────────────────────────────
    painter.rect_filled(rect_at(40.0, 66.0, 421.0, 390.0), px(16.0), CARD_GREY);
    painter.text(
        at(250.5, 96.0),
        Align2::CENTER_CENTER,
        t("月度总结"),
        font(17.0),
        INK,
    );
    monthly_select(
        ui,
        "month",
        rect_at(57.0, 127.0, 185.0, 42.0),
        &mut self.monthly_month,
        &months,
        s,
    );
    monthly_select(
        ui,
        "scope",
        rect_at(254.0, 127.0, 186.0, 42.0),
        &mut self.monthly_scope,
        &scopes,
        s,
    );

    let year = self.monthly_year.clone();
    let scope = self.monthly_scope.clone();
    let month = month_index(&self.monthly_month);
    let stats = self.monthly_totals(&year, month, &scope);
    let mut year_stats = MonthlyTotals::default();
    for m in 1..=12 {
        year_stats.add(self.monthly_totals(&year, m, &scope));
    }

    // Two bars: green = sales, red = total expense, on the same scale.
    let bar_bottom = y0 + px(434.0);
    let bar_max = px(185.0);
    let denom = stats.sales.max(stats.expense()).max(1.0) as f32;
    // A real month can have a tiny sales figure next to a huge payout; keep
    // a sliver visible so the bar never looks like a rendering artefact.
    let min_bar = px(14.0);
    let green_h = (bar_max * (stats.sales.max(0.0) as f32) / denom)
        .max(if stats.sales > 0.005 { min_bar } else { 0.0 });
    let red_h = (bar_max * (stats.expense().max(0.0) as f32) / denom)
        .max(if stats.expense() > 0.005 { min_bar } else { 0.0 });
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(x0 + px(67.0), bar_bottom - green_h),
            Vec2::new(px(36.0), green_h),
        ),
        px(18.0),
        MONTH_GREEN,
    );
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(x0 + px(126.0), bar_bottom - red_h),
            Vec2::new(px(36.0), red_h),
        ),
        px(18.0),
        ENTRY_ORDER_RED,
    );

    line(242.0, t("月销售额总结"), 15.0, INK, false);
    line(242.0, &balboa(stats.sales), 15.0, MONTH_GREEN, true);
    line(290.0, t("总支出"), 15.0, INK, false);
    line(290.0, &balboa(stats.expense()), 15.0, ENTRY_ORDER_RED, true);
    line(313.0, t("- 客户赢"), 12.5, MUTED, false);
    line(313.0, &balboa(stats.winnings), 13.0, INK, true);
    line(337.0, t("- 销售员佣金"), 12.5, MUTED, false);
    line(337.0, &balboa(stats.commission), 13.0, INK, true);
    painter.line_segment(
        [at(193.0, 379.0), at(444.0, 379.0)],
        Stroke::new(1.0_f32 * s, Color32::from_rgb(214, 214, 214)),
    );
    line(420.0, t("余额"), 15.0, INK, false);
    paint_month_bold(
        &painter,
        at(444.0, 420.0),
        Align2::RIGHT_CENTER,
        &balboa(stats.balance()),
        15.0 * s,
        INK,
    );

    // ── 12-month ledger ───────────────────────────────────────────────
    painter.rect_filled(rect_at(37.0, 486.0, 154.0, 334.0), px(16.0), CARD_GREY);
    for (index, name) in MONTH_NAMES.iter().enumerate() {
        let y = 486.0 + 34.0 + index as f32 * 26.0;
        let balance = self.monthly_totals(&year, index + 1, &scope).balance();
        let tone = if balance > 0.005 {
            MONTH_GREEN
        } else if balance < -0.005 {
            ENTRY_ORDER_RED
        } else {
            MUTED
        };
        painter.text(at(45.0, y), Align2::LEFT_CENTER, t(*name), font(14.0), INK);
        painter.text(
            at(183.0, y),
            Align2::RIGHT_CENTER,
            monthly_figure(balance),
            font(14.0),
            tone,
        );
    }

    // ── yearly P/L block ──────────────────────────────────────────────
    painter.rect_filled(rect_at(213.0, 486.0, 248.0, 348.0), px(16.0), CARD_GREY);
    let title_font = font(16.0);
    let g1 = ui.fonts(|f| f.layout_no_wrap(t("总金额").to_owned(), title_font.clone(), INK));
    let g2 = ui.fonts(|f| f.layout_no_wrap(t(" 输赢").to_owned(), title_font, MUTED));
    let w1 = g1.size().x;
    let h1 = g1.size().y;
    let start_x = x0 + px(337.0) - (w1 + g2.size().x) * 0.5;
    let title_y = y0 + px(527.0);
    painter.galley(Pos2::new(start_x, title_y - h1 * 0.5), g1, INK);
    painter.galley(Pos2::new(start_x + w1, title_y - h1 * 0.5), g2, MUTED);
    paint_month_bold(
        &painter,
        at(337.0, 585.0),
        Align2::CENTER_CENTER,
        &balboa(year_stats.balance()),
        34.0 * s,
        INK,
    );
    paint_month_arrow(&painter, at(245.5, 650.5), px(24.5), true, MONTH_GREEN);
    painter.text(at(293.0, 638.0), Align2::LEFT_CENTER, t("月销售额总结"), font(14.0), INK);
    painter.text(
        at(293.0, 663.0),
        Align2::LEFT_CENTER,
        balboa(year_stats.sales),
        font(16.0),
        MONTH_GREEN,
    );
    paint_month_arrow(&painter, at(245.5, 710.5), px(24.5), false, ENTRY_ORDER_RED);
    painter.text(at(293.0, 698.0), Align2::LEFT_CENTER, t("总支出"), font(14.0), INK);
    painter.text(
        at(293.0, 723.0),
        Align2::LEFT_CENTER,
        balboa(year_stats.expense()),
        font(16.0),
        ENTRY_ORDER_RED,
    );
}

pub(crate) fn monthly_year_options(&self) -> Vec<String> {
    let mut years: Vec<String> = self
        .orders
        .iter()
        .map(|order| order.date.chars().take(4).collect::<String>())
        .filter(|year| year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()))
        .collect();
    if !years.iter().any(|year| year == &self.monthly_year) {
        years.push(self.monthly_year.clone());
    }
    years.sort();
    years.dedup();
    years.reverse();
    years
}

pub(crate) fn monthly_scope_options(&self) -> Vec<String> {
    let mut options = vec!["团体汇总".to_owned()];
    for store in &self.stores {
        if !options.iter().any(|existing| existing == &store.name) {
            options.push(store.name.clone());
        }
    }
    for seller in self.summary_roster() {
        if !options.iter().any(|existing| existing == &seller.name) {
            options.push(seller.name);
        }
    }
    options
}

pub(crate) fn monthly_scope_matches(&self, order: &Order, scope: &str) -> bool {
    if scope == "团体汇总" {
        return true;
    }
    let roster = self.summary_roster();
    if self.stores.iter().any(|store| store.name == scope)
        || roster.iter().any(|seller| seller.store == scope)
    {
        return roster
            .iter()
            .any(|seller| seller.name == order.seller && seller.store == scope);
    }
    order.seller == scope
}

pub(crate) fn monthly_totals(&self, year: &str, month: usize, scope: &str) -> MonthlyTotals {
    let prefix = month_prefix(year, month);
    let mut totals = MonthlyTotals::default();
    for order in self.counted_orders() {
        if !order.date.starts_with(&prefix) || !self.monthly_scope_matches(order, scope) {
            continue;
        }
        totals.sales += order.total;
        totals.commission += order.commission;
        totals.winnings += self.order_winnings(order);
    }
    totals
}
}
