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
