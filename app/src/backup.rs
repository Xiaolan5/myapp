//! 本地数据备份导出：把业务表整体导出成一份 JSON 文件。
//!
//! 只读 SQLite，不改动任何业务数据；导出的内容包括订单、号码、开奖记录、
//! 销售员、门店、账号（密码只含 p2$ 哈希）、用户档案与额度、规则等设置。
//! `settings` 里以 `sync` 开头的本机同步配置（服务器地址、令牌、设备号）不导出，
//! 避免备份文件泄露同步凭据。

use std::path::{Path, PathBuf};

use rusqlite::types::ValueRef;
use rusqlite::Connection;
use serde_json::{json, Map, Value};

/// 备份包含的表（顺序即文件里的字段顺序）。
pub const BACKUP_TABLES: &[&str] = &[
    "orders",
    "tickets",
    "draws",
    "sellers",
    "stores",
    "accounts",
    "manage_users",
    "user_limits",
    "settings",
];

/// 把单张表全部行读成 JSON 数组；列类型按 SQLite 存储类型映射，BLOB 转十六进制。
fn dump_table(connection: &Connection, table: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(mut stmt) = connection.prepare(&format!("SELECT * FROM {table}")) else {
        return out;
    };
    let columns: Vec<String> = stmt
        .column_names()
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let Ok(mut rows) = stmt.query([]) else {
        return out;
    };
    while let Ok(Some(row)) = rows.next() {
        let mut obj = Map::new();
        for (index, name) in columns.iter().enumerate() {
            let value = match row.get_ref(index) {
                Ok(ValueRef::Null) | Err(_) => Value::Null,
                Ok(ValueRef::Integer(n)) => json!(n),
                Ok(ValueRef::Real(f)) => json!(f),
                Ok(ValueRef::Text(bytes)) => json!(String::from_utf8_lossy(bytes)),
                Ok(ValueRef::Blob(bytes)) => json!(hex_encode(bytes)),
            };
            // 同步配置（地址、令牌、设备 id 等）属于本机凭据，不进备份。
            if table == "settings"
                && name == "key"
                && matches!(&value, Value::String(key) if key.starts_with("sync"))
            {
                obj.clear();
                obj.insert("__skip__".to_owned(), Value::Bool(true));
                break;
            }
            obj.insert(name.clone(), value);
        }
        if obj.contains_key("__skip__") {
            continue;
        }
        out.push(Value::Object(obj));
    }
    out
}

fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

/// 生成完整备份 JSON 文本。
pub fn build_backup_json(
    connection: &Connection,
    version_name: &str,
    version_code: u32,
    exported_at: &str,
) -> Result<String, String> {
    let mut tables = Map::new();
    for table in BACKUP_TABLES {
        tables.insert((*table).to_owned(), Value::Array(dump_table(connection, table)));
    }
    let document = json!({
        "app": "sanbiao-lite",
        "version_name": version_name,
        "version_code": version_code,
        "exported_at": exported_at,
        "tables": Value::Object(tables),
    });
    serde_json::to_string_pretty(&document).map_err(|e| format!("生成备份失败：{e}"))
}

/// 把备份写到 `dir/sanbiao-backup-<stamp>.json`，返回文件路径。
pub fn write_backup_file(
    connection: &Connection,
    dir: &Path,
    stamp: &str,
    version_name: &str,
    version_code: u32,
    exported_at: &str,
) -> Result<PathBuf, String> {
    let text = build_backup_json(connection, version_name, version_code, exported_at)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("创建备份目录失败：{e}"))?;
    let path = dir.join(format!("sanbiao-backup-{stamp}.json"));
    std::fs::write(&path, text).map_err(|e| format!("写入备份文件失败：{e}"))?;
    Ok(path)
}

/// 恢复结果汇总：每张表实际导入了多少行。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RestoreSummary {
    pub orders: usize,
    pub tickets: usize,
    pub draws: usize,
    pub sellers: usize,
    pub stores: usize,
    pub accounts: usize,
    pub manage_users: usize,
    pub user_limits: usize,
    pub settings: usize,
}

impl RestoreSummary {
    pub fn total(&self) -> usize {
        self.orders
            + self.tickets
            + self.draws
            + self.sellers
            + self.stores
            + self.accounts
            + self.manage_users
            + self.user_limits
            + self.settings
    }

    /// 一句话摘要，用于 toast 提示。
    pub fn describe(&self) -> String {
        format!(
            "订单 {} · 号码 {} · 开奖 {} · 账号 {} · 销售员 {} · 门店 {}",
            self.orders, self.tickets, self.draws, self.accounts, self.sellers, self.stores
        )
    }
}

fn table_columns(connection: &Connection, table: &str) -> Result<Vec<String>, String> {
    let mut stmt = connection
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| format!("读取表结构失败：{e}"))?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| format!("读取表结构失败：{e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("读取表结构失败：{e}"))?;
    Ok(names)
}

fn json_to_sql(value: &Value) -> rusqlite::types::Value {
    use rusqlite::types::Value as Sql;
    match value {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(if *b { 1 } else { 0 }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Sql::Integer(i)
            } else if let Some(f) = n.as_f64() {
                Sql::Real(f)
            } else {
                Sql::Null
            }
        }
        Value::String(s) => Sql::Text(s.clone()),
        Value::Array(_) | Value::Object(_) => Sql::Text(value.to_string()),
    }
}

fn insert_rows(
    connection: &Connection,
    table: &str,
    rows: &[&Map<String, Value>],
) -> Result<usize, String> {
    if rows.is_empty() {
        return Ok(0);
    }
    let allowed = table_columns(connection, table)?;
    let mut inserted = 0;
    for (index, row) in rows.iter().enumerate() {
        // 备份里本来不含 sync* 设置；万一手工改过备份文件，也拒绝把本机同步凭据覆盖掉。
        if table == "settings" {
            if let Some(key) = row.get("key").and_then(Value::as_str) {
                if key.starts_with("sync") {
                    continue;
                }
            }
        }
        let cols: Vec<&String> = row
            .keys()
            .filter(|key| allowed.iter().any(|col| col == *key))
            .collect();
        if cols.is_empty() {
            return Err(format!("表 {table} 第 {} 行没有可识别的列", index + 1));
        }
        let placeholders: Vec<String> = (1..=cols.len()).map(|n| format!("?{n}")).collect();
        let col_list: Vec<String> = cols
            .iter()
            .map(|col| format!("\"{}\"", col.replace('"', "\"\"")))
            .collect();
        let sql = format!(
            "INSERT INTO {table} ({}) VALUES ({})",
            col_list.join(","),
            placeholders.join(",")
        );
        let values: Vec<rusqlite::types::Value> = cols.iter().map(|col| json_to_sql(&row[*col])).collect();
        connection
            .execute(&sql, rusqlite::params_from_iter(values))
            .map_err(|e| format!("表 {table} 第 {} 行写入失败：{e}", index + 1))?;
        inserted += 1;
    }
    Ok(inserted)
}

/// 从备份 JSON 恢复本地业务数据。
///
/// 先整体校验（应用标识、9 张表齐全、每行是对象），全部通过后才在单个事务里
/// 清空并重新导入；任何一步失败都会回滚，本地数据保持原样。
/// `settings` 里以 `sync` 开头的本机同步配置保留不动；同步队列、死信、
/// 行版本与拉取游标一并重置，恢复后由下一次同步按 LWW 重新与云端对齐。
pub fn restore_from_json(connection: &Connection, text: &str) -> Result<RestoreSummary, String> {
    let doc: Value = serde_json::from_str(text).map_err(|e| format!("备份文件不是合法 JSON：{e}"))?;
    if doc.get("app").and_then(Value::as_str) != Some("sanbiao-lite") {
        return Err("不是三标捞多D 的备份文件".to_owned());
    }
    let tables = doc
        .get("tables")
        .and_then(Value::as_object)
        .ok_or_else(|| "备份文件缺少 tables 字段".to_owned())?;
    let mut parsed: Vec<(&str, Vec<&Map<String, Value>>)> = Vec::new();
    for table in BACKUP_TABLES {
        let rows = tables
            .get(*table)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("备份文件缺少表 {table}"))?;
        let mut list = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            let obj = row
                .as_object()
                .ok_or_else(|| format!("表 {table} 第 {} 行格式不正确", index + 1))?;
            list.push(obj);
        }
        parsed.push((*table, list));
    }

    connection
        .execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| format!("开启恢复事务失败：{e}"))?;
    let result = (|| -> Result<RestoreSummary, String> {
        // 外键约束延后到提交时检查，清空/导入顺序不必再纠结。
        let _ = connection.execute_batch("PRAGMA defer_foreign_keys = ON");
        for table in [
            "user_limits",
            "manage_users",
            "tickets",
            "orders",
            "draws",
            "sellers",
            "stores",
            "accounts",
        ] {
            connection
                .execute(&format!("DELETE FROM {table}"), [])
                .map_err(|e| format!("清空 {table} 失败：{e}"))?;
        }
        connection
            .execute("DELETE FROM settings WHERE key NOT LIKE 'sync%'", [])
            .map_err(|e| format!("清空 settings 失败：{e}"))?;
        // 旧队列/游标与恢复后的数据不再匹配：清空后由下一次同步重新拉取对齐。
        for sql in [
            "DELETE FROM sync_outbox",
            "DELETE FROM sync_dead_letter",
            "DELETE FROM sync_row_version",
            "DELETE FROM sync_state WHERE key IN ('pull_cursors', 'pull_since')",
        ] {
            let _ = connection.execute(sql, []);
        }

        let mut summary = RestoreSummary::default();
        for (table, rows) in &parsed {
            let count = insert_rows(connection, table, rows)?;
            match *table {
                "orders" => summary.orders = count,
                "tickets" => summary.tickets = count,
                "draws" => summary.draws = count,
                "sellers" => summary.sellers = count,
                "stores" => summary.stores = count,
                "accounts" => summary.accounts = count,
                "manage_users" => summary.manage_users = count,
                "user_limits" => summary.user_limits = count,
                "settings" => summary.settings = count,
                _ => {}
            }
        }
        Ok(summary)
    })();

    match result {
        Ok(summary) => {
            connection
                .execute_batch("COMMIT")
                .map_err(|e| format!("提交恢复事务失败：{e}"))?;
            Ok(summary)
        }
        Err(err) => {
            let _ = connection.execute_batch("ROLLBACK");
            Err(err)
        }
    }
}

/// 列出备份目录里可恢复的备份文件，按文件名（含时间戳）从新到旧排序。
pub fn list_backup_files(dir: &Path) -> Vec<(PathBuf, String, u64)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, String, u64)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with("sanbiao-backup-") || !name.ends_with(".json") {
                return None;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            Some((entry.path(), name, size))
        })
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE orders(id TEXT PRIMARY KEY, total REAL NOT NULL, redeemed INTEGER NOT NULL);
             CREATE TABLE tickets(id INTEGER PRIMARY KEY AUTOINCREMENT, order_id TEXT, number TEXT, quantity INTEGER);
             CREATE TABLE draws(id TEXT PRIMARY KEY);
             CREATE TABLE sellers(name TEXT PRIMARY KEY);
             CREATE TABLE stores(name TEXT PRIMARY KEY);
             CREATE TABLE accounts(username TEXT PRIMARY KEY, password TEXT);
             CREATE TABLE manage_users(account TEXT PRIMARY KEY);
             CREATE TABLE user_limits(account TEXT, digits INTEGER, limit_value INTEGER);
             CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT);
             INSERT INTO orders VALUES ('o1', 12.5, 0);
             INSERT INTO tickets(order_id, number, quantity) VALUES ('o1', '05', 2);
             INSERT INTO accounts VALUES ('admin', 'p2$10000$aa$bb');
             INSERT INTO settings VALUES ('rules', '{}');
             INSERT INTO settings VALUES ('sync_token', 'secret');
             INSERT INTO settings VALUES ('sync_url', 'https://sync.example');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn backup_contains_business_tables_and_hides_sync_secrets() {
        let conn = sample_db();
        let text = build_backup_json(&conn, "0.11.30", 95, "2026-12-19 11:30:00").unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["version_name"], "0.11.30");
        assert_eq!(value["tables"]["orders"].as_array().unwrap().len(), 1);
        assert_eq!(value["tables"]["orders"][0]["total"], 12.5);
        assert_eq!(value["tables"]["tickets"][0]["number"], "05");
        assert_eq!(value["tables"]["accounts"][0]["password"], "p2$10000$aa$bb");
        let settings = value["tables"]["settings"].as_array().unwrap();
        assert_eq!(settings.len(), 1, "sync_* 设置不导出");
        assert_eq!(settings[0]["key"], "rules");
        assert!(!text.contains("secret"), "同步令牌绝不能出现在备份里");
    }

    #[test]
    fn backup_file_lands_in_target_directory() {
        let conn = sample_db();
        let dir = std::env::temp_dir().join(format!("sanbiao-backup-test-{}", std::process::id()));
        let path = write_backup_file(
            &conn,
            &dir,
            "20261219-113000",
            "0.11.30",
            95,
            "2026-12-19 11:30:00",
        )
        .unwrap();
        assert!(path.ends_with("sanbiao-backup-20261219-113000.json"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"orders\""));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn restore_db() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE orders(id TEXT PRIMARY KEY, total REAL NOT NULL, redeemed INTEGER NOT NULL);
             CREATE TABLE tickets(id INTEGER PRIMARY KEY AUTOINCREMENT, order_id TEXT, number TEXT, quantity INTEGER);
             CREATE TABLE draws(id TEXT PRIMARY KEY);
             CREATE TABLE sellers(name TEXT PRIMARY KEY);
             CREATE TABLE stores(name TEXT PRIMARY KEY);
             CREATE TABLE accounts(username TEXT PRIMARY KEY, password TEXT);
             CREATE TABLE manage_users(account TEXT PRIMARY KEY REFERENCES accounts(username) ON DELETE CASCADE);
             CREATE TABLE user_limits(account TEXT NOT NULL REFERENCES manage_users(account) ON DELETE CASCADE, digits INTEGER NOT NULL, limit_value INTEGER NOT NULL, PRIMARY KEY(account, digits));
             CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT);
             CREATE TABLE sync_outbox(seq INTEGER PRIMARY KEY AUTOINCREMENT, tbl TEXT, pk TEXT, payload TEXT, created_at INTEGER);
             CREATE TABLE sync_dead_letter(seq INTEGER PRIMARY KEY AUTOINCREMENT, tbl TEXT, pk TEXT, payload TEXT, error TEXT, created_at INTEGER);
             CREATE TABLE sync_row_version(tbl TEXT, pk TEXT, updated_at INTEGER, PRIMARY KEY(tbl, pk));
             CREATE TABLE sync_state(key TEXT PRIMARY KEY, value TEXT);
             INSERT INTO orders VALUES ('new', 99, 1);
             INSERT INTO accounts VALUES ('newuser', 'p2$new');
             INSERT INTO manage_users(account) VALUES ('newuser');
             INSERT INTO user_limits VALUES ('newuser', 2, 5);
             INSERT INTO settings VALUES ('sync_token', 'live-token');
             INSERT INTO settings VALUES ('sync_url', 'https://sync.live');
             INSERT INTO settings VALUES ('price_two', '9');
             INSERT INTO sync_outbox(tbl, pk, payload, created_at) VALUES ('orders', 'new', '{}', 1);
             INSERT INTO sync_dead_letter(tbl, pk, payload, error, created_at) VALUES ('orders', 'x', '{}', 'bad', 1);
             INSERT INTO sync_row_version VALUES ('orders', 'new', 1);
             INSERT INTO sync_state VALUES ('pull_since', '123');
             INSERT INTO sync_state VALUES ('pull_cursors', '{}');
             INSERT INTO sync_state VALUES ('revision', '7');",
        )
        .unwrap();
        conn
    }

    #[test]
    fn restore_replaces_business_data_and_keeps_sync_config() {
        let backup = build_backup_json(&sample_db(), "0.11.31", 96, "2026-12-19 12:00:00").unwrap();
        let conn = restore_db();
        let summary = restore_from_json(&conn, &backup).unwrap();
        assert_eq!(summary.orders, 1);
        assert_eq!(summary.tickets, 1);
        assert_eq!(summary.accounts, 1);
        assert_eq!(summary.settings, 1);

        let orders: Vec<(String, f64)> = conn
            .prepare("SELECT id, total FROM orders")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(orders, vec![("o1".to_owned(), 12.5)]);
        let accounts: Vec<String> = conn
            .prepare("SELECT username FROM accounts")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(accounts, vec!["admin".to_owned()]);

        // 业务设置被替换为备份里的内容；本机 sync* 配置保留不动。
        let price: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key='price_two'", [], |r| r.get(0))
            .ok();
        assert_eq!(price, None);
        let token: String = conn
            .query_row("SELECT value FROM settings WHERE key='sync_token'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(token, "live-token");
        let url: String = conn
            .query_row("SELECT value FROM settings WHERE key='sync_url'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(url, "https://sync.live");

        // 同步队列/死信/行版本/游标全部清空，revision 保留。
        for table in ["sync_outbox", "sync_dead_letter", "sync_row_version"] {
            let n: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0, "{table} 应被清空");
        }
        let since: i64 = conn
            .query_row("SELECT COUNT(*) FROM sync_state WHERE key IN ('pull_since','pull_cursors')", [], |r| r.get(0))
            .unwrap();
        assert_eq!(since, 0);
        let revision: String = conn
            .query_row("SELECT value FROM sync_state WHERE key='revision'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(revision, "7");
    }

    #[test]
    fn restore_rejects_invalid_backup_without_touching_data() {
        let conn = restore_db();
        assert!(restore_from_json(&conn, "not json").is_err());
        assert!(restore_from_json(&conn, r#"{"app":"other","tables":{}}"#).is_err());
        assert!(restore_from_json(&conn, r#"{"app":"sanbiao-lite","tables":{"orders":[]}}"#).is_err());
        let new_order: i64 = conn
            .query_row("SELECT COUNT(*) FROM orders WHERE id='new'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(new_order, 1, "校验失败不能改动本地数据");
        let new_user: i64 = conn
            .query_row("SELECT COUNT(*) FROM accounts WHERE username='newuser'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(new_user, 1);
    }

    #[test]
    fn restore_rolls_back_when_a_row_cannot_be_inserted() {
        let conn = restore_db();
        let mut doc = json!({
            "app": "sanbiao-lite",
            "tables": {
                // 两行主键相同：第二行插入失败，整个恢复必须回滚。
                "orders": [
                    { "id": "dup", "total": 1.0, "redeemed": 0 },
                    { "id": "dup", "total": 2.0, "redeemed": 0 }
                ],
                "tickets": [], "draws": [], "sellers": [], "stores": [],
                "accounts": [], "manage_users": [], "user_limits": [], "settings": []
            }
        });
        let err = restore_from_json(&conn, &doc.to_string()).unwrap_err();
        assert!(err.contains("orders"), "错误信息应指出出错的表：{err}");
        let new_order: i64 = conn
            .query_row("SELECT COUNT(*) FROM orders WHERE id='new'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(new_order, 1, "失败必须回滚，原数据仍在");
        let token: String = conn
            .query_row("SELECT value FROM settings WHERE key='sync_token'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(token, "live-token");

        // 去掉坏行后恢复应成功
        doc["tables"]["orders"] = json!([]);
        let summary = restore_from_json(&conn, &doc.to_string()).unwrap();
        assert_eq!(summary.total(), 0);
        let orders: i64 = conn.query_row("SELECT COUNT(*) FROM orders", [], |r| r.get(0)).unwrap();
        assert_eq!(orders, 0);
    }

    #[test]
    fn list_backup_files_filters_and_sorts_newest_first() {
        let dir = std::env::temp_dir().join(format!("sanbiao-backup-list-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sanbiao-backup-20261218-100000.json"), "{}").unwrap();
        std::fs::write(dir.join("sanbiao-backup-20261219-090000.json"), "{}").unwrap();
        std::fs::write(dir.join("other.json"), "{}").unwrap();
        let files = list_backup_files(&dir);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].1, "sanbiao-backup-20261219-090000.json");
        assert_eq!(files[1].1, "sanbiao-backup-20261218-100000.json");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
