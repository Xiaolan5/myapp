// 页面模块：full_entry（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
/// 输入全单：日期标题 + 00–99 号码表（横向滚动，每列十位相同）+ 4 位数
/// chip + 号码输入行 + Section Number / Price / 落单 + 备注。
pub(crate) fn full_entry_page(&mut self, ui: &mut egui::Ui) {
    if !self.full_synced {
        self.sync_full_grid_from_draft();
    }
    let wrap_w = ui.available_width().min(460.0);
    let content_left = ui.available_rect_before_wrap().left();
    let left = content_left + ((ui.available_width() - wrap_w) * 0.5).max(0.0);
    let lock_reason = ordering_block_reason(&self.rules, self.now_seconds());
    let open = lock_reason.is_none();

    // ---- 日期标题（参照截图：2026-12-16 miércoles） ------------------
    let header_h = 38.0;
    let (header_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), header_h), Sense::hover());
    let painter = ui.painter().clone();
    let title = format!("{} {}", local_date_string(), spanish_weekday());
    let title_font = FontId::proportional(17.0);
    for (dx, dy) in [(0.0, 0.0), (0.6, 0.0), (0.0, 0.6)] {
        painter.text(
            Pos2::new(left + dx, header_rect.center().y + dy),
            Align2::LEFT_CENTER,
            &title,
            title_font.clone(),
            Color32::BLACK,
        );
    }

    // ---- 00–99 号码表：10 列 × 10 行，列 = 十位，行 = 个位 -----------
    const GRID_COLS: usize = 10;
    const GRID_ROWS: usize = 10;
    let col_w = 80.0_f32;
    let label_w = 25.0_f32;
    let inner_gap = 3.0_f32;
    let input_w = col_w - label_w - inner_gap;
    let col_gap = 7.0_f32;
    let row_h = 32.0_f32;
    let row_gap = 5.0_f32;
    let grid_w = GRID_COLS as f32 * col_w + (GRID_COLS as f32 - 1.0) * col_gap;
    let grid_h = GRID_ROWS as f32 * row_h + (GRID_ROWS as f32 - 1.0) * row_gap;
    let (grid_slot, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), grid_h), Sense::hover());
    let grid_origin = Pos2::new(left, grid_slot.top());
    ui.allocate_new_ui(
        egui::UiBuilder::new().max_rect(Rect::from_min_size(
            grid_origin,
            Vec2::new(wrap_w, grid_h),
        )),
        |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("full_grid_scroll")
                .scroll_bar_visibility(
                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                )
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let (canvas, _) = ui.allocate_exact_size(
                        Vec2::new(grid_w, grid_h),
                        Sense::hover(),
                    );
                    let clip = ui.clip_rect();
                    let focused = ui.memory(|m| m.focused());
                    for col in 0..GRID_COLS {
                        let col_x = canvas.left() + col as f32 * (col_w + col_gap);
                        let col_rect = Rect::from_min_size(
                            Pos2::new(col_x, canvas.top()),
                            Vec2::new(col_w, grid_h),
                        );
                        let has_focus = (0..GRID_ROWS).any(|row| {
                            let index = col * GRID_ROWS + row;
                            focused == Some(egui::Id::new(("full_grid_qty", index)))
                        });
                        let offscreen = col_rect.right() <= clip.left()
                            || col_rect.left() >= clip.right();
                        if has_focus && offscreen {
                            // 格子被横向滑出屏幕就放弃焦点并收键盘，避免输入落进
                            // 看不见的号码；同时清掉 sticky 记录，滑回来不会再抢焦点。
                            if let Some(id) = focused {
                                ui.memory_mut(|m| m.surrender_focus(id));
                                ui.data_mut(|d| {
                                    d.remove::<(bool, u64)>(id.with("was-focused"))
                                });
                                ui.ctx().output_mut(|o| o.ime = None);
                                #[cfg(target_os = "android")]
                                ime::force_hide();
                            }
                            continue;
                        }
                        if !has_focus
                            && (col_rect.right() < clip.left() - 12.0
                                || col_rect.left() > clip.right() + 12.0)
                        {
                            continue;
                        }
                        for row in 0..GRID_ROWS {
                            let index = col * GRID_ROWS + row;
                            let number = format!("{index:02}");
                            let y = canvas.top() + row as f32 * (row_h + row_gap);
                            let label_rect = Rect::from_min_size(
                                Pos2::new(col_x, y),
                                Vec2::new(label_w, row_h),
                            );
                            let painter = ui.painter().clone();
                            painter.rect(
                                label_rect,
                                3.0,
                                Color32::from_rgb(242, 242, 242),
                                Stroke::new(1.0_f32, Color32::from_rgb(155, 155, 155)),
                                egui::StrokeKind::Inside,
                            );
                            painter.text(
                                label_rect.center(),
                                Align2::CENTER_CENTER,
                                &number,
                                FontId::proportional(12.5),
                                Color32::from_rgb(35, 35, 35),
                            );
                            let field_rect = Rect::from_min_size(
                                Pos2::new(label_rect.right() + inner_gap, y),
                                Vec2::new(input_w, row_h),
                            );
                            let changed = ui
                                .allocate_new_ui(
                                    egui::UiBuilder::new().max_rect(field_rect),
                                    |ui| {
                                        soft_text_field_styled(
                                            ui,
                                            egui::Id::new(("full_grid_qty", index)),
                                            &mut self.full_grid[index],
                                            "",
                                            false,
                                            FieldStyle::new()
                                                .width(input_w)
                                                .height(row_h)
                                                .text_size(13.0)
                                                .radius(3.0)
                                                .border_color(Color32::from_rgb(135, 135, 135))
                                                .focus_color(ENTRY_BLUE)
                                                .numeric(),
                                        )
                                        .changed
                                    },
                                )
                                .inner;
                            if changed {
                                self.on_full_grid_changed(index, &number);
                            }
                        }
                    }
                });
        },
    );

    // ---- 4 位数 chip（与落单页同一写法 *号码*|节数，× 删除） ---------
    let chip_font = FontId::proportional(15.0);
    let chip_h = 38.0_f32;
    let chip_gap = 8.0_f32;
    let mut chip_rows: Vec<Vec<(usize, f32, String)>> = Vec::new();
    let mut current_row: Vec<(usize, f32, String)> = Vec::new();
    let mut row_w = 0.0_f32;
    for (idx, ticket) in self.draft_tickets.iter().enumerate() {
        if ticket.kind != TicketKind::FourDigit {
            continue;
        }
        let label = format!("*{}*|{}", ticket.number, ticket.quantity);
        let text_w = ui
            .fonts(|f| f.layout_no_wrap(label.clone(), chip_font.clone(), ENTRY_PURPLE))
            .size()
            .x;
        let chip_w = text_w + 42.0;
        if !current_row.is_empty() && row_w + chip_gap + chip_w > wrap_w {
            chip_rows.push(std::mem::take(&mut current_row));
            row_w = 0.0;
        }
        if !current_row.is_empty() {
            row_w += chip_gap;
        }
        row_w += chip_w;
        current_row.push((idx, chip_w, label));
    }
    if !current_row.is_empty() {
        chip_rows.push(current_row);
    }
    let chips_top = 4.0_f32;
    let chips_content_h = if chip_rows.is_empty() {
        0.0
    } else {
        chip_rows.len() as f32 * chip_h + (chip_rows.len() as f32 - 1.0) * chip_gap
    };
    let chips_h = (chips_top + chips_content_h + 8.0).max(46.0);
    let (chips_area, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), chips_h), Sense::hover());
    let painter = ui.painter().clone();
    let mut remove_chip = None;
    for (r, chips) in chip_rows.iter().enumerate() {
        let mut x = left;
        let y = chips_area.top() + chips_top + r as f32 * (chip_h + chip_gap);
        for (idx, chip_w, label) in chips {
            let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(*chip_w, chip_h));
            painter.rect(
                rect,
                6.0,
                Color32::WHITE,
                Stroke::new(1.0_f32, Color32::from_rgb(224, 224, 228)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(rect.left() + 12.0, rect.center().y),
                Align2::LEFT_CENTER,
                label,
                chip_font.clone(),
                ENTRY_PURPLE,
            );
            let cross = Pos2::new(rect.right() - 16.0, rect.center().y);
            paint_cross(&painter, cross, 5.5, ENTRY_ORDER_RED);
            if ui
                .interact(
                    Rect::from_center_size(cross, Vec2::splat(28.0)),
                    ui.id().with(("full_chip_rm", *idx)),
                    Sense::click(),
                )
                .clicked()
            {
                remove_chip = Some(*idx);
            }
            x += *chip_w + chip_gap;
        }
    }
    if let Some(idx) = remove_chip {
        self.draft_tickets.remove(idx);
    }

    // ---- 票种 + 号码输入（蓝色下划线）+ 确定 -------------------------
    let row_h2 = 44.0_f32;
    let (entry_area, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h2), Sense::hover());
    let painter = ui.painter().clone();
    let kind_w = 76.0_f32;
    let confirm_w = 78.0_f32;
    let confirm_x = left + wrap_w - confirm_w;
    let field_x = left + kind_w;
    let field_w = (confirm_x - 8.0 - field_x).max(40.0);
    painter.text(
        Pos2::new(left + 4.0, entry_area.center().y),
        Align2::LEFT_CENTER,
        format!(
            "{}位数>",
            match self.entry_kind {
                TicketKind::TwoDigit => "2",
                TicketKind::FourDigit => "4",
            }
        ),
        FontId::proportional(15.5),
        CHIP_BLUE,
    );
    if ui
        .interact(
            Rect::from_min_size(
                Pos2::new(left, entry_area.top()),
                Vec2::new(kind_w, row_h2),
            ),
            ui.id().with("full_kind_toggle"),
            Sense::click(),
        )
        .clicked()
    {
        self.entry_kind = match self.entry_kind {
            TicketKind::TwoDigit => TicketKind::FourDigit,
            TicketKind::FourDigit => TicketKind::TwoDigit,
        };
        self.entry_number.clear();
        sync_ime_host("");
    }
    let field_rect = Rect::from_min_size(
        Pos2::new(field_x, entry_area.top() + 3.0),
        Vec2::new(field_w, 36.0),
    );
    let mut submitted = false;
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(field_rect), |ui| {
        submitted = soft_text_field_styled(
            ui,
            egui::Id::new("full_entry_number"),
            &mut self.entry_number,
            "",
            false,
            FieldStyle::new()
                .height(36.0)
                .width(field_w)
                .text_size(16.0)
                .radius(0.0)
                .focus_color(ENTRY_BLUE)
                .underline()
                .numeric(),
        )
        .submitted;
    });
    painter.line_segment(
        [
            Pos2::new(field_rect.left(), field_rect.bottom() - 1.0),
            Pos2::new(field_rect.right(), field_rect.bottom() - 1.0),
        ],
        Stroke::new(1.6_f32, ENTRY_BLUE),
    );
    let confirm_rect = Rect::from_min_size(
        Pos2::new(confirm_x, entry_area.top() + 2.0),
        Vec2::new(confirm_w, 38.0),
    );
    painter.rect_filled(confirm_rect, 6.0, ENTRY_BLUE);
    painter.text(
        confirm_rect.center(),
        Align2::CENTER_CENTER,
        t("确定"),
        FontId::proportional(15.0),
        Color32::WHITE,
    );
    if ui
        .interact(confirm_rect, ui.id().with("full_confirm_btn"), Sense::click())
        .clicked()
    {
        if !open {
            self.toast = Some(
                lock_reason
                    .clone()
                    .unwrap_or_else(|| t("尚未开设新期，不能继续落单").to_owned()),
            );
        } else if !self.entry_number.trim().is_empty() {
            self.add_full_entry_ticket();
        }
    }
    let enter_pressed = !self.remark_open
        && ui.ctx().input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Enter,
                        pressed: true,
                        ..
                    }
                )
            })
        });
    let ime_enter = std::mem::take(&mut self.ime_enter_pending);
    if !self.remark_open && Self::order_submit_requested(submitted, enter_pressed, ime_enter) {
        if !open {
            self.toast = Some(
                lock_reason
                    .clone()
                    .unwrap_or_else(|| t("尚未开设新期，不能继续落单").to_owned()),
            );
        } else if !self.entry_number.trim().is_empty() {
            self.add_full_entry_ticket();
        }
    }

    // ---- Section Number / Price + 落单 --------------------------------
    let status_h = 46.0_f32;
    let (status_area, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), status_h), Sense::hover());
    let painter = ui.painter().clone();
    let total_qty: u32 = self.draft_tickets.iter().map(|ticket| ticket.quantity).sum();
    let total_price = self.draft_total();
    painter.text(
        Pos2::new(left + 4.0, status_area.center().y),
        Align2::LEFT_CENTER,
        format!(
            "Section Number: {total_qty}    Price: {}",
            money(total_price)
        ),
        FontId::proportional(14.5),
        Color32::BLACK,
    );
    let submit_w = 78.0_f32;
    let submit_rect = Rect::from_min_size(
        Pos2::new(left + wrap_w - submit_w, status_area.top() + 3.0),
        Vec2::new(submit_w, 38.0),
    );
    painter.rect_filled(
        submit_rect,
        6.0,
        if open {
            ENTRY_BLUE
        } else {
            Color32::from_rgb(176, 186, 199)
        },
    );
    painter.text(
        submit_rect.center(),
        Align2::CENTER_CENTER,
        t("落单"),
        FontId::proportional(15.0),
        Color32::WHITE,
    );
    if ui
        .interact(submit_rect, ui.id().with("full_submit_btn"), Sense::click())
        .clicked()
    {
        if !open {
            self.toast = Some(
                lock_reason
                    .clone()
                    .unwrap_or_else(|| t("尚未开设新期，不能继续落单").to_owned()),
            );
        } else if self.draft_tickets.is_empty() {
            self.toast = Some(t("请先添加号码").to_owned());
        } else {
            self.save_order_and_print();
        }
    }

    // ---- 备注（圆角输入框，点击打开备注弹窗） --------------------------
    ui.add_space(4.0);
    let remark_h = 52.0_f32;
    let (remark_area, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), remark_h), Sense::hover());
    let remark_rect = Rect::from_min_size(
        Pos2::new(left, remark_area.top()),
        Vec2::new(wrap_w, remark_h),
    );
    let painter = ui.painter().clone();
    painter.rect(
        remark_rect,
        22.0,
        Color32::WHITE,
        Stroke::new(1.2_f32, Color32::from_rgb(130, 130, 135)),
        egui::StrokeKind::Inside,
    );
    let remark_box = remark_box_text(&self.order_remark);
    let remark_font = FontId::proportional(15.0);
    let (remark_text, remark_color) = match remark_box {
        None => (t("备注").to_owned(), Color32::from_rgb(110, 110, 110)),
        Some(text) => (
            ellipsize_single_line(ui, &text, &remark_font, remark_rect.width() - 36.0),
            INK,
        ),
    };
    ui.painter()
        .with_clip_rect(remark_rect.shrink2(Vec2::new(16.0, 4.0)))
        .text(
            Pos2::new(remark_rect.left() + 18.0, remark_rect.center().y),
            Align2::LEFT_CENTER,
            remark_text,
            remark_font,
            remark_color,
        );
    if ui
        .interact(remark_rect, ui.id().with("full_remark_btn"), Sense::click())
        .clicked()
    {
        self.remark_open = true;
        // 弹窗里的备注框立即接管输入焦点，避免仍聚焦的号码框把后续输入吃进去。
        ui.memory_mut(|m| m.request_focus(egui::Id::new("order_remark")));
        #[cfg(target_os = "android")]
        ime::focus(
            egui::Id::new("order_remark").value(),
            &self.order_remark,
            self.order_remark.chars().count(),
            false,
        );
    }

    let ctx = ui.ctx().clone();
    if self.remark_open {
        let mut visible = self.remark_open;
        let mut remark = self.order_remark.clone();
        let mut remark_submitted = false;
        dialog_window(t("备注"))
            .open(&mut visible)
            .collapsible(false)
            .resizable(false)
            .default_width(300.0)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(&ctx, |ui| {
                let remark_id = egui::Id::new("order_remark");
                if !ui.memory(|m| m.has_focus(remark_id)) {
                    ui.memory_mut(|m| m.request_focus(remark_id));
                }
                remark_submitted = soft_text_field_styled(
                    ui,
                    remark_id,
                    &mut remark,
                    t("输入本单备注"),
                    false,
                    FieldStyle::new(),
                )
                .submitted;
            });
        self.order_remark = remark;
        // 回车即确认备注并收起弹窗，备注内容随即显示在备注框里。
        if Self::remark_dialog_confirmed(remark_submitted, ime_enter) {
            visible = false;
        }
        self.remark_open = visible;
        if !visible {
            // 关闭备注弹窗：一起放掉它占着的焦点与键盘。
            let id = egui::Id::new("order_remark");
            ctx.memory_mut(|m| m.surrender_focus(id));
            ctx.data_mut(|d| d.remove::<(bool, u64)>(id.with("was-focused")));
            ctx.output_mut(|o| o.ime = None);
            #[cfg(target_os = "android")]
            ime::force_hide();
        }
    }
    ui.add_space(24.0);
}
}
