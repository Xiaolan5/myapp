// 页面模块：receipt（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
pub(crate) fn render_receipt(&self, ui: &mut egui::Ui, order: &Order) {
    let receipt = self.receipt_text(order);
    ui.label(RichText::new(receipt).monospace().size(12.0).color(INK));
}

pub(crate) fn receipt_text(&self, order: &Order) -> String {
    let (date, time) = order
        .date
        .split_once(' ')
        .map(|(date, time)| (date.to_owned(), time.to_owned()))
        .unwrap_or_else(|| (order.date.clone(), String::new()));
    let mut lines = vec![
        "buenas suerte".to_owned(),
        format!("{date} {time}"),
        format!("FacturaID: {}", order.id),
        format!("Tiempo: {time}"),
        format!("VendedorID: {}", order.seller),
        "Efectivo: $0.00".to_owned(),
        "Precio: $0.25".to_owned(),
        "--------------------------------".to_owned(),
        "Numero  Cantidad  Subtotal".to_owned(),
    ];
    for ticket in &order.tickets {
        let price = match ticket.kind {
            TicketKind::TwoDigit => self.rules.price_two,
            TicketKind::FourDigit => self.rules.price_four,
        };
        let subtotal = ticket.quantity as f64 * price;
        lines.push(format!(
            "{:<7} {:<8} {:>8}",
            ticket.number,
            ticket.quantity,
            money(subtotal)
        ));
    }
    lines.push("--------------------------------".to_owned());
    lines.push(format!("Precio Total: {}", money(order.total)));
    lines.push(format!("Total: {}", money(order.total)));
    lines.push("Firma: __________________".to_owned());
    lines.push("Confirmed".to_owned());
    lines.push("Guarde su recibo para el canje".to_owned());
    lines.join("\n")
}

pub(crate) fn print_order_ticket(&mut self, order: &Order) {
    let receipt = self.receipt_text(order);
    #[cfg(target_os = "android")]
    {
        let bytes = escpos_receipt(&receipt);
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
        if std::fs::write(&path, &receipt).is_ok() {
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
