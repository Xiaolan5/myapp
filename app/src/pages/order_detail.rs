// 页面模块：order_detail（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
/// 落单记录「查看」：一比一复刻参考票据弹窗（内容区可上下滚动）。
pub(crate) fn order_details_window(&mut self, ctx: &egui::Context) {
    let Some(index) = self.selected_order else {
        return;
    };
    if index >= self.orders.len() {
        self.selected_order = None;
        return;
    }
    let order = self.orders[index].clone();
    let screen = ctx.screen_rect();
    // The reference shots are 498x1080; scale by whichever axis is tighter
    // so the card keeps the same relative size on any phone/desktop window.
    let s = (screen.width() / 498.0).min(screen.height() / 1080.0);
    let px = |v: f32| v * s;
    let card = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.center().y + px(17.0)),
        Vec2::new(px(399.0), px(938.0)),
    );
    let font = |size: f32| FontId::proportional(size * s);
    let at = |x: f32, y: f32| Pos2::new(card.min.x + px(x), card.min.y + px(y));
    let rect_at = |x: f32, y: f32, w: f32, h: f32| {
        Rect::from_min_size(at(x, y), Vec2::new(px(w), px(h)))
    };

    let scrim_clicked = egui::Area::new(egui::Id::new("order_detail_scrim"))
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
    egui::Area::new(egui::Id::new("order_detail_card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(card.min)
        .show(ctx, |ui| {
            let (whole, _) = ui.allocate_exact_size(card.size(), Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(whole, px(6.0), SURFACE);
            // The thin receipt frame stays fixed while its contents scroll.
            let frame = Rect::from_min_max(at(27.0, 24.0), at(370.0, 830.0));
            painter.rect_stroke(
                frame,
                0.0,
                Stroke::new(0.9 * s, INK),
                egui::StrokeKind::Outside,
            );

            let close_rect = rect_at(318.0, 884.0, 58.0, 32.0);
            if ui
                .interact(close_rect, ui.id().with("receipt_close"), Sense::click())
                .clicked()
            {
                close = true;
            }
            painter.text(
                close_rect.center(),
                Align2::CENTER_CENTER,
                "Close",
                font(17.0),
                RECEIPT_BLUE_DEEP,
            );

            let inner = Rect::from_min_max(at(28.0, 25.0), at(369.0, 829.0));
            let extra = order.tickets.len().saturating_sub(3) as f32 * 30.0;
            let remark_lines = receipt_remark_lines(&order.remark);
            let remark_extra = if remark_lines.is_empty() {
                0.0
            } else {
                remark_lines.len() as f32 * 22.0 + 6.0
            };
            let scroll_offset = receipt_scroll_argument().map(px);
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                let mut area = egui::ScrollArea::vertical()
                    .id_salt("receipt_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(
                        egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden,
                    );
                if let Some(offset) = scroll_offset {
                    area = area.vertical_scroll_offset(offset);
                }
                area.show(ui, |ui| {
                        let (content, _) = ui.allocate_exact_size(
                            Vec2::new(px(341.0), px(960.0 + extra + remark_extra)),
                            Sense::hover(),
                        );
                        let p = ui.painter().with_clip_rect(inner);
                        let c = |x: f32, y: f32| {
                            Pos2::new(content.min.x + px(x), content.min.y + px(y))
                        };
                        let text = |x: f32,
                                    y: f32,
                                    value: &str,
                                    size: f32,
                                    color: Color32,
                                    align: Align2| {
                            p.text(c(x, y), align, value, font(size), color);
                        };
                        let hairline = |y: f32| {
                            p.line_segment(
                                [c(20.0, y), c(316.0, y)],
                                Stroke::new(0.7 * s, Color32::from_rgb(215, 215, 215)),
                            );
                        };
                        // painter.text has no bold face in the bundled fonts:
                        // a second, slightly offset pass fakes the weight.
                        let bold = |x: f32,
                                    y: f32,
                                    value: &str,
                                    size: f32,
                                    color: Color32| {
                            p.text(c(x - 0.6, y), Align2::CENTER_CENTER, value, font(size), color);
                            p.text(c(x + 0.6, y), Align2::CENTER_CENTER, value, font(size), color);
                        };

                        paint_seal(
                            &p,
                            Rect::from_min_size(c(52.0, 29.0), Vec2::splat(px(49.0))),
                            s,
                        );
                        paint_seal(
                            &p,
                            Rect::from_min_size(c(239.0, 29.0), Vec2::splat(px(49.0))),
                            s,
                        );
                        let weekday = spanish_weekday();
                        let first = weekday.chars().next().unwrap_or('d');
                        let title = format!(
                            "{}{}",
                            first.to_uppercase().collect::<String>(),
                            &weekday[first.len_utf8()..]
                        );
                        text(170.0, 59.0, &title, 30.0, INK, Align2::CENTER_CENTER);
                        text(
                            170.0,
                            105.0,
                            &local_date_string(),
                            26.0,
                            INK,
                            Align2::CENTER_CENTER,
                        );
                        let number = order_no(&order);
                        text(
                            20.0,
                            145.0,
                            &format!("orderNo: {number}"),
                            20.0,
                            INK,
                            Align2::LEFT_CENTER,
                        );
                        text(
                            20.0,
                            175.0,
                            &format!("Pedido: {}", order.date),
                            20.0,
                            INK,
                            Align2::LEFT_CENTER,
                        );
                        text(
                            20.0,
                            205.0,
                            &format!(
                                "Chance {:.2}  Billete {:.2}",
                                self.rules.price_two, self.rules.price_four
                            ),
                            20.0,
                            INK,
                            Align2::LEFT_CENTER,
                        );
                        hairline(225.0);
                        text(20.0, 256.0, "Numero", 20.0, INK, Align2::LEFT_CENTER);
                        text(120.0, 256.0, t("数量"), 20.0, INK, Align2::LEFT_CENTER);
                        text(316.0, 256.0, "Subtotal", 20.0, INK, Align2::RIGHT_CENTER);

                        let mut total_qty = 0u32;
                        let mut total_money = 0.0_f64;
                        let mut row_y = 301.0;
                        for ticket in &order.tickets {
                            let price = match ticket.kind {
                                TicketKind::TwoDigit => self.rules.price_two,
                                TicketKind::FourDigit => self.rules.price_four,
                            };
                            let subtotal = ticket.quantity as f64 * price;
                            text(
                                20.0,
                                row_y,
                                &format!("*{}*", ticket.number),
                                20.0,
                                INK,
                                Align2::LEFT_CENTER,
                            );
                            text(
                                137.0,
                                row_y,
                                &ticket.quantity.to_string(),
                                20.0,
                                INK,
                                Align2::CENTER_CENTER,
                            );
                            text(
                                316.0,
                                row_y,
                                &format!("{subtotal:.2}"),
                                20.0,
                                INK,
                                Align2::RIGHT_CENTER,
                            );
                            total_qty += ticket.quantity;
                            total_money += subtotal;
                            row_y += 30.0;
                        }
                        let tail = |v: f32| v + extra;
                        hairline(tail(387.0));
                        text(20.0, tail(410.0), t("合计"), 20.0, INK, Align2::LEFT_CENTER);
                        text(
                            137.0,
                            tail(410.0),
                            &total_qty.to_string(),
                            20.0,
                            INK,
                            Align2::CENTER_CENTER,
                        );
                        text(
                            316.0,
                            tail(410.0),
                            &format!("{total_money:.2}"),
                            20.0,
                            INK,
                            Align2::RIGHT_CENTER,
                        );
                        text(
                            170.0,
                            tail(459.0),
                            "-三标管理员2-",
                            18.0,
                            INK,
                            Align2::CENTER_CENTER,
                        );
                        // 有备注时原样显示在二维码正上方，行距与高度预留一致。
                        for (i, line_text) in remark_lines.iter().enumerate() {
                            text(
                                170.0,
                                tail(487.0) + i as f32 * 22.0,
                                line_text,
                                16.0,
                                INK,
                                Align2::CENTER_CENTER,
                            );
                        }
                        let payload = order_qr_payload(&order);
                        if self.rules.qr_enabled {
                            paint_receipt_qr(
                                &p,
                                Rect::from_min_size(
                                    c(118.0, tail(487.0 + remark_extra)),
                                    Vec2::splat(px(105.0)),
                                ),
                                &payload,
                            );
                        }
                        bold(
                            170.0,
                            tail(623.0 + remark_extra),
                            "AVISO IMPORTANTE",
                            24.0,
                            RECEIPT_BLUE,
                        );
                        for (i, line_text) in AVISO_LINES.iter().enumerate() {
                            let y = tail(653.0 + remark_extra) + i as f32 * 30.0;
                            let emphasize = i >= 7;
                            let color = if emphasize { RECEIPT_BLUE_DEEP } else { RECEIPT_BLUE };
                            if emphasize {
                                bold(170.0, y, line_text, 19.0, color);
                            } else {
                                text(170.0, y, line_text, 19.0, color, Align2::CENTER_CENTER);
                            }
                        }
                    });
            });
        });
    if close {
        self.selected_order = None;
    }
}

pub(crate) fn print_preview_window(&mut self, ctx: &egui::Context) {
    let Some(index) = self.print_order else {
        return;
    };
    if index >= self.orders.len() {
        self.print_order = None;
        return;
    }
    let order = self.orders[index].clone();
    let mut open = true;
    let mut print_clicked = false;
    dialog_window(t("打印小票"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(320.0)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    self.render_receipt(ui, &order);
                });
            ui.add_space(8.0);
            if ui
                .add_sized(
                    [ui.available_width(), 36.0],
                    egui::Button::new(
                        RichText::new(t("打印"))
                            .size(13.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(TEAL)
                    .corner_radius(7.0),
                )
                .clicked()
            {
                print_clicked = true;
            }
        });
    if print_clicked {
        self.print_order_ticket(&order);
        self.print_order = None;
    }
    if !open {
        self.print_order = None;
    }
}

pub(crate) fn edit_order_window(&mut self, ctx: &egui::Context) {
    let Some(index) = self.editing_order else {
        return;
    };
    if index >= self.orders.len() {
        self.editing_order = None;
        return;
    }
    let order_id = self.orders[index].id.clone();
    let mut open = true;
    let mut save = false;
    let mut tickets = self.edit_tickets.clone();
    dialog_window(crate::tf!("修改落单 {order_id}", order_id))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(360.0)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(t("修改号码和数量"))
                    .size(15.0)
                    .strong()
                    .color(INK),
            );
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (ticket_index, ticket) in tickets.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(ticket.kind.label()).size(10.5).color(MUTED),
                            );
                            soft_text_field_styled(
                                ui,
                                egui::Id::new(("ticket_number", ticket_index)),
                                &mut ticket.number,
                                "",
                                false,
                                FieldStyle::new().width(120.0).height(30.0).mono_size(14.0).numeric(),
                            );
                            ui.label(RichText::new(t("数量")).size(10.5).color(MUTED));
                            ui.add(
                                egui::DragValue::new(&mut ticket.quantity)
                                    .range(1..=999)
                                    .speed(1.0),
                            );
                        });
                    }
                });
            ui.add_space(10.0);
            if ui
                .add_sized(
                    [ui.available_width(), 36.0],
                    egui::Button::new(
                        RichText::new(t("保存修改"))
                            .size(13.0)
                            .strong()
                            .color(Color32::WHITE),
                    )
                    .fill(TEAL)
                    .corner_radius(7.0),
                )
                .clicked()
            {
                save = true;
            }
        });
    // The window rebuilds `tickets` from `self.edit_tickets` on every
    // frame; without this write-back each keystroke was thrown away on the
    // next repaint.
    self.edit_tickets = tickets.clone();
    if save {
        if let Some(order) = self.orders.get_mut(index) {
            order.tickets = tickets;
            order.total = order
                .tickets
                .iter()
                .map(|ticket| {
                    let price = match ticket.kind {
                        TicketKind::TwoDigit => self.rules.price_two,
                        TicketKind::FourDigit => self.rules.price_four,
                    };
                    ticket.quantity as f64 * price
                })
                .sum();
            order.commission = order.total * self.rules.seller_commission;
        }
        self.toast = Some(t("落单已修改").to_owned());
        self.editing_order = None;
    }
    if !open {
        self.editing_order = None;
    }
}
}
