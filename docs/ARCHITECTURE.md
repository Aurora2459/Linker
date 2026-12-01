# 工程架构与开源组件候选

## 1. 架构

[MUST] 浏览器 WebUI 为业务入口，桌面运行窗口只管理本地服务生命周期。采用模块化单体，独立的项目管理数据层。不强制引入 Tauri 或 Electron；应用不应同时运行不必要的 WebView 与浏览器。

[CANDIDATE] Rust + Axum + Tokio + egui/eframe + Vue 3 + SQLite。Windows 优先，尽量保留 Linux 可移植性。Agent 根据 PoC 决定最终技术栈；替换方案应比较分发、启动、内存、依赖、维护成本，而不是单纯追求新技术。

```mermaid
flowchart TD
  L[桌面运行窗口] --> A[本地服务 / 生命周期]
  W[浏览器 WebUI] -->|本地 HTTP API| A
  W --> P[预览与编辑适配器]
  A --> F[项目 / 文件系统 / 监听]
  A --> M[元数据 / 标签 / 关联]
  A --> V[版本与快照]
  F --> D[原生项目目录]
  M --> S[.linker 元数据]
  V --> D
  V --> S
```

模块职责：Application（生命周期、单实例、配置、日志）；Project（授权项目根目录、打开/关闭）；FileSystem（扫描、身份协调、文件操作、监听）；Metadata（数据访问、标签、关联）；Version（快照、恢复、冲突与一致性）；API（授权、资源服务、事件通知）；WebUI（文件浏览、详情、关联、预览/编辑适配器）。模块不是独立服务。预览组件接收授权资源句柄/URL、版本选择与只读标记，不直接操作内部快照。

## 2. 开源候选清单

以下来源为此前调研的候选项目链接，**不是已经审计/测试通过的依赖清单**。Agent 必须核实仓库真实性、维护状态、许可证（含传递依赖）、实际能力、体积、离线资源及兼容版本；小型项目尤其要审查。不直接 fork 整个应用，除非确有明显收益且符合产品边界。

| 功能 | 优先候选 | 备选 / 注意 |
|---|---|---|
| Web 服务 | [Axum](https://github.com/tokio-rs/axum)、[Tokio](https://github.com/tokio-rs/tokio) | [tower-http](https://github.com/tower-rs/tower-http) 静态资源/Range；须授权媒体请求 |
| 桌面运行窗 | [egui/eframe](https://github.com/emilk/egui) | [Slint](https://github.com/slint-ui/slint) / [Iced](https://github.com/iced-rs/iced)，实测启动和空闲占用；Slint 注意许可证 |
| 前端 | [Vue 3](https://github.com/vuejs/core)、[Vite](https://github.com/vitejs/vite)、TypeScript | [Naive UI](https://github.com/tusen-ai/naive-ui)、[Lucide](https://github.com/lucide-icons/lucide) |
| 文件浏览组件 | [SVAR Vue File Manager](https://github.com/svar-widgets/vue-filemanager) | [VueFinder](https://github.com/n1crack/vuefinder)；若适配版本状态/关联入口困难，Naive UI 自行组合 |
| 图片查看 | [Viewer.js](https://github.com/fengyuanchen/viewerjs) | [PhotoSwipe](https://github.com/dimsemenov/PhotoSwipe)，侧重画廊 |
| 音视频 | HTML5 audio/video + HTTP Range | [Video.js](https://github.com/videojs/video.js) 可选；不内置 FFmpeg/libmpv，除非有明确需求 |
| Markdown | [Vditor](https://github.com/Vanessa219/vditor) | [Milkdown](https://github.com/Milkdown/milkdown)、[Ink MDE](https://github.com/davidmyersdev/ink-mde)、[CodeMirror 6](https://codemirror.net/) + [markdown-it](https://github.com/markdown-it/markdown-it)；关键是本地资源、自定义引用及原文保留 |
| 普通文本 | CodeMirror 6 或轻量文本编辑组件 | 不引入完整 IDE |
| 文件扫描 | Rust std::fs、[walkdir](https://github.com/BurntSushi/walkdir) | 惰性扫描、管理目录排除 |
| 文件监听 | [notify](https://github.com/notify-rs/notify)、[notify-debouncer-full](https://crates.io/crates/notify-debouncer-full) | 事件会丢失/合并，不依赖监听作为唯一事实来源 |
| 文件身份 | [file-id](https://crates.io/crates/file-id)、[uuid](https://github.com/uuid-rs/uuid) | 路径、系统 ID、哈希联合判断；不自动合并相同内容文件 |
| 文件识别 | [infer](https://crates.io/crates/infer)、[mime_guess](https://crates.io/crates/mime_guess) | 不信任 MIME 作安全授权依据 |
| 系统交互 | [trash](https://crates.io/crates/trash)、[rfd](https://github.com/PolyMeilex/rfd)、[open](https://crates.io/crates/open) | 回收站、选择文件夹、外部打开 |
| 缩略图 | [image](https://github.com/image-rs/image) | 按需生成、尺寸/内存限制 |
| 快照/安全写入 | [BLAKE3](https://github.com/BLAKE3-team/BLAKE3)、[tempfile](https://crates.io/crates/tempfile) | SHA256 也可；哈希格式确定后记入持久化规范 |
| 元数据 | [SQLite](https://sqlite.org/)、[rusqlite](https://github.com/rusqlite/rusqlite)、[serde](https://github.com/serde-rs/serde) | FTS5 按需；异步服务勿阻塞运行时，采用明确 DB 执行策略 |
| 应用基础 | [tracing](https://github.com/tokio-rs/tracing)、[directories](https://crates.io/crates/directories)、[single-instance](https://crates.io/crates/single-instance) | 单实例库不等于已有实例唤醒 IPC |
| 打包 | [rust-embed](https://crates.io/crates/rust-embed)、[cargo-dist](https://github.com/axodotdev/cargo-dist) | 前端嵌入可执行文件，先验证 Windows |
| 后续增强 | [similar](https://github.com/mitsuhiko/similar)、[Cytoscape.js](https://github.com/cytoscape/cytoscape.js)、[Vue Flow](https://github.com/bcakmakoglu/vue-flow) | P1 文本 diff、关系图；MVP 不强制依赖 |

## 3. 完整项目参考（不作为强制依赖）

- [TagSpaces](https://github.com/tagspaces/tagspaces)：非侵入式本地资产管理、sidecar 元数据及预览机制；主仓库曾采用 AGPL，须核查实际许可证，单独扩展也须单独核查。
- [PicMgr](https://github.com/Ricardo-Kaslana/pic-mgr)：候选参考本地文件工作区、标签、索引与缩略图；小型仓库，先核验可用性和质量。
- [File Browser](https://github.com/filebrowser/filebrowser)：原生目录 Web 文件管理、文件操作和服务接口；关注项目维护情况。
- [File Lite](https://github.com/canwdev/file-lite)：候选参考前端资源嵌入与单程序分发；先审查质量和许可证。
- [Gitoxide](https://github.com/GitoxideLabs/gitoxide)、[Restic](https://github.com/restic/restic)：仅参考内容寻址和去重思想，不引入项目级 Git/完整备份系统。

许可证默认倾向 MIT/Apache 等宽松协议。Linker 自身许可证暂推荐 MIT，发布前由 Agent 核查依赖兼容及归属声明；未经核查不添加不实版权声明。

## 4. PoC（优先完成，记录实测）

| 验证项 | 通过条件 |
|---|---|
| 控制窗 + HTTP + 浏览器 | 双击可运行；打开 WebUI；关窗后端口释放；异常状态显示真实 |
| 文件浏览组件 | 自定义状态标识/菜单/关系入口，树与网格不卡顿；不绑定封闭后端 |
| 本地文件访问 | 项目明确授权，外部路径/跨源请求被拒绝，图片大图及 Range 流式播放可用 |
| 编辑器 | 全离线、打开/保存正常 Markdown、相对路径图片、只读历史、固定版本内嵌引用可实现，避免意外格式变化 |
| 文件监听 | 外部写入/移动/重命名、关闭期间变化、重复文件与歧义处理 |
| 版本存储 | 稳定复制、哈希去重、历史不可变、模拟失败/磁盘满/中断后无破损已发布版本 |
| 打包 | 前端资源嵌入，清洁 Windows 环境无手动开发运行时可启动 |

必要时制作最小独立实验，验证后决定取舍；不要为了 PoC 将所有候选依赖装入最终程序。维护简短测试结果表：日期、平台、组件版本、命令、结果、限制、选择理由。

## 5. 性能目标 [CANDIDATE]

以下为初始优化目标而非硬性通过承诺：控制窗冷启动约 2 秒内；空闲后端+控制窗内存约 100 MB 以内（不含浏览器）；Windows 发布包约 30 MB 以内；一万文件项目的基本浏览流畅；空闲 CPU 接近零。Agent 先测量真实基线，注明硬件、系统、构建模式、测试数据、浏览器是否计入。若不达标，优先优化或记录合理原因，不牺牲数据安全及核心功能，不虚构实测。

## 6. 工程目录建议

```text
Linker/
├── AGENTS.md
├── README.md
├── docs/
├── backend/            # 可改为 Rust workspace/crate 等
│   └── src/            # application/project/filesystem/metadata/version/relation/api
├── webui/              # Vue、组件和预览适配器
├── tests/              # 集成、端到端、故障测试
└── scripts/            # 可重复构建/打包
```

实际目录、API 约定、事件机制、数据库 schema 与构建指令由 Agent 验证后记录。不要求每个逻辑模块独立 crate，不设计通用插件 API。资源读取采用受控 ID 与流式服务；跨模块传递错误及状态，不暴露任意路径读取接口。
