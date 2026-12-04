# Linker

> 轻量、非侵入式的个人文件资产管理器。

Linker 在**普通文件夹之上**增加一层辅助管理能力：为单个文件保存不可变历史版本，
在任意文件或版本之间建立有向关联，用标签组织内容。它**不接管你的数据**——
原始文件留在原地，目录结构不变，删掉 `Linker` 之后它们照常可用。

- **本地、离线、单用户**。只监听 loopback，无账号体系，无遥测。
- **格式无关**。任何普通文件都能管理；预览能力不影响管理能力。
- **辅助而非自动决策**。关联只记录与展示，不做依赖解析、不检测冲突、不自动升级。

## 快速开始

### 直接运行

发布产物按渠道与版本存放于 `releases/`：

```text
releases/alpha/v0.1.0-alpha.7/linker.exe
```

双击运行，会弹出一个小控制窗口并启动本地服务；点「打开 WebUI」进入浏览器界面。

- **便携模式**：日志与最近项目写在 exe 同目录的 `data/`，不动系统盘。
- **关闭控制窗口 = 完全退出**，服务随之停止，不常驻后台、不驻留托盘。
- 想自定义数据位置：设环境变量 `LINKER_APPDATA=<绝对路径>`。

### 从源码构建

前置：**Rust 1.80+**、**Node.js 20+**。

```bash
bash scripts/build.sh          # release（默认）
bash scripts/build.sh debug    # debug
```

构建顺序不可颠倒：前端先产出真实的 `webui/dist`，后端再用 `rust-embed`
把它嵌进 exe。脚本在前端产物缺失时会**直接失败**，避免打出一个嵌了占位页的发布物。

手动等价步骤：

```bash
cd webui && npm ci && npx vue-tsc --noEmit && npm run build
cd ../backend && cargo build --release
```

### 测试

```bash
cd backend
cargo test                    # 68 项：单元 + 集成 + 迁移 + 新文件登记
cargo test --test e2e_smoke   # 仅端到端（覆盖 U01/U02/U04/U05/U06/U08/U12）
```

前端类型检查：

```bash
cd webui && npx vue-tsc --noEmit
```

测试使用**合成项目**，在项目内 `.tmp/` 建临时目录，不触碰真实资产。

### 归档发布版本

```bash
bash scripts/release.sh alpha 0.1.0-alpha.8   # 指定渠道与版本
bash scripts/release.sh                       # 自动编号，默认 alpha
```

会把 exe 复制到 `releases/<渠道>/v<版本>/`，计算 SHA-256 并生成 `BUILD-INFO.md`。
渠道定义与进入条件见 [releases/README.md](releases/README.md)。

## 技术栈

| 层 | 选型 |
|---|---|
| 后端 | Rust / Axum 0.7 / Tokio / rusqlite（bundled，WAL） |
| 前端 | Vue 3 + Vite + TypeScript（无 UI 框架，自建组件层） |
| 桌面窗 | eframe 0.29 + egui |
| 存储 | 内容寻址快照（BLAKE3 去重）+ SQLite 元数据 |

release 产物约 **7.8 MB**（strip + LTO）。依赖全部为宽松许可。

## 项目结构

```text
backend/          Rust 后端：API、元数据、版本快照、文件监听、桌面窗
webui/            Vue 3 前端
docs/             设计与格式文档
scripts/          构建与发布脚本
releases/         归档的构建产物（exe 不纳入版本库，仅保留构建记录）
```

Stage 0 的技术验证代码（`.poc/`）已由后端实现取代，不再纳入版本库；
相关结论记录在 `docs/ARCHITECTURE.md` 与 `docs/DECISIONS.md`。

## 数据放在哪里

用一个普通文件夹作为项目时，Linker 在其中创建：

```text
<项目>/
├── <你的文件与目录>          # 保持不变，Linker 不移动、不改名
└── .linker/
    ├── project.json         # 项目标识与格式版本
    ├── metadata.sqlite      # 身份、版本、标签、关联
    ├── objects/             # 不可变内容快照，按 BLAKE3 寻址
    └── cache/               # 可重建的缩略图等
```

**删除 `.linker/` 会丢失版本、标签与关联记录**——原始文件仍在，但管理信息不会自动恢复。
仓库级配置与日志放在 exe 旁的 `data/`，不混入项目。

## 文档

| 文档 | 内容 |
|---|---|
| [DESIGN](docs/DESIGN.md) | 产品定位、原则与边界 |
| [REQUIREMENTS](docs/REQUIREMENTS.md) | 功能与优先级 |
| [BEHAVIOR](docs/BEHAVIOR.md) | 版本、关联、文件操作、安全行为 |
| [DATA_MODEL](docs/DATA_MODEL.md) | 逻辑数据模型 |
| [DATA_FORMAT](docs/DATA_FORMAT.md) | 持久化格式与迁移规范 |
| [ARCHITECTURE](docs/ARCHITECTURE.md) | 模块职责与技术选型 |
| [API](docs/API.md) | 本地 HTTP 契约 |
| [UI](docs/UI.md) | 界面与高频操作 |
| [TEMPLATE-FILL](docs/TEMPLATE-FILL.md) | Markdown 模板填充语法 |
| [ROADMAP](docs/ROADMAP.md) | 阶段与后续优先级 |
| [ACCEPTANCE](docs/ACCEPTANCE.md) | 验收场景与测试矩阵 |
| [DECISIONS](docs/DECISIONS.md) | 决策记录 |
| [PROGRESS](docs/PROGRESS.md) | 实测进度与已知限制 |

## 状态

**alpha**。核心功能（浏览、版本、关联、标签、预览、编辑、模板填充）已实现，
后端 68 项测试通过。**尚未经过完整的真实使用验收**，性能基线也未测量。

已确认的限制见 [docs/PROGRESS.md](docs/PROGRESS.md) 的「已知限制」与「未验证」两节。
不要在有价值的真实资产上试用，除非已做备份。

## 许可证

[MIT](LICENSE)
