-- 0.6.2：新增登录许可表。
--
-- 有效期以前只存在 manage_users 里，而管理员没有档案行，所以后台给管理员设的
-- 期限根本落不到 App 的登录判断上。这张表把「谁能登录、能登到哪天」独立出来，
-- 由后台下发、App 只读镜像：登录时先看它，没有行再退回 manage_users。

CREATE TABLE IF NOT EXISTS licenses (
    account       TEXT PRIMARY KEY,
    license_start TEXT NOT NULL,
    license_end   TEXT NOT NULL,
    active        INTEGER NOT NULL DEFAULT 1,
    updated_at    INTEGER NOT NULL,
    deleted       INTEGER NOT NULL DEFAULT 0,
    device_id     TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_licenses_updated ON licenses(updated_at);
