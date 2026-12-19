# 三标捞多D · 后台管理

管理 App 会员账号的 Web 后台：登录、左侧「会员」侧栏、创建管理员 / 员工、增删账号、设置有效期（含到期提醒）。零依赖，`node:http` + `node:sqlite` 直接跑，不需要 `npm install`。

## 启动

```powershell
node --no-warnings admin/server.mjs
# 或双击 admin/start.cmd
```

打开 <http://127.0.0.1:8788>。首次启动会创建默认账号 `admin / 123456`；**当前部署已改名为 `superadmin` 并改过密码**，密码不要写进文档或外发，忘了就到服务端 `admins` 表重置。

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
| 云同步 | 把会员改动推到 Cloudflare D1（`accounts` / `manage_users` / `user_limits` / `licenses`），也能把云端改动拉回来；「重新下发」补推全部会员 |

保护规则：**不允许删除或降级最后一名管理员**，避免把自己锁在门外。

## 数据在哪

`admin/data/admin.db`（SQLite，WAL），首次启动自动建表并写入 4 个种子账号（admin / c002 / c003 / c004，与 App 的种子一致）。`admin/data/` 已在 `.gitignore` 里。

备份：生产服务器由 `sanbiao-backup.timer` 每天 03:30 自动在线备份到 `/opt/sanbiao-lite/backups/`（保留 14 天，见根目录 README「服务器数据库备份」）；本机开发环境可停服务后复制 `admin/data/admin.db`（连同 `-wal` / `-shm`），或使用 `sqlite3 admin/data/admin.db ".backup backup.db"` 在线备份。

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
| 新建/修改员工 | `accounts` + `manage_users` + `user_limits`（2 位、4 位各一行）+ `licenses` |
| 新建/修改管理员 | `accounts` + `licenses`（App 的用户管理页本来就没有管理员档案，期限只能走 `licenses`） |
| 员工 → 管理员 | `accounts` 更新 + 旧的 `manage_users` / `user_limits` 推 `deleted=1` 墓碑 + `licenses` 更新 |
| 删除 | 这几类行全部推墓碑 |
| 「重新下发」 | 把所有活着的会员按上表重新排一遍队（新装设备 / 升级 0.6.2 后补齐 `licenses` 用） |

日期在推的时候转成 App 的 `M/D/YYYY`，拉回来再转 `YYYY-MM-DD`。`licenses` 是单向的：App 只读镜像，从不往回推，所以后台永远是期限的权威来源。

### 已知边界

- **期限按角色生效（App 0.6.5 起）**：后台把每个会员的期限写进 `licenses` 表（管理员没有 `manage_users` 档案行，也能有期限）。App 登录先看 `licenses`，没有行再退回 `manage_users`。**员工**到期 / 未生效 → 拦在登录页；**管理员**只是后台授予的身份，到期 / 未生效照常登录，但进入只读模式（不能落单、开奖、兑奖、删除、改用户管理/设置），页面顶部有黄条说明，续期后自动解锁。截止日当天仍可用；没设期限（`待设置`）或日期格式认不出来时一律放行，避免把自己锁在门外。
- **停用是硬闸门（0.6.3 起）**：`active = 0` 不分管理员/员工，立刻拦登录，且不看日期。会话中途下发停用也会马上踢回登录页。
- 已经上线过的老会员需要点一次「重新下发」才会补上 `licenses` 行；没补之前登录走的是 `manage_users` 的期限，行为一样。
- 推送后要等 App 下一次拉取（启动时或 25 秒空闲定时）才能在手机上看到。
- **当前部署的正式同步地址是 `https://sync.sanbiaolaoduo.com`**（Worker 自定义域名，国内可直连，不需要代理，也不要 `adb reverse`）。`python scripts/prod_relay.py` + `adb reverse tcp:8791 tcp:8791` 只是断网/调试时的兜底方案。
- 同步走 LWW，本地有未推行时不会被远端更旧的版本覆盖；冲突以时间戳大者为准。

## 版本发布（App 更新推送）

后台左侧「版本发布」页可上传新的安卓安装包：填 versionCode（须大于线上版本）、版本名、最低可用版本（低于它的 App 会被强制更新，0 表示不强制）与更新说明，上传时显示进度。

- APK 存到 `public/download/sanbiao-lite-<versionName>-arm64.apk`，同时重写 `public/download/version.json`（versionCode / versionName / apkUrl / sha256 / notes / minVersionCode / publishedAt），并在 `app_releases` 表留一条发布记录。
- App 每次冷启动请求 `https://admin.sanbiaolaoduo.com/download/version.json`：`versionCode` 比本机大就弹「软件更新」窗；点「立即更新」跳系统浏览器下载 APK，覆盖安装即可（同包名同签名，数据保留）；点「稍后」后同一版本不再提示。
- 接口（需后台登录）：`GET /api/app/releases`、`POST /api/app/release/prepare`（JSON 元数据，返回一次性上传 token）、`PUT /api/app/release/upload?token=...`（原始 APK 字节，上限 100MB，校验 ZIP 头）。
- 回滚：Android 不允许低 versionCode 覆盖，只能重新发布一个更高 versionCode 的旧版安装包。

## 安卓 APK

`admin/android/` 是一个独立的 Gradle 工程，把后台装成手机 App。**它是 WebView 外壳，不是把 Node 服务塞进手机**——手机的活儿只是打开电脑/服务器上的那个网址，所以后台必须能被手机访问到。

```powershell
# 出包（约 45 秒，离线复用 app/tools 里的 JDK17 + Gradle 缓存）
powershell -ExecutionPolicy Bypass -File .\admin\build-admin-apk.ps1
# 产物：sanbiao-admin-0.1.0.apk
```

首次启动只有一屏配置：

- 手填地址，例如 `http://192.168.1.5:8788`（不带端口会自动补 8788）
- 或点「自动查找局域网后台」，扫本机所在 /24 网段的 8788 端口
- 连上后地址会记住，下次直接进；连不上时底部红条提供「重试 / 换地址」

### 前提：手机必须真的能访问到后台

这是最容易踩空的一步。把电脑和手机放到**同一个子网**才算通：

| 场景 | 做法 |
| --- | --- |
| 店里/家里有 WiFi | 电脑和手机连同一台路由器（电脑有无线网卡就别用有线） |
| 临时演示、外出 | 手机开热点，电脑连这个热点 |
| 想随时随地用 | 把后台部署到有公网地址的服务器，或 Cloudflare Tunnel 映射本机 |

判断方法：后台日志会打印监听地址，`--host 0.0.0.0` 才能被局域网访问（默认 `127.0.0.1` 只有本机能连）。

```bash
node --no-warnings admin/server.mjs --host 0.0.0.0   # 局域网可访问
```

如果电脑的 IP 和手机不在同一段（例如电脑 `192.248.210.x`、手机 `192.168.1.x`），自动查找一定扫不到，属于网络不通，不是 App 的问题。

### 装上被 MIUI 拦

小米/红米会直接返回 `INSTALL_FAILED_USER_RESTRICTED`。打开 **设置 → 更多设置 → 开发者选项 → USB 安装**（可能需要登录小米账号），然后重新 `adb install -r` 即可。

## 公网访问（Cloudflare 隧道）

手机上要"随时随地"打开后台，本机必须能被公网访问。8080/8788 这类端口**不要**直接映射出去（明文 HTTP），用 Cloudflare 隧道把流量加密转发：

```
手机 → https://你的地址 → Cloudflare 边缘 → 加密隧道 → 本机 127.0.0.1:8788
```

本机 **不需要公网 IP、不用开端口、不用改路由**，只要出网能连 Cloudflare 就行。

### 两种隧道

| | 临时隧道（免费，零配置） | 固定隧道（推荐长期用） |
| --- | --- | --- |
| 启动 | `admin\start-public.cmd` | `admin\start-public-named.cmd` |
| 地址 | `https://<随机词>.trycloudflare.com` | `https://admin.你的域名` |
| 稳定性 | **每次重启都变**；Cloudflare 对同一 IP 有创建频率限制，会返回 `429` | 固定不变 |
| 前提 | 无 | 一个域名，NS 已指向 Cloudflare |

临时隧道适合"先跑起来看看"，**不适合当日常入口**——地址一变，手机 App 里存的地址就失效了。

**当前部署已切到固定隧道**：域名 `sanbiaolaoduo.com` 已接入 Cloudflare，固定隧道名 `sanbiao-admin`（ID `8137445d-1ed3-450e-a2ad-0733add997a4`），DNS 为 `admin.sanbiaolaoduo.com` → `<tunnel-id>.cfargotunnel.com`（已代理）。启动命令：

```powershell
# 在 cloudflare\bin 目录下，确保 config.yml 和 sanbiao-admin.json 都在
cloudflared.exe tunnel --config config.yml run sanbiao-admin
# 或直接在项目根目录：admin\start-public-named.cmd（会同时拉起后台服务和隧道）
```

后台固定入口：**https://admin.sanbiaolaoduo.com**；App/后台同步入口：**https://sync.sanbiaolaoduo.com**。两个地址都不再随重启变化，App 同步也不需要 `adb reverse`。

### 常开服务器部署（2026-12-17 起，推荐）

后台 Node 服务与固定隧道已从 Windows 电脑迁到常开的雨云香港服务器，电脑关机不再影响后台：

- 服务器：雨云 cn-hk1（中国香港四区，IIJ 线路），`38.244.14.194`，Ubuntu 24.04，2C/2G/30G，月付（下次到期 2027-01-17，控制台可开自动续费）。
- 程序目录：`/opt/sanbiao-lite/admin`（`server.mjs`、`sync.mjs`、`schema.sql`、`public/`、`data/admin.db`、`data/secret.key`、`data/sync.json`）；Node v22.24.0 装在 `/usr/local/bin/node`。
- systemd 两个常驻服务：`sanbiao-admin.service`（监听 `127.0.0.1:8788`，`Restart=always`）和 `sanbiao-tunnel.service`（cloudflared，配置在 `/etc/cloudflared/config.yml`，凭据 `/etc/cloudflared/sanbiao-admin.json`）。
- 常用命令：`systemctl status sanbiao-admin sanbiao-tunnel`、`journalctl -u sanbiao-admin -f`、`systemctl restart sanbiao-admin`。
- 更新代码：本地改完 `admin/server.mjs` 等后，用 scp 传到 `/opt/sanbiao-lite/admin/` 再 `systemctl restart sanbiao-admin`；数据库备份可 `sqlite3 /opt/sanbiao-lite/admin/data/admin.db ".backup /root/admin-backup-$(date +%F).db"`。
- 本机的 `admin\start-public-named.cmd` 仅作为应急备用，平时不要同时启动（同一隧道双连接会分流请求）。

### 配置固定隧道（一次性）

```powershell
# 1. 先确认域名已接入 Cloudflare（NS 生效）
# 2. 一条命令完成登录授权、建隧道、绑 DNS、写配置
powershell -ExecutionPolicy Bypass -File .\admin\setup-tunnel.ps1 -Domain example.com

# 3. 之后每次启动
admin\start-public-named.cmd
```

`setup-tunnel.ps1` 会打开浏览器让你授权（选域名所在的同一账号），然后生成 `cloudflare/bin/config.yml`。域名开销一般在每年几十元，是这个方案里唯一的成本。

### 暴露到公网后的安全约束

- **必须改掉默认密码** `admin/123456`。后台已内置防护：同一 IP 连续失败 5 次锁 60 秒（返回 `429`）。
- 会话 Cookie 会按协议自动加 `Secure`：走隧道（https）时加，局域网 http 直连时不加，两种情况都能正常登录。
- 改密码会让**所有已登录设备立即掉线**（会话里绑了密码指纹），换密码后记得各处重新登录。
- 会员密码在库里是明文（沿用 App / D1 的现状），这个后台不要外发给无关人员。
- 想再加一层门：Cloudflare Zero Trust 的 Access 可以在隧道前加邮箱/OTP 验证，免费版够用。

## 安全须知

- 不打算对外时只在本机或内网跑；要对外就走 Cloudflare 隧道，**不要把 8788 端口直接映射到公网**（明文 HTTP、无 TLS）。
- 走公网前先改掉默认密码；登录已有限流（5 次失败锁 60 秒），改密码会踢掉所有旧会话。
- 会员密码是明文存储，这是沿用 App / D1 的现状；后台里能改密码，别把库文件外发。
- 后台账号（`admins` 表）与会员账号（`members`）完全分离，会员改密码不会影响后台登录。

## 文件

```
admin/
├── server.mjs          # 服务端：路由、鉴权、SQLite、静态文件
├── sync.mjs            # 云同步：拆行/拼行、push、pull、出网（curl/fetch）
├── schema.sql          # admins / members / audit_log / sync_outbox / sync_state
├── start.cmd           # 双击启动
├── start-public.cmd    # 后台 + 临时公网隧道（地址每次变）
├── start-public-named.cmd  # 后台 + 固定域名隧道
├── setup-tunnel.ps1    # 一次性配置固定域名隧道
├── build-admin-apk.ps1 # 打安卓包
├── public/
│   ├── index.html      # 登录页 + 后台布局 + 弹窗 + 云同步页
│   ├── style.css
│   └── app.js
├── android/            # 安卓外壳工程（纯 Java + WebView，零第三方依赖）
│   └── app/src/main/
│       ├── AndroidManifest.xml
│       ├── java/com/sanbiao/admin/MainActivity.java
│       └── res/drawable/ic_launcher.xml
└── data/               # 运行时生成（admin.db / sync.json / secret.key，不入库）
```
