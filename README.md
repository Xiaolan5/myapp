# 三标捞多D · sanbiao-lite

多店铺彩票「三标」落单与结算系统。原版为 Flutter 应用，本项目是用 **Rust + egui/eframe** 重写的桌面端与 Android 端实现，单进程本地运行、数据落在本地 SQLite；**不联网也能用**，开启云同步后多台设备按行合并。

## 功能

| 模块 | 说明 |
| --- | --- |
| 登录 | 账号密码登录，按账号绑定门店；账号分管理员 / 员工两级，员工不可用「用户管理」「月度总结」「中奖号码录入」；Android 上走系统输入法 |
| 账号层级 | `accounts` → `manage_users` → `user_limits` 三级外键关联，管理员可在用户管理页新增员工账号、设置密码与位数限制 |
| 总览 | 今日/期数维度的销售、中奖、佣金统计，按店铺筛选 |
| 新增落单 | 两位数 / 四位数号码录入、限购校验、实时合计 |
| 落单记录 | 搜索、按兑奖状态筛选、查看 / 修改、批量勾选删除 |
| 兑奖中心 | 待兑奖与已完成兑奖的订单列表，逐笔兑奖 |
| 中奖号码 | 按开奖结果计算每笔订单命中一标/二标/三标的奖金，可重复获奖 |
| 用户与门店 | 销售人员与门店档案、佣金比例、授权到期 |
| 规则设置 | 期数、开奖号码、单价、限购数量、佣金比例 |
| 月度总结 | 按年份 / 月份 / 团体口径查看销售额、客户赢、佣金、余额与 12 个月台账 |
| 用户管理 | 账号与授权列表、已分配位数限制合计，点击铅笔弹出用户名 / 账号 / 密码 / 佣金 / 限制编辑卡片 |
| 云同步 | 可选：把订单票单、账号权限、店铺规则、开奖兑奖推送到 Cloudflare D1，并从云端拉取其他设备的改动（按行 last-write-wins + 软删除） |

## 技术栈

- **UI**：`eframe` / `egui` 0.31.1，自绘界面（无系统控件），桌面与手机共用同一套页面代码，按可用宽度切换单列卡片 / 多列表格布局
- **数据**：`rusqlite`（bundled SQLite），本地库文件是权威源；`sync_outbox` 队列负责把变更推上云
- **云同步**：`ureq` + `rustls`（ring 后端）→ Cloudflare Worker + D1，代码在 `cloudflare/`
- **Android**：`winit` + `android-activity` 的 `NativeActivity` 后端，Rust 编成 `cdylib` 由 Gradle 打进 APK

## 目录结构

```
app/
├── src/
│   ├── lib.rs                 # 全部界面与业务逻辑（桌面/Android 共用）
│   └── main.rs                # 桌面入口
├── Cargo.toml
├── build.rs
├── android_rust/              # Android 工程（Gradle）
│   └── app/src/main/
│       ├── AndroidManifest.xml
│       └── java/com/sanbiao/lite/MainActivity.java   # NativeActivity 子类 + 输入法桥
├── assets/                    # 界面用图
└── MECHANICS.md               # 原版 Dart 快照逆向出的业务规则
build-rust-apk.ps1             # 交叉编译 + 打包 APK 的一键脚本
build-android.ps1
```

## 构建

### 桌面

```bash
cd app
cargo run --bin sanbiao-lite
```

支持调试参数：`--page orders|summary|redeem|...`、`--size 400x856`、`--screenshot out.png`、`--autologin`。

### Android

```powershell
powershell -ExecutionPolicy Bypass -File .\build-rust-apk.ps1 -Release
# 产物：app/android_rust/app/build/outputs/apk/release/app-release.apk
```

前置条件（路径在脚本里是绝对路径，按本机情况调整）：

- Rust target `aarch64-linux-android`
- Android SDK + NDK 28.x，设置 `CC/AR/RANLIB/LINKER` 指向 NDK 的 clang 工具链
- JDK 17、Gradle（走 wrapper）
- `CARGO_TARGET_DIR` 指向纯 ASCII 路径：仓库路径含中文时 `ld.lld` 无法打开对象文件
- 依赖离线构建所需的 `vendor/` 目录不在版本库内，首次构建前执行 `cargo vendor > .cargo/config.toml`

## 版本进度

| 版本 | versionCode | 内容 |
| --- | --- | --- |
| 0.7.0 | 33 | 中奖号码页新增「锁单设置」：可填本地日期时间（`YYYYMMDD` + `HHMM`）保存锁单时间，或用「立即锁单 / 解除锁单」快捷操作；到点后落单页显示「已锁单」、落单/确定按钮同步禁用且不能再购买号码。新增「锁定特别号码」：输入 2 位（Chance）/ 4 位（Billete）号码加入黑名单，支持逐个移除；锁定号码不能加入订单，锁单前已进入草稿的号码在保存时也会被拦截。锁单时间与号码列表都存进 `settings` 并纳入云同步规则白名单，坏日期/坏数据一律不锁单；新增 5 项单元测试（时间解析、锁单判定、号码黑名单、草稿拦截、数据库往返） |
| 0.6.9 | 32 | 个人销售页的「销售人员」改为关联后台管理系统的员工：同步下来的 `accounts`(role=employee) 按账号关联 `manage_users`，姓名、门店、佣金比例、启用/停用全部以后台为准（管理员不列入，同名员工只保留第一条，脏佣金退回默认比例）；删掉页面里已无意义的本地「添加用户」表单，改为只读列表并提示数据来自后台；落单时的销售员不再硬编码，改记当前登录账号对应的后台员工姓名（管理员无员工档案则记账号名）；尚未同步过 `accounts` 的新装设备仍退回本机旧 `sellers` 表/种子数据 |
| 0.6.8 | 31 | 左侧抽屉用户名与角色下方新增账户有效期一行，数据源与登录校验完全一致：优先读后台下发并同步到本机的 `licenses`（起止日期），无行退回 `manage_users`，都没有或日期无法识别显示「有效期未设置」；日期统一成后台列表的 `YYYY/MM/DD`（兼容 `M/D/YYYY` 与 `YYYY-MM-DD`）；手机抽屉显示 `有效期 起 → 止`，桌面宽屏侧栏（226px）只显示 `有效期至 截止日`；每次重绘实时读取 SQLite，后台改期限并同步后下次绘制即更新 |
| 0.6.7 | 30 | 开奖号码页精简排版：删除一标/二标/三标号码卡片右侧的 `Chance 后两位 xx`，删除底部整条 `Chance 比三组号码的最后两位；Billete 从第一位起按顺序比对，尾数不派奖` 提示；当前开奖号码的三张卡片改为同排等宽对齐；更新开奖号码的三个输入框改为同排，输入 ID、数字键盘与保存逻辑不变 |
| 0.6.6 | 29 | 退出登录改为二次确认弹窗（侧栏与设置页两个入口都弹窗，强制踢出仍直接退出）；管理员汇总页末尾新增销售员销量卡片，按日期+销售员分组显示总销量、佣金率、中奖金额合计与收入；员工汇总页不显示该卡片 |
| 0.6.5 | 28 | 管理员只是后台授予的身份，也会过期：**到期/未生效仍能登录、只能看不能写**（落单、开奖、兑奖、删除、用户管理、设置全部锁住，顶部黄条说明原因），续期后自动解锁；员工到期依旧禁止登录；停用（`active=0`）不分角色一律拦登录。云同步中途下发新期限会实时重算权限，无需重新登录；`persist()` 再加一道硬闸，只读状态绝不写盘 |
| 0.6.3 | 26 | 停用即登不上：登录闸门先看 `licenses.active`（无行再退回 `manage_users.active`），后台一按「停用」立刻挡人、不等日期，提示「账号已停用，请联系管理员」；停用判定排在日期解析之前，所以日期是脏数据（`待设置`）也照样拦；管理员不豁免，口径统一「一视同仁」——因此 admin 账号本身也要保持启用并设有效期内 |
| 0.6.2 | 25 | 到期即登不上：新增 `licenses` 表（后台下发、App 只读镜像），登录闸门在密码校验之后比对 `license_end`，过期提示「账号已于 X 到期，请联系管理员续期」，截止日当天仍可用；没有许可行（未设期限 / 老数据）一律放行，坏日期不会把人锁在门外；桌面端首次运行自动建 `data/` 目录（原先目录不存在会静默退化成纯种子模式）；`--login` 截图脚本同样过闸门 |
| 0.6.1 | 24 | 云同步状态卡片补「累计行数」：单次拉取常是 0 行，光看最近一次会以为没同步；同时同步开启时每秒补一帧，静止不碰屏幕也能看到远端改动自动浮上来（原先要动一下屏幕才刷新） |
| 0.6.0 | 23 | 云同步落地：账号三级表（`accounts`/`manage_users`/`user_limits`）随档案差量入队并首次整份播种；拉取按行合并（本地待推行优先、远端更旧跳过、`deleted=1` 删行）；被 Worker 逐行拒绝的行计入 `attempts`，5 次失败进死信并可一键重试；schema 走 `PRAGMA user_version` 迁移；按服务端时间校时钟偏差、Worker 回收 180 天前墓碑、失败指数退避；行内「查看 / 修改 / 打印」热区改 34×30 |
| 0.3.3 | 6 | 落单记录改为批量删除：顶部「删除订单」进入多选，支持全选、勾选高亮、二次确认与合计金额；删除只作用于当前筛选结果 |
| 0.3.2 | 5 | Android 软键盘桥接（Java `MainActivity` + 1×1 `EditText` 快照回传）；惯性滑动；键盘弹出时导航栏浮于键盘之上；切页重置焦点不再误弹输入法；登录后自动收键盘；汇总页「期数」换行错位修复；移除登录页默认账号提示 |
| 0.3.1 | 4 | 兑奖页窄屏金额与按钮重叠修复 |
| 0.3.0 | 3 | 首个可安装到真机的 arm64 APK |

## 已知事项

- **软键盘**：Android `NativeActivity` 不提供 `InputConnection`，输入法提交的文本无处可写。项目自建 `MainActivity`（Java）内挂一个 1×1 的 `EditText` 作为 IME 宿主，把整段文本 + 光标以快照回传 Rust。因此原生线程里不能用 `FindClass` 找应用自己的类，统一走 `GetObjectClass(activity)`。
- **键盘避让**：`adjustResize` 在 `NativeActivity` 上不生效，改用 `adjustNothing` + Java 上报 IME 高度，Rust 用底部面板预留空间。
- **窗口尺寸**：手机逻辑宽度按 400pt 设计，宽度小于 620pt 时页面切换为单列卡片布局。
- **`*.workers.dev` 在国内网络会被重置**：表现为 `pull failed: io: unexpected end of file` 或 `timeout: global`，Web 端能打开不代表 App 能连。已给 Worker 绑定自定义域名 **`https://sync.sanbiaolaoduo.com`**（wrangler 路由 + Cloudflare DNS CNAME），手机和后台都改用它，实测国内直连可拉取，不再需要 SOCKS 代理或 USB 端口转发。`python scripts/prod_relay.py` + `adb reverse tcp:8791 tcp:8791` 仅作断网调试兜底。
- **后台固定公网入口**：`https://admin.sanbiaolaoduo.com`（Cloudflare 固定隧道 `sanbiao-admin`），取代原来每次重启都变的 `trycloudflare.com` 临时地址。启动方式见 `admin/README.md`「固定隧道」一节。
- **拉取游标取各表最大时间的「最小值」**：同一张表一次返回超过 5000 行且时间戳完全相同时，可能漏行；单店铺量级不会碰到。
- **有效期 / 停用的生效范围**：**停用（`active=0`）是硬闸门**，不分角色一律拦登录，且不看日期立刻生效。**日期类限制按角色分流**：员工到期（`license_end` 之后）/ 未生效（`license_start` 之前）拦登录；管理员只是后台授予的身份，到期仍能进页面，但进入只读模式——落单、开奖、兑奖、删除订单、用户管理、设置全部禁用，顶部黄条写明原因，续期后自动解锁。会话中途云端下发新期限会实时重算权限，不用重新登录。`licenses` 没有对应行时退回读员工档案 `manage_users`；两处都没有记录（纯种子模式 / 读不到库）才放行。
