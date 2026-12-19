// 测试模块（自 lib.rs 拆出）：cjk_font_tests
// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。

use super::*;

/// 造一个最小 TTC：每个 face 只有一张 name 表（Windows UTF-16BE 的 family 名）。
fn build_ttc(families: &[&str]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"ttcf");
    out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    out.extend_from_slice(&(families.len() as u32).to_be_bytes());
    for _ in families {
        out.extend_from_slice(&0_u32.to_be_bytes());
    }
    for (i, family) in families.iter().enumerate() {
        let face = out.len();
        out[12 + i * 4..12 + i * 4 + 4].copy_from_slice(&(face as u32).to_be_bytes());
        // sfnt header：version + numTables=1 + searchRange/entrySelector/rangeShift
        out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
        out.extend_from_slice(&1_u16.to_be_bytes());
        out.extend_from_slice(&[0_u8; 6]);
        // 表目录：tag=name，offset 指向文件绝对偏移
        let rec = out.len();
        out.extend_from_slice(b"name");
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        out.extend_from_slice(&0_u32.to_be_bytes());
        let name_at = out.len();
        out[rec + 8..rec + 12].copy_from_slice(&(name_at as u32).to_be_bytes());
        // name 表：format=0, count=1, stringOffset=18
        let utf16: Vec<u8> = family
            .encode_utf16()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        out.extend_from_slice(&0_u16.to_be_bytes());
        out.extend_from_slice(&1_u16.to_be_bytes());
        out.extend_from_slice(&18_u16.to_be_bytes());
        // 记录：platform=3, encoding=1, language=0x0409, nameID=1, len, offset=0
        out.extend_from_slice(&3_u16.to_be_bytes());
        out.extend_from_slice(&1_u16.to_be_bytes());
        out.extend_from_slice(&0x0409_u16.to_be_bytes());
        out.extend_from_slice(&1_u16.to_be_bytes());
        out.extend_from_slice(&(utf16.len() as u16).to_be_bytes());
        out.extend_from_slice(&0_u16.to_be_bytes());
        out.extend_from_slice(&utf16);
        let len = (out.len() - name_at) as u32;
        out[rec + 12..rec + 16].copy_from_slice(&len.to_be_bytes());
    }
    out
}

#[test]
fn ttc_picks_simplified_chinese_face_not_japanese() {
    // Android 的 NotoSansCJK-Regular.ttc 顺序：JP / KR / SC / TC / HK
    let ttc = build_ttc(&[
        "Noto Sans CJK JP",
        "Noto Sans CJK KR",
        "Noto Sans CJK SC",
        "Noto Sans CJK TC",
        "Noto Sans CJK HK",
    ]);
    assert_eq!(cjk_face_index(&ttc), 2);
    // macOS PingFang.ttc：SC 不在第 0 个时同样能挑出来
    let pingfang = build_ttc(&["PingFang TC", "PingFang SC"]);
    assert_eq!(cjk_face_index(&pingfang), 1);
}

#[test]
fn non_ttc_and_missing_sc_fall_back_to_face_zero() {
    // 单字体 TTF/OTF（如桌面 Deng.ttf、DroidSansFallback.ttf）恒取 0。
    assert_eq!(cjk_face_index(&[0, 1, 0, 0, 9, 9, 9, 9]), 0);
    // 没有 SC 的集合退回第 0 个 face，不越界不崩溃。
    let jp_only = build_ttc(&["Noto Sans CJK JP", "Noto Sans CJK KR"]);
    assert_eq!(cjk_face_index(&jp_only), 0);
    // 截断/损坏的 TTC 数据也只退回 0。
    assert_eq!(cjk_face_index(b"ttcf"), 0);
    assert_eq!(cjk_face_index(&ttc_header_only(3)), 0);
}

fn ttc_header_only(faces: u32) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"ttcf");
    out.extend_from_slice(&0x0001_0000_u32.to_be_bytes());
    out.extend_from_slice(&faces.to_be_bytes());
    out
}
