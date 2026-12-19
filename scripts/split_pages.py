# -*- coding: utf-8 -*-
"""把 lib.rs 中 App 的页面方法按页面拆到 app/src/pages/*.rs。

每个页面文件形如：
    use crate::*;

    impl App {
        pub(crate) fn xxx_page(&mut self, ...) { ... }
    }

App 结构体定义在 crate 根，其私有字段对后代模块可见；页面方法统一提升为
pub(crate)，供 crate 根与其它页面模块调用。
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIB = ROOT / "app" / "src" / "lib.rs"
PAGES = ROOT / "app" / "src" / "pages"

GROUPS = {
    "summary": [
        "summary_page", "seller_sales_cards", "summary_filters",
        "available_dates", "summary_orders", "summary_rate",
    ],
    "monthly": [
        "monthly_summary_page", "monthly_year_options", "monthly_scope_options",
        "monthly_scope_matches", "monthly_totals",
    ],
    "users": ["user_management_page", "open_new_user", "open_user_edit", "user_edit_window"],
    "new_order": ["new_order_page"],
    "paste": ["paste_dialog"],
    "full_entry": ["full_entry_page"],
    "winning": ["winning_tickets_page", "winning_date_options", "winning_store_matches", "winning_detail_window"],
    "orders": ["orders_page", "order_delete_window", "order_visible_to_self", "filtered_orders", "filtered_order_indices"],
    "winners": ["winners_editor", "winners_page", "winners_history_list"],
    "settings": ["settings_page"],
    "order_detail": ["order_details_window", "print_preview_window", "edit_order_window"],
    "bluetooth": ["bluetooth_page", "disconnect_printer", "open_bluetooth_settings"],
    "receipt": ["render_receipt", "receipt_text", "print_order_ticket"],
}


def skip_string(src, i, quote='"'):
    i += 1
    n = len(src)
    while i < n:
        c = src[i]
        if c == '\\':
            i += 2
            continue
        if c == quote:
            return i + 1
        i += 1
    raise ValueError("unterminated string")


def skip_raw_string(src, i):
    n = len(src)
    j = i
    if src[j] == 'b':
        j += 1
    assert src[j] == 'r'
    j += 1
    hashes = 0
    while j < n and src[j] == '#':
        hashes += 1
        j += 1
    if j >= n or src[j] != '"':
        return None
    j += 1
    end = '"' + '#' * hashes
    k = src.find(end, j)
    if k < 0:
        raise ValueError("unterminated raw string")
    return k + len(end)


def skip_char_or_lifetime(src, i):
    n = len(src)
    if i + 1 >= n:
        return i + 1
    if src[i + 1] == '\\':
        j = i + 2
        while j < n and src[j] != "'":
            j += 1
        return min(j + 1, n)
    j = i + 1
    if j < n and src[j] not in "\n'":
        j += 1
        if j < n and src[j] == "'":
            return j + 1
    return i + 1


def find_matching_brace(src, open_pos):
    assert src[open_pos] == '{'
    depth = 0
    i = open_pos
    n = len(src)
    while i < n:
        c = src[i]
        if c == '/' and i + 1 < n:
            if src[i + 1] == '/':
                j = src.find('\n', i)
                i = n if j < 0 else j + 1
                continue
            if src[i + 1] == '*':
                depth_c = 1
                j = i + 2
                while j < n and depth_c:
                    if src.startswith('/*', j):
                        depth_c += 1
                        j += 2
                    elif src.startswith('*/', j):
                        depth_c -= 1
                        j += 2
                    else:
                        j += 1
                i = j
                continue
        if c == '"':
            i = skip_string(src, i)
            continue
        if c == "'":
            i = skip_char_or_lifetime(src, i)
            continue
        if c == 'r' or (c == 'b' and i + 1 < n and src[i + 1] in 'r"'):
            prev = src[i - 1] if i > 0 else ' '
            if not (prev.isalnum() or prev == '_'):
                if c == 'r':
                    end = skip_raw_string(src, i)
                    if end is not None:
                        i = end
                        continue
                else:
                    if src[i + 1] == 'r':
                        end = skip_raw_string(src, i + 1)
                        if end is not None:
                            i = end
                            continue
                    elif src[i + 1] == '"':
                        i = skip_string(src, i + 1)
                        continue
        if c == 'b' and i + 1 < n and src[i + 1] == '"':
            prev = src[i - 1] if i > 0 else ' '
            if not (prev.isalnum() or prev == '_'):
                i = skip_string(src, i + 1)
                continue
        if c == '{':
            depth += 1
        elif c == '}':
            depth -= 1
            if depth == 0:
                return i
        i += 1
    raise ValueError("unbalanced braces")


def main():
    src = LIB.read_text(encoding="utf-8")
    lines = src.split("\n")
    all_names = [n for names in GROUPS.values() for n in names]

    # 找到每个方法在 lib.rs 中的行范围 [start_line, end_line]（0-based，含首尾）
    spans = {}
    for name in all_names:
        pat = re.compile(rf"^    (pub(\(crate\))? )?fn {name}\b")
        hits = [i for i, line in enumerate(lines) if pat.match(line)]
        if len(hits) != 1:
            raise SystemExit(f"{name}: expected 1 definition, found {len(hits)} at {hits}")
        line_idx = hits[0]
        start = line_idx
        # 向上吸收文档注释与属性
        while start > 0 and re.match(r"^    (///|//[^/]|#\[)", lines[start - 1]):
            start -= 1
        # 找到方法体起始 '{'
        text = "\n".join(lines[line_idx:])
        offset = 0
        while True:
            pos = text.find("{", offset)
            if pos < 0:
                raise SystemExit(f"{name}: no body brace")
            # 跳过签名中的字符串/注释（签名里一般没有，简单判断）
            break
        # 用字符偏移定位方法体开括号
        line_starts = [0]
        for line in lines:
            line_starts.append(line_starts[-1] + len(line) + 1)
        abs_open = line_starts[line_idx] + pos
        close = find_matching_brace(src, abs_open)
        end = src.count("\n", 0, close)
        spans[name] = (start, end)
        print(f"{name}: lines {start + 1}-{end + 1}")

    # 检查范围不重叠
    ordered = sorted(spans.items(), key=lambda kv: kv[1][0])
    for (a, (s1, e1)), (b, (s2, e2)) in zip(ordered, ordered[1:]):
        if s2 <= e1:
            raise SystemExit(f"overlap between {a} and {b}: {s1}-{e1} vs {s2}-{e2}")

    if "--apply" not in sys.argv:
        return

    PAGES.mkdir(exist_ok=True)
    # 按组生成文件
    mod_names = []
    for mod, names in GROUPS.items():
        mod_names.append(mod)
        chunks = []
        for name in names:
            s, e = spans[name]
            block = lines[s:e + 1]
            # 提升可见性
            for i, line in enumerate(block):
                m = re.match(r"^    fn ", line)
                if m:
                    block[i] = line.replace("    fn ", "    pub(crate) fn ", 1)
                    break
            dedented = [line[4:] if line.startswith("    ") else line for line in block]
            chunks.append("\n".join(dedented))
        header = f"// 页面模块：{mod}（自 lib.rs 的 impl App 拆出）。\nuse crate::*;\n\nimpl App {{\n"
        body = "\n\n".join(chunks)
        (PAGES / f"{mod}.rs").write_text(header + body + "\n}\n", encoding="utf-8")

    (PAGES / "mod.rs").write_text(
        "// 页面模块：每个文件承载一组 App 页面方法，统一通过 impl App 挂回。\n"
        + "\n".join(f"mod {m};" for m in mod_names) + "\n",
        encoding="utf-8",
    )

    # 从 lib.rs 删除这些方法（从后往前）
    for name, (s, e) in sorted(spans.items(), key=lambda kv: kv[1][0], reverse=True):
        # 同时删掉其后的一个空行
        end = e + 1
        if end < len(lines) and lines[end].strip() == "":
            end += 1
        del lines[s:end]
    new_src = "\n".join(lines)
    new_src = new_src.replace("mod backup;\n", "mod backup;\nmod pages;\n", 1)
    LIB.write_text(new_src, encoding="utf-8")
    print(f"moved {len(spans)} methods; lib.rs now {len(lines)} lines")


if __name__ == "__main__":
    main()
