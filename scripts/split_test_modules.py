# -*- coding: utf-8 -*-
"""把 app/src/lib.rs 里的 #[cfg(test)] mod xxx { ... } 测试模块拆成独立文件。

一次性工具：拆分后 lib.rs 只保留 `#[cfg(test)] mod xxx;` 声明，
每个测试模块落到 app/src/xxx.rs，模块内 `use super::*;` 仍指向 crate 根。
"""
import re
import sys
from pathlib import Path

LIB = Path(__file__).resolve().parent.parent / "app" / "src" / "lib.rs"


def skip_string(src, i, quote='"'):
    """i 指向开引号；返回闭引号之后的位置。"""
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
    """i 指向 r 或 br 的 r；返回字符串结束后的位置。"""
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
    """i 指向单引号；字符字面量返回结束位置，生命周期返回 i+1。"""
    n = len(src)
    if i + 1 >= n:
        return i + 1
    if src[i + 1] == '\\':
        j = i + 2
        while j < n and src[j] != "'":
            j += 1
        return min(j + 1, n)
    # 单字符（可能是多字节 UTF-8）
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
            # 原始字符串 / 字节原始字符串 / 普通字节串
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
    pattern = re.compile(r"(?m)^#\[cfg\(test\)\]\nmod (\w+) \{\n")
    modules = []
    pos = 0
    while True:
        m = pattern.search(src, pos)
        if not m:
            break
        name = m.group(1)
        open_pos = m.end() - 2  # '{'
        close_pos = find_matching_brace(src, open_pos)
        line_start = m.start()
        line_end = src.find('\n', close_pos)
        if line_end < 0:
            line_end = len(src)
        modules.append((name, line_start, line_end, open_pos, close_pos))
        pos = line_end

    print(f"found {len(modules)} test modules")
    if "--apply" not in sys.argv:
        for name, ls, le, _, _ in modules:
            print(f"  {name}: lines {src.count(chr(10), 0, ls) + 1}-{src.count(chr(10), 0, le) + 1}")
        return

    src_dir = LIB.parent
    # 从后往前替换，保证前面的偏移不变
    for name, line_start, line_end, open_pos, close_pos in reversed(modules):
        body = src[open_pos + 1:close_pos]
        lines = body.split("\n")
        # 去掉首行空行与末行缩进
        if lines and lines[0].strip() == "":
            lines = lines[1:]
        while lines and lines[-1].strip() == "":
            lines = lines[:-1]
        dedented = []
        for line in lines:
            if line.startswith("    "):
                dedented.append(line[4:])
            else:
                dedented.append(line)
        header = (
            f"// 测试模块（自 lib.rs 拆出）：{name}\n"
            "// 位于 crate 根，`use super::*;` 可直接访问 crate 私有实现。\n\n"
        )
        out_path = src_dir / f"{name}.rs"
        out_path.write_text(header + "\n".join(dedented) + "\n", encoding="utf-8")
        replacement = f"#[cfg(test)]\nmod {name};"
        src = src[:line_start] + replacement + src[line_end:]

    LIB.write_text(src, encoding="utf-8")
    print(f"wrote {len(modules)} files; lib.rs now {src.count(chr(10)) + 1} lines")


if __name__ == "__main__":
    main()
