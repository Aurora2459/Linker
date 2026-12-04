# Linux 无头端方案

> 状态：技术方案，尚未实施。最后更新：2026-12-04。
> 本文只定义 Linux 无头端的工程边界与最小实现方案；不代表相关构建、测试或发布已经完成。
>
> Linux 无头端是用户明确提出的独立 P2 工作（REQUIREMENTS/API-01），不改变 Windows MVP 验收及 P1-01 的既定优先级；其设计与实施不代表前置验收已经完成。

## 1. 目标与定位

Linker Linux 端是**现有 Linker 的无头运行入口**，面向 Debian 服务器：使用同一套 Rust 后端与 Vue WebUI，通过 HTTPS 和单用户密码保护，管理启动时明确授权的一个项目。

Windows 保持现有桌面本地应用：eframe 控制窗口管理 loopback 服务，浏览器 WebUI 作为业务入口。Linux 不实现桌面窗口，不另写服务端或 WebUI。

核心原则：

- 复用当前 Vue 3、Rust/Axum、SQLite、BLAKE3 快照、版本、关联、标签、Markdown 引用和 HTTP 安全实现。
- 保持模块化单体和单可执行程序，按平台替换最外层宿主，不拆微服务或引入第二套业务代码。
- 单用户、无账号体系、无遥测；远程模式仅增加保护该单用户入口所需的最小认证。
- 默认离线仍是产品原则；HTTPS 和登录只用于用户主动配置的远程访问，不引入云服务或外部认证依赖。
- 原始文件保留原位，`.linker/` 管理格式不变。

Linker Linux 端**不是**公网网盘、多用户协作系统、通用服务器文件管理器、证书管理器、部署运维平台或系统服务管理器。

## 2. 范围与明确不做

### 2.1 首版交付

1. 一个 Linux x86_64 无头可执行文件。
2. 一个最小配置文件，以及启动参数指定单个项目。
3. 加载用户提供的 PEM 证书链与私钥，直接提供 HTTPS。
4. 本机 CLI 设置/修改单用户密码。
5. WebUI 登录、退出、安全 Cookie、内存会话和必要的 CSRF 防护。
6. 复用现有 WebUI 和核心业务能力。
7. 单进程前台运行，支持 `SIGINT`/`SIGTERM` 优雅退出。
8. 提供最小 systemd 配置，由 systemd 托管后台、开机启动和失败重启；Linker 不实现守护进程。
9. 无头 WebUI 按服务端能力隐藏桌面操作，并提供下载副本及明确的永久删除确认。
10. Linux 构建、测试和简明运行说明。

### 2.2 明确不纳入首版

- ACME、Let’s Encrypt、HTTP-01、TLS-ALPN-01、DNS-01。
- 证书申请、签发、续期、到期监控、自动热更新或域名所有权验证。
- 多用户、角色、权限矩阵、OAuth、邮箱、找回密码、默认密码或设备管理界面。
- JWT、Redis、第三方认证服务、验证码、独立数据库服务。
- Linker 内置守护进程、PID 文件、进程管理界面或自动安装系统服务；Docker/Nginx/Caddy 前置要求。
- 反向代理语义、Forwarded/X-Forwarded-For 信任或多层部署适配。
- 远程任意目录选择器、服务器根目录浏览、远程切换项目。
- Linux 桌面窗、托盘、自动打开浏览器、外部打开/文件管理器定位。
- 不因移植引入新的预览、协作、部署或存储技术。
- deb/rpm/AUR/Flatpak/Snap、aarch64 等额外分发；有真实需求后另行决定。
- 为 Linux 单独设计 SSH 隧道认证路径；首版只实现下述 HTTPS + 密码模式。

## 3. 技术栈定案

| 层 | 选型 | 跨平台策略 |
|---|---|---|
| WebUI | Vue 3 + TypeScript + Vite | 完全共用，只增加登录入口及无头能力反馈 |
| HTTP/API | Rust + Axum 0.7 + Tokio | 完全共用 |
| HTTPS | rustls；与 Axum 0.7 兼容的 TLS 服务封装 | Linux 无头端使用，Windows 本地模式不启用 |
| PEM | rustls 对应 PEM 解析组件 | 仅消费外部证书文件 |
| 密码散列 | Argon2id | 只保存散列，不保存明文密码 |
| 随机会话 | 操作系统安全随机数 + 服务端内存会话 | 不引入 JWT 或会话数据库 |
| 元数据 | SQLite + rusqlite（bundled，WAL） | schema 不变 |
| 快照 | 普通文件系统 + BLAKE3 内容寻址 | 对象和发布顺序不变 |
| 文件监听 | notify + notify-debouncer-full | Linux 使用 inotify，不自行实现新监听框架 |
| 文件身份 | UUID + 相对路径 + file-id 辅助 | Linux device/inode 仅作辅助线索 |
| 图片处理 | image | 完全共用 |
| 媒体 | 浏览器原生 HTML5 + HTTP Range | 完全共用 |
| WebUI 嵌入 | rust-embed | 两端使用同一份真实 `webui/dist` |
| Windows 宿主 | eframe 0.29 + egui；现有 rfd/open/trash | 保留当前行为 |
| Linux 宿主 | CLI + 前台 Axum HTTPS 服务 | 不包含 eframe/rfd/GTK/X11/Wayland |

TLS 服务封装优先考虑 `axum-server`，实施前核实其与 Axum 0.7 的兼容性、维护状态、传递依赖及许可证；不预先引入大型安全框架。

## 4. 运行形态

### 4.1 Windows 桌面模式（保持现状）

- 双击 `linker.exe`，eframe 控制窗启动。
- 服务仅监听 loopback，使用现有本地随机会话凭据。
- 控制窗可打开本机浏览器；关闭控制窗完全退出。
- 不要求管理员密码，不配置 HTTPS，不开放远程监听。

### 4.2 Linux 无头模式

```bash
linker --project /srv/linker/MyProject --config /etc/linker/config.toml
```

- 不启动或加载桌面窗口和目录选择器。
- 应用本身保持前台运行；收到 `SIGINT` 或 `SIGTERM` 后停止接收新写入，等待或明确取消进行中的文件写入，关闭监听器与数据库并释放项目锁。
- 共用 router、业务 handler、AppState 和项目生命周期；抽取可配置监听地址、认证方式与 TLS 的服务启动入口，不复用当前会重建本地 Auth 的 `start_server` 整体。
- 退出前检查服务端可见的未保存编辑会话；状态不确定时给出明确警告，不宣称无损退出。
- 强制 HTTPS 和已初始化的单用户密码。
- 一次只管理 `--project` 授权的项目；不接受浏览器提交任意服务器绝对路径来打开项目。
- 无桌面能力的功能显示明确“不支持”，不能伪装成功。

首版不额外提供不同的 Linux 本地/SSH 隧道认证模式，避免增加宿主状态分支。

## 5. 最小 HTTPS 方案

Linker **只消费证书，不管理证书**。用户或既有运维工具负责取得、部署和更新证书。Linker 无需占用 80/443，也不以 root 运行为前提。

```toml
[server]
bind = "0.0.0.0"
port = 8443
public_origin = "https://linker.example.com:8443"

[tls]
certificate = "/etc/linker/tls/fullchain.pem"
private_key = "/etc/linker/tls/privkey.pem"
```

启动时必须验证：

- 证书链和私钥路径同时配置且文件可读。
- PEM 可解析，证书与私钥匹配。
- `public_origin` 为 HTTPS，并与预期 Host/Origin 策略一致。
- 私钥文件权限符合安全要求；过于开放时拒绝启动并说明原因。
- 管理员密码已初始化。
- 任一条件不满足时拒绝启动远程服务，不退化为明文 HTTP。

首版由 Linker 直接终止 TLS，不适配反向代理。证书由外部工具原子替换后，重启 Linker 加载；首版不做热加载。

`0.0.0.0` 只表示监听接口，是否可从公网访问由用户防火墙和部署环境控制。不得宣传为“配置密码即可安全暴露任意网络”。

## 6. 最简登录与会话

### 6.1 密码初始化/修改

在 Debian 本机执行：

```bash
linker --config /etc/linker/config.toml --set-password
```

- CLI 交互输入且不回显；密码不出现在命令行参数、shell 历史或日志中。
- 使用 Argon2id 保存散列，参数在实现时依据目标机器实测选定并记录。
- 散列保存在应用私有配置目录，不写入项目 `.linker/`，不进入项目复制/迁移。
- 应用配置目录继续支持 `LINKER_APPDATA`；无头部署的目录与文件权限需文档化。
- 未初始化密码时拒绝启动 Linux 服务。
- 密码初始化与修改只允许在服务停止时进行，避免独立 CLI 进程无法撤销运行中会话；启动后全部旧会话自然失效。

### 6.2 登录

未登录访问 HTTPS 地址时显示同一 Vue WebUI 中的登录页。登录成功后创建高强度随机会话 ID，服务端仅在内存保存会话。

Cookie 至少设置：

```text
Secure
HttpOnly
SameSite=Strict
Path=/
```

首版会话规则：

- 空闲过期；具体默认值在实现时确定并记录。
- 主动退出立即删除会话。
- 服务停止后改密，再启动时旧会话全部失效；首版不支持在线改密。
- 进程重启后全部失效，用户重新登录。
- 不将登录态写入项目数据库，不实现登录设备管理。

登录请求采用进程内**全局/账户维度**失败计数、渐进延迟和临时拒绝，来源维度只能作为附加限制，不能替代全局限速。失败反馈保持统一，不暴露内部状态。日志只记录必要的时间、来源和结果，不记录密码、会话令牌或文件正文。

## 7. HTTP 与文件访问安全

登录不是全部安全边界。Linux 远程模式必须复用并补齐现有防护：

- 校验 Host、Origin，并以 `public_origin` 限定合法浏览器来源。
- 会话 Cookie 之外，所有写操作要求 CSRF Token；登录接口也应有防跨站提交措施。
- 不开放宽松 CORS；不通过 URL 长期携带可复用会话 token。
- Linux 远程模式禁用本地 `/auth/session` 启动凭据交换和 Bearer 认证入口，只允许密码建立的会话；Windows 保留现有方式。
- 上传、项目操作、预览和 HTTP Range 请求均验证会话。
- API 只接受资产 ID、版本 ID 和项目内相对路径；不提供任意绝对路径读写。
- 项目根启动时规范化；继续防止路径穿越、符号链接逃逸和 `.linker/` 暴露。
- Markdown 继续消毒、限制远程资源，保持合理 CSP。
- 上传大小、并发和资源读取仍受限，使用流式读写。

Windows 现有入口 URL 的一次性启动凭据可以保留；Linux 不照搬 URL token 作为远程登录方式。

## 8. 无头 WebUI 能力降级

复用 WebUI 不等于保留不可用的桌面按钮。后端提供一个很小的 capabilities 状态（可并入现有 `/api/status`），至少区分：目录选择、外部打开、文件管理器定位、回收站删除；前端据此隐藏或禁用入口，不自行猜测操作系统。

- 无头模式禁用项目选择、外部打开和文件管理器定位，不显示会必然失败的按钮。
- 未知格式及历史版本提供**下载/导出副本**，不以外部打开作为唯一回退。
- 删除继续走后端 `trash` 能力：回收站不可用时返回可识别错误并取消该次删除，不静默永久删除。现有前端已有永久删除确认，可复用该闭环。
- 永久删除必须由用户再次明确确认，且不得暗示 Linker 能恢复工作文件；既有历史快照和关联记录仍按现有规范处理。

capabilities 只描述宿主能力，不引入通用插件接口或新权限模型。

## 9. 后台运行（最小 systemd 托管）

Linker 保持单进程前台运行，由 systemd 负责后台、开机启动和失败重启。提供示例 unit 与文档即可，不自动安装/启停服务，不增加 `--daemon`、PID 文件或服务管理 API。`Type=simple`，不要自行 fork。

```ini
[Unit]
Description=Linker
After=network.target

[Service]
Type=simple
User=linker
Group=linker
WorkingDirectory=/srv/linker
Environment=LINKER_APPDATA=/var/lib/linker
ExecStart=/usr/local/bin/linker --project /srv/linker/MyProject --config /etc/linker/config.toml
Restart=on-failure
RestartSec=5

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now linker
systemctl status linker
journalctl -u linker -f
```

- 除文件日志外，将必要运行日志输出到 stdout/stderr，供 journald 收集；不输出密码、会话令牌或文档正文。
- systemd 停止服务发送 `SIGTERM`，复用与 `Ctrl+C` 相同的退出流程。
- `linker` 用户需按实际操作获得项目及 `.linker/` 读写权限，并安全读取配置、密码散列和 TLS 私钥；私钥不得全局可读。
- `LINKER_APPDATA` 指向独立应用状态目录，与项目 `.linker/` 分离。
- 使用 8443 等非特权端口，不以 root 运行。证书更新后由用户执行 `systemctl restart linker`。
- `Restart=on-failure` 只处理异常退出；配置/证书错误仍需查看日志修复，不宣传为高可用。

## 10. 数据与跨平台迁移

Linux 沿用 `.linker/`、`format_version`、SQLite schema、资产 UUID、BLAKE3 对象路径和 Markdown `linker:` 引用编码。首版不应因移植而升级数据格式。

跨平台迁移方式：

1. 完全退出来源端 Linker，避免直接复制正在写入的 SQLite/WAL。
2. 复制整个项目目录，包括 `.linker/`；不要只复制 `metadata.sqlite`。
3. 在目标端打开项目，检查资产、版本、标签、关联、正文固定版本引用和历史对象。
4. `cache/` 可删除重建，不作为唯一数据；保留原项目作为验证完成前的回退副本。

文件身份规则：

- 项目 UUID + 相对路径是跨平台恢复的主要线索。
- 复制后 file ID/inode 改变不能导致整套文件被登记为新资产。
- device/inode 仅辅助外部移动识别；inode 复用不能自动接管旧身份。
- 内容相同但身份不能唯一确认时不自动合并。
- 大小写、Unicode 路径、原子替换、符号链接及外部文件系统需专项测试。
- 当前保守路径校验先保留，避免 Linux 创建的项目回到 Windows 后不可用。

## 11. 最小代码边界

不先拆 Rust workspace 或多个 crate：

```text
backend/src/
├── main.rs             # 按平台进入桌面或无头入口
├── lib.rs              # 现有服务启动，按 TLS 需要最小调整
├── api/                # 复用路由，增加认证/会话中间件
├── project/            # 复用，补 Linux 身份与监听测试
├── meta/               # 复用
├── version/            # 复用
├── watch/              # 复用 notify，验证 inotify
├── desktop.rs          # Windows 保留
├── provider.rs         # Linux 使用 NullProvider
├── config.rs           # 读取无头配置
└── headless.rs         # CLI、HTTPS、密码与生命周期
```

桌面依赖按目标平台启用，确保 Linux 构建不需要 GTK/X11/Wayland。构建/发布脚本按平台识别 `linker` 与 `linker.exe`，Linux 使用 `sha256sum`，不依赖 `certutil`。前端仍先构建真实 `webui/dist`，后端再嵌入。

认证状态应通过现有 `AppState`/中间件接入，不复制业务 handler。无头模式禁用项目选择、外部打开等桌面能力，不将服务器路径授权改成任意 HTTP 输入。

## 12. 实施与验证顺序

1. **Linux 构建 PoC**：确认业务后端可编译，桌面依赖不进入无头产物。
2. **宿主最小纵切面**：CLI 配置、单项目授权、前台/SIGTERM 生命周期、内嵌 WebUI 与能力降级。
3. **HTTPS**：加载 PEM、失败拒绝启动、rustls 服务。
4. **登录**：密码初始化、登录/退出、内存会话、CSRF、限速。
5. **Linux 文件语义**：inotify、原子替换、身份恢复、路径和快照安全。
6. **跨平台回归**：Windows 构建和现有测试不退化，项目双向复制可用。
7. **发布**：单二进制、SHA-256、配置示例、实际验证结果和已知限制。

至少验证：

| 类别 | 通过条件 |
|---|---|
| 构建 | Linux 后端测试、前端类型检查和生产构建通过；Windows 回归通过 |
| TLS | 无效/不匹配/不可读证书拒绝启动；不存在明文登录回退 |
| 登录 | 未登录不可访问业务 API；退出、过期、改密后会话失效 |
| 请求安全 | 非法 Host/Origin、CSRF、路径穿越、`.linker/` 访问均被拒绝 |
| 文件身份 | 项目复制不重复登记资产；inode 改变/复用不错误合并 |
| 数据安全 | 快照发布与恢复逻辑保持；权限不足和写入失败不发布破损版本 |
| WebUI | Chromium/Firefox 完成浏览、版本、关联、Markdown 和 Range 媒体主要流程；桌面按钮隐藏，下载与永久删除确认可用 |
| 生命周期 | SIGINT/SIGTERM 后停止新写入，无半成品成为有效版本，项目锁释放且可再次打开；systemd 状态与日志真实 |
| 干净环境 | 无 Rust/Node/GUI 依赖的 Debian 可运行发布物 |

未实际运行的平台、发行版、性能和故障注入项目必须记录为未验证，不能以 Windows 测试结果替代 Linux 验收。

## 13. 决策边界

本方案新增远程 HTTPS 和密码登录，属于用户已明确要求的 Linux 无头端基础能力。实施不得借此改变单文件版本、自由关联、原始文件保留、历史不可变等项目核心语义。

以下变更仍需单独确认：多用户/角色、公网账号体系、证书管理、默认公网监听、自动后台服务、不兼容持久化格式变化、远程任意路径授权，以及新增超出首版范围的部署功能。后台运行仅采用上述外部 systemd 托管，不演变为 Linker 内置服务管理器。