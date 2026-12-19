// 页面模块：orders（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
pub(crate) fn orders_page(&mut self, ui: &mut egui::Ui) {
    // 参考图：整页纯白。顶部是带灰色下划线与放大镜的「输入单号」搜索栏，
    // 下面是落单列表：左侧编号 / 时间 / 销售员（绿色）/ 删除时间（红色，仅已删除）/
    // 金额（橙色），右侧 2×2 彩色按钮（查看 / 修改 / 打印 / 删除）；
    // 已删除的单只剩一个「查看」按钮。
    let pad_x = if ui.available_width() < 620.0 { 14.0 } else { 20.0 };
    ui.add_space(6.0);
    Frame::new()
        .fill(SURFACE)
        .inner_margin(Margin {
            left: pad_x as i8,
            right: pad_x as i8,
            top: 0,
            bottom: 0,
        })
        .show(ui, |ui| {
            // ---- 搜索栏（下划线 + 右侧放大镜） -------------------------
            let row_h = 44.0_f32;
            let total_w = ui.available_width();
            let (row, _) = ui.allocate_exact_size(Vec2::new(total_w, row_h), Sense::hover());
            let painter = ui.painter().clone();
            let field_rect = Rect::from_min_size(row.min, Vec2::new(total_w - 30.0, row_h));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(field_rect), |ui| {
                soft_text_field_styled(
                    ui,
                    egui::Id::new("order_search"),
                    &mut self.order_search,
                    t("输入单号"),
                    false,
                    FieldStyle::new().height(row_h).underline(),
                );
            });
            painter.line_segment(
                [
                    Pos2::new(row.min.x, row.min.y + row_h - 0.5),
                    Pos2::new(row.max.x, row.min.y + row_h - 0.5),
                ],
                Stroke::new(1.2_f32, Color32::from_rgb(190, 195, 202)),
            );
            paint_search_icon(
                &painter,
                Pos2::new(row.max.x - 15.0, row.min.y + row_h * 0.5 - 1.0),
                Color32::from_rgb(146, 152, 160),
                8.0,
            );
            ui.add_space(4.0);

            // ---- 订单列表 ---------------------------------------------
            let indices = self.filtered_order_indices();
            let mut view_index = None;
            let mut edit_index = None;
            let mut print_index = None;
            let mut delete_index = None;
            // 订单量大时启用虚拟滚动：只绘制视口内的行，避免每帧为全部
            // 订单构建控件；小列表仍走原来的整表布局，观感与截图不变。
            const VIRTUAL_ORDER_THRESHOLD: usize = 60;
            const VIRTUAL_ORDER_ROW_H: f32 = 120.0;
            if indices.len() > VIRTUAL_ORDER_THRESHOLD {
                let max_h = (ui.available_height() - 8.0).max(240.0);
                egui::ScrollArea::vertical()
                    .id_salt("orders_virtual_list")
                    .max_height(max_h)
                    .auto_shrink([false, false])
                    .show_rows(ui, VIRTUAL_ORDER_ROW_H, indices.len(), |ui, range| {
                        for position in range {
                            let index = indices[position];
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), VIRTUAL_ORDER_ROW_H),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    let action = order_row_widget(ui, &self.orders[index]);
                                    match action {
                                        OrderRowAction::View => view_index = Some(index),
                                        OrderRowAction::Edit => edit_index = Some(index),
                                        OrderRowAction::Print => print_index = Some(index),
                                        OrderRowAction::Delete => delete_index = Some(index),
                                        OrderRowAction::None => {}
                                    }
                                    let y = ui.max_rect().bottom() - 1.0;
                                    let left = ui.max_rect().left();
                                    let right = ui.max_rect().right();
                                    ui.painter().hline(
                                        left..=right,
                                        y,
                                        Stroke::new(1.0_f32, ORDER_ROW_LINE),
                                    );
                                },
                            );
                        }
                    });
            } else {
                for index in indices {
                    let action = order_row_widget(ui, &self.orders[index]);
                    match action {
                        OrderRowAction::View => view_index = Some(index),
                        OrderRowAction::Edit => edit_index = Some(index),
                        OrderRowAction::Print => print_index = Some(index),
                        OrderRowAction::Delete => delete_index = Some(index),
                        OrderRowAction::None => {}
                    }
                    // 行与行之间的细分隔线。
                    let y = ui.cursor().top();
                    let left = ui.max_rect().left();
                    let right = ui.max_rect().right();
                    ui.painter()
                        .hline(left..=right, y, Stroke::new(1.0_f32, ORDER_ROW_LINE));
                }
            }
            if let Some(index) = view_index {
                // 查看与修改/打印/删除确认互斥：先收起旧弹窗再开小票。
                self.close_order_overlays();
                self.selected_order = Some(index);
            }
            if let Some(index) = edit_index {
                let tickets = self.orders.get(index).map(|order| order.tickets.clone());
                if let Some(tickets) = tickets {
                    self.close_order_overlays();
                    self.edit_tickets = tickets;
                    self.editing_order = Some(index);
                }
            }
            if let Some(index) = print_index {
                self.request_print(index);
            }
            if let Some(index) = delete_index {
                self.close_order_overlays();
                self.order_delete_confirm = Some(index);
            }
            if self.filtered_orders().is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(t("没有找到符合条件的订单"))
                            .size(13.0)
                            .color(MUTED),
                    );
                });
                ui.add_space(20.0);
            }
        });
    self.order_delete_window(ui.ctx());
    ui.add_space(20.0);
}

/// 单笔删除的二次确认：与旧批量删除共用同一套软删除规则（标 voided 留痕、
/// 记删除时间、不计入统计、随云同步），但只作用于这一笔订单。
pub(crate) fn order_delete_window(&mut self, ctx: &egui::Context) {
    let Some(index) = self.order_delete_confirm else {
        return;
    };
    let Some(order) = self.orders.get(index).cloned() else {
        self.order_delete_confirm = None;
        return;
    };
    if order.voided {
        self.order_delete_confirm = None;
        return;
    }
    let mut open = true;
    let mut confirmed = false;
    let mut cancelled = false;
    dialog_window(t("删除落单"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(300.0);
            ui.label(
                RichText::new(t("确定删除这笔落单？"))
                    .size(14.5)
                    .strong()
                    .color(INK),
            );
            ui.add_space(8.0);
            Frame::new()
                .fill(Color32::from_rgb(248, 247, 241))
                .corner_radius(7.0)
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(crate::tf!(
                            "{} · {} 项 · {}",
                            order_no(&order),
                            order.tickets.len(),
                            money(order.total)
                        ))
                        .size(11.5)
                        .monospace()
                        .color(INK),
                    );
                    ui.add_space(2.0);
                    ui.label(RichText::new(&order.date).size(11.0).color(MUTED));
                });
            ui.add_space(8.0);
            ui.label(
                RichText::new(t("删除后订单仍留在列表里显示「已删除」，但不计入销售额、佣金与汇总。"))
                    .size(10.5)
                    .color(MUTED),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(t("已删除的订单会留在列表留痕，不计入统计且不能恢复。"))
                    .size(11.0)
                    .color(CORAL),
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                let button_width = ((ui.available_width() - 8.0) / 2.0).max(96.0);
                if ui
                    .add_sized(
                        [button_width, 34.0],
                        egui::Button::new(RichText::new(t("取消")).size(12.5).color(INK))
                            .fill(Color32::from_rgb(242, 242, 237))
                            .corner_radius(7.0),
                    )
                    .clicked()
                {
                    cancelled = true;
                }
                if ui
                    .add_sized(
                        [button_width, 34.0],
                        egui::Button::new(
                            RichText::new(t("确认删除"))
                                .size(12.5)
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(CORAL)
                        .corner_radius(7.0),
                    )
                    .clicked()
                {
                    confirmed = true;
                }
            });
        });
    if confirmed {
        // 软删除：订单留在列表里留痕，标 voided 并记下删除时刻，
        // 不计入统计且不推硬删除墓碑。
        if let Some(order) = self.orders.get_mut(index) {
            mark_order_voided(order, now_local_seconds());
        }
        self.toast = Some(t("已删除落单（可在列表中查看）").to_owned());
        if self.selected_order == Some(index) {
            self.selected_order = None;
        }
        if self.editing_order == Some(index) {
            self.editing_order = None;
        }
        self.order_delete_confirm = None;
    } else if cancelled || !open {
        self.order_delete_confirm = None;
    }
}

/// 当前账号可见的落单：管理员看全部，员工只看自己名下（按 seller 姓名）。
pub(crate) fn order_visible_to_self(&self, order: &Order) -> bool {
    order_visible(&self.visible_seller(), order)
}

pub(crate) fn filtered_orders(&self) -> Vec<&Order> {
    self.orders
        .iter()
        .filter(|order| self.order_visible_to_self(order))
        .filter(|order| match self.order_filter {
            OrderFilter::All => true,
            OrderFilter::Open => !order.redeemed,
            OrderFilter::Redeemed => order.redeemed,
        })
        .filter(|order| order_matches(order, &self.order_search))
        .collect()
}

pub(crate) fn filtered_order_indices(&self) -> Vec<usize> {
    self.orders
        .iter()
        .enumerate()
        .filter(|(_, order)| self.order_visible_to_self(order))
        .filter(|(_, order)| match self.order_filter {
            OrderFilter::All => true,
            OrderFilter::Open => !order.redeemed,
            OrderFilter::Redeemed => order.redeemed,
        })
        .filter(|(_, order)| order_matches(order, &self.order_search))
        .map(|(index, _)| index)
        .collect()
}
}
