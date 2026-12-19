// 页面模块：receipt（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
pub(crate) fn render_receipt(&self, ui: &mut egui::Ui, order: &Order) {
    let receipt = self.receipt_text(order);
    for line in receipt.lines() {
        if line == RECEIPT_QR_MARKER {
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 126.0), Sense::hover());
            paint_receipt_qr(
                ui.painter(),
                Rect::from_center_size(rect.center(), Vec2::splat(116.0)),
                &order_qr_payload(order),
            );
        } else {
            ui.label(RichText::new(line).monospace().size(12.0).color(INK));
        }
    }
}

pub(crate) fn receipt_text(&self, order: &Order) -> String {
    receipt_lines(&self.rules, order).join("\n")
}

pub(crate) fn print_order_ticket(&mut self, order: &Order) {
    let receipt = self.receipt_text(order);
    #[cfg(target_os = "android")]
    {
        let payload = order_qr_payload(order);
        let qr_payload = self.rules.qr_enabled.then_some(payload.as_str());
        let bytes = escpos_receipt_with_qr(&receipt, qr_payload);
        if self.printer_connected {
            printer::print_bytes(&bytes);
            self.toast = Some(t("正在发送到打印机…").to_owned());
        } else if let Some(address) =
            printer_device_addr(&self.printer_device).map(str::to_owned)
        {
            // App 重启后本机设置里还留着设备地址但 socket 已断：先自动重连，
            // 连上后由 `handle_printer_events` 把这份小票发出去。
            self.printer_pending_print = Some(bytes);
            self.printer_connecting =
                Some(printer_device_name(&self.printer_device).to_owned());
            self.toast = Some(t("正在连接打印机…").to_owned());
            printer::connect(&address);
        } else {
            self.toast = Some(t("请先在蓝牙打印页连接打印设备").to_owned());
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let path = std::env::temp_dir().join(format!("sanbiao_receipt_{}.txt", order.id));
        let printable = receipt.replace(
            RECEIPT_QR_MARKER,
            &format!("QR: {}", order_qr_payload(order)),
        );
        if std::fs::write(&path, &printable).is_ok() {
            let _ = std::process::Command::new("notepad")
                .arg("/p")
                .arg(&path)
                .spawn();
            self.toast = Some(t("小票已发送到系统默认打印机").to_owned());
        } else {
            self.toast = Some(t("打印内容生成失败").to_owned());
        }
    }
}
}
