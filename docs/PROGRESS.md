# 开发进度

> 最后更新：2026-11-25
> 本文件只记录**实际运行过**的命令与结果。未验证的内容单独列在「未验证」一节。

## 当前阶段

**MVP 基础功能已实现，后端测试全绿，发布构建可重复。等待设计者实际使用验收。**

## 环境基线（实测）

| 项 | 值 |
|---|---|
| OS | Windows (x86_64-pc-windows-gnu) |
| Rust | stable，`rustup default` = `stable-x86_64-pc-windows-gnu` |
| 工具链位置 | `.toolchain/`（CARGO_HOME / RUSTUP_HOME / CARGO_TARGET_DIR 全在项目内） |
| Node | v24.15.0 |
| 前端工具 | vite 7.3.8、vue-tsc 5.9.3 |
| 环境入口 | `source .toolchain/env.sh` |

**落盘约定**：所有项目文件、工具链、缓存、日志、构建产物、临时数据一律留在
`D:\Files\Projects\Linker` 内，不写 C 盘。测试用临时目录走项目内 `.tmp/`。

## 已完成并通过实测

### 后端

```
cargo build --message-format=short   → 0 error, 0 warning
cargo test                           → 61 单元 + 1 端到端，0 failed
```

单元测试覆盖：SQLite 迁移与回滚、路径授权与穿越防护、内容寻址对象发布与去重、
Markdown 引用解析（含括号/空格边界）、缩略图生成与缓存淘汰、单实例锁、最近项目往返。

### 前端

```
npx vue-tsc --noEmit   → 退出码 0（strict + noUnusedLocals 下真实 0 error）
npm run build          → 成功，222 modules
```

产物：`dist/assets/index-*.js`（864 KB）+ `style-*.css`（55 KB）。
组件层共 32 个 `.vue`，覆盖三栏骨架、目录树、列表/网格、预览、详情、版本、
标签、关联、19 个对话框、右键菜单、搜索、状态栏。

### 打包与运行时（实测）

```
bash scripts/build.sh  → release exe 7.7 MB
```

启动实测：

| 检查 | 结果 |
|---|---|
| 监听地址 | 仅 `127.0.0.1:<随机端口>` ✅ |
| `/health` | `{"ok":true,"version":"0.1.0"}` ✅ |
| 内嵌前端 | `GET /` 返回真实 HTML，引用 `./assets/index-*.js`，该 JS `200` 且 864 KB ✅ |
| 无会话凭据访问 API | `403` ✅ |
| 伪造 `Host: evil.com` | `403`（DNS rebinding 防护）✅ |
| 便携模式数据位置 | exe 旁 `data/`，不写系统盘 ✅ |

### 端到端测试（`backend/tests/e2e_smoke.rs`）

进程内启动真实服务，走完整 HTTP 链路。覆盖：

- **U01** 打开已有目录为项目；`.linker/` 独立创建；原始文件字节不变；`.linker` 不出现在文件树
- **U02** 目录树与单层列表
- **U04** 显式创建 1.0/1.1/1.2 三个版本；保存版本不改写工作文件；版本对象哈希 == 工作文件哈希；历史快照内容与创建时一致
- **U05** 文件级 + 固定版本级关联；双向导航（入边可见）；Markdown 正文引用索引
- **U06** 新增 1.2 后，正文对 1.1 的固定引用**不漂移**
- **U08** 恢复历史版本到工作文件；恢复后 3 个历史版本仍完整
- **引用完整性** 跨资产的错误版本归属被拒绝
- **U12** 整个项目（含 `.linker/`）复制到新路径后仍可打开，版本/关联/正文索引全部保留

## 本轮修复的真实缺陷

| 缺陷 | 性质 | 修法 |
|---|---|---|
| `encodeMarkdownPath` 把 `%20` 还原成字面空格 | **损坏数据**：含空格路径生成非法 Markdown，GitHub/Typora 无法解析；后端索引随之丢失 | 保留 `%20` 编码 |
| 后端解析器在空格处截断 target | 同上；`(1)` 被误当标题，`linker:` 元数据丢失 | 两段式解析：先找紧贴 `)` 的 linker 标题，失败则回退标准解析 |
| `linker:open-asset` / `open-path` / `refresh-dir` 三个事件 **0 监听** | 关联面板与 Markdown 链接**点击无反应** | 在 `AppShell.vue` 接线，复用 `actions.ts` 既有能力 |
| `reconcile` 不重建正文引用索引 | 外部编辑器改了引用后，重扫看不到变化（违反 BEHAVIOR §4） | 重扫后重建工作文件正文索引（幂等全量替换） |
| `client.ts` 把 `inlineRefs` 断言成 `Relation[]` | 类型契约错误 | 改为 `InlineRef[]` |
| `stores/asset.ts` 的 `restoreVersion` 缺 `'cancel'` | 与 `RestoreOnDirty` 三值不一致 | 补全类型 |
| `utils/format.ts` 的 `kindLabel` 硬编码中文 | 违反「代码与 UI 文案分离」 | 改读 locale |
| `config.rs` 两个测试并发改写进程级环境变量 | flaky（全量并行时偶发失败） | 测试内互斥串行化 |

## 已知限制

- 仓库无 git 历史，改动无法用 diff 追溯。
- 需要真实窗口/外部软件的用例（U07 部分、U09、U10 外部编辑器、U11 关闭窗口）**未自动化**，
  需人工复现。
- `/api/relation/for` 要求 `assetId` 必填，而 `docs/API.md` §6 写的是两参数均可选——
  实现与文档有偏差，已在文档侧记录，未改动行为（前端调用点与实现一致）。
- 虚拟滚动未做：超大目录（数千项）一次性渲染，可能卡顿。
- 「切文件不丢浏览位置」目前只在标签维度生效；目录视图与网格视图切换不保留滚动。
- Markdown 相对图片的 `src` 需异步反查 assetId，首帧有短暂空白。

## 未验证（不得当作已通过）

- 性能目标全部**未测量**：冷启动耗时、空闲内存/CPU、一万文件浏览流畅度、大视频 Range 内存占用
- 文件监听的实时行为（`watch/` 已实现，但未做端到端验证）
- 磁盘满 / 进程崩溃后的恢复行为（`op_journal` 已实现，未做故障注入测试）
- 干净 Windows 环境下的分发验证（当前在本机验证）
- 许可证清单文件尚未生成（PoC 阶段的审计结论见下）

## 追加需求

- **P1-01 浏览器扩展与外部资产导入** 已登记为 MVP 之后的最高优先级 P1。
  见 [P1-01-BROWSER-EXTENSION](P1-01-BROWSER-EXTENSION.md)、`ROADMAP.md`、`REQUIREMENTS.md`。
  当前**不开发**，仅做架构支持度核查（结论：现有能力可支撑，无需提前改造）。

## 发布归档

构建产物按渠道归档，见 [releases/README.md](../releases/README.md)。

| 渠道 | 当前版本 |
|---|---|
| alpha | `v0.1.0-alpha.7`（2026-11-27，修复新文件无法打开／右栏空白） |
| beta | 无 |
| release | 无 |

归档命令：`bash scripts/release.sh [alpha|beta|release] [版本]`，
自动计算 SHA-256 并生成 `BUILD-INFO.md`。

**未转入 beta 的理由**：beta 的进入条件是「主要流程经真实资产副本使用确认 +
性能基线已测量」，这两项都还没做（见下方「未验证」）。

## 下一步

1. 设计者按 `docs/ACCEPTANCE.md` 实际使用验收（重点：浏览、添加、关联三个高频操作）
2. 依据真实反馈决定 P1 顺序；P1-01 优先
3. 补齐性能基线与故障注入测试
4. 生成依赖许可证清单与归属声明
