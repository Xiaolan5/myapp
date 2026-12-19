// 测试模块（自 lib.rs 拆出）：field_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

fn frame(ctx: &egui::Context, text: &mut String, events: Vec<egui::Event>) {
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)));
    raw.events = events;
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            soft_text_field(ui, egui::Id::new("field"), text, "hint", false, 40.0);
        });
    });
}

fn click_events() -> Vec<egui::Event> {
    vec![
        egui::Event::PointerMoved(Pos2::new(40.0, 20.0)),
        egui::Event::PointerButton {
            pos: Pos2::new(40.0, 20.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        },
        egui::Event::PointerButton {
            pos: Pos2::new(40.0, 20.0),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::default(),
        },
    ]
}

/// egui hit-tests against the previous frame's widget rects, so the field
/// needs one warm-up pass before the click can land on it.
fn focus_field(ctx: &egui::Context, text: &mut String) {
    frame(ctx, text, vec![]);
    frame(ctx, text, click_events());
    frame(ctx, text, vec![]);
}

fn text_event(s: &str) -> egui::Event {
    egui::Event::Text(s.to_owned())
}

/// A whole word arriving as a single burst must land in full.
#[test]
fn burst_of_text_is_not_truncated() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    focus_field(&ctx, &mut text);
    frame(&ctx, &mut text, vec![text_event("admin")]);
    assert_eq!(text, "admin", "one burst should append every character");
}

/// Characters arriving one per frame must accumulate, not replace.
#[test]
fn per_character_events_accumulate() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    focus_field(&ctx, &mut text);
    for ch in ["a", "d", "m", "i", "n"] {
        frame(&ctx, &mut text, vec![text_event(ch)]);
    }
    assert_eq!(text, "admin", "each keystroke should append to the buffer");
}

/// Typing across several frames with idle frames in between must keep
/// appending (nothing resets the buffer between passes).
#[test]
fn text_accumulates_across_idle_frames() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    focus_field(&ctx, &mut text);
    frame(&ctx, &mut text, vec![text_event("ad")]);
    frame(&ctx, &mut text, vec![]);
    frame(&ctx, &mut text, vec![text_event("min")]);
    assert_eq!(text, "admin", "idle frames must not drop already typed text");
}

/// Backspace removes exactly one character.
#[test]
fn backspace_deletes_one_char() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    focus_field(&ctx, &mut text);
    frame(&ctx, &mut text, vec![text_event("admin")]);
    frame(
        &ctx,
        &mut text,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }],
    );
    assert_eq!(text, "admi");
}

/// Enter is reported as a submit instead of inserted into the buffer.
#[test]
fn enter_submits_without_inserting() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    focus_field(&ctx, &mut text);
    frame(&ctx, &mut text, vec![text_event("admin")]);

    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)));
    raw.events = vec![egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::default(),
    }];
    let mut submitted = false;
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let out = soft_text_field(ui, egui::Id::new("field"), &mut text, "hint", false, 40.0);
            submitted |= out.submitted;
        });
    });
    assert!(submitted, "Enter should be reported as submitted");
    assert_eq!(text, "admin");
}

/// Two styled fields stacked in one panel keep independent ids, buffers and
/// carets: typing a burst into the lower field must land only there, and the
/// upper field must keep its own text afterwards.
#[test]
fn stacked_styled_fields_keep_separate_buffers() {
    let ctx = egui::Context::default();
    let mut user = String::new();
    let mut pass = String::new();

    let run = |events: Vec<egui::Event>, user: &mut String, pass: &mut String| {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)));
        raw.events = events;
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                soft_text_field_styled(
                    ui,
                    egui::Id::new("user"),
                    user,
                    t("用户名"),
                    false,
                    FieldStyle::new().height(40.0),
                );
                ui.add_space(8.0);
                soft_text_field_styled(
                    ui,
                    egui::Id::new("pass"),
                    pass,
                    t("密码"),
                    true,
                    FieldStyle::new().width(200.0).height(34.0),
                );
            });
        });
    };

    fn click_at(x: f32, y: f32) -> Vec<egui::Event> {
        let pos = Pos2::new(x, y);
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            },
        ]
    }

    run(vec![], &mut user, &mut pass);
    run(click_at(40.0, 70.0), &mut user, &mut pass);
    run(vec![], &mut user, &mut pass);
    run(vec![text_event("123456")], &mut user, &mut pass);
    assert_eq!(pass, "123456", "burst should land in the lower field");
    assert_eq!(user, "", "the upper field must stay untouched");

    run(click_at(40.0, 28.0), &mut user, &mut pass);
    run(vec![], &mut user, &mut pass);
    run(vec![text_event("admin")], &mut user, &mut pass);
    assert_eq!(user, "admin", "upper field receives the second burst");
    assert_eq!(pass, "123456", "lower field keeps what was typed before");
}

/// The winners page rebuilds its edit buffer every pass, so the buffer must
/// live in egui's temp storage: otherwise keystrokes vanish on the next
/// frame and the saved rules stay untouched. This mirrors winners_page.
#[test]
fn page_draft_survives_rebuild_and_leaves_saved_value_alone() {
    let ctx = egui::Context::default();
    let saved = "1024".to_owned();
    let draft_id = egui::Id::new("winners_draft");
    let mut draft_seen = String::new();

    fn click_at_end() -> Vec<egui::Event> {
        let pos = Pos2::new(300.0, 20.0);
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            },
        ]
    }

    let mut run = |events: Vec<egui::Event>| {
        let mut draft: String = ctx
            .data(|d| d.get_temp(draft_id))
            .unwrap_or_else(|| saved.clone());
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0)));
        raw.events = events;
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                soft_text_field_styled(
                    ui,
                    egui::Id::new("drawn"),
                    &mut draft,
                    "",
                    false,
                    FieldStyle::new().height(40.0).mono_size(18.0).numeric(),
                );
            });
        });
        ctx.data_mut(|d| d.insert_temp(draft_id, draft.clone()));
        draft_seen = draft;
    };

    run(vec![]);
    run(click_at_end());
    run(vec![]);
    run(vec![text_event("5678")]);

    assert_eq!(draft_seen, "10245678", "typed digits must survive repaint");
    assert_eq!(saved, "1024", "saved rules stay untouched until a save");
}

/// 点击导航栏 / 切页时调用 reset_text_focus：当场放下输入框焦点并发布新
/// epoch，之后同一输入框不再吃键，也不会把焦点和键盘抢回来。
#[test]
fn reset_text_focus_drops_focus_and_insulates_from_stale_claim() {
    let ctx = egui::Context::default();
    let mut text = String::new();
    focus_field(&ctx, &mut text);
    let id = egui::Id::new("field");
    assert!(ctx.memory(|m| m.has_focus(id)), "前提：输入框已聚焦");

    let mut epoch = focus_epoch(&ctx);
    epoch += 1;
    reset_text_focus(&ctx, epoch);
    assert!(!ctx.memory(|m| m.has_focus(id)), "点导航后输入框必须失焦");
    assert_eq!(
        focus_epoch(&ctx),
        epoch,
        "新 epoch 必须立即发布，旧 was-focused 标记随之失效"
    );

    frame(&ctx, &mut text, vec![text_event("9")]);
    assert_eq!(text, "", "失焦后的输入框不再接收按键");
    assert!(
        !ctx.memory(|m| m.has_focus(id)),
        "下一帧也不能自动把焦点抢回来"
    );
}

/// 导航栏 / 抽屉的点击判定：只认落在该区域内的点击，页面内容上的点击不算。
#[test]
fn click_inside_only_matches_clicks_within_the_bar() {
    let ctx = egui::Context::default();
    let bar = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 60.0));
    let click_at = |pos: Pos2| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            },
        ]
    };
    let run = |events: Vec<egui::Event>| {
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 400.0)));
        raw.events = events;
        let mut hit = false;
        let _ = ctx.run(raw, |ctx| {
            hit = click_inside(ctx, bar);
        });
        hit
    };

    // 先跑一帧空输入，让指针状态初始化。
    let _ = run(vec![]);
    assert!(!run(vec![]), "没有点击时不应触发");
    assert!(run(click_at(Pos2::new(100.0, 20.0))), "点导航栏内应触发");
    assert!(!run(click_at(Pos2::new(100.0, 200.0))), "点页面内容不触发");
}
