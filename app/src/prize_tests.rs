// 测试模块（自 lib.rs 拆出）：prize_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

/// A four-digit ticket is only paid when its leading digits match the draw.
/// Matching the tail ("last two digits") must not produce a prize.
#[test]
fn billete_matches_only_from_the_first_digit() {
    assert_eq!(billete_level("1024", "1024", 0), Some(4));
    assert_eq!(billete_level("1025", "1024", 0), Some(3));
    assert_eq!(billete_level("1035", "1024", 0), Some(2));
    assert_eq!(billete_level("1999", "1024", 0), Some(1));
    assert_eq!(billete_level("9924", "1024", 0), None, "tail 24 must not pay");
    assert_eq!(billete_level("9824", "1024", 0), None, "tail 24 must not pay");
    assert_eq!(billete_level("8324", "1024", 0), None, "tail 24 must not pay");
}

/// A two-digit hit pays the fixed prize, independent of the ticket price.
#[test]
fn chance_pays_fixed_prize_not_scaled_by_price() {
    let mut rules = Rules::default();
    rules.price_two = 0.25;
    assert_eq!(chance_prize(&rules, "24", 1), 56.0);
    assert_eq!(chance_prize(&rules, "24", 3), 168.0);
    assert_eq!(chance_prize(&rules, "08", 2), 24.0);
    assert_eq!(chance_prize(&rules, "51", 1), 8.0);
    assert_eq!(chance_prize(&rules, "99", 1), 0.0);
}

/// One two-digit line collects the prize from every draw it matches: with
/// draws 3321 / 2121 / 4421 all ending in 21, a single ticket on 21 pays
/// 56 + 12 + 8 = 76, and each breakdown row keeps its own amount.
#[test]
fn chance_collects_every_matching_draw() {
    let mut rules = Rules::default();
    rules.drawn_first = "3321".to_owned();
    rules.drawn_second = "2121".to_owned();
    rules.drawn_third = "4421".to_owned();

    assert_eq!(chance_prize(&rules, "21", 1), 76.0);
    assert_eq!(chance_prize(&rules, "21", 3), 228.0);

    assert_eq!(chance_place_prize(&rules, "21", 1, 0), 56.0);
    assert_eq!(chance_place_prize(&rules, "21", 1, 1), 12.0);
    assert_eq!(chance_place_prize(&rules, "21", 1, 2), 8.0);

    assert_eq!(chance_prize(&rules, "99", 1), 0.0);
    assert_eq!(chance_prize(&rules, "33", 1), 0.0, "leading digits must not pay");
}
