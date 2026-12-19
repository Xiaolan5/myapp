// 测试模块（自 lib.rs 拆出）：order_enter_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

/// Enter reaches the order page from three places: the field's own submit
/// flag, the injected egui key event, and the direct Android IME channel.
/// They must collapse to ONE request per frame, otherwise one key press
/// would add the same number twice.
#[test]
fn enter_channels_collapse_to_one_submit() {
    let combos = [
        (false, false, false, false),
        (true, false, false, true),
        (false, true, false, true),
        (false, false, true, true),
        (true, true, false, true),
        (true, false, true, true),
        (false, true, true, true),
        (true, true, true, true),
    ];
    for (field, key_event, ime, expected) in combos {
        assert_eq!(
            App::order_submit_requested(field, key_event, ime),
            expected,
            "field={field} key={key_event} ime={ime}"
        );
    }
}

/// 备注弹窗里按回车：桌面键盘事件（submitted）与 Android 输入法直连
/// （ime_enter）任一到达都应确认并收起弹窗，备注显示到备注框。
#[test]
fn remark_enter_confirms_dialog() {
    assert!(!App::remark_dialog_confirmed(false, false));
    assert!(App::remark_dialog_confirmed(true, false));
    assert!(App::remark_dialog_confirmed(false, true));
    assert!(App::remark_dialog_confirmed(true, true));
}

/// 备注框展示：空备注继续显示占位「备注」，非空备注压成单行。
#[test]
fn remark_box_text_collapses_blank_and_newlines() {
    assert_eq!(remark_box_text(""), None);
    assert_eq!(remark_box_text("  \n\t "), None);
    assert_eq!(remark_box_text("放门口"), Some("放门口".to_owned()));
    assert_eq!(
        remark_box_text("放门口\n谢谢"),
        Some("放门口 谢谢".to_owned())
    );
}

/// 落单页键盘弹出时上方内容平滑上移：首帧只挪一小步、单调逼近目标、
/// 不越过目标，最终收敛；目标变回 0 时平滑回落并精确归零。
#[test]
fn new_order_shift_eases_toward_target() {
    let dt = 1.0 / 60.0;
    let first = animate_shift(0.0, 100.0, dt);
    assert!(first > 0.0 && first < 30.0, "first={first}");
    let mut current = 0.0_f32;
    for _ in 0..240 {
        let next = animate_shift(current, 100.0, dt);
        assert!(next >= current, "must not move back");
        assert!(next <= 100.0, "must not overshoot");
        current = next;
    }
    assert!((current - 100.0).abs() < 0.01, "current={current}");
    let back = animate_shift(100.0, 0.0, dt);
    assert!(back < 100.0 && back > 0.0);
    assert_eq!(animate_shift(0.2, 0.0, dt), 0.0);
}
