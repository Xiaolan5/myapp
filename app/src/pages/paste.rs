// 页面模块：paste（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
/// 「粘贴号码」弹窗：左侧输入 / 粘贴多行文本，右侧实时列出解析结果，
/// 底部统计号码个数与张数，点「加入订单」把解析结果并入当前草稿。
pub(crate) fn paste_dialog(&mut self, ctx: &egui::Context) {
    // 剪贴板读取结果（桌面同步、Android 异步回调）在这里落地。
    if let Some(text) = take_clipboard_text() {
        if text.trim().is_empty() {
            self.toast = Some(t("剪贴板为空").to_owned());
        } else {
            self.paste_input = text;
            sync_ime_host(&self.paste_input);
        }
    }

    let screen = ctx.screen_rect();
    #[cfg(target_os = "android")]
    let keyboard = ime::keyboard_height();
    #[cfg(not(target_os = "android"))]
    let keyboard = 0.0_f32;
    let avail_h = (screen.height() - keyboard).max(320.0);
    let dlg_w = (screen.width() - 30.0).clamp(320.0, 420.0);
    let dlg_h = (avail_h - 100.0).clamp(340.0, 660.0);
    let margin = 16.0;
    let inner_w = dlg_w - margin * 2.0;
    let inner_h = dlg_h - margin * 2.0;

    let visible = self.paste_open;
    let mut close_requested = false;
    let mut add_requested = false;
    let mut paste_requested = false;
    let mut clear_requested = false;
    let mut mode_switch: Option<PasteMode> = None;

    // 半透明遮罩：压暗底下的落单页并吞掉点击，避免误触底层按钮。
    egui::Area::new(egui::Id::new("paste_scrim"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .interactable(true)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(96));
        });

    egui::Window::new("paste_numbers")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(dlg_w, dlg_h))
        .anchor(
            Align2::CENTER_CENTER,
            Vec2::new(0.0, -(keyboard * 0.5)),
        )
        .order(egui::Order::Debug)
        .frame(
            egui::Frame::new()
                .fill(Color32::WHITE)
                .corner_radius(20.0)
                .inner_margin(Margin::same(margin as i8))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 6],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(60),
                }),
        )
        .show(ctx, |ui| {
            let (root, _) =
                ui.allocate_exact_size(Vec2::new(inner_w, inner_h), Sense::hover());
            let left = root.left();
            let top = root.top();

            // ---- title row ----
            let title_rect =
                Rect::from_min_size(Pos2::new(left, top), Vec2::new(inner_w, 30.0));
            ui.painter().text(
                Pos2::new(title_rect.left(), title_rect.center().y),
                Align2::LEFT_CENTER,
                t("粘贴号码"),
                FontId::proportional(21.0),
                PASTE_GREEN,
            );
            let close_rect = Rect::from_center_size(
                Pos2::new(title_rect.right() - 12.0, title_rect.center().y),
                Vec2::splat(36.0),
            );
            {
                let c = close_rect.center();
                let r = 7.5;
                let stroke = Stroke::new(2.0_f32, INK);
                ui.painter()
                    .line_segment([Pos2::new(c.x - r, c.y - r), Pos2::new(c.x + r, c.y + r)], stroke);
                ui.painter()
                    .line_segment([Pos2::new(c.x + r, c.y - r), Pos2::new(c.x - r, c.y + r)], stroke);
            }
            if ui
                .interact(close_rect, ui.id().with("paste_close"), Sense::click())
                .clicked()
            {
                close_requested = true;
            }

            // ---- mode segmented control ----
            let seg_rect = Rect::from_min_size(
                Pos2::new(left, title_rect.bottom() + 12.0),
                Vec2::new(inner_w, 54.0),
            );
            let half = inner_w * 0.5;
            let left_tab = Rect::from_min_size(seg_rect.min, Vec2::new(half, 54.0));
            let right_tab = Rect::from_min_max(
                Pos2::new(seg_rect.left() + half, seg_rect.top()),
                seg_rect.max,
            );
            ui.painter().rect(
                seg_rect,
                12.0,
                Color32::WHITE,
                Stroke::new(1.4_f32, PASTE_GREEN),
                egui::StrokeKind::Inside,
            );
            let paint_tab = |painter: &egui::Painter, rect: Rect, mode: PasteMode, selected: bool| {
                let title_color = if selected { Color32::WHITE } else { PASTE_GREEN };
                let sub_color = if selected {
                    Color32::from_rgb(225, 244, 239)
                } else {
                    PASTE_GREEN
                };
                painter.text(
                    Pos2::new(rect.center().x, rect.top() + 18.0),
                    Align2::CENTER_CENTER,
                    mode.title(),
                    FontId::proportional(15.0),
                    title_color,
                );
                painter.text(
                    Pos2::new(rect.center().x, rect.top() + 38.0),
                    Align2::CENTER_CENTER,
                    mode.example(),
                    FontId::proportional(11.5),
                    sub_color,
                );
            };
            if self.paste_mode == PasteMode::NumberQty {
                ui.painter().rect_filled(
                    left_tab,
                    egui::CornerRadius {
                        nw: 11,
                        ne: 0,
                        sw: 11,
                        se: 0,
                    },
                    PASTE_GREEN,
                );
            } else {
                ui.painter().rect_filled(
                    right_tab,
                    egui::CornerRadius {
                        nw: 0,
                        ne: 11,
                        sw: 0,
                        se: 11,
                    },
                    PASTE_GREEN,
                );
            }
            paint_tab(ui.painter(), left_tab, PasteMode::NumberQty, self.paste_mode == PasteMode::NumberQty);
            paint_tab(ui.painter(), right_tab, PasteMode::QtyNumber, self.paste_mode == PasteMode::QtyNumber);
            if ui
                .interact(left_tab, ui.id().with("paste_mode_num"), Sense::click())
                .clicked()
            {
                mode_switch = Some(PasteMode::NumberQty);
            }
            if ui
                .interact(right_tab, ui.id().with("paste_mode_qty"), Sense::click())
                .clicked()
            {
                mode_switch = Some(PasteMode::QtyNumber);
            }

            // ---- actions row: 粘贴 / 清空 ----
            let action_rect = Rect::from_min_size(
                Pos2::new(left, seg_rect.bottom() + 8.0),
                Vec2::new(inner_w, 34.0),
            );
            let clear_rect = Rect::from_min_size(
                Pos2::new(action_rect.right() - 48.0, action_rect.top()),
                Vec2::new(48.0, 34.0),
            );
            let paste_rect = Rect::from_min_size(
                Pos2::new(clear_rect.left() - 82.0, action_rect.top()),
                Vec2::new(82.0, 34.0),
            );
            {
                // 小剪贴板图标 + 文字
                let icon_c = Pos2::new(paste_rect.left() + 10.0, paste_rect.center().y);
                let body = Rect::from_center_size(icon_c, Vec2::new(11.0, 14.0));
                ui.painter().rect(
                    body,
                    2.0,
                    Color32::TRANSPARENT,
                    Stroke::new(1.5_f32, PASTE_GREEN),
                    egui::StrokeKind::Inside,
                );
                ui.painter().rect_filled(
                    Rect::from_center_size(
                        Pos2::new(icon_c.x, icon_c.y - 6.0),
                        Vec2::new(5.0, 3.0),
                    ),
                    1.0,
                    PASTE_GREEN,
                );
                ui.painter().text(
                    Pos2::new(paste_rect.left() + 24.0, paste_rect.center().y),
                    Align2::LEFT_CENTER,
                    t("粘贴"),
                    FontId::proportional(15.0),
                    PASTE_GREEN,
                );
                ui.painter().text(
                    clear_rect.center(),
                    Align2::CENTER_CENTER,
                    t("清空"),
                    FontId::proportional(15.0),
                    PASTE_RED,
                );
            }
            if ui
                .interact(paste_rect, ui.id().with("paste_read_clip"), Sense::click())
                .clicked()
            {
                paste_requested = true;
            }
            if ui
                .interact(clear_rect, ui.id().with("paste_clear"), Sense::click())
                .clicked()
            {
                clear_requested = true;
            }

            // ---- two boxes ----
            let bottom_h = 50.0;
            let boxes_top = action_rect.bottom() + 6.0;
            let boxes_bottom = root.bottom() - bottom_h - 10.0;
            let boxes_h = (boxes_bottom - boxes_top).max(100.0);
            let boxes_rect =
                Rect::from_min_size(Pos2::new(left, boxes_top), Vec2::new(inner_w, boxes_h));
            let gap = 12.0;
            let box_w = (inner_w - gap) * 0.5;
            let left_box = Rect::from_min_size(boxes_rect.min, Vec2::new(box_w, boxes_h));
            let right_box = Rect::from_min_size(
                Pos2::new(boxes_rect.left() + box_w + gap, boxes_rect.top()),
                Vec2::new(box_w, boxes_h),
            );
            let changed = multiline_text_area(
                ui,
                egui::Id::new("paste_input"),
                &mut self.paste_input,
                left_box,
                self.paste_mode.hint(),
                PASTE_RED_BORDER,
                15.0,
            );
            let _ = changed;
            if clear_requested {
                self.paste_input.clear();
                sync_ime_host("");
            }

            // ---- parsed results ----
            let tickets = parse_paste_tickets(&self.paste_input, self.paste_mode);
            let total_qty: u32 = tickets.iter().map(|ticket| ticket.quantity).sum();

            ui.painter().rect(
                right_box,
                8.0,
                Color32::WHITE,
                Stroke::new(1.2_f32, PASTE_GREEN),
                egui::StrokeKind::Inside,
            );
            let r_pad = 8.0;
            let row_h = 30.0;
            let painter = ui.painter().with_clip_rect(right_box.shrink(2.0));
            if tickets.is_empty() {
                if !self.paste_input.trim().is_empty() {
                    painter.text(
                        Pos2::new(right_box.left() + 12.0, right_box.top() + 14.0),
                        Align2::LEFT_TOP,
                        t("没有可识别的号码"),
                        FontId::proportional(13.0),
                        MUTED,
                    );
                }
            } else {
                let max_rows = ((right_box.height() - r_pad * 2.0) / row_h).floor() as usize;
                for (row, ticket) in tickets.iter().enumerate() {
                    let y = right_box.top() + r_pad + row as f32 * row_h;
                    if row >= max_rows {
                        break;
                    }
                    if row % 2 == 0 {
                        painter.rect_filled(
                            Rect::from_min_size(
                                Pos2::new(right_box.left() + 1.5, y),
                                Vec2::new(right_box.width() - 3.0, row_h),
                            ),
                            3.0,
                            PASTE_STRIPE,
                        );
                    }
                    let cy = y + row_h * 0.5;
                    painter.text(
                        Pos2::new(right_box.left() + 12.0, cy),
                        Align2::LEFT_CENTER,
                        ticket.number.clone(),
                        FontId::proportional(15.0),
                        PASTE_GREEN,
                    );
                    painter.text(
                        Pos2::new(right_box.right() - 12.0, cy),
                        Align2::RIGHT_CENTER,
                        ticket.quantity.to_string(),
                        FontId::proportional(15.0),
                        PASTE_GREEN,
                    );
                }
            }

            // ---- bottom bar ----
            let bottom_rect = Rect::from_min_size(
                Pos2::new(left, root.bottom() - bottom_h),
                Vec2::new(inner_w, bottom_h),
            );
            ui.painter().line_segment(
                [
                    Pos2::new(bottom_rect.left(), bottom_rect.top() + 1.0),
                    Pos2::new(bottom_rect.right(), bottom_rect.top() + 1.0),
                ],
                Stroke::new(1.0_f32, Color32::from_rgb(232, 232, 232)),
            );
            ui.painter().text(
                Pos2::new(bottom_rect.left() + 2.0, bottom_rect.center().y + 1.0),
                Align2::LEFT_CENTER,
                crate::tf!("{} 个号码 · {} 张", tickets.len(), total_qty),
                FontId::proportional(15.5),
                INK,
            );
            let add_rect = Rect::from_min_size(
                Pos2::new(bottom_rect.right() - 132.0, bottom_rect.top() + 4.0),
                Vec2::new(132.0, 44.0),
            );
            let add_enabled = !tickets.is_empty();
            let add_bg = if add_enabled {
                PASTE_GREEN
            } else {
                Color32::from_rgb(232, 232, 232)
            };
            let add_fg = if add_enabled {
                Color32::WHITE
            } else {
                Color32::from_rgb(160, 160, 160)
            };
            ui.painter().rect_filled(add_rect, 13.0, add_bg);
            {
                // 左侧「列表 + 加号」小图标
                let ic = Pos2::new(add_rect.left() + 26.0, add_rect.center().y);
                let stroke = Stroke::new(1.8_f32, add_fg);
                ui.painter().line_segment(
                    [Pos2::new(ic.x - 7.0, ic.y - 5.0), Pos2::new(ic.x + 1.0, ic.y - 5.0)],
                    stroke,
                );
                ui.painter().line_segment(
                    [Pos2::new(ic.x - 7.0, ic.y), Pos2::new(ic.x - 1.0, ic.y)],
                    stroke,
                );
                ui.painter().line_segment(
                    [Pos2::new(ic.x - 7.0, ic.y + 5.0), Pos2::new(ic.x + 1.0, ic.y + 5.0)],
                    stroke,
                );
                let plus = Pos2::new(ic.x + 7.0, ic.y);
                ui.painter().line_segment(
                    [Pos2::new(plus.x - 4.0, plus.y), Pos2::new(plus.x + 4.0, plus.y)],
                    stroke,
                );
                ui.painter().line_segment(
                    [Pos2::new(plus.x, plus.y - 4.0), Pos2::new(plus.x, plus.y + 4.0)],
                    stroke,
                );
            }
            ui.painter().text(
                Pos2::new(add_rect.left() + 44.0, add_rect.center().y),
                Align2::LEFT_CENTER,
                t("加入订单"),
                FontId::proportional(15.5),
                add_fg,
            );
            if ui
                .interact(add_rect, ui.id().with("paste_add_order"), Sense::click())
                .clicked()
                && add_enabled
            {
                add_requested = true;
            }
        });

    if let Some(mode) = mode_switch {
        self.paste_mode = mode;
    }
    if paste_requested {
        request_clipboard_text();
        // 桌面端是同步读入收件箱，但结果要下一帧才落地；Android 回调也会唤醒。
        ctx.request_repaint();
    }
    if add_requested {
        let tickets = parse_paste_tickets(&self.paste_input, self.paste_mode);
        if !tickets.is_empty() {
            if let Some(reason) = ordering_block_reason(&self.rules, self.now_seconds()) {
                self.toast = Some(crate::tf!("{reason}，不能再购买号码", reason));
            } else if let Some(ticket) = tickets
                .iter()
                .find(|ticket| number_is_locked(&self.rules, ticket.kind, &ticket.number))
            {
                let number = ticket.number.clone();
                self.toast = Some(crate::tf!("号码 {number} 已锁定，不能购买", number));
            } else {
                let add_two: u32 = tickets
                    .iter()
                    .filter(|ticket| ticket.kind == TicketKind::TwoDigit)
                    .map(|ticket| ticket.quantity)
                    .fold(0_u32, |sum, quantity| sum.saturating_add(quantity));
                let add_four: u32 = tickets
                    .iter()
                    .filter(|ticket| ticket.kind == TicketKind::FourDigit)
                    .map(|ticket| ticket.quantity)
                    .fold(0_u32, |sum, quantity| sum.saturating_add(quantity));
                let limit_two = self.rules.limit_two;
                let limit_four = self.rules.limit_four;
                // 任一种票超过限购整批拒绝，不往草稿里写入任何号码。
                if App::draft_add_exceeds_limit(
                    &self.draft_tickets,
                    TicketKind::TwoDigit,
                    add_two,
                    limit_two,
                ) {
                    self.toast = Some(crate::tf!("超过本店限购数量：{limit_two}", limit_two));
                } else if App::draft_add_exceeds_limit(
                    &self.draft_tickets,
                    TicketKind::FourDigit,
                    add_four,
                    limit_four,
                ) {
                    self.toast = Some(crate::tf!("超过本店限购数量：{limit_four}", limit_four));
                } else {
                    for ticket in &tickets {
                        if let Some(existing) = self
                            .draft_tickets
                            .iter_mut()
                            .find(|t| t.kind == ticket.kind && t.number == ticket.number)
                        {
                            existing.quantity = existing.quantity.saturating_add(ticket.quantity);
                        } else {
                            self.draft_tickets.push(ticket.clone());
                        }
                    }
                    self.toast = Some(t("号码已加入订单").to_owned());
                    self.paste_input.clear();
                    sync_ime_host("");
                    self.paste_open = false;
                }
            }
        }
    }
    if close_requested {
        self.paste_open = false;
    }
    self.paste_open = self.paste_open && visible;
    if !self.paste_open {
        // 关闭弹窗：一起放掉多行输入框占着的焦点与键盘。
        let id = egui::Id::new("paste_input");
        ctx.memory_mut(|m| m.surrender_focus(id));
        ctx.data_mut(|d| d.remove::<(bool, u64)>(id.with("was-focused")));
        ctx.output_mut(|o| o.ime = None);
        #[cfg(target_os = "android")]
        ime::force_hide();
    }
}
}
