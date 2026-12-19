// 页面模块：bluetooth（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
/// 蓝牙打印全屏页：显示当前连接状态、可选设备列表，连接/断开即写回
/// 本机 `printer_device`（只存本机，不随云同步）。真实配对在系统蓝牙里完成。
pub(crate) fn bluetooth_page(&mut self, ui: &mut egui::Ui) {
    let connected = self.printer_device.clone();
    let connected_name = printer_device_name(&connected).to_owned();
    let connecting_name = self.printer_connecting.clone();
    let mut connect_to: Option<(String, String)> = None;
    let mut disconnect = false;
    let mut open_settings = false;
    let mut refresh = false;

    // 进入蓝牙页首次自动拉取系统里已配对的设备（Android）。
    #[cfg(target_os = "android")]
    if !self.printer_list_loaded {
        self.printer_list_loaded = true;
        printer::list_devices();
    }
    // 桌面端没有蓝牙栈：未用 --demo-printer 预置设备时沿用演示设备列表。
    let devices: Vec<(String, String)> =
        if self.printer_devices.is_empty() && !cfg!(target_os = "android") {
            BLUETOOTH_PRINTERS
                .iter()
                .map(|name| ((*name).to_owned(), String::new()))
                .collect()
        } else {
            self.printer_devices.clone()
        };

    let width = ui.available_width().min(560.0);
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(10.0)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(width - 32.0);
            ui.label(RichText::new(t("打印设备")).size(15.0).strong().color(INK));
            ui.add_space(10.0);

            // ── 当前连接状态 ──────────────────────────────────────────
            egui::Frame::new()
                .fill(if connected.is_empty() { BLUE_SOFT } else { TEAL_SOFT })
                .corner_radius(10.0)
                .inner_margin(Margin::symmetric(14, 12))
                .show(ui, |ui| {
                    if connected.is_empty() {
                        ui.label(
                            RichText::new(t("尚未连接打印设备"))
                                .size(14.0)
                                .strong()
                                .color(INK),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(t("连接后才能打印落单记录里的小票"))
                                .size(11.5)
                                .color(MUTED),
                        );
                    } else {
                        ui.label(
                            RichText::new(crate::tf!(
                                "已连接：{connected}",
                                td(&connected_name)
                            ))
                            .size(14.0)
                            .strong()
                            .color(INK),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(t("可以打印落单记录里的小票了"))
                                .size(11.5)
                                .color(MUTED),
                        );
                        ui.add_space(8.0);
                        if ui
                            .add_sized(
                                [ui.available_width(), 32.0],
                                egui::Button::new(
                                    RichText::new(t("断开连接")).size(12.5).color(CORAL),
                                )
                                .fill(SURFACE)
                                .corner_radius(7.0),
                            )
                            .clicked()
                        {
                            disconnect = true;
                        }
                    }
                });

            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t("可选设备")).size(13.0).strong().color(INK));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t("刷新设备")).size(11.5).color(BLUE),
                            )
                            .frame(false),
                        )
                        .clicked()
                    {
                        refresh = true;
                    }
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(t("请先在系统蓝牙中完成配对，再在此连接。"))
                    .size(11.0)
                    .color(MUTED),
            );
            ui.add_space(8.0);

            if devices.is_empty() {
                ui.label(
                    RichText::new(t("未发现已配对的蓝牙设备，请先在系统蓝牙中配对打印机"))
                        .size(12.0)
                        .color(MUTED),
                );
                ui.add_space(4.0);
            }
            for (name, address) in &devices {
                let is_current = !connected.is_empty() && *name == connected_name;
                let is_connecting = connecting_name.as_deref() == Some(name.as_str());
                egui::Frame::new()
                    .fill(BG)
                    .corner_radius(8.0)
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(td(name)).size(12.5).color(INK));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if is_current {
                                    ui.label(RichText::new(t("使用中")).size(11.0).color(TEAL));
                                } else if is_connecting {
                                    ui.label(
                                        RichText::new(t("连接中…")).size(11.0).color(MUTED),
                                    );
                                } else if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(t("连接")).size(11.5).color(Color32::WHITE),
                                        )
                                        .fill(BLUE)
                                        .corner_radius(6.0),
                                    )
                                    .clicked()
                                {
                                    connect_to = Some((name.clone(), address.clone()));
                                }
                            });
                        });
                    });
                ui.add_space(6.0);
            }

            ui.add_space(10.0);
            if ui
                .add_sized(
                    [ui.available_width(), 34.0],
                    egui::Button::new(
                        RichText::new(t("打开系统蓝牙设置")).size(12.0).strong(),
                    )
                    .corner_radius(7.0),
                )
                .clicked()
            {
                open_settings = true;
            }
        });

    if refresh {
        #[cfg(target_os = "android")]
        {
            self.printer_list_loaded = true;
            printer::list_devices();
        }
        #[cfg(not(target_os = "android"))]
        {
            self.toast = Some(t("桌面端请使用演示设备列表").to_owned());
        }
    }
    if let Some((name, address)) = connect_to {
        if cfg!(target_os = "android") {
            self.printer_connecting = Some(name.clone());
            self.toast = Some(crate::tf!("正在连接打印机：{name}", td(&name)));
            printer::connect(&address);
        } else {
            self.printer_device = name.clone();
            self.toast = Some(crate::tf!("已连接打印设备：{name}", td(&name)));
        }
    }
    if disconnect {
        let _ = self.disconnect_printer();
        self.toast = Some(t("已断开打印设备").to_owned());
    }
    if open_settings {
        self.open_bluetooth_settings();
    }
}

/// 断开当前打印设备：清空本机 `printer_device`（persist 会随之下发清空并落盘）
/// 并通知 Android 侧关闭蓝牙 socket。返回断开前是否已连接 / 连接中。
pub(crate) fn disconnect_printer(&mut self) -> bool {
    let was_linked = reset_printer_link(
        &mut self.printer_device,
        &mut self.printer_connected,
        &mut self.printer_connecting,
        &mut self.printer_pending_print,
    );
    if was_linked {
        printer::disconnect();
    }
    was_linked
}

pub(crate) fn open_bluetooth_settings(&mut self) {
    #[cfg(target_os = "android")]
    {
        // 跳系统蓝牙设置页，让用户配对打印机；配对完回到蓝牙页点「刷新设备」。
        printer::open_settings();
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg("ms-settings:bluetooth")
            .spawn();
    }
}
}
