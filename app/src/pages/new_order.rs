// 页面模块：new_order（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
/// Phone "落单" screen, rebuilt to match the reference screenshot: a live
/// countdown to the 15:00 draw, a grey ticket canvas holding removable
/// number chips, and the two-row action pad. All geometry is hand-painted so
/// the layout stays identical on a 400pt phone and on a wide desktop window.
pub(crate) fn new_order_page(&mut self, ui: &mut egui::Ui) {
    let w = ui.available_width().min(400.0);
    let count_h = 56.0;
    let gap_card = 16.0;
    let tools_h = 46.0;
    let gap_pad = 10.0;
    let row_h = 46.0;
    let row_gap = 6.0;
    let head_h = 96.0;
    let chip_pad = 14.0;
    let chip_gap = 8.0;
    let chip_h = 38.0;
    let chip_row_gap = 10.0;
    let chip_w = (w - chip_pad * 2.0 - chip_gap * 2.0) / 3.0;
    let ticket_count = self.draft_tickets.len();
    let chip_rows = (ticket_count + 2) / 3;
    let chips_block_h = if chip_rows == 0 {
        0.0
    } else {
        chip_rows as f32 * chip_h + (chip_rows - 1) as f32 * chip_row_gap
    };
    // 键盘弹出时底部工具行/操作区/输入框钉在键盘上方，上方倒计时+卡片占满
    // 剩余高度；号码多到装不下时卡片随行数增高，内容平滑上移（参考图）。
    let keyboard_up = keyboard_height() > 4.0;
    let viewport_h = ui.clip_rect().height();
    let bottom_block_h = tools_h + gap_pad + row_h + row_gap + row_h + 12.0;
    let (total_h, card_h, keyboard_tools_y) = if keyboard_up {
        let total_h = viewport_h.max(bottom_block_h + count_h + 60.0);
        let tools_y = total_h - bottom_block_h;
        let top_area_h = (tools_y - gap_card).max(count_h + 60.0);
        let fill_card_h = (top_area_h - count_h).max(60.0);
        let needed_card_h = head_h + chips_block_h + chip_pad * 2.0;
        (total_h, needed_card_h.max(fill_card_h), Some(tools_y))
    } else {
        let fixed_h = count_h + gap_card + bottom_block_h;
        let card_h = (viewport_h - fixed_h).clamp(180.0, 500.0);
        (fixed_h + card_h, card_h, None)
    };
    let (area, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width().max(w), total_h), Sense::hover());
    let left = area.left() + (area.width() - w) * 0.5;
    let painter = ui.painter().clone();
    let (tools_y, content_bottom, top_clip) = if let Some(rel_y) = keyboard_tools_y {
        let tools_y = area.top() + rel_y;
        let content_bottom = tools_y - gap_card;
        let clip = Rect::from_min_max(
            Pos2::new(area.left(), area.top()),
            Pos2::new(area.right(), content_bottom),
        );
        (tools_y, content_bottom, clip)
    } else {
        let tools_y = area.top() + count_h + card_h + gap_card;
        (tools_y, area.bottom(), area)
    };
    if keyboard_up {
        let target_shift = (count_h + card_h - (content_bottom - area.top())).max(0.0);
        let dt = ui.input(|i| i.stable_dt).min(0.05).max(0.0);
        let next = animate_shift(self.new_order_shift, target_shift, dt);
        if (next - target_shift).abs() > 0.01 {
            ui.ctx().request_repaint();
        }
        self.new_order_shift = next;
    } else {
        self.new_order_shift = 0.0;
    }
    let shift = if keyboard_up { self.new_order_shift } else { 0.0 };
    let top = area.top() - shift;
    let top_painter = painter.with_clip_rect(top_clip);
    let now_secs = self.now_seconds();
    let lock_reason = ordering_block_reason(&self.rules, now_secs);
    let open = lock_reason.is_none();

    // ---- countdown：显示距管理员锁单时刻的剩余可下单时间 ----
    let count_rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(w, count_h));
    let clock = order_countdown_text(&self.rules, now_secs);
    let count_font = FontId::proportional(26.0);
    let galley = ui
        .fonts(|f| f.layout_no_wrap(clock.clone(), count_font, Color32::BLACK));
    let icon_w = 30.0;
    let start = left + (w - (icon_w + 6.0 + galley.size().x)) * 0.5;
    let cy = top + count_h * 0.5;
    paint_stopwatch(&top_painter, Pos2::new(start + icon_w * 0.5, cy), 13.0);
    // The reference uses a heavy black face; our font has no bold cut, so
    // the glyphs are stamped a few times with sub-pixel offsets.
    for (dx, dy) in [(0.0, 0.0), (0.7, 0.0), (0.0, 0.7)] {
        top_painter.galley(
            Pos2::new(start + icon_w + 6.0 + dx, cy - galley.size().y * 0.5 + dy),
            galley.clone(),
            Color32::BLACK,
        );
    }
    if let Some(badge) = countdown_badge(&self.rules, now_secs) {
        let urgent = badge == t("已锁单");
        top_painter.text(
            Pos2::new(count_rect.right() - 4.0, cy),
            Align2::RIGHT_CENTER,
            badge,
            FontId::proportional(if urgent { 12.0 } else { 10.5 }),
            if urgent { ENTRY_ORDER_RED } else { MUTED },
        );
    }

    // ---- grey ticket canvas --------------------------------------------
    let card = Rect::from_min_size(Pos2::new(left, top + count_h), Vec2::new(w, card_h));
    top_painter.rect_filled(card, 0.0, ENTRY_CARD);
    let head = Rect::from_min_size(card.min, Vec2::new(w, head_h));
    let cx = left + w * 0.5;

    // 订单编号：落单页卡片顶部独立一行，进入页面即预生成、落单后立即
    // 换新。提示用户这是本单在云端数据库里的正式编号。
    let no_y = head.top() + 14.0;
    top_painter.text(
        Pos2::new(left + 20.0, no_y),
        Align2::LEFT_CENTER,
        t("订单编号"),
        FontId::proportional(11.5),
        MUTED,
    );
    let no_text = if self.draft_ticket_no.is_empty() {
        "—".to_owned()
    } else {
        self.draft_ticket_no.clone()
    };
    let no_g = ui.fonts(|f| {
        f.layout_no_wrap(no_text.clone(), FontId::proportional(15.0), ENTRY_BLUE_DARK)
    });
    top_painter.galley(Pos2::new(left + w - 20.0 - no_g.size().x, no_y - no_g.size().y * 0.5), no_g, ENTRY_BLUE_DARK);

    let logo_y = head.top() + 52.0;
    paint_tt(&top_painter, Pos2::new(left + 20.0, logo_y));
    // 左上角 TT 图标：点击弹出「请输入单号」，按落单记录里的单号把该单
    // 的号码恢复回当前草稿（参考图：TT → 输入单号 → 恢复后的落单页）。
    let tt_hit = Rect::from_min_size(
        Pos2::new(left + 4.0, logo_y - 24.0),
        Vec2::new(64.0, 48.0),
    );
    if top_clip.contains(tt_hit.center())
        && ui
            .interact(tt_hit, ui.id().with("tt_restore"), Sense::click())
            .clicked()
    {
        self.restore_open = true;
        self.restore_input.clear();
        ui.memory_mut(|m| m.request_focus(egui::Id::new("restore_no")));
        #[cfg(target_os = "android")]
        ime::focus(
            egui::Id::new("restore_no").value(),
            &self.restore_input,
            self.restore_input.chars().count(),
            false,
        );
    }
    // 右上角二维码图标：打开扫码页（参考图一橙红取景框），扫到订单二维码
    // 后把该单号码恢复到当前草稿；只读订单，不改动落单记录。
    let qr_c = Pos2::new(left + w - 34.0, logo_y);
    paint_qr(&top_painter, qr_c);
    let qr_hit = Rect::from_center_size(qr_c, Vec2::splat(48.0));
    if top_clip.contains(qr_hit.center())
        && ui
            .interact(qr_hit, ui.id().with("qr_scan"), Sense::click())
            .clicked()
    {
        #[cfg(target_os = "android")]
        {
            // 进相机前先收起键盘与焦点，返回落单页时不被软键盘挡住。
            ui.memory_mut(|m| m.stop_text_input());
            ime::force_hide();
            ime::start_scan(self.language.code(), "restore");
        }
        #[cfg(not(target_os = "android"))]
        {
            self.toast = Some(t("请在手机上使用摄像头扫码").to_owned());
        }
    }

    let title_font = FontId::proportional(17.0);
    let weekday = spanish_weekday();
    let g1 = ui.fonts(|f| f.layout_no_wrap(weekday.to_owned(), title_font.clone(), ENTRY_RED));
    let g2 = ui.fonts(|f| {
        f.layout_no_wrap(t(" (全国)").to_owned(), title_font.clone(), ENTRY_GREEN)
    });
    let g1w = g1.size().x;
    let line1_w = g1w + g2.size().x;
    top_painter.galley(Pos2::new(cx - line1_w * 0.5, head.top() + 32.0), g1, ENTRY_RED);
    top_painter.galley(
        Pos2::new(cx - line1_w * 0.5 + g1w, head.top() + 32.0),
        g2,
        ENTRY_GREEN,
    );
    let date_g = ui.fonts(|f| {
        f.layout_no_wrap(local_date_string(), title_font.clone(), ENTRY_RED)
    });
    top_painter.galley(
        Pos2::new(cx - date_g.size().x * 0.5, head.top() + 55.0),
        date_g,
        ENTRY_RED,
    );
    top_painter.line_segment(
        [
            Pos2::new(card.left(), head.bottom()),
            Pos2::new(card.right(), head.bottom()),
        ],
        Stroke::new(1.0_f32, Color32::from_rgb(210, 210, 210)),
    );

    // Everything below the header is clipped to the canvas; the top-region
    // painter is additionally clipped to the space above the pinned tool row.
    let canvas = Rect::from_min_max(Pos2::new(card.left(), head.bottom()), card.max);
    let canvas_painter = top_painter.with_clip_rect(canvas);
    // Scale the mark with the available height so it stays entirely inside
    // the shrunken canvas instead of being sliced in half by the clip.
    let wm_scale = (canvas.height() / 148.0).clamp(0.45, 1.0);
    paint_lnb_watermark(&canvas_painter, canvas.center(), wm_scale);

    // ---- number chips (3 per row, × removes one ticket) -----------------
    // 按录入顺序从旧到新排列，最新号码固定在最后一行；装不下时整块贴底、
    // 旧行从画布顶部滑出，配合键盘弹出时内容上移，最新号码始终看得见。
    let chips_fit = chips_block_h + chip_pad * 2.0 <= canvas.height();
    let chip_y0 = if chips_fit {
        canvas.top() + chip_pad
    } else {
        canvas.bottom() - chip_pad - chips_block_h
    };
    let mut remove_index = None;
    for (index, ticket) in self.draft_tickets.iter().enumerate() {
        let col = index % 3;
        let row = index / 3;
        let chip = Rect::from_min_size(
            Pos2::new(
                left + chip_pad + col as f32 * (chip_w + chip_gap),
                chip_y0 + row as f32 * (chip_h + chip_row_gap),
            ),
            Vec2::new(chip_w, chip_h),
        );
        if !chip.intersects(canvas) || !chip.intersects(top_clip) {
            continue;
        }
        canvas_painter.rect_filled(chip, 5.0, Color32::WHITE);
        canvas_painter.text(
            Pos2::new(chip.left() + 10.0, chip.center().y),
            Align2::LEFT_CENTER,
            format!("*{}*|{}", ticket.number, ticket.quantity),
            FontId::proportional(16.0),
            ENTRY_PURPLE,
        );
        let cross = Pos2::new(chip.right() - 15.0, chip.center().y);
        paint_cross(&canvas_painter, cross, 6.0, ENTRY_ORDER_RED);
        if canvas.contains(cross)
            && top_clip.contains(cross)
            && ui
                .interact(
                    Rect::from_center_size(cross, Vec2::splat(28.0)),
                    ui.id().with(("chip_remove", index)),
                    Sense::click(),
                )
                .clicked()
        {
            remove_index = Some(index);
        }
    }
    if let Some(index) = remove_index {
        self.draft_tickets.remove(index);
    }

    // ---- 备注 / clipboard / 电子单 --------------------------------------
    let tool_gap = 8.0;
    let clip_w = 64.0;
    let side_w = (w - clip_w - tool_gap * 2.0) * 0.5;
    let r_note = Rect::from_min_size(Pos2::new(left, tools_y), Vec2::new(side_w, tools_h));
    let r_clip = Rect::from_min_size(
        Pos2::new(r_note.right() + tool_gap, tools_y),
        Vec2::new(clip_w, tools_h),
    );
    let r_slip = Rect::from_min_size(
        Pos2::new(r_clip.right() + tool_gap, tools_y),
        Vec2::new(side_w, tools_h),
    );
    let note_stroke = Stroke::new(1.0_f32, Color32::from_rgb(150, 150, 150));
    painter.rect(
        r_note,
        23.0,
        Color32::WHITE,
        note_stroke,
        egui::StrokeKind::Inside,
    );
    match remark_box_text(&self.order_remark) {
        None => {
            painter.text(
                r_note.center(),
                Align2::CENTER_CENTER,
                t("备注"),
                FontId::proportional(16.0),
                Color32::from_rgb(90, 90, 90),
            );
        }
        Some(remark) => {
            // 已输入备注：备注框直接显示内容（超长省略），点击可继续修改。
            let remark_font = FontId::proportional(14.0);
            let label = ellipsize_single_line(ui, &remark, &remark_font, r_note.width() - 24.0);
            painter
                .with_clip_rect(r_note.shrink(2.0))
                .text(
                    Pos2::new(r_note.left() + 12.0, r_note.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    remark_font,
                    Color32::from_rgb(50, 50, 50),
                );
        }
    }
    painter.rect_filled(r_clip, 12.0, ENTRY_BLUE_DARK);
    paint_clipboard(&painter, r_clip.center());
    paint_outline_button(
        &painter,
        r_slip,
        23.0,
        Stroke::new(1.6_f32, Color32::BLACK),
        t("电子单"),
        16.0,
        Color32::BLACK,
    );
    if ui
        .interact(r_note, ui.id().with("note_btn"), Sense::click())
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
    if ui
        .interact(r_clip, ui.id().with("clip_btn"), Sense::click())
        .clicked()
    {
        // 打开前清掉可能残留的旧剪贴板结果，避免一开弹窗就填进上次的内容。
        let _ = take_clipboard_text();
        self.paste_open = true;
    }
    if ui
        .interact(r_slip, ui.id().with("slip_btn"), Sense::click())
        .clicked()
    {
        if self.draft_tickets.is_empty() {
            self.toast = Some(t("本单还没有号码").to_owned());
        } else {
            self.open_draft_slip();
        }
    }

    // ---- action pad -----------------------------------------------------
    let pad_y = tools_y + tools_h + gap_pad;
    let left_col = 84.0;
    let right_col = 90.0;
    let col_gap = 7.0;
    let mid_x = left + left_col + col_gap;
    let mid_w = w - left_col - right_col - col_gap * 2.0;
    let right_x = mid_x + mid_w + col_gap;

    let r_amount = Rect::from_min_size(Pos2::new(left, pad_y), Vec2::new(left_col, row_h));
    painter.text(
        Pos2::new(left + 20.0, r_amount.center().y),
        Align2::LEFT_CENTER,
        entry_amount(self.draft_total()),
        FontId::proportional(18.0),
        ENTRY_AMOUNT_RED,
    );
    let r_kind = Rect::from_min_size(
        Pos2::new(left, pad_y + row_h + row_gap),
        Vec2::new(left_col, row_h),
    );
    painter.text(
        Pos2::new(left + 20.0, r_kind.center().y),
        Align2::LEFT_CENTER,
        crate::tf!("{}位数>", self.entry_kind.digits()),
        FontId::proportional(16.0),
        CHIP_BLUE,
    );
    if ui
        .interact(r_kind, ui.id().with("kind_toggle"), Sense::click())
        .clicked()
    {
        self.entry_kind = match self.entry_kind {
            TicketKind::TwoDigit => TicketKind::FourDigit,
            TicketKind::FourDigit => TicketKind::TwoDigit,
        };
        self.entry_number.clear();
        sync_ime_host("");
    }

    let half = (mid_w - 4.0) * 0.5;
    let r_order = Rect::from_min_size(Pos2::new(mid_x, pad_y), Vec2::new(half, row_h));
    let r_delete = Rect::from_min_size(
        Pos2::new(mid_x + half + 4.0, pad_y),
        Vec2::new(half, row_h),
    );
    painter.rect_filled(r_order, 5.0, ENTRY_ORDER_RED);
    painter.text(
        r_order.center(),
        Align2::CENTER_CENTER,
        t("落单"),
        FontId::proportional(15.0),
        Color32::WHITE,
    );
    painter.rect_filled(r_delete, 5.0, ENTRY_GREY);
    painter.text(
        r_delete.center(),
        Align2::CENTER_CENTER,
        t("删除"),
        FontId::proportional(15.0),
        Color32::BLACK,
    );
    if ui
        .interact(r_order, ui.id().with("order_btn"), Sense::click())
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
    if ui
        .interact(r_delete, ui.id().with("delete_btn"), Sense::click())
        .clicked()
        && !self.draft_tickets.is_empty()
    {
        self.draft_tickets.clear();
        self.toast = Some(t("已清空本单号码").to_owned());
    }

    let r_confirm = Rect::from_min_size(
        Pos2::new(right_x, pad_y),
        Vec2::new(right_col, row_h * 2.0 + row_gap),
    );
    painter.rect_filled(
        r_confirm,
        5.0,
        if open { ENTRY_BLUE } else { Color32::from_rgb(176, 186, 199) },
    );
    painter.text(
        r_confirm.center(),
        Align2::CENTER_CENTER,
        t("确定"),
        FontId::proportional(15.0),
        Color32::WHITE,
    );
    if ui
        .interact(r_confirm, ui.id().with("confirm_btn"), Sense::click())
        .clicked()
    {
        if !open {
            self.toast = Some(
                lock_reason
                    .clone()
                    .unwrap_or_else(|| t("尚未开设新期，不能继续落单").to_owned()),
            );
        } else if !self.entry_number.trim().is_empty() {
            self.add_draft_ticket();
        }
    }

    let r_input = Rect::from_min_size(
        Pos2::new(mid_x, pad_y + row_h + row_gap),
        Vec2::new(mid_w, row_h),
    );
    let mut submitted = false;
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(r_input), |ui| {
        let out = soft_text_field_styled(
            ui,
            egui::Id::new("order_number"),
            &mut self.entry_number,
            "",
            false,
            FieldStyle::new()
                .height(row_h)
                .width(mid_w)
                .text_size(17.0)
                .radius(5.0)
                .focus_color(CHIP_BLUE)
                .border_color(CHIP_BLUE)
                .numeric(),
        );
        submitted = out.submitted;
    });
    // The Java bridge reports Enter as an injected egui key event. If the
    // field's focus bookkeeping hiccupped for that one frame, the field can
    // miss it, so also look at the raw event stream here. It is harmless to
    // check twice: add_draft_ticket() clears the number, and the combined
    // condition is evaluated only once per frame.
    let enter_pressed = !self.remark_open
        && !self.draft_slip_open
        && !self.paste_open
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
    // Direct channel from the Android IME: `Msg::Enter` lands here even if
    // the injected key event was filtered by focus bookkeeping. `take`
    // makes sure it is consumed exactly once, on this frame only.
    let ime_enter = std::mem::take(&mut self.ime_enter_pending);
    // Small helper windows live on their own layers, so they can be opened
    // from inside the scrolling page without disturbing its layout.
    let ctx = ui.ctx().clone();
    if self.restore_open {
        // 恢复单号弹窗：回车（含 IME 的 Enter）在弹窗里提交，不落到号码输入框。
        self.restore_dialog(&ctx, ime_enter);
    } else if !self.remark_open
        && Self::order_submit_requested(submitted, enter_pressed, ime_enter)
    {
        if !open {
            self.toast = Some(
                lock_reason
                    .clone()
                    .unwrap_or_else(|| t("尚未开设新期，不能继续落单").to_owned()),
            );
        } else if !self.entry_number.trim().is_empty() {
            self.add_draft_ticket();
        }
    }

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
        // 回车即确认备注并收起弹窗，备注内容随即显示在落单页的备注框里。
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
    if self.draft_slip_open {
        // 电子单整页预览由 update() 里单独绘制（盖住整屏），这里不再画弹窗。
    }
    if self.paste_open {
        self.paste_dialog(&ctx);
    }
}
}
