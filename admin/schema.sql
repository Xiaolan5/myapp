-- 三标捞多D · 后台管理（本地 SQLite）
-- 会员表字段与 App 的 accounts / manage_users 对齐，后续可整行推到 D1 云同步。
-- 唯一区别：日期统一存 ISO（YYYY-MM-DD），推云时再转成 App 用的 M/D/YYYY。

PRAGMA journal_mode = WAL;

-- 后台登录账号，与业务会员账号分离：会员改密码不会把管理员锁在门外。
CREATE TABLE IF NOT EXISTS admins (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    username      TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    display_name  TEXT NOT NULL DEFAULT '',
    created_at    INTEGER NOT NULL,
    last_login_at INTEGER
);

-- 会员 = 能登录 App 的账号，role 两种：admin（管理员）/ employee（员工）。
CREATE TABLE IF NOT EXISTS members (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    account       TEXT NOT NULL,
    name          TEXT NOT NULL,
    role          TEXT NOT NULL DEFAULT 'employee',
    store         TEXT NOT NULL DEFAULT '中心店',
    password      TEXT NOT NULL,
    commission    TEXT NOT NULL DEFAULT '0.12',
    license_start TEXT NOT NULL,
    license_end   TEXT NOT NULL,
    active        INTEGER NOT NULL DEFAULT 1,
    note          TEXT NOT NULL DEFAULT '',
    -- App 的 user_limits：2 位数 / 4 位数各自的限购数量，0 表示没有这一档
    limit_two     INTEGER NOT NULL DEFAULT 200,
    limit_four    INTEGER NOT NULL DEFAULT 10,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL,
    deleted       INTEGER NOT NULL DEFAULT 0
);

-- 软删除后允许用同一个账号名重建，这条部分索引只约束"活着"的行。
CREATE UNIQUE INDEX IF NOT EXISTS idx_members_account_live
    ON members(account) WHERE deleted = 0;

-- 待推送队列：同一条云端行（tbl+pk）只保留最后一次改动，推成功就删。
CREATE TABLE IF NOT EXISTS sync_outbox (
    tbl        TEXT NOT NULL,
    pk         TEXT NOT NULL,
    payload    TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (tbl, pk)
);

CREATE TABLE IF NOT EXISTS sync_state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_log (
    id     INTEGER PRIMARY KEY AUTOINCREMENT,
    at     INTEGER NOT NULL,
    actor  TEXT NOT NULL,
    action TEXT NOT NULL,
    target TEXT NOT NULL,
    detail TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_audit_at ON audit_log(at DESC);

-- App 版本发布记录：每次上传 APK 写一行；线上清单以 public/download/version.json 为准。
CREATE TABLE IF NOT EXISTS app_releases (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    version_code     INTEGER NOT NULL,
    version_name     TEXT NOT NULL,
    apk_file         TEXT NOT NULL,
    apk_size         INTEGER NOT NULL,
    sha256           TEXT NOT NULL,
    notes            TEXT NOT NULL DEFAULT '',
    min_version_code INTEGER NOT NULL DEFAULT 0,
    published_at     TEXT NOT NULL,
    published_by     TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_app_releases_at ON app_releases(id DESC);
