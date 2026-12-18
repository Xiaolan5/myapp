# 云同步后端（Cloudflare Worker + D1）

本地 SQLite 仍是权威数据源，云端只做汇聚与分发。按行 last-write-wins + 软删除。

## 已部署资源

| 资源 | 值 |
|---|---|
| Worker | `sanbiao-lite-sync` |
| 入口 | `https://sanbiao-lite-sync.2411762397.workers.dev` |
| D1 库 | `sanbiao-lite` |
| D1 ID | 见本地 `wrangler.toml`（不入库） |
| 账号 | `2411762397@qq.com's Account`（`57e907861d530172358c3dffb1efadf7`） |
| Region | WNAM（首次查询后按访问位置就近路由） |

> 注意：`*.workers.dev` 在部分国内网络会被 RST / DNS 污染，需要自定义域名或可访问的网络环境。

### 首次在新机器上部署

```bash
cd cloudflare
cp wrangler.example.toml wrangler.toml     # 填上自己的 database_id（wrangler d1 list 查）
wrangler d1 execute sanbiao-lite --remote --file schema.sql
wrangler deploy
wrangler secret put SYNC_TOKEN             # 粘贴 .dev.vars 里那个值
```

`wrangler` 不支持环境变量插值，所以真实的 `wrangler.toml` 只留在本地（已 gitignore）。

## 令牌

同步令牌存在 `cloudflare/.dev.vars` 的 `SYNC_TOKEN`，**已加入 .gitignore，不入库**。
云端同名 secret 已用 `wrangler secret put SYNC_TOKEN` 写入。

轮换方式：

```bash
cd cloudflare
NEW=$(node -e "process.stdout.write(require('crypto').randomBytes(24).toString('hex'))")
printf 'SYNC_TOKEN=%s\n' "$NEW" > .dev.vars
printf '%s' "$NEW" | wrangler secret put SYNC_TOKEN
```

## 表结构

与 App 本地 SQLite 的 8 张表一一对应（`accounts` / `manage_users` / `user_limits` / `orders` / `tickets` / `sellers` / `stores` / `settings`），
外加 0.6.2 起的 `licenses`（后台下发的登录许可，App 只读镜像）。每张表都额外带三列：

- `updated_at` 毫秒时间戳，LWW 比较依据
- `deleted` 软删除标记
- `device_id` 最后修改来源设备

另加 `devices` 表登记接入设备。

`tickets` 的主键改为 `(order_id, kind, number)`，因为本地自增 id 跨设备会撞。

开奖号码（`drawn_first/second/third`）和规则一起以 JSON 存在 `settings.rules` 里。

## 接口

除 `/`、`/v1/health` 和 `POST /v1/auth/login` 外均需 `Authorization: Bearer <SYNC_TOKEN>`。
登录接口直接查 D1 校验账号密码，不需要令牌；校验通过时响应里带回 `sync_token`，
App 自动保存到本地并开启同步，新设备不用再手工放 `sync.json`。

```
GET  /                       概览页（各表行数）
GET  /v1/health              健康检查
POST /v1/auth/login          登录校验（免令牌，成功带回 sync_token）
POST /v1/auth/change-password  修改密码（需令牌 + 旧密码相符，新密码 4~64 位）
POST /v1/push                推送变更
GET  /v1/pull?since=<ms>     拉取增量
POST /v1/devices/register    登记设备
```

改密接口 body：`{ "username", "old_password", "new_password" }`。旧密码须与 D1
`accounts.password` 相符；新密码 4~64 位且不得与旧密码相同。成功后 `UPDATE
accounts SET password=?, updated_at=now`，用当前时间作最新版本，避免被后台
较早的一次账号下发覆盖。改完 App 会同步本地 accounts 密码与基线，防止旧
密码又通过增量推送写回云端。注意密码仍是明文比对（与登录同源），后台
管理系统里也要同步改成新密码，否则后台编辑该会员时可能下发回旧密码。

推送体：

```json
{
  "device_id": "abc123",
  "device_name": "红姐的手机",
  "platform": "android",
  "changes": {
    "orders": [{ "id": "127-0001", "date": "...", "seller": "...", "customer": "...",
                 "total": 2.25, "commission": 0.27, "redeemed": 0,
                 "updated_at": 1765000000000 }],
    "tickets": [{ "order_id": "127-0001", "kind": "two", "number": "13",
                  "quantity": 3, "updated_at": 1765000000000 }]
  }
}
```

- `updated_at` 必填，缺失会被拒绝（避免用错时间戳覆盖别人数据）
- 同一主键、`updated_at` 不比云端新 → 静默跳过（返回 `written` 但行不变）
- 删除 → 推 `deleted: 1` + 更新的 `updated_at`
- 单批建议 ≤ 500 行；Worker 内部按 40 条一组 `batch()` 提交

推送响应会逐行回报结果：

```json
{ "ok": true, "written": 2,
  "rejected": { "accounts[1]": "accounts.password 缺失" },
  "rejected_rows": [{ "table": "accounts", "index": 1, "error": "accounts.password 缺失" }] }
```

`rejected_rows` 里的 `index` 是该表数组内的下标，客户端据此**只删掉被收下的行**，
被拒的行留在本地队列里重试；连续失败 5 次进 `sync_dead_letter`，不再堵队头。

拉取响应：

```json
{ "ok": true, "since": 0, "next_since": 1765000123456, "has_more": false,
  "counts": { "orders": 5, "tickets": 8 },
  "changes": { "orders": [ ... ], "tickets": [ ... ] } }
```

- `next_since` 下次带上它即增量；`changes` 里 `deleted: 1` 表示本地要删
- `has_more` 为真说明某张表被 `limit` 截断（默认 5000），客户端会继续翻页
- 墓碑（`deleted = 1`）保留 180 天后在下次推送时清掉

## 常用命令

```bash
cd cloudflare
wrangler deploy                                   # 发布
wrangler tail                                     # 看实时日志
wrangler d1 execute sanbiao-lite --remote --command "SELECT COUNT(*) FROM orders"
wrangler d1 execute sanbiao-lite --remote --file schema.sql   # 首次建表
wrangler d1 execute sanbiao-lite --remote --file migrations/002-licenses.sql  # 0.6.2 的登录许可表（已有库补建）
wrangler d1 execute sanbiao-lite --remote --file migrations/003-orders-voided.sql  # 0.9.7 的订单作废列（已有库补建）
wrangler dev --port 8787                          # 本地跑（本地 D1 + .dev.vars）
```

本地模式首次需先建表：

```bash
wrangler d1 execute sanbiao-lite --local --file schema.sql
```

## 已通过的验证

### 2026-12-14 双向同步（0.6.0）

本地 `wrangler dev` + 桌面 App 端到端：

- 缺列行 → `rejected_rows` 精确到 `{table, index}`，好行照常入库（`written: 1`）
- `pull?since=0` 返回账号行，`has_more: false`
- 用返回的 `next_since` 再拉 → 0 行（游标正确、无重复）
- 推墓碑 → 增量里 `deleted: 1`
- `limit=1` → 只回 1 行且 `has_more: true`
- 错误 token → 401
- 桌面 App `--sync-once`：首推 17 行账号（5 accounts / 4 manage_users / 8 user_limits）
- 云端插一条订单 → App 拉取 2 行（1 单 + 1 票），本地库出现该单，`pull_since` 前进
- 云端把该行 `updated_at` 改旧 → 拉取 0 行，本地保持原值（LWW 生效）
- 云端把该行标 `deleted=1` → 拉取 1 行，本地删单并清掉它的票

### 2026-12-14 单向推送

- 无 token → 401；带 token → 正常
- push 4 类数据 → `written: 5`，`applied` 分表计数正确
- 推更旧 `updated_at` → 不覆盖（total 保持 2.25）
- 推更新 `updated_at` → 覆盖（total 3.5、redeemed 1）
- 软删除 → 增量返回 `deleted: 1`
- `pull?since=` 增量只返回新变化，`next_since` 正确
- 远端 D1：9 张表齐全，INSERT/SELECT/DELETE 往返正常

### 真机（Xiaomi 17 Pro Max / 0.5.3）端到端

- 首次联网推送 `[sync] pushed 21 rows, 0 left`，D1 落库
  orders 5 / tickets 8 / sellers 4 / stores 3 / settings 1 / devices 1
- 新增落单 → 只推 2 行（1 单 + 1 票），云端 orders 6 / tickets 9
- 删除该单 → 推 2 行墓碑，云端 `deleted=1`，有效行回到 5 / 8
- `adb logcat -s sanbiao` 可看到 `[sync] pushed N rows` / `[sync] push failed: …`

## App 端配置

新设备**什么都不用配**：直接输入账号密码登录，Worker 校验通过后下发 `sync_token`，
App 自动写入 settings 并启动同步。

手动入口只用于自定义服务器或覆盖令牌：

1. App「规则设置 → 云同步」里填「服务器地址」（留空自动用 `DEFAULT_BASE_URL`）和「同步令牌」，点「启用同步」。
2. **配置文件导入**（自定义地址/离线兜底）：手机键盘敲 48 位令牌容易被中文输入法搞乱，
   可以把 `sync.json` 推到应用外部目录，下次启动自动导入并改名为 `sync.json.imported`：

```bash
cat > sync.json <<'EOF'
{ "url": "https://sanbiao-lite-sync.2411762397.workers.dev",
  "token": "<.dev.vars 里的 SYNC_TOKEN>",
  "enabled": true }
EOF
adb push sync.json /sdcard/Android/data/com.sanbiao.lite/files/sync.json
adb shell am force-stop com.sanbiao.lite && adb shell am start -n com.sanbiao.lite/.MainActivity
```

启动时 `sync::import_provision_file()` 会读取并改名成 `sync.json.imported`，不会反复覆盖。

> **权限坑**：`AndroidManifest.xml` 必须声明 `android.permission.INTERNET`。
> 少了它，`getaddrinfo` 直接返回 `No address associated with hostname`，
> 界面上的表现是「同步失败：io: failed to lookup address information」，
> 极易被误判成 DNS / 墙的问题。

## 本地库的同步元数据

App 侧新增三张内部表（不进同步范围）：

| 表 | 用途 |
|---|---|
| `sync_outbox` | 待推队列。`attempts` / `last_error` 记录失败次数与原因 |
| `sync_dead_letter` | 连续 5 次被拒的行，可在设置页「重试死信」搬回队列 |
| `sync_state` | `pull_since` 游标、`revision`（UI 重载信号）、`clock_offset`、`accounts_seeded` |
| `sync_row_version` | 每行最后已知的 `updated_at`，拉取时用来判断谁更新 |

冲突规则三条：

1. 本机这一行还在 `sync_outbox` 里没推出去 → 一律以本地为准
2. 远端 `updated_at` 不比本地记录的新 → 跳过
3. 否则应用远端（含 `deleted` 的删除）

`clock_offset` 用每次响应里的 `server_time` 校准，避免设备时间偏差让某台机器永远赢。

## 尚未完成

- **自定义域名**：`*.workers.dev` 在部分网络被阻断，配个自有域名最省事。
  联调阶段的绕法：本机跑 `python scripts/prod_relay.py`（明文 HTTP → 经本机
  SOCKS5 转发到生产的 Worker），`adb reverse tcp:8791 tcp:8791`，手机端
  `sync_url` 填 `http://127.0.0.1:8791` 即可在真机上跑通生产库的推拉。
- **`has_more` 的边界**：单表一次超过 5000 行、且这些行时间戳完全相同时，
  分页边界上的行可能被跳过。当前数据量离这个量级很远。
