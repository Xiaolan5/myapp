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
