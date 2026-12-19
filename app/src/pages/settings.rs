// 页面模块：settings（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
pub(crate) fn settings_page(&mut self, ui: &mut egui::Ui) {
    // 员工账号没有规则设置权限：页面仍可进入查看，但价格、限购、赔率、
    // 云同步配置与备份恢复全部只读禁用；导出备份与检查更新不受影响。
    let can_edit = settings_editable(self.current_role());
    if !can_edit {
        Frame::new()
            .fill(Color32::from_rgb(255, 244, 224))
            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(230, 170, 80)))
            .corner_radius(8.0)
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(t("员工账号仅可查看规则设置，不能修改"))
                        .size(12.0)
                        .color(Color32::from_rgb(120, 72, 12)),
                );
            });
        ui.add_space(10.0);
    }
    let event_name = self.rules.event_name.clone();
    let mut price_two = self.rules.price_two;
    let mut price_four = self.rules.price_four;
    let mut limit_two = self.rules.limit_two;
    let mut limit_four = self.rules.limit_four;
    let mut seller_commission = self.rules.seller_commission;
    let mut chance_first = self.rules.chance_first;
    let mut chance_second = self.rules.chance_second;
    let mut chance_third = self.rules.chance_third;
    let mut four_first_full = self.rules.four_first_full;
    let mut four_first_three = self.rules.four_first_three;
    let mut four_first_two = self.rules.four_first_two;
    let mut four_first_last = self.rules.four_first_last;
    let mut four_second_full = self.rules.four_second_full;
    let mut four_second_three = self.rules.four_second_three;
    let mut four_second_two = self.rules.four_second_two;
    let mut four_third_full = self.rules.four_third_full;
    let mut four_third_three = self.rules.four_third_three;
    let mut four_third_two = self.rules.four_third_two;
    two_panels(
        ui,
        |ui| {
            if !can_edit {
                ui.disable();
            }
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(8.0)
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    section_heading(ui, t("价格与限购"), t("用于当前会话"));
                    ui.add_space(12.0);
                    settings_number_row(ui, t("2 位数单价"), &mut price_two, "$", 0.5);
                    settings_number_row(ui, t("4 位数单价"), &mut price_four, "$", 0.5);
                    settings_u32_row(ui, t("2 位数限购"), &mut limit_two, t("张"));
                    settings_u32_row(ui, t("4 位数限购"), &mut limit_four, t("张"));
                    settings_percent_row(ui, t("门店佣金"), &mut seller_commission);
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(crate::tf!("当前事件：{}", event_name))
                            .size(11.0)
                            .color(MUTED),
                    );
                });
        },
        |ui| {
            if !can_edit {
                ui.disable();
            }
            Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0_f32, BORDER))
                .corner_radius(8.0)
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    section_heading(ui, t("奖项奖金"), t("普通场基础规则"));
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(t("Chance · 2 位数"))
                            .size(11.5)
                            .strong()
                            .color(TEAL),
                    );
                    settings_number_row(ui, t("一标后两位"), &mut chance_first, "$", 1.0);
                    settings_number_row(ui, t("二标后两位"), &mut chance_second, "$", 1.0);
                    settings_number_row(ui, t("三标后两位"), &mut chance_third, "$", 1.0);
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(t("Billete · 4 位数一标"))
                            .size(11.5)
                            .strong()
                            .color(GOLD),
                    );
                    settings_number_row(ui, t("4 位全中"), &mut four_first_full, "$", 5.0);
                    settings_number_row(
                        ui,
                        t("前 3 位"),
                        &mut four_first_three,
                        "$",
                        1.0,
                    );
                    settings_number_row(ui, t("前 2 位"), &mut four_first_two, "$", 1.0);
                    settings_number_row(ui, t("前 1 位"), &mut four_first_last, "$", 1.0);
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(t("Billete · 4 位数二标"))
                            .size(11.5)
                            .strong()
                            .color(TEAL),
                    );
                    settings_number_row(ui, t("4 位全中"), &mut four_second_full, "$", 5.0);
                    settings_number_row(
                        ui,
                        t("前 3 位"),
                        &mut four_second_three,
                        "$",
                        1.0,
                    );
                    settings_number_row(ui, t("前 2 位"), &mut four_second_two, "$", 1.0);
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(t("Billete · 4 位数三标"))
                            .size(11.5)
                            .strong()
                            .color(BLUE),
                    );
                    settings_number_row(ui, t("4 位全中"), &mut four_third_full, "$", 5.0);
                    settings_number_row(
                        ui,
                        t("前 3 位"),
                        &mut four_third_three,
                        "$",
                        1.0,
                    );
                    settings_number_row(ui, t("前 2 位"), &mut four_third_two, "$", 1.0);
                });
        },
    );
    // 只有管理员才能把规则改动写回内存状态（员工端控件已禁用，这里再兜一道）。
    if can_edit {
        self.rules.price_two = price_two;
        self.rules.price_four = price_four;
        self.rules.limit_two = limit_two;
        self.rules.limit_four = limit_four;
        self.rules.seller_commission = seller_commission;
        self.rules.chance_first = chance_first;
        self.rules.chance_second = chance_second;
        self.rules.chance_third = chance_third;
        self.rules.four_first_full = four_first_full;
        self.rules.four_first_three = four_first_three;
        self.rules.four_first_two = four_first_two;
        self.rules.four_first_last = four_first_last;
        self.rules.four_second_full = four_second_full;
        self.rules.four_second_three = four_second_three;
        self.rules.four_second_two = four_second_two;
        self.rules.four_third_full = four_third_full;
        self.rules.four_third_three = four_third_three;
        self.rules.four_third_two = four_third_two;
    }

    ui.add_space(16.0);
    {
        let mut url = self.sync_url.clone();
        let mut token = self.sync_token.clone();
        let mut enabled = self.sync_enabled;
        let status = self.sync.status();
        let mut push_now = false;
        let mut retry_dead = false;
        let mut show_dead = false;
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                if !can_edit {
                    ui.disable();
                }
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(t("云同步")).size(14.0).strong().color(INK));
                        ui.label(
                            RichText::new(status.summary()).size(11.0).color(MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let color = if !status.configured || !enabled {
                            MUTED
                        } else if !status.last_error.is_empty() {
                            CORAL
                        } else {
                            TEAL
                        };
                        let label = if enabled && status.configured {
                            t("● 已启用")
                        } else {
                            t("○ 未启用")
                        };
                        ui.label(RichText::new(label).size(11.0).color(color));
                    });
                });
                ui.add_space(10.0);
                field_label(ui, t("服务器地址"));
                soft_text_field_styled(
                    ui,
                    egui::Id::new("sync_url"),
                    &mut url,
                    sync::DEFAULT_BASE_URL,
                    false,
                    FieldStyle::new().height(38.0).text_size(12.0),
                );
                ui.add_space(8.0);
                field_label(ui, t("同步令牌"));
                soft_text_field_styled(
                    ui,
                    egui::Id::new("sync_token"),
                    &mut token,
                    t("在 cloudflare/.dev.vars 的 SYNC_TOKEN"),
                    true,
                    FieldStyle::new().height(38.0).text_size(12.0),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let toggle = if enabled { t("关闭同步") } else { t("启用同步") };
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(toggle).size(12.0).color(Color32::WHITE),
                            )
                            .fill(if enabled { MUTED } else { TEAL })
                            .corner_radius(7.0)
                            .min_size(Vec2::new(96.0, 34.0)),
                        )
                        .clicked()
                    {
                        enabled = !enabled;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t("立即同步")).size(12.0).color(TEAL),
                            )
                            .fill(SURFACE)
                            .stroke(Stroke::new(1.0_f32, TEAL))
                            .corner_radius(7.0)
                            .min_size(Vec2::new(96.0, 34.0)),
                        )
                        .clicked()
                    {
                        push_now = true;
                    }
                });
                if status.dead > 0 {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(crate::tf!("{} 行被云端反复拒收", status.dead))
                                .size(11.0)
                                .color(CORAL),
                        );
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(t("查看明细")).size(11.0).color(TEAL),
                                )
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0_f32, TEAL))
                                .corner_radius(6.0)
                                .min_size(Vec2::new(78.0, 30.0)),
                            )
                            .clicked()
                        {
                            show_dead = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(t("重试死信")).size(11.0).color(CORAL),
                                )
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0_f32, CORAL))
                                .corner_radius(6.0)
                                .min_size(Vec2::new(78.0, 30.0)),
                            )
                            .clicked()
                        {
                            retry_dead = true;
                        }
                    });
                }
            });

        if can_edit {
            let changed = url != self.sync_url
                || token != self.sync_token
                || enabled != self.sync_enabled;
            self.sync_url = url;
            self.sync_token = token;
            self.sync_enabled = enabled;
            if changed {
                if let Some(connection) = self.db.as_ref() {
                    save_setting(connection, "sync_url", &self.sync_url);
                    save_setting(connection, "sync_token", &self.sync_token);
                    save_setting(
                        connection,
                        "sync_enabled",
                        if self.sync_enabled { "1" } else { "0" },
                    );
                }
                self.toast = Some(if self.sync_token.trim().is_empty() {
                    t("云同步已保存，但还缺令牌").to_owned()
                } else if self.sync_enabled {
                    t("云同步已开启，正在后台推送").to_owned()
                } else {
                    t("云同步已关闭").to_owned()
                });
                self.sync.wake();
            }
            if push_now {
                self.sync.sync_now();
                self.toast = Some(t("正在推送并拉取…").to_owned());
            }
            if retry_dead {
                let moved = sync::retry_dead_letters(&database_path());
                self.sync.wake();
                self.toast = Some(crate::tf!("已把 {moved} 行死信放回队列", moved));
            }
            if show_dead {
                self.dead_letters = sync::dead_letters(&database_path());
                self.dead_letter_window = true;
            }
        }
    }

    // 数据备份：把订单、开奖记录、规则与账号哈希导出成 JSON 文件，也可从备份恢复。
    ui.add_space(12.0);
    {
        let mut export_backup = false;
        let mut open_restore = false;
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(t("数据备份")).size(14.0).strong().color(INK),
                );
                ui.label(
                    RichText::new(t("导出订单、开奖记录、规则与账号到 JSON 文件，或从备份恢复"))
                        .size(11.0)
                        .color(MUTED),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.scope(|ui| {
                        if !can_edit {
                            ui.disable();
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(t("从备份恢复")).size(12.0).color(TEAL),
                                )
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0_f32, TEAL))
                                .corner_radius(7.0)
                                .min_size(Vec2::new(104.0, 34.0)),
                            )
                            .clicked()
                        {
                            open_restore = true;
                        }
                    });
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t("导出备份")).size(12.0).color(TEAL),
                            )
                            .fill(SURFACE)
                            .stroke(Stroke::new(1.0_f32, TEAL))
                            .corner_radius(7.0)
                            .min_size(Vec2::new(104.0, 34.0)),
                        )
                        .clicked()
                    {
                        export_backup = true;
                    }
                });
            });
        if export_backup {
            self.export_backup();
        }
        if open_restore {
            self.open_restore_window();
        }
    }

    // 页面底部：查看当前版本号，并可在弹窗里检查是否有新版本。
    ui.add_space(12.0);
    {
        let mut open_version = false;
        Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(8.0)
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(t("查看当前版本号")).size(14.0).strong().color(INK),
                        );
                        ui.label(
                            RichText::new(crate::tf!(
                                "当前版本 v{}（版本号 {}）",
                                APP_VERSION_NAME,
                                APP_VERSION_CODE
                            ))
                            .size(11.0)
                            .color(MUTED),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(t("检查更新")).size(12.0).color(TEAL),
                                )
                                .fill(SURFACE)
                                .stroke(Stroke::new(1.0_f32, TEAL))
                                .corner_radius(7.0)
                                .min_size(Vec2::new(96.0, 34.0)),
                            )
                            .clicked()
                        {
                            open_version = true;
                        }
                    });
                });
            });
        if open_version {
            self.open_version_window();
        }
    }
    ui.add_space(20.0);
}
}
