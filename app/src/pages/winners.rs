// 页面模块：winners（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
/// 中奖信息录入（当前期编辑）：购买限制 / 锁单设置 / 更新开奖号码 / 中奖明细。
pub(crate) fn winners_editor(&mut self, ui: &mut egui::Ui) {
    // 开奖号码只能在锁单之后更新：当前时间早于锁单时刻（或未设锁单）时
    // 禁止保存，避免号码在可落单期间被改动。
    let now_secs = self.now_seconds();
    let lock_reached = order_lock_reason(&self.rules, now_secs).is_some();
    let period_label = current_period_label(&self.rules);

    // ---- 购买限制：2 位数 / 4 位数，与规则设置页共用同一份 rules --------
    let limit_two_id = egui::Id::new("winners_limit_two");
    let limit_four_id = egui::Id::new("winners_limit_four");
    let limit_source_id = egui::Id::new("winners_limit_source");
    let saved_limits = format!("{}|{}", self.rules.limit_two, self.rules.limit_four);
    let limit_source: String = ui.data(|d| d.get_temp(limit_source_id)).unwrap_or_default();
    if limit_source != saved_limits {
        // 规则设置页或云同步改了限购值后，输入框跟着刷新。
        ui.data_mut(|d| {
            d.insert_temp(limit_two_id, self.rules.limit_two.to_string());
            d.insert_temp(limit_four_id, self.rules.limit_four.to_string());
            d.insert_temp(limit_source_id, saved_limits);
        });
    }
    let mut limit_two_text: String = ui
        .data(|d| d.get_temp(limit_two_id))
        .unwrap_or_else(|| self.rules.limit_two.to_string());
    let mut limit_four_text: String = ui
        .data(|d| d.get_temp(limit_four_id))
        .unwrap_or_else(|| self.rules.limit_four.to_string());
    let mut limit_message: Option<String> = None;
    ui.add_space(16.0);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(8.0)
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            section_heading(ui, t("购买限制"), t("单笔订单的张数上限"));
            ui.add_space(12.0);
            ui.columns(2, |columns| {
                for (index, column) in columns.iter_mut().enumerate() {
                    let (label, id, text) = if index == 0 {
                        (t("2 位数限购（张）"), limit_two_id, &mut limit_two_text)
                    } else {
                        (t("4 位数限购（张）"), limit_four_id, &mut limit_four_text)
                    };
                    field_label(column, label);
                    column.add_space(4.0);
                    let width = column.available_width();
                    soft_text_field_styled(
                        column,
                        id,
                        text,
                        "",
                        false,
                        FieldStyle::new()
                            .width(width)
                            .height(40.0)
                            .mono_size(18.0)
                            .numeric(),
                    );
                }
            });
            ui.add_space(12.0);
            if ui
                .add_sized(
                    [ui.available_width(), 38.0],
                    egui::Button::new(
                        RichText::new(t("保存购买限制"))
                            .size(13.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(TEAL)
                    .corner_radius(7.0),
                )
                .clicked()
            {
                match (
                    limit_two_text.trim().parse::<u32>().ok(),
                    limit_four_text.trim().parse::<u32>().ok(),
                ) {
                    (Some(two), Some(four)) if two > 0 && four > 0 && two <= 1_000_000 && four <= 1_000_000 => {
                        self.rules.limit_two = two;
                        self.rules.limit_four = four;
                        limit_message = Some(crate::tf!(
                            "购买限制已保存：2 位数 {two} 张 / 4 位数 {four} 张",
                            two,
                            four
                        ));
                        sync_ime_host("");
                    }
                    _ => limit_message = Some(t("两项都需为大于 0 的整数").to_owned()),
                }
            }
        });
    ui.data_mut(|d| {
        d.insert_temp(limit_two_id, limit_two_text);
        d.insert_temp(limit_four_id, limit_four_text);
    });
    if let Some(message) = limit_message {
        self.toast = Some(message);
    }

    // ---- 锁单时间与锁定号码 --------------------------------------------
    let saved_lock = self.rules.order_lock_at.clone();
    let lock_source_id = egui::Id::new("winners_lock_source");
    let lock_date_id = egui::Id::new("winners_lock_date");
    let lock_time_id = egui::Id::new("winners_lock_time");
    let locked_input_id = egui::Id::new("winners_locked_input");
    let picker_id = egui::Id::new("winners_lock_picker");
    let mut lock_date: String = ui.data(|d| d.get_temp(lock_date_id)).unwrap_or_default();
    let mut lock_time: String = ui.data(|d| d.get_temp(lock_time_id)).unwrap_or_default();
    let mut locked_input: String = ui.data(|d| d.get_temp(locked_input_id)).unwrap_or_default();
    let lock_source: String = ui.data(|d| d.get_temp(lock_source_id)).unwrap_or_default();
    let mut picker: LockPickerState = ui
        .data(|d| d.get_temp(picker_id))
        .unwrap_or_else(|| {
            // Dev-only: `--lock-picker date|time` opens the dialog on launch
            // so the screenshot harness can capture it.
            let mut state = LockPickerState::default();
            let args: Vec<String> = std::env::args().collect();
            if let Some(kind) = args
                .windows(2)
                .find(|pair| pair[0] == "--lock-picker")
                .map(|pair| pair[1].as_str())
            {
                state.open = match kind {
                    "date" => 1,
                    "time" => 2,
                    _ => 0,
                };
            }
            state
        });
    if lock_source != saved_lock {
        // 云同步下发新锁单时间 / 解除锁单后，输入框跟着刷新。
        let (date, time) = saved_lock.split_once(' ').unwrap_or((saved_lock.as_str(), ""));
        lock_date = date.to_owned();
        lock_time = time.to_owned();
        ui.data_mut(|d| d.insert_temp(lock_source_id, saved_lock.clone()));
    }
    let mut lock_action_clicked: Option<LockAction> = None;
    let mut next_locked: Vec<String> = self.rules.locked_numbers.clone();
    let mut lock_message: Option<String> = None;
    let now = self.now_seconds();
    let locked_now = order_lock_reason(&self.rules, now).is_some();
    ui.add_space(16.0);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(8.0)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            // 标题行右上角显示当前期数（小号字），不再单占一块。
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t("锁单设置"))
                        .size(14.0)
                        .strong()
                        .color(INK),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(&period_label)
                            .size(11.5)
                            .strong()
                            .color(BLUE),
                    );
                });
            });
            ui.add_space(10.0);
            let status = if let Some(reason) = order_lock_reason(&self.rules, now) {
                crate::tf!("● {reason}，不能落单", reason)
            } else if let Some(deadline) = parse_lock_datetime(&self.rules.order_lock_at) {
                let remain = (deadline - now).max(0);
                crate::tf!(
                    "○ 将于 {} 锁单（剩余 {}:{}:{}）",
                    self.rules.order_lock_at,
                    format!("{:02}", remain / 3_600),
                    format!("{:02}", (remain % 3_600) / 60),
                    format!("{:02}", remain % 60)
                )
            } else {
                t("○ 未设置锁单时间").to_owned()
            };
            ui.label(
                RichText::new(status)
                    .size(11.5)
                    .color(if locked_now { CORAL } else { MUTED }),
            );
            ui.add_space(10.0);
            field_label(ui, t("锁单时间（本地时间）"));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let half = ((ui.available_width() - 10.0) * 0.5).max(1.0);
                if lock_picker_field(ui, &lock_date, t("选择日期"), half, 38.0) {
                    let fallback = local_date_string();
                    let source = if parse_lock_datetime(&format!("{fallback} 00:00")).is_some() {
                        if lock_date.is_empty() { fallback.as_str() } else { lock_date.as_str() }
                    } else {
                        fallback.as_str()
                    };
                    let (year, month, day) = parse_lock_datetime(&format!("{source} 00:00"))
                        .map(|secs| civil_from_days(secs.div_euclid(86_400)))
                        .unwrap_or_else(|| civil_from_days(now_local_seconds().div_euclid(86_400)));
                    picker.view_year = year;
                    picker.view_month = month;
                    picker.sel_year = year;
                    picker.sel_month = month;
                    picker.sel_day = day;
                    picker.open = 1;
                }
                if lock_picker_field(ui, &lock_time, t("选择时间"), half, 38.0) {
                    let (hour, minute, second) =
                        if parse_lock_datetime(&format!("2000-01-01 {lock_time}")).is_some() {
                            let secs = parse_lock_datetime(&format!("2000-01-01 {lock_time}"))
                                .unwrap_or(0);
                            (
                                (secs.rem_euclid(86_400) / 3_600) as u32,
                                (secs.rem_euclid(3_600) / 60) as u32,
                                (secs.rem_euclid(60)) as u32,
                            )
                        } else {
                            (15, 0, 0)
                        };
                    picker.hour = hour;
                    picker.minute = minute;
                    picker.second = second;
                    picker.dial_segment = 0;
                    picker.open = 2;
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t("保存锁单时间")).clicked() {
                    let candidate = format!("{lock_date} {lock_time}");
                    if parse_lock_datetime(&candidate).is_some() {
                        lock_action_clicked = Some(LockAction::Save(candidate));
                    } else {
                        lock_message = Some(t("请先选择锁单日期和时间").to_owned());
                    }
                }
                if ui.button(t("解除锁单")).clicked() {
                    lock_action_clicked = Some(LockAction::Unlock);
                }
            });
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(10.0);
            field_label(ui, t("锁定特别号码（2 位 / 4 位，逗号分隔）"));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let field_width = (ui.available_width() - 66.0).max(1.0);
                soft_text_field_styled(
                    ui,
                    locked_input_id,
                    &mut locked_input,
                    t("如 12,88,3456"),
                    false,
                    FieldStyle::new()
                        .width(field_width)
                        .height(38.0)
                        .mono_size(14.0)
                        .numeric(),
                );
                if ui.button(t("锁定")).clicked() {
                    let parsed = parse_locked_numbers(&locked_input);
                    if parsed.is_empty() {
                        lock_message = Some(t("请输入 2 位或 4 位数字号码").to_owned());
                    } else {
                        let mut added = 0;
                        for number in parsed {
                            if !next_locked.contains(&number) {
                                next_locked.push(number);
                                added += 1;
                            }
                        }
                        locked_input.clear();
                        // 手机输入法的隐藏 EditText 仍是旧号码：不同步清空，
                        // 下次输入时它会把「旧号码 + 新号码」整串快照送回来。
                        sync_ime_host("");
                        lock_message = Some(crate::tf!("已锁定 {added} 个号码", added));
                    }
                }
            });
            if !next_locked.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for number in next_locked.clone() {
                        Frame::new()
                            .fill(CORAL_SOFT)
                            .corner_radius(5.0)
                            .inner_margin(Margin::symmetric(7, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(&number)
                                            .size(12.0)
                                            .monospace()
                                            .strong()
                                            .color(CORAL),
                                    );
                                    if ui.small_button("×").clicked() {
                                        next_locked.retain(|item| item != &number);
                                    }
                                });
                            });
                    }
                });
                ui.label(RichText::new(t("锁定的号码不能加入订单")).size(10.5).color(MUTED));
            }
        });
    if let Some((kind, value)) = draw_lock_picker(ui.ctx(), &mut picker) {
        if kind == 1 {
            lock_date = value.clone();
            lock_message = Some(crate::tf!("锁单日期已选为 {value}", value));
        } else {
            lock_time = value.clone();
            lock_message = Some(crate::tf!("锁单时间已选为 {value}", value));
        }
    }
    ui.data_mut(|data| {
        data.insert_temp(lock_date_id, lock_date);
        data.insert_temp(lock_time_id, lock_time);
        data.insert_temp(locked_input_id, locked_input);
        data.insert_temp(picker_id, picker);
    });
    // 锁单两操作点击后不立即生效，交给确认弹窗处理（见 lock_confirm_window）。
    if lock_action_clicked.is_some() {
        self.lock_confirm = lock_action_clicked;
    }
    self.rules.locked_numbers = next_locked;
    if let Some(message) = lock_message {
        self.toast = Some(message);
    }

    // ---- 更新开奖号码：锁单后才能保存，右上角显示当前期数 --------------
    // Only reading the saved numbers here. The editable fields below write
    // into a draft buffer, because a plain local `String` gets rebuilt from
    // `self.rules` on every frame — any keystroke landed in that throwaway
    // copy and disappeared before the next repaint.
    let display_first = self.rules.drawn_first.clone();
    let display_second = self.rules.drawn_second.clone();
    let display_third = self.rules.drawn_third.clone();
    let draft_id = egui::Id::new("winners_drawn_draft");
    let draft_source_id = egui::Id::new("winners_drawn_source");
    let saved_source = format!("{display_first}|{display_second}|{display_third}");
    let mut draft: [String; 3] = ui.data(|d| {
        let source: Option<String> = d.get_temp(draft_source_id);
        let stored: Option<[String; 3]> = d.get_temp(draft_id);
        match (source, stored) {
            (Some(source), Some(stored)) if source == saved_source => stored,
            _ => [
                display_first.clone(),
                display_second.clone(),
                display_third.clone(),
            ],
        }
    });
    let mut pending_save: Option<[String; 3]> = None;
    let mut save_message: Option<String> = None;
    ui.add_space(16.0);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(8.0)
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t("更新开奖号码"))
                        .size(14.0)
                        .strong()
                        .color(INK),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(&period_label)
                            .size(12.5)
                            .strong()
                            .color(BLUE),
                    );
                });
            });
            ui.add_space(14.0);
            ui.columns(3, |columns| {
                for (index, (column, (label, id))) in columns
                    .iter_mut()
                    .zip([
                        (t("一标"), "drawn_first"),
                        (t("二标"), "drawn_second"),
                        (t("三标"), "drawn_third"),
                    ])
                    .enumerate()
                {
                    field_label(column, label);
                    column.add_space(4.0);
                    let width = column.available_width();
                    soft_text_field_styled(
                        column,
                        egui::Id::new(id),
                        &mut draft[index],
                        "",
                        false,
                        FieldStyle::new()
                            .width(width)
                            .height(40.0)
                            .mono_size(18.0)
                            .numeric(),
                    );
                }
            });
            ui.add_space(16.0);
            // 锁单后才能更新开奖号码：未锁单时输入框与保存都禁用。
            if !lock_reached {
                ui.label(
                    RichText::new(t("锁单之后才能更新开奖号码"))
                        .size(11.5)
                        .color(CORAL),
                );
                ui.add_space(6.0);
            }
            let save_ready = lock_reached;
            if ui
                .add_sized(
                    [ui.available_width(), 38.0],
                    egui::Button::new(
                        RichText::new(t("保存开奖号码"))
                            .size(13.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(if save_ready {
                        TEAL
                    } else {
                        Color32::from_rgb(176, 186, 199)
                    })
                    .corner_radius(7.0),
                )
                .clicked()
                && lock_reached
            {
                let valid_len = draft.iter().all(|value| value.chars().count() == 4);
                let all_digits = draft
                    .iter()
                    .all(|value| value.chars().all(|char| char.is_ascii_digit()));
                if valid_len && all_digits {
                    pending_save = Some(draft.clone());
                } else {
                    save_message = Some(t("三组开奖号码需各为 4 位数字").to_owned());
                }
            }
        });
    // Keep whatever is in the fields for the next frame; only the confirm
    // dialog promotes the draft into the saved rules.
    ui.data_mut(|d| {
        d.insert_temp(draft_source_id, saved_source);
        d.insert_temp(draft_id, draft);
    });
    if let Some(values) = pending_save {
        self.draw_save_confirm = Some(values);
    }
    if let Some(message) = save_message {
        self.toast = Some(message);
    }

    ui.add_space(16.0);
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(8.0)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            section_heading(ui, t("中奖明细"), t("按当前订单实时计算"));
            ui.add_space(10.0);
            let mut found = false;
            for order in self.counted_orders() {
                for ticket in &order.tickets {
                    let winnings = self.ticket_winnings(ticket);
                    if winnings <= 0.0 {
                        continue;
                    }
                    found = true;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&ticket.number)
                                .size(14.0)
                                .monospace()
                                .strong()
                                .color(INK),
                        );
                        ui.label(RichText::new(ticket.kind.label()).size(10.5).color(MUTED));
                        ui.label(
                            RichText::new(format!("{} ×{}", order.id, ticket.quantity))
                                .size(10.5)
                                .color(MUTED),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(money(winnings))
                                    .size(12.0)
                                    .strong()
                                    .color(TEAL),
                            );
                        });
                    });
                    ui.separator();
                }
            }
            if !found {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(t("当前号码没有产生中奖")).color(MUTED));
                });
                ui.add_space(28.0);
            }
        });
    ui.add_space(20.0);
}

/// 中奖信息录入页容器：顶部两个 tab（铅笔=当前录入、列表=往期记录），
/// 默认落在当前录入页，直接输入中奖号码；保存后才切到往期列表。
pub(crate) fn winners_page(&mut self, ui: &mut egui::Ui) {
    // ── tab 切换（居中两个图标，选中项下方蓝色下划线）────────────────
    let tab_w = 120.0_f32;
    let tab_h = 44.0_f32;
    let total = tab_w * 2.0;
    let start_x = ui.max_rect().left() + (ui.available_width() - total) * 0.5;
    let top = ui.cursor().top() + 8.0;
    let editor_rect = Rect::from_min_size(Pos2::new(start_x, top), Vec2::new(tab_w, tab_h));
    let history_rect = Rect::from_min_size(
        Pos2::new(start_x + tab_w, top),
        Vec2::new(tab_w, tab_h),
    );
    let editor_hover = ui.interact(editor_rect, ui.id().with("win_tab_editor"), Sense::click());
    let history_hover = ui.interact(history_rect, ui.id().with("win_tab_history"), Sense::click());
    if editor_hover.clicked() {
        self.winners_history_tab = false;
    }
    if history_hover.clicked() {
        self.winners_history_tab = true;
    }
    let painter = ui.painter();
    let (active_rect, _) = if self.winners_history_tab {
        (history_rect, editor_rect)
    } else {
        (editor_rect, history_rect)
    };
    // 选中 tab 下方蓝色下划线
    painter.line_segment(
        [
            Pos2::new(active_rect.left(), active_rect.bottom() - 2.0),
            Pos2::new(active_rect.right(), active_rect.bottom() - 2.0),
        ],
        Stroke::new(3.0_f32, BLUE),
    );
    // 铅笔 / 列表图标：直接用线条绘制，避免手机字体缺字形显示成方框。
    let icon_color = |active: bool| if active { INK } else { MUTED };
    let pencil = editor_rect.center();
    let pc = icon_color(!self.winners_history_tab);
    // 铅笔：一条粗斜线作笔身 + 短横线作笔尖
    painter.line_segment(
        [
            Pos2::new(pencil.x - 8.0, pencil.y + 8.0),
            Pos2::new(pencil.x + 6.0, pencil.y - 6.0),
        ],
        Stroke::new(3.0_f32, pc),
    );
    painter.line_segment(
        [
            Pos2::new(pencil.x - 9.0, pencil.y + 10.0),
            Pos2::new(pencil.x - 6.0, pencil.y + 7.0),
        ],
        Stroke::new(2.0_f32, pc),
    );
    let list = history_rect.center();
    let lc = icon_color(self.winners_history_tab);
    for row in -1..=1 {
        let y = list.y + row as f32 * 5.0;
        painter.line_segment(
            [Pos2::new(list.x - 9.0, y), Pos2::new(list.x + 9.0, y)],
            Stroke::new(2.0_f32, lc),
        );
    }
    ui.allocate_space(Vec2::new(ui.available_width(), tab_h + 16.0));

    if self.winners_history_tab {
        self.winners_history_list(ui);
    } else {
        self.winners_editor(ui);
    }
}

/// 往期开奖记录列表：每张卡片显示期号 + 开奖时间 + 「查看」按钮。
pub(crate) fn winners_history_list(&mut self, ui: &mut egui::Ui) {
    if self.draws.is_empty() {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(t("暂无往期开奖记录")).size(14.0).color(MUTED));
            ui.add_space(8.0);
            ui.label(
                RichText::new(t("在左侧铅笔页保存开奖号码后会自动归档"))
                    .size(11.0)
                    .color(MUTED),
            );
        });
        return;
    }
    // 往期开奖长期积累后会到几百条：超过阈值时只绘制视口内的卡片，
    // 小列表仍走原来的整表布局，观感与截图不变。
    const VIRTUAL_DRAW_THRESHOLD: usize = 40;
    const DRAW_ROW_H: f32 = 106.0;
    let mut opened: Option<String> = None;
    if self.draws.len() > VIRTUAL_DRAW_THRESHOLD {
        let max_h = (ui.available_height() - 8.0).max(240.0);
        egui::ScrollArea::vertical()
            .id_salt("winners_history_scroll")
            .max_height(max_h)
            .auto_shrink([false, false])
            .show_rows(ui, DRAW_ROW_H, self.draws.len(), |ui, range| {
                for index in range {
                    draw_history_card(ui, &self.draws[index], &mut opened);
                }
            });
    } else {
        egui::ScrollArea::vertical()
            .id_salt("winners_history_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for draw in &self.draws {
                    draw_history_card(ui, draw, &mut opened);
                }
            });
    }
    if let Some(id) = opened {
        self.winners_detail = Some(id);
    }
}
}

/// 往期开奖记录单张卡片：期号 + 开奖时间 + 「查看」按钮。
fn draw_history_card(ui: &mut egui::Ui, draw: &DrawRecord, opened: &mut Option<String>) {
    let card_h = 96.0_f32;
    let gap = 10.0_f32;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), card_h),
        Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, SURFACE);
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0_f32, INK),
        egui::StrokeKind::Outside,
    );
    let left = rect.left() + 14.0;
    painter.text(
        Pos2::new(left, rect.top() + 30.0),
        Align2::LEFT_CENTER,
        draw.period_label(),
        FontId::proportional(19.0),
        INK,
    );
    painter.text(
        Pos2::new(left, rect.top() + 62.0),
        Align2::LEFT_CENTER,
        crate::tf!("开奖时间：{}", draw.draw_date),
        FontId::proportional(14.0),
        INK,
    );
    let btn = Rect::from_min_size(
        Pos2::new(rect.right() - 88.0, rect.center().y - 19.0),
        Vec2::new(72.0, 38.0),
    );
    let br = ui.interact(btn, ui.id().with(("view", &draw.id)), Sense::click());
    painter.rect_filled(btn, 4.0, BLUE);
    painter.text(
        btn.center(),
        Align2::CENTER_CENTER,
        t("查看"),
        FontId::proportional(15.0),
        Color32::WHITE,
    );
    if br.clicked() {
        *opened = Some(draw.id.clone());
    }
    ui.add_space(gap);
}
