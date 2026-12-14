# 云同步后端（Cloudflare Worker + D1）

本地 SQLite 仍是权威数据源，云端只做汇聚与分发。按行 last-write-wins + 软删除。

## 已部署资源

| 资源 | 值 |
|---|---|
| Worker | `sanbiao-lite-sync` |
| 入口 | `https://sanbiao-lite-sync.2411762397.workers.dev` |
| D1 库 | `sanbiao-lite` |
| D1 ID | `242b04ec-650e-446d-b3ef-5d8a7e5c0846` |
| 账号 | `2411762397@qq.com's Account`（`57e907861d530172358c3dffb1efadf7`） |
| Region | WNAM（首次查询后按访问位置就近路由） |

> 注意：`*.workers.dev` 在部分国内网络会被 RST / DNS 污染，需要自定义域名或可访问的网络环境。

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
额外三列：

- `updated_at` 毫秒时间戳，LWW 比较依据
- `deleted` 软删除标记
- `device_id` 最后修改来源设备

另加 `devices` 表登记接入设备。

`tickets` 的主键改为 `(order_id, kind, number)`，因为本地自增 id 跨设备会撞。

开奖号码（`drawn_first/second/third`）和规则一起以 JSON 存在 `settings.rules` 里。

## 接口

除 `/` 和 `/v1/health` 外均需 `Authorization: Bearer <SYNC_TOKEN>`。

```
GET  /                       概览页（各表行数）
GET  /v1/health              健康检查
POST /v1/push                推送变更
GET  /v1/pull?since=<ms>     拉取增量
POST /v1/devices/register    登记设备
```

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

拉取响应含 `next_since`，下次带上它即增量；`changes` 里 `deleted: 1` 表示本地要删。

## 常用命令

```bash
cd cloudflare
wrangler deploy                                   # 发布
wrangler tail                                     # 看实时日志
wrangler d1 execute sanbiao-lite --remote --command "SELECT COUNT(*) FROM orders"
wrangler d1 execute sanbiao-lite --remote --file schema.sql   # 首次建表
wrangler dev --port 8787                          # 本地跑（本地 D1 + .dev.vars）
```

本地模式首次需先建表：

```bash
wrangler d1 execute sanbiao-lite --local --file schema.sql
```

## 已通过的验证（2026-12-14）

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

两条路，效果一样（都写进本地 `settings` 表）：

1. **设置页 → 规则设置 → 云同步**：填「服务器地址」（留空自动用 `DEFAULT_BASE_URL`）
   和「同步令牌」，点「启用同步」。
2. **配置文件导入**（推荐，手机键盘敲 48 位令牌很容易被中文输入法搞乱）：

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

## 尚未完成

- **拉取（pull）方向**：目前只有 push。另一台设备要读到云端变化，需要再做
  `GET /v1/pull?since=` 的合并逻辑（接口与增量游标已就绪）。
- **自定义域名**：`*.workers.dev` 在部分网络被阻断，配个自有域名最省事。
