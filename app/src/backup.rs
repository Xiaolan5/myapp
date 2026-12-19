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
}
