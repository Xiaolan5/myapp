// 页面模块：users（自 lib.rs 的 impl App 拆出）。
use crate::*;

impl App {
/// 用户管理 list, hand-painted against the 498pt reference width. The row
/// pencil opens the centred edit popup (see `user_edit_window`).
pub(crate) fn user_management_page(&mut self, ui: &mut egui::Ui) {
    let w = ui.available_width().min(498.0);
    let s = w / 498.0;
    let px = |v: f32| v * s;
    let rows = self.users.len();
    let (whole, _) = ui.allocate_exact_size(
        Vec2::new(w, px(120.0 + rows as f32 * 122.0 + 54.0)),
        Sense::hover(),
    );
    let painter = ui.painter().clone();
    let x0 = whole.left();
    let y0 = whole.top();
    let at = |x: f32, y: f32| Pos2::new(x0 + px(x), y0 + px(y));
    let font = |size: f32| FontId::proportional(size * s);
    // painter.text has no bold face in the bundled fonts; a second pass
    // offset by a fraction of a point gives the headline its weight.
    let bold_text = |x: f32, y: f32, value: &str, size: f32, color: Color32| {
        let pos = at(x, y);
        let f = font(size);
        painter.text(pos, Align2::LEFT_CENTER, value, f.clone(), color);
        painter.text(
            pos + Vec2::new(0.6 * s, 0.0),
            Align2::LEFT_CENTER,
            value,
            f,
            color,
        );
    };
    // A line of differently-weighted segments ("2 位数限制: 600 / 20000").
    let run = |x: f32, y: f32, parts: &[(&str, f32, Color32, bool)]| {
        let mut cursor = at(x, y).x;
        for (value, size, color, bold) in parts {
            let galley = ui.fonts(|f| f.layout_no_wrap((*value).to_owned(), font(*size), *color));
            let h = galley.size().y;
            let pos = Pos2::new(cursor, at(x, y).y - h * 0.5);
            painter.galley(pos, galley.clone(), *color);
            if *bold {
                painter.galley(pos + Vec2::new(0.6 * s, 0.0), galley.clone(), *color);
            }
            cursor += galley.size().x;
        }
    };

    let two = allocated_limit(&self.users, 2).to_string();
    let four = allocated_limit(&self.users, 4).to_string();
    let cap_two = USER_LIMIT_CAP_TWO.to_string();
    let cap_four = USER_LIMIT_CAP_FOUR.to_string();
    run(
        45.0,
        34.0,
        &[
            (t("2 位数限制: "), 15.0, INK, false),
            (two.as_str(), 18.0, INK, true),
            (" / ", 18.0, INK, true),
            (cap_two.as_str(), 18.0, INK, true),
        ],
    );
    run(
        45.0,
        66.0,
        &[
            (t("4 位数限制: "), 15.0, INK, false),
            (four.as_str(), 18.0, INK, true),
            (" / ", 18.0, INK, true),
            (cap_four.as_str(), 18.0, INK, true),
        ],
    );

    let mut open: Option<usize> = None;
    for (index, user) in self.users.iter().enumerate() {
        let top = 120.0 + index as f32 * 122.0;
        bold_text(57.0, top + 24.0, &user.name, 16.0, INK);
        let dot = if user.active { USER_GREEN } else { ENTRY_ORDER_RED };
        painter.circle_filled(at(46.0, top + 54.0), px(6.5), dot);
        painter.text(
            at(57.0, top + 54.0),
            Align2::LEFT_CENTER,
            format!("license: {} ~ {}", user.license_start, user.license_end),
            font(15.0),
            INK,
        );
        painter.text(
            at(57.0, top + 78.0),
            Align2::LEFT_CENTER,
            format!("commission: {}", user.commission),
            font(15.0),
            INK,
        );
        paint_user_pencil(&painter, at(430.0, top + 54.0), s);
        let btn = Rect::from_center_size(at(430.0, top + 54.0), Vec2::splat(px(44.0)));
        if ui
            .interact(btn, ui.id().with(("user_edit_open", index)), Sense::click())
            .clicked()
        {
            open = Some(index);
        }
        painter.line_segment(
            [at(20.0, top + 106.0), at(478.0, top + 106.0)],
            Stroke::new(1.0 * s, TBL_LINE),
        );
    }
    // Administrator-only entry for growing the account hierarchy. It sits
    // below the list so the reference's list geometry is untouched.
    let add_y = 120.0 + rows as f32 * 122.0 + 10.0;
    let add_rect = Rect::from_min_size(at(45.0, add_y), Vec2::new(px(160.0), px(34.0)));
    painter.text(
        at(45.0, add_y + 17.0),
        Align2::LEFT_CENTER,
        t("+ 新增账号"),
        font(14.0),
        USER_BLUE,
    );
    if ui
        .interact(add_rect, ui.id().with("user_add_account"), Sense::click())
        .clicked()
    {
        self.open_new_user();
    }
    if let Some(index) = open {
        self.open_user_edit(index);
    }
}

pub(crate) fn open_new_user(&mut self) {
    self.user_edit = Some(blank_user_edit(&self.users));
}

pub(crate) fn open_user_edit(&mut self, index: usize) {
    let Some(user) = self.users.get(index) else {
        return;
    };
    self.user_edit = Some(UserEdit {
        index,
        is_new: false,
        name: user.name.clone(),
        account: user.account.clone(),
        password: String::new(),
        commission: user.commission.clone(),
        limit_two: user.limit_for(2).to_string(),
        limit_four: user.limit_for(4).to_string(),
        new_digits: String::new(),
        new_limit: String::new(),
    });
}

/// Centred edit card over a dimmed page, matching 用户管理2.jpg. All the
/// geometry is scaled from the 498pt reference so it holds on a phone and
/// on a wide desktop window.
pub(crate) fn user_edit_window(&mut self, ctx: &egui::Context) {
    let Some(mut edit) = self.user_edit.take() else {
        return;
    };
    let screen = ctx.screen_rect();
    let s = (screen.width() / 498.0)
        .min((screen.height() - 40.0) / 705.0)
        .min(1.35)
        .max(0.35);
    let px = |v: f32| v * s;
    let card = Rect::from_center_size(
        Pos2::new(screen.center().x, screen.center().y + px(18.0)),
        Vec2::new(px(398.0), px(705.0)),
    );

    let scrim_clicked = egui::Area::new(egui::Id::new("user_edit_scrim"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let response = ui.allocate_rect(screen, Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_black_alpha(140));
            response.clicked()
        })
        .inner;

    let font = |size: f32| FontId::proportional(size * s);
    let at = |x: f32, y: f32| Pos2::new(card.min.x + px(x), card.min.y + px(y));
    let rect_at = |x: f32, y: f32, ww: f32, hh: f32| {
        Rect::from_min_size(at(x, y), Vec2::new(px(ww), px(hh)))
    };
    let field = |ui: &mut egui::Ui,
                 r: Rect,
                 id: &'static str,
                 value: &mut String,
                 size: f32,
                 numeric: bool| {
        let mut style = FieldStyle::new()
            .height(r.height())
            .width(r.width())
            .text_size(size)
            .underline();
        if numeric {
            style = style.numeric();
        }
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(r), |ui| {
            soft_text_field_styled(
                ui,
                egui::Id::new(("user_edit", id)),
                value,
                "",
                false,
                style,
            );
        });
    };

    let mut close = scrim_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let mut updated = false;
    let mut added = false;
    egui::Area::new(egui::Id::new("user_edit_card"))
        .order(egui::Order::Tooltip)
        .fixed_pos(card.min)
        .show(ctx, |ui| {
            let (whole, _) = ui.allocate_exact_size(card.size(), Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(whole, px(6.0), SURFACE);
            let label = |x: f32, y: f32, value: &str, size: f32, color: Color32| {
                painter.text(at(x, y), Align2::LEFT_CENTER, value, font(size), color);
            };

            label(20.0, 60.0, t("用户名"), 13.0, MUTED);
            field(ui, rect_at(20.0, 72.0, 360.0, 43.0), "name", &mut edit.name, 19.0, false);
            label(20.0, 160.0, t("账号"), 13.0, MUTED);
            field(ui, rect_at(20.0, 172.0, 360.0, 43.0), "account", &mut edit.account, 19.0, false);
            label(20.0, 265.0, t("密码"), 13.0, MUTED);
            field(ui, rect_at(20.0, 277.0, 360.0, 43.0), "password", &mut edit.password, 19.0, false);
            label(20.0, 350.0, t("佣金"), 13.0, MUTED);
            field(ui, rect_at(20.0, 362.0, 360.0, 45.0), "commission", &mut edit.commission, 19.0, true);

            label(20.0, 450.0, t("2 位数限制"), 13.0, MUTED);
            label(208.0, 450.0, t("4 位数限制"), 13.0, MUTED);
            field(ui, rect_at(20.0, 461.0, 168.0, 44.0), "limit_two", &mut edit.limit_two, 19.0, true);
            field(ui, rect_at(208.0, 461.0, 172.0, 44.0), "limit_four", &mut edit.limit_four, 19.0, true);
            // Extra digit quotas (anything other than 2/4) are listed here;
            // with the seeded data this line stays empty, as in the reference.
            let extras: Vec<String> = self
                .users
                .get(edit.index)
                .map(|u| {
                    u.limits
                        .iter()
                        .filter(|l| l.digits != 2 && l.digits != 4)
                        .map(|l| crate::tf!("{} 位数限制 {}", l.digits, l.limit))
                        .collect()
                })
                .unwrap_or_default();
            if !extras.is_empty() {
                painter.text(
                    at(20.0, 523.0),
                    Align2::LEFT_CENTER,
                    extras.join(" · "),
                    font(11.5),
                    MUTED,
                );
            }

            let update_btn = rect_at(158.0, 537.0, 82.0, 49.0);
            painter.rect_filled(update_btn, px(6.0), USER_BLUE);
            painter.text(
                update_btn.center(),
                Align2::CENTER_CENTER,
                if edit.is_new { t("新增") } else { t("更新") },
                font(16.0),
                Color32::WHITE,
            );
            if ui
                .interact(update_btn, ui.id().with("user_update"), Sense::click())
                .clicked()
            {
                updated = true;
            }

            label(20.0, 650.0, t("位数"), 17.0, INK);
            label(208.0, 650.0, t("限制"), 17.0, INK);
            field(ui, rect_at(20.0, 662.0, 158.0, 24.0), "new_digits", &mut edit.new_digits, 15.0, true);
            field(ui, rect_at(208.0, 662.0, 72.0, 24.0), "new_limit", &mut edit.new_limit, 15.0, true);
            let plus_btn = rect_at(298.0, 635.0, 82.0, 42.0);
            painter.rect_filled(plus_btn, px(6.0), USER_BLUE);
            painter.text(
                plus_btn.center(),
                Align2::CENTER_CENTER,
                "+",
                font(24.0),
                Color32::WHITE,
            );
            if ui
                .interact(plus_btn, ui.id().with("user_add_limit"), Sense::click())
                .clicked()
            {
                added = true;
            }
        });

    if updated {
        let account_name = edit.account.trim().to_owned();
        let name = edit.name.trim().to_owned();
        if account_name.is_empty() || name.is_empty() {
            self.toast = Some(t("请填写用户名和账号").to_owned());
        } else if edit.is_new {
            if self
                .accounts
                .iter()
                .any(|a| a.username.eq_ignore_ascii_case(&account_name))
            {
                self.toast = Some(t("账号已存在").to_owned());
            } else {
                let default_password = edit.password.is_empty();
                let plain = if default_password {
                    "123456".to_owned()
                } else {
                    edit.password.clone()
                };
                self.accounts.push(Account {
                    username: account_name.clone(),
                    // 只保存带盐哈希，明文不落库、不上云。
                    password: password::hash_new_password(&plain),
                    store: if self.current_store.is_empty() {
                        "中心店".to_owned()
                    } else {
                        self.current_store.clone()
                    },
                    role: AccountRole::Employee,
                });
                let mut user = ManagedUser {
                    name,
                    account: account_name.clone(),
                    commission: edit.commission.clone(),
                    license_start: "2/6/2026".to_owned(),
                    license_end: "2/6/2027".to_owned(),
                    active: true,
                    limits: Vec::new(),
                };
                user.set_limit(2, parse_user_u32(&edit.limit_two));
                user.set_limit(4, parse_user_u32(&edit.limit_four));
                self.users.push(user);
                self.save_account_hierarchy();
                self.toast = Some(if default_password {
                    crate::tf!("员工账号 {account_name} 已创建（默认密码 123456）", account_name)
                } else {
                    crate::tf!("员工账号 {account_name} 已创建", account_name)
                });
                close = true;
            }
        } else {
            let old_account = self
                .users
                .get(edit.index)
                .map(|u| u.account.clone())
                .unwrap_or_default();
            // 登录账号大小写不敏感匹配，改名时不能改成与别人仅大小写不同的账号。
            let clash = self.accounts.iter().any(|a| {
                a.username != old_account && a.username.eq_ignore_ascii_case(&account_name)
            });
            if clash {
                self.toast = Some(t("账号已存在").to_owned());
            } else {
                if let Some(user) = self.users.get_mut(edit.index) {
                    user.name = name;
                    user.account = account_name.clone();
                    user.commission = edit.commission.clone();
                    user.set_limit(2, parse_user_u32(&edit.limit_two));
                    user.set_limit(4, parse_user_u32(&edit.limit_four));
                }
                // The parent login row owns the key: renaming it here keeps
                // manage_users / user_limits aligned (both use `account`).
                if let Some(account) = self.accounts.iter_mut().find(|a| a.username == old_account) {
                    account.username = account_name.clone();
                    account.role = AccountRole::Employee;
                    if !edit.password.is_empty() {
                        account.password = password::hash_new_password(&edit.password);
                    }
                } else {
                    let plain = if edit.password.is_empty() {
                        "123456".to_owned()
                    } else {
                        edit.password.clone()
                    };
                    self.accounts.push(Account {
                        username: account_name.clone(),
                        password: password::hash_new_password(&plain),
                        store: if self.current_store.is_empty() {
                            "中心店".to_owned()
                        } else {
                            self.current_store.clone()
                        },
                        role: AccountRole::Employee,
                    });
                }
                self.save_account_hierarchy();
                self.toast = Some(t("用户资料已更新").to_owned());
                close = true;
            }
        }
    }
    if added {
        let digits = parse_user_u32(&edit.new_digits);
        if digits > 0 && !edit.new_limit.trim().is_empty() {
            let limit = parse_user_u32(&edit.new_limit);
            if let Some(user) = self.users.get_mut(edit.index) {
                user.set_limit(digits, limit);
            }
            if digits == 2 {
                edit.limit_two = limit.to_string();
            }
            if digits == 4 {
                edit.limit_four = limit.to_string();
            }
            edit.new_digits.clear();
            edit.new_limit.clear();
            sync_ime_host("");
            // While a brand-new account is still unsaved there is no parent
            // row for the quota; the 2/4-digit columns carry it until 新增.
            if !edit.is_new {
                self.save_account_hierarchy();
            }
            self.toast = Some(crate::tf!("已设置 {digits} 位数限制 {limit}", digits, limit));
        } else {
            self.toast = Some(t("请填写位数和限制").to_owned());
        }
    }
    if close {
        ctx.memory_mut(|m| m.stop_text_input());
        ctx.output_mut(|o| o.ime = None);
        #[cfg(target_os = "android")]
        ime::force_hide();
    } else {
        self.user_edit = Some(edit);
    }
}
}
