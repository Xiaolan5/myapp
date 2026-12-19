// 测试模块（自 lib.rs 拆出）：monthly_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

#[test]
fn chinese_month_names_map_to_calendar_months() {
    assert_eq!(month_index("一月"), 1);
    assert_eq!(month_index("六月"), 6);
    assert_eq!(month_index("十二月"), 12);
    assert_eq!(month_index("未知"), 12, "an unknown label falls back to December");
    assert_eq!(month_prefix("2026", 1), "2026-01");
    assert_eq!(month_prefix("2026", 12), "2026-12");
}

#[test]
fn balance_is_sales_minus_winnings_and_commission() {
    let december = MonthlyTotals {
        sales: 962.0,
        winnings: 442.0,
        commission: 127.56,
    };
    assert!((december.expense() - 569.56).abs() < 1e-9);
    assert!((december.balance() - 392.44).abs() < 1e-9);

    let mut year = MonthlyTotals::default();
    year.add(december);
    year.add(MonthlyTotals {
        sales: 100.0,
        winnings: 20.0,
        commission: 5.0,
    });
    assert!((year.sales - 1062.0).abs() < 1e-9);
    assert!((year.expense() - 594.56).abs() < 1e-9);
    assert!((year.balance() - 467.44).abs() < 1e-9);
}

#[test]
fn monthly_figures_keep_two_decimals_without_negative_zero() {
    assert_eq!(balboa(962.0), "B/. 962.00");
    assert_eq!(balboa(39396.5), "B/. 39396.50");
    assert_eq!(balboa(-0.001), "B/. 0.00");
    assert_eq!(monthly_figure(-383.27), "-383.27");
    assert_eq!(monthly_figure(0.0), "0.00");
    assert_eq!(monthly_figure(-0.001), "0.00");
}
