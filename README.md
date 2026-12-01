# Linker

> 轻量、非侵入式、即开即用的个人文件资产管理器。

**产品设计基线：Design v0.1（2026-11-24）**
**当前状态：MVP 基础功能已实现，后端测试全绿；等待设计者实际使用验收。**
详见 [docs/PROGRESS.md](docs/PROGRESS.md) 的实测记录。

## 快速开始

### 直接运行（无需安装任何开发环境）

已归档的构建产物按渠道和版本存放，见 [releases/](releases/README.md)：

```text
releases/alpha/v0.1.0-alpha.1/linker.exe    # 当前最新（alpha）
```

双击运行即可。会弹出一个小控制窗口并启动本地服务，点「打开 WebUI」进入浏览器界面。

- 便携模式：日志与最近项目保存在 **exe 同目录的 `data/`** 下，不写系统盘。
- 关闭控制窗口 = 完全退出，服务随之停止，不常驻后台、不驻留托盘。
- 想指定数据位置：设环境变量 `LINKER_APPDATA=<绝对路径>`。

### 从源码构建

前置：Node.js 20+、Rust 1.80+。本仓库把工具链固定在 `.toolchain/`（不写 C 盘），
若你已有独立工具链可忽略 `env.sh`。

```bash
bash scripts/build.sh          # release 构建（默认）
bash scripts/build.sh debug    # debug 构建
```

脚本顺序不可颠倒：前端先产出真实的 `webui/dist`，后端再用 `rust-embed` 把它嵌进 exe。
脚本会在前端产物缺失时**直接失败**，避免打出一个嵌入占位页的假发布物。

手动等价步骤：

```bash
source .toolchain/env.sh
cd webui && npm ci && npx vue-tsc --noEmit && npm run build
cd ../backend && cargo build --release
```

### 测试

```bash
source .toolchain/env.sh
cd backend
cargo test                    # 61 单元 + 1 端到端，全部通过
cargo test --test e2e_smoke   # 仅端到端（覆盖 U01/U02/U04/U05/U06/U08/U12）
```

端到端测试使用**合成项目**，在项目内 `.tmp/` 创建临时目录，不触碰任何真实资产、不写 C 盘。

### 归档发布版本

```bash
bash scripts/release.sh                # 自动编号，默认 alpha 渠道
bash scripts/release.sh alpha 0.1.0-alpha.2
bash scripts/release.sh beta  0.1.0-beta.1
```

会复制 exe 到 `releases/<渠道>/v<版本>/`，计算 SHA-256 并生成 `BUILD-INFO.md`。
渠道定义与进入条件见 [releases/README.md](releases/README.md)。

## 技术栈（已实测定型）

Rust 1.80+ / Axum 0.7 / Tokio / SQLite（bundled，WAL）/ eframe 0.29 + egui / Vue 3 + Vite + TypeScript。

发布包实测 **7.7 MB**（release，strip + LTO），优于 30 MB 目标。
许可证审计：461 个 crate 全部宽松许可（仅 `option-ext` 为 MPL-2.0）。

## 阅读与执行顺序

## 为什么做 Linker

项目源于昕辰（AURORA / A-01）角色设定管理：角色图片、Markdown 设定、表情包、音视频等不断增多，普通文件夹能够存放资产，却难以查看单文件历史版本、记录版本之间的引用和追溯创作依据。

Linker 在普通文件夹之上增加一层辅助管理能力，不接管用户的数据，不要求用户采用特定的工作流。它也适用于游戏资产、世界观、工程设计等个人资料，但不为这些领域建立专门的业务模型。

## 核心能力

- 将已有文件夹直接作为项目；原始文件及目录结构保持可独立使用。
- 任意类型文件可管理：独立版本、标签、关联、搜索。
- 在 WebUI 中切换查看历史版本；显式创建版本、恢复旧内容。
- 任意文件或其具体版本之间自由建立关联，双向查看、跳转；Markdown 支持正文内嵌引用。
- 图片、音视频、Markdown 预览；Markdown 及基础纯文本编辑；未知格式回退为通用文件详情。
- 桌面小窗口只负责显示运行状态、打开 WebUI、明确退出；主要操作在浏览器中完成。
- 本地、离线、单用户、优先复用成熟开源组件，无须配置数据库服务器或 Docker。

## 阅读与执行顺序

| 文档 | 用途 |
|---|---|
| [AGENTS.md](AGENTS.md) | Agent 必须先阅读的协作与开发规则 |
| [DESIGN](docs/DESIGN.md) | 产品定位、原则、边界与真实场景 |
| [REQUIREMENTS](docs/REQUIREMENTS.md) | 功能及优先级 |
| [BEHAVIOR](docs/BEHAVIOR.md) | 版本、关联、文件操作、安全行为规范 |
| [DATA_MODEL](docs/DATA_MODEL.md) | 逻辑数据模型与磁盘布局 |
| [ARCHITECTURE](docs/ARCHITECTURE.md) | 模块职责、候选技术栈、开源组件与 PoC |
| [UI](docs/UI.md) | 界面设计与高频操作 |
| [ROADMAP](docs/ROADMAP.md) | 开发阶段及交付物 |
| [ACCEPTANCE](docs/ACCEPTANCE.md) | 场景验收与测试要求 |
| [DECISIONS](docs/DECISIONS.md) | 已确认设计、推荐默认值与待验证事项 |
| [DSH_START](DSH_START.md) | 可直接复制给 dsh 的启动任务 |

文档标记：**[MUST]** 为产品硬约束；**[DEFAULT]** 为设计者授权采用的推荐默认行为；**[CANDIDATE]** 为可替换的工程建议；**[LATER]** 为非 MVP。遇到冲突，产品硬约束与设计者最新明确决定优先；其余冲突应记录并按 AGENTS.md 处理。

不要把本初始化文档包误当作已有代码仓库或已完成的技术验证。实际构建、运行、测试和发布方法由 Agent 在验证后补充本 README。
