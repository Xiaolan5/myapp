# 三标捞多D · 后台管理

管理 App 会员账号的 Web 后台：登录、左侧「会员」侧栏、创建管理员 / 员工、增删账号、设置有效期（含到期提醒）。零依赖，`node:http` + `node:sqlite` 直接跑，不需要 `npm install`。

## 启动

```powershell
node --no-warnings admin/server.mjs
# 或双击 admin/start.cmd
```

打开 <http://127.0.0.1:8788>，默认后台账号 **admin / 123456**（首次登录后到「账号设置」改掉）。

可选参数：`--port 8788`、`--host 127.0.0.1`（想让同网段手机访问就写 `--host 0.0.0.0`）。

## 功能

| 区域 | 说明 |
| --- | --- |
| 登录页 | 后台独立账号，scrypt 加盐哈希 + HMAC 签名 Cookie，7 天免登录 |
| 左侧「会员」 | 全部会员 / 管理员 / 员工三种视图，带人数角标 |
| 新增会员 | 分段选择**管理员**或**员工**，填姓名、登录账号、初始密码、门店、佣金、备注 |
| 有效期 | 起始 / 到期日期，3 个月 / 半年 / 1 年 / 3 年快捷，实时显示「剩余 N 天」；列表里过期标红、30 天内标黄 |
| 编辑 | 改任意字段，含角色升降级、启停、密码（留空则不变） |
| 删除 | 二次确认，软删除（`deleted=1`），账号名可重新使用 |
| 账号设置 | 修改后台登录密码 |
| 操作记录 | 登录、增删改会员、改密码、同步操作全部留痕，带前后值 |
| 云同步 | 把会员改动推到 Cloudflare D1（`accounts` / `manage_users` / `user_limits`），也能把云端改动拉回来 |

保护规则：**不允许删除或降级最后一名管理员**，避免把自己锁在门外。

## 数据在哪

`admin/data/admin.db`（SQLite，WAL），首次启动自动建表并写入 4 个种子账号（admin / c002 / c003 / c004，与 App 的种子一致）。`admin/data/` 已在 `.gitignore` 里。

备份：停服务后直接复制 `admin/data/admin.db`（连同 `-wal` / `-shm`）。

## 与 App 账号体系的关系

会员表字段刻意与 App 的 `accounts` / `manage_users` 对齐，方便后续整行推到 D1：

| 后台 `members` | App / D1 | 备注 |
| --- | --- | --- |
| `account` | `accounts.username` = `manage_users.account` | 两表的主键 |
| `password` | `accounts.password` | 保持明文，因为 App 端是明文比对 |
| `role` | `accounts.role` | `admin` / `employee` |
| `store` | `accounts.store` | |
| `name` / `commission` / `license_start` / `license_end` / `active` | `manage_users` 同名列 | 日期存 ISO，推云时转成 App 的 `M/D/YYYY` |
| `updated_at` / `deleted` | 同步列 | LWW + 软删除，和 Worker 协议一致 |

> **数据流**：后台先写本地 `admin.db`（权威、断网也能改），同时进 `sync_outbox` 队列，再由「云同步」推到 D1；云端改动也能拉回来合并。本地库不会被云端直接覆盖——有未推的改动时以本地为准。

## 下一步接云同步（已实现，见下节）

后台保存会员后会自动推到 Cloudflare D1，手机端 App 下拉即可登录。

## 云同步（已接通）

侧栏「云同步」页填三项即可：

| 项 | 值 |
| --- | --- |
| Worker 地址 | `https://sanbiao-lite-sync.2411762397.workers.dev` |
| 同步令牌 | 与 `cloudflare/.dev.vars` 的 `SYNC_TOKEN` 一致（保存后显示打码值，留空表示不改） |
| 出网代理 | `socks5h://127.0.0.1:1080`（国内直连 `*.workers.dev` 会被重置；留空走直连） |

打开「自动推送」，保存会员后 800ms 防抖推送；启动时若队列里有积压也会补推。

**首次点「立即同步」**会全量拉取云端账号，并清掉从没编辑过的示例会员（`updated_at == created_at` 的那几行），所以第一次看到的列表就是云端真实数据。

### 行怎么拆、怎么拼

| 后台动作 | 推到 D1 的行 |
| --- | --- |
| 新建/修改员工 | `accounts` + `manage_users` + `user_limits`（2 位、4 位各一行） |
| 新建/修改管理员 | 只推 `accounts`（App 的用户管理页本来就没有管理员档案） |
| 员工 → 管理员 | `accounts` 更新 + 旧的 `manage_users` / `user_limits` 推 `deleted=1` 墓碑 |
| 删除 | 三类行全部推墓碑 |

日期在推的时候转成 App 的 `M/D/YYYY`，拉回来再转 `YYYY-MM-DD`。

### 已知边界

- **管理员的有效期只在后台生效**：App 的 `accounts` 表没有有效期字段，`manage_users` 里也没有管理员这一行，所以 App 登录不校验管理员的到期时间。员工的有效期同样只是展示，App 目前不拦过期登录——要硬性封禁得改 Rust 端登录逻辑。
- 推送后要等 App 下一次拉取（启动时或 25 秒空闲定时）才能在手机上看到。
- 手机联调：`python scripts/prod_relay.py` + `adb reverse tcp:8791 tcp:8791`，手机端 `sync_url = http://127.0.0.1:8791`。
- 同步走 LWW，本地有未推行时不会被远端更旧的版本覆盖；冲突以时间戳大者为准。

## 安全须知

- 只在本机或内网跑，**不要直接把 8788 端口暴露到公网**（无 HTTPS、会话 Cookie 无 Secure）。
- 会员密码是明文存储，这是沿用 App / D1 的现状；后台里能改密码，别把库文件外发。
- 后台账号（`admins` 表）与会员账号（`members`）完全分离，会员改密码不会影响后台登录。

## 文件

```
admin/
├── server.mjs        # 服务端：路由、鉴权、SQLite、静态文件
├── sync.mjs          # 云同步：拆行/拼行、push、pull、出网（curl/fetch）
├── schema.sql        # admins / members / audit_log / sync_outbox / sync_state
├── start.cmd         # 双击启动
├── public/
│   ├── index.html    # 登录页 + 后台布局 + 弹窗 + 云同步页
│   ├── style.css
│   └── app.js
└── data/             # 运行时生成（admin.db / sync.json / secret.key，不入库）
```
