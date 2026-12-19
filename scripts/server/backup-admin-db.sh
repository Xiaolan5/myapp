#!/usr/bin/env bash
# 三标捞多D · 后台数据库每日备份
# 使用 Python sqlite3 在线 backup API（等价于 sqlite3 .backup），
# 能读到 WAL 中的最新提交，不锁业务写入，产出的备份是单个自包含文件。
set -euo pipefail

DB="/opt/sanbiao-lite/admin/data/admin.db"
DIR="/opt/sanbiao-lite/backups"
KEEP_DAYS="${KEEP_DAYS:-14}"
STAMP="$(date +%Y%m%d-%H%M%S)"
OUT="$DIR/admin-$STAMP.db"
TMP="$OUT.part"

mkdir -p "$DIR"
chmod 700 "$DIR"
rm -f "$TMP"

python3 - "$DB" "$TMP" <<'PY'
import sqlite3, sys

src_path, dst_path = sys.argv[1], sys.argv[2]
src = sqlite3.connect(src_path, timeout=30)
dst = sqlite3.connect(dst_path)
try:
    with dst:
        src.backup(dst)
    # 备份文件用 DELETE 日志模式，保证单文件自包含、可直接拷走恢复
    dst.execute("PRAGMA journal_mode=DELETE")
    integrity = dst.execute("PRAGMA integrity_check").fetchone()[0]
    if integrity != "ok":
        raise SystemExit(f"integrity_check failed: {integrity}")
    members = dst.execute("SELECT COUNT(*) FROM members WHERE deleted = 0").fetchone()[0]
    admins = dst.execute("SELECT COUNT(*) FROM admins").fetchone()[0]
finally:
    dst.close()
    src.close()

print(f"members={members} admins={admins}")
PY

mv "$TMP" "$OUT"
chmod 600 "$OUT"

# 清理超过保留天数的旧备份
find "$DIR" -maxdepth 1 -type f -name 'admin-*.db' -mtime +"$KEEP_DAYS" -delete
# 清理上次异常中断留下的 .part
find "$DIR" -maxdepth 1 -type f -name 'admin-*.db.part' -mtime +1 -delete

COUNT="$(find "$DIR" -maxdepth 1 -type f -name 'admin-*.db' | wc -l)"
SIZE="$(stat -c %s "$OUT")"
echo "[backup] $(date '+%F %T') ok -> $OUT (${SIZE} bytes, total=${COUNT})"
