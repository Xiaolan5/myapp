// 页面模块：winners（自 lib.rs 的 impl App 拆出）。
use crate::*;

const WIN_BLUE: Color32 = Color32::from_rgb(74, 155, 245);
const WIN_HEADER: Color32 = Color32::from_rgb(172, 212, 241);
const WIN_FIELD_LINE: Color32 = Color32::from_rgb(160, 160, 160);
const WIN_TABLE_LINE: Color32 = Color32::from_rgb(150, 150, 150);

impl App {
    /// 把当前 rules 快照归档为指定开奖日期的一期往期记录，并写入本地/同步队列。
    fn archive_current_draw(&mut self, draw_date: String) -> Option<DrawRecord> {
        let record = DrawRecord::from_rules(&self.rules, draw_date);
        if record.id.is_empty() {
            return None;
        }
        if let Some(db) = self.db.as_ref() {
            let _ = save_draw_record(db, &record);
        }
        upsert_draw(&mut self.draws, record.clone());
        Some(record)
    }

    /// 中奖信息录入（当前期编辑）：按参考图还原的简洁原生表单。
    /// 购买限制 / 锁单时间（沿用原日期时间选择器组件）/ 中奖号码表 / 锁特别号码。
    pub(crate) fn winners_editor(&mut self, ui: &mut egui::Ui) {
        let editable = self.readonly_reason.is_none();

        // ---- 购买限制：2 位数 / 4 位数（下划线输入，确认锁单时一并保存） ----
        let limit_two_id = egui::Id::new("winners_limit_two");
        let limit_four_id = egui::Id::new("winners_limit_four");
        let limit_source_id = egui::Id::new("winners_limit_source");
        let saved_limits = format!("{}|{}", self.rules.limit_two, self.rules.limit_four);
        let limit_source: String = ui.data(|d| d.get_temp(limit_source_id)).unwrap_or_default();
        if limit_source != saved_limits {
            ui.data_mut(|d| {
                d.insert_temp(limit_two_id, self.rules.limit_two.to_string());
                d.insert_temp(limit_four_id, self.rules.limit_four.to_string());
                d.insert_temp(limit_source_id, saved_limits.clone());
            });
        }
        let mut limit_two_text: String = ui
            .data(|d| d.get_temp(limit_two_id))
            .unwrap_or_else(|| self.rules.limit_two.to_string());
        let mut limit_four_text: String = ui
            .data(|d| d.get_temp(limit_four_id))
            .unwrap_or_else(|| self.rules.limit_four.to_string());

        ui.add_space(6.0);
        winners_limit_fields(
            ui,
            limit_two_id,
            limit_four_id,
            &mut limit_two_text,
            &mut limit_four_text,
        );

        // ---- 锁单时间：沿用原日期 / 时间点击选择器组件 --------------------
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
            let (date, time) = saved_lock.split_once(' ').unwrap_or((saved_lock.as_str(), ""));
            lock_date = date.to_owned();
            lock_time = time.to_owned();
            ui.data_mut(|d| d.insert_temp(lock_source_id, saved_lock.clone()));
        }

        ui.add_space(18.0);
        ui.label(RichText::new(t("锁单时间:")).size(16.0).color(INK));
        ui.add_space(6.0);
        let save_lock_clicked = winners_lock_time_row(ui, &mut lock_date, &mut lock_time, &mut picker);

        // ---- 中奖号码（nacional）：一标 / 二标 / 三标 ----------------------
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
                _ => [display_first, display_second, display_third],
            }
        });
        let mut prize_confirm_clicked = false;
        ui.add_space(18.0);
        ui.label(
            RichText::new(t("中奖号码: (nacional)"))
                .size(17.0)
                .color(CORAL),
        );
        ui.add_space(8.0);
        winners_prize_table(
            ui,
            [
                egui::Id::new("winners_drawn_first"),
                egui::Id::new("winners_drawn_second"),
                egui::Id::new("winners_drawn_third"),
            ],
            &mut draft,
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if winners_blue_button(ui, t("确认"), 64.0, 38.0).clicked() {
                    prize_confirm_clicked = true;
                }
            });
        });

        // ---- 锁特别号码：下划线输入 + 蓝色加号 ----------------------------
        ui.add_space(16.0);
        ui.label(RichText::new(t("锁特别号码:")).size(16.0).color(INK));
        ui.add_space(6.0);
        let mut add_locked_clicked = false;
        let mut remove_locked: Option<String> = None;
        ui.horizontal(|ui| {
            let gap = 8.0_f32;
            let btn_w = 56.0_f32;
            let avail = ui.available_width();
            let field_w = (avail - btn_w - gap).max(80.0);
            soft_text_field_styled(
                ui,
                locked_input_id,
                &mut locked_input,
                "",
                false,
                FieldStyle::new()
                    .width(field_w)
                    .height(38.0)
                    .text_size(16.0)
                    .underline()
                    .underline_color(Color32::from_rgb(140, 140, 140))
                    .focus_color(WIN_BLUE)
                    .numeric(),
            );
            if winners_blue_button(ui, "+", btn_w, 38.0).clicked() {
                add_locked_clicked = true;
            }
        });
        if !self.rules.locked_numbers.is_empty() {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for number in self.rules.locked_numbers.clone() {
                    Frame::new()
                        .fill(CORAL_SOFT)
                        .corner_radius(4.0)
                        .inner_margin(Margin::symmetric(7, 3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&number)
                                        .size(12.5)
                                        .monospace()
                                        .strong()
                                        .color(CORAL),
                                );
                                if ui.small_button("×").clicked() {
                                    remove_locked = Some(number.clone());
                                }
                            });
                        });
                }
            });
        }

        if let Some((kind, value)) = draw_lock_picker(ui.ctx(), &mut picker) {
            if kind == 1 {
                lock_date = value.clone();
                self.toast = Some(crate::tf!("锁单日期已选为 {value}", value));
            } else {
                lock_time = value.clone();
                self.toast = Some(crate::tf!("锁单时间已选为 {value}", value));
            }
        }

        // 点击动作在绘制结束后统一落地。
        if save_lock_clicked && editable {
            let candidate = format!("{lock_date} {lock_time}");
            let limits = (
                limit_two_text.trim().parse::<u32>().ok(),
                limit_four_text.trim().parse::<u32>().ok(),
            );
            if parse_lock_datetime(&candidate).is_none() {
                self.toast = Some(t("请先选择锁单日期和时间").to_owned());
            } else {
                match limits {
                    (Some(two), Some(four))
                        if two > 0 && four > 0 && two <= 1_000_000 && four <= 1_000_000 =>
                    {
                        self.rules.limit_two = two;
                        self.rules.limit_four = four;
                        // 保存锁单时间即按所选日期归档当期并进入下一期；
                        // 往期列表立刻能看到这一期的期数和开奖时间。
                        self.apply_lock_action(&LockAction::Save(candidate));
                    }
                    _ => self.toast = Some(t("两项都需为大于 0 的整数").to_owned()),
                }
            }
        }
        if prize_confirm_clicked && editable {
            let valid = draft.iter().all(|value| {
                value.chars().count() == 4 && value.chars().all(|ch| ch.is_ascii_digit())
            });
            if !valid {
                self.toast = Some(t("三组开奖号码需各为 4 位数字").to_owned());
            } else {
                self.rules.drawn_first = draft[0].clone();
                self.rules.drawn_second = draft[1].clone();
                self.rules.drawn_third = draft[2].clone();
                let draw_date = self
                    .rules
                    .order_lock_at
                    .split_whitespace()
                    .next()
                    .filter(|date| parse_lock_datetime(&format!("{date} 00:00")).is_some())
                    .map(str::to_owned)
                    .unwrap_or_else(local_date_string);
                self.archive_current_draw(draw_date);
                self.winners_history_tab = true;
                self.persist();
                self.sync.wake();
                self.toast = Some(crate::tf!(
                    "{}开奖号码已保存，兑奖金额同步重算",
                    current_period_label(&self.rules)
                ));
            }
        }
        if add_locked_clicked && editable {
            let parsed = parse_locked_numbers(&locked_input);
            if parsed.is_empty() {
                self.toast = Some(t("请输入 2 位或 4 位数字号码").to_owned());
            } else {
                let mut added = 0;
                for number in parsed {
                    if !self.rules.locked_numbers.contains(&number) {
                        self.rules.locked_numbers.push(number);
                        added += 1;
                    }
                }
                locked_input.clear();
                sync_ime_host("");
                self.toast = Some(crate::tf!("已锁定 {added} 个号码", added));
            }
        }
        if let Some(number) = remove_locked {
            if editable {
                self.rules.locked_numbers.retain(|item| item != &number);
            }
        }

        // 保存本帧输入状态，供下一帧继续编辑。
        ui.data_mut(|data| {
            data.insert_temp(limit_two_id, limit_two_text);
            data.insert_temp(limit_four_id, limit_four_text);
            data.insert_temp(limit_source_id, saved_limits);
            data.insert_temp(lock_date_id, lock_date);
            data.insert_temp(lock_time_id, lock_time);
            data.insert_temp(locked_input_id, locked_input);
            data.insert_temp(picker_id, picker);
            data.insert_temp(lock_source_id, saved_lock);
            data.insert_temp(draft_source_id, saved_source);
            data.insert_temp(draft_id, draft);
        });
    }

    /// 中奖信息录入页容器：顶部两个 tab（铅笔=当前录入、列表=往期记录），
    /// 默认落在当前录入页；保存后才切到往期列表。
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
        // 点击页签（切去往期列表或回到录入页）时一并收起输入焦点与软键盘。
        if editor_hover.clicked() || history_hover.clicked() {
            self.dismiss_keyboard(ui.ctx());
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
            Stroke::new(3.0_f32, WIN_BLUE),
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
        // 往期开奖长期积累后会到几百条：超过阈值时只绘制视口内的卡片。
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

    /// 「查看」往期记录的编辑弹窗：可修改中奖号码、锁定特别号码，以及该期的
    /// 限购与锁单时间；最新一期修改后会同步回当前开奖规则参与兑奖计算。
    pub(crate) fn winners_detail_window(&mut self, ctx: &egui::Context) {
        let Some(id) = self.winners_detail.clone() else {
            return;
        };
        let Some(draw) = self.draws.iter().find(|item| item.id == id).cloned() else {
            self.winners_detail = None;
            return;
        };
        let editable = self.readonly_reason.is_none();
        let screen = ctx.screen_rect();

        let scrim_clicked = egui::Area::new(egui::Id::new("win_detail_scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let response = ui.allocate_rect(screen, Sense::click());
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_black_alpha(140));
                response.clicked()
            })
            .inner;
        let mut close = scrim_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape));

        let limit_src_id = egui::Id::new(("win_detail_limit_src", id.as_str()));
        let limit_two_id = egui::Id::new(("win_detail_limit_two", id.as_str()));
        let limit_four_id = egui::Id::new(("win_detail_limit_four", id.as_str()));
        let saved_limits = format!("{}|{}", draw.limit_two, draw.limit_four);
        let limit_src: String = ctx
            .data(|d| d.get_temp(limit_src_id))
            .unwrap_or_default();
        let (mut limit_two_text, mut limit_four_text) = if limit_src == saved_limits {
            (
                ctx.data(|d| d.get_temp(limit_two_id))
                    .unwrap_or_else(|| draw.limit_two.to_string()),
                ctx.data(|d| d.get_temp(limit_four_id))
                    .unwrap_or_else(|| draw.limit_four.to_string()),
            )
        } else {
            (draw.limit_two.to_string(), draw.limit_four.to_string())
        };

        let lock_src_id = egui::Id::new(("win_detail_lock_src", id.as_str()));
        let lock_date_id = egui::Id::new(("win_detail_lock_date", id.as_str()));
        let lock_time_id = egui::Id::new(("win_detail_lock_time", id.as_str()));
        let picker_id = egui::Id::new("win_detail_picker");
        let (saved_date, saved_time) = draw
            .lock_at
            .split_once(' ')
            .map(|(date, time)| (date.to_owned(), time.to_owned()))
            .unwrap_or_else(|| (draw.lock_at.clone(), String::new()));
        let saved_lock = draw.lock_at.clone();
        let lock_src: String = ctx.data(|d| d.get_temp(lock_src_id)).unwrap_or_default();
        let (mut lock_date, mut lock_time, mut picker): (String, String, LockPickerState) =
            if lock_src == saved_lock || lock_src.is_empty() {
                (
                    ctx.data(|d| d.get_temp(lock_date_id)).unwrap_or(saved_date.clone()),
                    ctx.data(|d| d.get_temp(lock_time_id)).unwrap_or(saved_time.clone()),
                    ctx.data(|d| d.get_temp(picker_id))
                        .unwrap_or_default(),
                )
            } else {
                (saved_date.clone(), saved_time.clone(), LockPickerState::default())
            };

        let drawn_id = egui::Id::new(("win_detail_drawn", id.as_str()));
        let drawn_src_id = egui::Id::new(("win_detail_drawn_src", id.as_str()));
        let saved_drawn = format!("{}|{}|{}", draw.first, draw.second, draw.third);
        let drawn_src: String = ctx
            .data(|d| d.get_temp(drawn_src_id))
            .unwrap_or_default();
        let mut draft: [String; 3] = if drawn_src == saved_drawn {
            ctx.data(|d| d.get_temp(drawn_id)).unwrap_or_else(|| {
                [draw.first.clone(), draw.second.clone(), draw.third.clone()]
            })
        } else {
            [draw.first.clone(), draw.second.clone(), draw.third.clone()]
        };

        let locked_input_id = egui::Id::new(("win_detail_locked_input", id.as_str()));
        let mut locked_input: String = ctx
            .data(|d| d.get_temp(locked_input_id))
            .unwrap_or_default();

        let card_w = (screen.width() - 32.0).min(410.0).max(280.0);
        // 窗口坐标是真实屏幕：扣掉软键盘占位，弹窗整体留在键盘上方。
        let usable_bottom = (screen.max.y - keyboard_height() - 12.0).max(screen.min.y + 220.0);
        // 软键盘弹出时把弹窗整体上提，保证底部「锁特别号码」也在键盘上方。
        let top = if keyboard_height() > 4.0 {
            (usable_bottom - 540.0).clamp(screen.min.y + 8.0, screen.min.y + 76.0)
        } else {
            screen.min.y + 76.0
        };
        let max_h = (usable_bottom - top).max(190.0);

        let mut save_header = false;
        let mut save_prize = false;
        let mut add_locked = false;
        let mut remove_locked: Option<String> = None;

        egui::Area::new(egui::Id::new("win_detail_card"))
            .order(egui::Order::Tooltip)
            .fixed_pos(Pos2::new(screen.center().x - card_w * 0.5, top))
            .default_size(Vec2::new(card_w, max_h))
            .show(ctx, |ui| {
                ui.set_width(card_w);
                egui::Frame::new()
                    .fill(SURFACE)
                    .corner_radius(8.0)
                    .inner_margin(Margin::symmetric(18, 14))
                    .show(ui, |ui| {
                        let inner_w = (card_w - 36.0).max(120.0);
                        ui.set_width(inner_w);
                        // 右上角关闭 X
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let close_btn = egui::Button::new(
                                    RichText::new("×").size(26.0).color(INK),
                                )
                                .frame(false)
                                .min_size(Vec2::splat(34.0));
                                if ui.add(close_btn).clicked() {
                                    close = true;
                                }
                            });
                        });
                        ui.set_width(inner_w);
                        ui.spacing_mut().item_spacing.y = 6.0;

                                // 限购（该期）
                                winners_limit_fields(
                                    ui,
                                    limit_two_id,
                                    limit_four_id,
                                    &mut limit_two_text,
                                    &mut limit_four_text,
                                );
                                ui.add_space(8.0);

                                // 锁单时间（沿用原日期 / 时间选择器）
                                ui.label(
                                    RichText::new(t("锁单时间:")).size(15.5).color(INK),
                                );
                                if winners_lock_time_row(
                                    ui,
                                    &mut lock_date,
                                    &mut lock_time,
                                    &mut picker,
                                ) {
                                    save_header = true;
                                }
                                ui.add_space(10.0);

                                // 中奖号码 (nacional)
                                ui.label(
                                    RichText::new(t("中奖号码: (nacional)"))
                                        .size(16.0)
                                        .color(CORAL),
                                );
                                ui.add_space(4.0);
                                winners_prize_table(
                                    ui,
                                    [
                                        egui::Id::new((
                                            "win_detail_drawn_0",
                                            id.as_str(),
                                        )),
                                        egui::Id::new((
                                            "win_detail_drawn_1",
                                            id.as_str(),
                                        )),
                                        egui::Id::new((
                                            "win_detail_drawn_2",
                                            id.as_str(),
                                        )),
                                    ],
                                    &mut draft,
                                );
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if winners_blue_button(ui, t("确认"), 60.0, 36.0)
                                            .clicked()
                                        {
                                            save_prize = true;
                                        }
                                    });
                                });
                                ui.add_space(8.0);

                                // 锁特别号码：输入 + 蓝色加号
                                ui.label(
                                    RichText::new(t("锁特别号码:")).size(15.5).color(INK),
                                );
                                ui.horizontal(|ui| {
                                    let gap = 6.0_f32;
                                    let btn_w = 50.0_f32;
                                    let avail = ui.available_width();
                                    let field_w = (avail - btn_w - gap).max(70.0);
                                    soft_text_field_styled(
                                        ui,
                                        locked_input_id,
                                        &mut locked_input,
                                        "",
                                        false,
                                        FieldStyle::new()
                                            .width(field_w)
                                            .height(36.0)
                                            .text_size(15.0)
                                            .underline()
                                            .underline_color(Color32::from_rgb(140, 140, 140))
                                            .focus_color(WIN_BLUE)
                                            .numeric(),
                                    );
                                    if winners_blue_button(ui, "+", btn_w, 36.0).clicked() {
                                        add_locked = true;
                                    }
                                });
                                if !draw.locked.is_empty() {
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for number in draw.locked.clone() {
                                            Frame::new()
                                                .fill(CORAL_SOFT)
                                                .corner_radius(4.0)
                                                .inner_margin(Margin::symmetric(6, 2))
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
                                                            remove_locked =
                                                                Some(number.clone());
                                                        }
                                                    });
                                                });
                                        }
                                    });
                                }
                    });
            });

        if let Some((kind, value)) = draw_lock_picker(ctx, &mut picker) {
            if kind == 1 {
                lock_date = value.clone();
            } else {
                lock_time = value.clone();
            }
        }

        let mut changed_record = false;
        let mut changed_rules = false;
        let active = self
            .draws
            .first()
            .map(|item| item.id == draw.id)
            .unwrap_or(false)
            || draw.id == period_number(&self.rules.event_name)
            || previous_period_number(&self.rules.event_name).as_deref() == Some(draw.id.as_str());
        let mut record = draw.clone();
        let mut message: Option<String> = None;
        let mut clear_locked_input = false;

        if save_header && editable {
            let candidate = format!("{lock_date} {lock_time}");
            let limits = (
                limit_two_text.trim().parse::<u32>().ok(),
                limit_four_text.trim().parse::<u32>().ok(),
            );
            if parse_lock_datetime(&candidate).is_none() {
                message = Some(t("请先选择锁单日期和时间").to_owned());
            } else {
                match limits {
                    (Some(two), Some(four))
                        if two > 0 && four > 0 && two <= 1_000_000 && four <= 1_000_000 =>
                    {
                        record.limit_two = two;
                        record.limit_four = four;
                        record.lock_at = candidate;
                        changed_record = true;
                        if active {
                            self.rules.limit_two = two;
                            self.rules.limit_four = four;
                            self.rules.order_lock_at = record.lock_at.clone();
                            changed_rules = true;
                        }
                        message = Some(crate::tf!(
                            "已保存第{}期限购与锁单时间",
                            record.id
                        ));
                    }
                    _ => message = Some(t("两项都需为大于 0 的整数").to_owned()),
                }
            }
        }
        if save_prize && editable {
            let valid = draft.iter().all(|value| {
                value.chars().count() == 4 && value.chars().all(|ch| ch.is_ascii_digit())
            });
            if !valid {
                message = Some(t("三组开奖号码需各为 4 位数字").to_owned());
            } else {
                record.first = draft[0].clone();
                record.second = draft[1].clone();
                record.third = draft[2].clone();
                changed_record = true;
                if active {
                    self.rules.drawn_first = record.first.clone();
                    self.rules.drawn_second = record.second.clone();
                    self.rules.drawn_third = record.third.clone();
                    changed_rules = true;
                }
                message = Some(crate::tf!(
                    "第{}期开奖号码已保存，兑奖金额同步重算",
                    record.id
                ));
            }
        }
        if add_locked && editable {
            let parsed = parse_locked_numbers(&locked_input);
            if parsed.is_empty() {
                message = Some(t("请输入 2 位或 4 位数字号码").to_owned());
            } else {
                let mut added = 0;
                for number in parsed {
                    if !record.locked.contains(&number) {
                        record.locked.push(number);
                        added += 1;
                    }
                }
                changed_record = added > 0;
                clear_locked_input = true;
                if active {
                    self.rules.locked_numbers = record.locked.clone();
                    changed_rules = true;
                }
                message = Some(crate::tf!("已锁定 {added} 个特别号码", added));
            }
        }
        if let Some(number) = remove_locked {
            if editable && record.locked.iter().any(|item| item == &number) {
                record.locked.retain(|item| item != &number);
                changed_record = true;
                if active {
                    self.rules.locked_numbers = record.locked.clone();
                    changed_rules = true;
                }
            }
        }

        if changed_record {
            if let Some(db) = self.db.as_ref() {
                let _ = save_draw_record(db, &record);
            }
            upsert_draw(&mut self.draws, record.clone());
            self.sync.wake();
            if changed_rules {
                self.persist();
            }
        } else if changed_rules {
            self.persist();
        }
        if clear_locked_input {
            locked_input.clear();
            sync_ime_host("");
        }
        if let Some(message) = message {
            self.toast = Some(message);
        }
        if close {
            if let Some(focused) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(focused));
            }
            ctx.output_mut(|o| o.ime = None);
            #[cfg(target_os = "android")]
            ime::force_hide();
            self.winners_detail = None;
        } else {
            // 关闭帧不需要再保存草稿；其余帧写回临时状态供下一帧继续编辑。
            ctx.data_mut(|data| {
                data.insert_temp(limit_src_id, saved_limits);
                data.insert_temp(limit_two_id, limit_two_text);
                data.insert_temp(limit_four_id, limit_four_text);
                data.insert_temp(lock_src_id, saved_lock);
                data.insert_temp(lock_date_id, lock_date);
                data.insert_temp(lock_time_id, lock_time);
                data.insert_temp(picker_id, picker);
                data.insert_temp(drawn_src_id, saved_drawn);
                data.insert_temp(drawn_id, draft);
                data.insert_temp(locked_input_id, locked_input);
            });
        }
    }
}

/// 蓝色实心按钮（参考图的方形浅蓝按钮）。
fn winners_blue_button(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    height: f32,
) -> egui::Response {
    ui.add_sized(
        [width, height],
        egui::Button::new(RichText::new(label).size(14.5).color(Color32::WHITE))
            .fill(WIN_BLUE)
            .corner_radius(2.0),
    )
}

/// 打开日期选择器：按当前日期文本（为空则按今天）定位到对应年月日。
fn open_date_picker_for(lock_date: &str, picker: &mut LockPickerState) {
    let fallback = local_date_string();
    let source = if lock_date.is_empty() {
        fallback.as_str()
    } else {
        lock_date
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

/// 打开时间选择器：按当前时间文本（为空则 15:00:00）定位时/分/秒。
fn open_time_picker_for(lock_time: &str, picker: &mut LockPickerState) {
    let (hour, minute, second) =
        parse_lock_datetime(&format!("2000-01-01 {lock_time}"))
            .map(|secs| {
                (
                    (secs.rem_euclid(86_400) / 3_600) as u32,
                    (secs.rem_euclid(3_600) / 60) as u32,
                    secs.rem_euclid(60) as u32,
                )
            })
            .unwrap_or((15, 0, 0));
    picker.hour = hour;
    picker.minute = minute;
    picker.second = second;
    picker.dial_segment = 0;
    picker.open = 2;
}

/// 锁单时间行里的蓝色「确认」：与选择框同高、圆角一致。
fn lock_time_confirm_button(ui: &mut egui::Ui, width: f32, height: f32) -> bool {
    let button = egui::Button::new(
        RichText::new(t("确认")).size(14.5).strong().color(Color32::WHITE),
    )
    .fill(WIN_BLUE)
    .corner_radius(8.0);
    ui.add_sized([width, height], button).clicked()
}

/// 「锁单时间」选择组：浅灰蓝圆角卡片里并排「日期 + 时间 + 确认」。
/// 时间框给足宽度完整显示 HH:MM:SS，日期框自适应剩余宽度；面板过窄
/// （宽度不够三者同行）时自动折成两行，确认按钮靠右，不与选择框重叠。
/// 返回是否点了「确认」。日期 / 时间仍走原来的日历、钟面弹窗。
fn winners_lock_time_row(
    ui: &mut egui::Ui,
    lock_date: &mut String,
    lock_time: &mut String,
    picker: &mut LockPickerState,
) -> bool {
    const FIELD_H: f32 = 42.0;
    const GAP: f32 = 6.0;
    const TIME_W: f32 = 106.0;
    const OK_W: f32 = 54.0;
    const DATE_MIN: f32 = 112.0;
    let mut confirmed = false;
    Frame::new()
        .fill(Color32::from_rgb(246, 249, 253))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(226, 233, 242)))
        .corner_radius(12.0)
        .inner_margin(Margin::symmetric(8, 8))
        .show(ui, |ui| {
            let avail = ui.available_width();
            let single_row = avail >= DATE_MIN + TIME_W + OK_W + GAP * 2.0;
            if single_row {
                let date_w = avail - TIME_W - OK_W - GAP * 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    if lock_picker_field(ui, lock_date, t("选择日期"), date_w, FIELD_H) {
                        open_date_picker_for(lock_date, picker);
                    }
                    if lock_picker_field(ui, lock_time, t("选择时间"), TIME_W, FIELD_H) {
                        open_time_picker_for(lock_time, picker);
                    }
                    if lock_time_confirm_button(ui, OK_W, FIELD_H) {
                        confirmed = true;
                    }
                });
            } else {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = GAP;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = GAP;
                        let date_w = (avail - TIME_W - GAP).max(96.0);
                        if lock_picker_field(ui, lock_date, t("选择日期"), date_w, FIELD_H) {
                            open_date_picker_for(lock_date, picker);
                        }
                        if lock_picker_field(ui, lock_time, t("选择时间"), TIME_W, FIELD_H) {
                            open_time_picker_for(lock_time, picker);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if lock_time_confirm_button(ui, OK_W, FIELD_H) {
                                confirmed = true;
                            }
                        });
                    });
                });
            }
        });
    confirmed
}

/// 2/4 位数限制：上方灰色小标签 + 下方下划线数字输入框。
fn winners_limit_fields(
    ui: &mut egui::Ui,
    id_two: egui::Id,
    id_four: egui::Id,
    two: &mut String,
    four: &mut String,
) {
    let gap = 16.0_f32;
    let avail = ui.available_width();
    let col_w = ((avail - gap) * 0.5).max(70.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(
            Vec2::new(col_w, 58.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(col_w);
                ui.label(
                    RichText::new(t("2位数限制"))
                        .size(13.0)
                        .color(MUTED),
                );
                ui.add_space(2.0);
                soft_text_field_styled(
                    ui,
                    id_two,
                    two,
                    "",
                    false,
                    FieldStyle::new()
                        .width(col_w)
                        .height(34.0)
                        .text_size(19.0)
                        .underline()
                        .underline_color(WIN_FIELD_LINE)
                        .focus_color(WIN_BLUE)
                        .numeric(),
                );
            },
        );
        ui.allocate_ui_with_layout(
            Vec2::new(col_w, 58.0),
            Layout::top_down(Align::Min),
            |ui| {
                ui.set_width(col_w);
                ui.label(
                    RichText::new(t("4 位数限制"))
                        .size(13.0)
                        .color(MUTED),
                );
                ui.add_space(2.0);
                soft_text_field_styled(
                    ui,
                    id_four,
                    four,
                    "",
                    false,
                    FieldStyle::new()
                        .width(col_w)
                        .height(34.0)
                        .text_size(19.0)
                        .underline()
                        .underline_color(WIN_FIELD_LINE)
                        .focus_color(WIN_BLUE)
                        .numeric(),
                );
            },
        );
    });
}

/// 三列中奖号码表：浅蓝表头（一标 / 二标 / 三标）+ 白色可编辑输入格。
fn winners_prize_table(ui: &mut egui::Ui, ids: [egui::Id; 3], draft: &mut [String; 3]) {
    let avail = ui.available_width().max(150.0);
    let header_h = 46.0_f32;
    let row_h = 46.0_f32;
    let (table_rect, _) =
        ui.allocate_exact_size(Vec2::new(avail, header_h + row_h), Sense::hover());
    let col_w = avail / 3.0;
    let painter = ui.painter().clone();
    let labels = [t("一标"), t("二标"), t("三标")];
    for index in 0..3 {
        let x = table_rect.left() + col_w * index as f32;
        let header = Rect::from_min_size(
            Pos2::new(x, table_rect.top()),
            Vec2::new(col_w, header_h),
        );
        let data_cell = Rect::from_min_size(
            Pos2::new(x, table_rect.top() + header_h),
            Vec2::new(col_w, row_h),
        );
        painter.rect_filled(header, 0.0, WIN_HEADER);
        painter.rect_filled(data_cell, 0.0, Color32::WHITE);
        painter.rect_stroke(
            header,
            0.0,
            Stroke::new(1.0_f32, WIN_TABLE_LINE),
            egui::StrokeKind::Inside,
        );
        painter.rect_stroke(
            data_cell,
            0.0,
            Stroke::new(1.0_f32, WIN_TABLE_LINE),
            egui::StrokeKind::Inside,
        );
        painter.text(
            header.center(),
            Align2::CENTER_CENTER,
            labels[index],
            FontId::proportional(15.5),
            Color32::from_rgb(20, 20, 20),
        );
    }
    for index in 0..3 {
        let x = table_rect.left() + col_w * index as f32;
        let data_cell = Rect::from_min_size(
            Pos2::new(x, table_rect.top() + header_h),
            Vec2::new(col_w, row_h),
        );
        let inner_w = (data_cell.width() - 16.0).max(16.0);
        let field_h = data_cell.height() - 4.0;
        let field_rect = Rect::from_min_size(
            Pos2::new(data_cell.left() + 8.0, data_cell.top() + 2.0),
            Vec2::new(inner_w, field_h),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(field_rect), |ui| {
            soft_text_field_styled(
                ui,
                ids[index],
                &mut draft[index],
                "",
                false,
                FieldStyle::new()
                    .width(inner_w)
                    .height(field_h)
                    .text_size(17.0)
                    .underline()
                    .underline_color(Color32::from_rgb(175, 175, 175))
                    .focus_color(WIN_BLUE)
                    .numeric(),
            );
        });
        if ui.memory(|m| m.has_focus(ids[index])) {
            ui.painter().line_segment(
                [
                    Pos2::new(data_cell.left() + 5.0, data_cell.bottom() - 2.0),
                    Pos2::new(data_cell.right() - 5.0, data_cell.bottom() - 2.0),
                ],
                Stroke::new(2.2_f32, WIN_BLUE),
            );
        }
    }
}

/// 往期开奖记录单张卡片：期号 + 开奖时间 + 「查看」按钮。
fn draw_history_card(ui: &mut egui::Ui, draw: &DrawRecord, opened: &mut Option<String>) {
    let card_h = 92.0_f32;
    let gap = 14.0_f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), card_h), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, SURFACE);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.2_f32, Color32::from_rgb(40, 40, 40)),
        egui::StrokeKind::Inside,
    );
    let left = rect.left() + 14.0;
    // 期号做一点叠描，模拟参考图里的粗体。
    for (dx, dy) in [(0.0_f32, 0.0_f32), (0.55_f32, 0.0_f32)] {
        painter.text(
            Pos2::new(left + dx, rect.top() + 29.0 + dy),
            Align2::LEFT_CENTER,
            draw.period_label(),
            FontId::proportional(18.5),
            INK,
        );
    }
    painter.text(
        Pos2::new(left, rect.top() + 60.0),
        Align2::LEFT_CENTER,
        crate::tf!("开奖时间：{}", draw.draw_date),
        FontId::proportional(14.5),
        INK,
    );
    let btn = Rect::from_min_size(
        Pos2::new(rect.right() - 86.0, rect.center().y - 18.0),
        Vec2::new(72.0, 36.0),
    );
    let br = ui.interact(btn, ui.id().with(("view", &draw.id)), Sense::click());
    painter.rect_filled(btn, 2.0, WIN_BLUE);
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
