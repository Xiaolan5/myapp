-- 登录失败限流表：Worker /v1/auth/login 按 IP+账号 记录连续失败次数。
CREATE TABLE IF NOT EXISTS login_guard (
    guard_key    TEXT PRIMARY KEY,
    fails        INTEGER NOT NULL DEFAULT 0,
    locked_until INTEGER NOT NULL DEFAULT 0,
    updated_at   INTEGER NOT NULL
);
