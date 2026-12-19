-- 三标捞多D 云端库（Cloudflare D1）
-- 与 App 本地 SQLite 的 8 张表一一对应，只多出三个同步列：
--   updated_at  毫秒时间戳，最后一次修改（LWW 依据）
--   deleted     软删除标记，1 表示已在某台设备上删除
--   device_id   最后一次修改来自哪台设备，便于排查
-- D1 不强制外键，这里的 REFERENCES 仅作文档说明。

CREATE TABLE IF NOT EXISTS accounts (
    username   TEXT PRIMARY KEY,
    password   TEXT NOT NULL,
    store      TEXT NOT NULL,
    role       TEXT NOT NULL,
    position   INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted    INTEGER NOT NULL DEFAULT 0,
    device_id  TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS manage_users (
    account       TEXT PRIMARY KEY,
    name          TEXT NOT NULL,
    commission    TEXT NOT NULL,
    license_start TEXT NOT NULL,
    license_end   TEXT NOT NULL,
    active        INTEGER NOT NULL,
    position      INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL,
    deleted       INTEGER NOT NULL DEFAULT 0,
    device_id     TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS user_limits (
    account     TEXT NOT NULL,
    digits      INTEGER NOT NULL,
    limit_value INTEGER NOT NULL,
    updated_at  INTEGER NOT NULL,
    deleted     INTEGER NOT NULL DEFAULT 0,
    device_id   TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (account, digits)
);

-- 后台下发的登录许可，App 端只读。登录时 App 优先看这张表，没有行再退回
-- manage_users 的期限（员工的档案行里也存着一份，供用户管理页显示）。
CREATE TABLE IF NOT EXISTS licenses (
    account       TEXT PRIMARY KEY,
    license_start TEXT NOT NULL,
    license_end   TEXT NOT NULL,
    active        INTEGER NOT NULL DEFAULT 1,
    updated_at    INTEGER NOT NULL,
    deleted       INTEGER NOT NULL DEFAULT 0,
    device_id     TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS orders (
    id         TEXT PRIMARY KEY,
    date       TEXT NOT NULL,
    seller     TEXT NOT NULL,
    customer   TEXT NOT NULL,
    total      REAL NOT NULL,
    commission REAL NOT NULL,
    redeemed   INTEGER NOT NULL,
    voided     INTEGER NOT NULL DEFAULT 0,
    qr_token   TEXT NOT NULL DEFAULT '',
    ticket_no  TEXT NOT NULL DEFAULT '',
    voided_at  TEXT NOT NULL DEFAULT '',
    redeemed_at TEXT NOT NULL DEFAULT '',
    remark     TEXT NOT NULL DEFAULT '',
    updated_at INTEGER NOT NULL,
    deleted    INTEGER NOT NULL DEFAULT 0,
    device_id  TEXT NOT NULL DEFAULT ''
);

-- 本地 tickets 的自增 id 跨设备会撞，云端改用业务键 (order_id, kind, number)
CREATE TABLE IF NOT EXISTS tickets (
    order_id   TEXT NOT NULL,
    kind       TEXT NOT NULL,
    number     TEXT NOT NULL,
    quantity   INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted    INTEGER NOT NULL DEFAULT 0,
    device_id  TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (order_id, kind, number)
);

CREATE TABLE IF NOT EXISTS sellers (
    name            TEXT PRIMARY KEY,
    store           TEXT NOT NULL,
    commission_rate REAL NOT NULL,
    active          INTEGER NOT NULL,
    updated_at      INTEGER NOT NULL,
    deleted         INTEGER NOT NULL DEFAULT 0,
    device_id       TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS stores (
    name          TEXT PRIMARY KEY,
    manager       TEXT NOT NULL,
    license_end   TEXT NOT NULL,
    monthly_sales REAL NOT NULL,
    updated_at    INTEGER NOT NULL,
    deleted       INTEGER NOT NULL DEFAULT 0,
    device_id     TEXT NOT NULL DEFAULT ''
);

-- 往期中奖记录：每次保存开奖号码时自动归档一期，同期号覆盖。
CREATE TABLE IF NOT EXISTS draws (
    id          TEXT PRIMARY KEY,
    draw_date   TEXT NOT NULL,
    limit_two   INTEGER NOT NULL,
    limit_four  INTEGER NOT NULL,
    lock_at     TEXT NOT NULL,
    first       TEXT NOT NULL,
    second      TEXT NOT NULL,
    third       TEXT NOT NULL,
    locked      TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted    INTEGER NOT NULL DEFAULT 0,
    device_id  TEXT NOT NULL DEFAULT ''
);

-- Rules（含 drawn_first/second/third 开奖号码）整体以 JSON 存在这里
CREATE TABLE IF NOT EXISTS settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted    INTEGER NOT NULL DEFAULT 0,
    device_id  TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS devices (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL DEFAULT '',
    platform   TEXT NOT NULL DEFAULT '',
    last_seen  INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

-- 登录失败限流：按 IP+账号 计数，连续失败 10 次锁 15 分钟，成功登录即清除。
CREATE TABLE IF NOT EXISTS login_guard (
    guard_key    TEXT PRIMARY KEY,
    fails        INTEGER NOT NULL DEFAULT 0,
    locked_until INTEGER NOT NULL DEFAULT 0,
    updated_at   INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_orders_updated      ON orders(updated_at);
CREATE INDEX IF NOT EXISTS idx_tickets_updated     ON tickets(updated_at);
CREATE INDEX IF NOT EXISTS idx_accounts_updated    ON accounts(updated_at);
CREATE INDEX IF NOT EXISTS idx_users_updated       ON manage_users(updated_at);
CREATE INDEX IF NOT EXISTS idx_limits_updated      ON user_limits(updated_at);
CREATE INDEX IF NOT EXISTS idx_licenses_updated    ON licenses(updated_at);
CREATE INDEX IF NOT EXISTS idx_sellers_updated     ON sellers(updated_at);
CREATE INDEX IF NOT EXISTS idx_stores_updated      ON stores(updated_at);
CREATE INDEX IF NOT EXISTS idx_draws_updated       ON draws(updated_at);
CREATE INDEX IF NOT EXISTS idx_settings_updated    ON settings(updated_at);
