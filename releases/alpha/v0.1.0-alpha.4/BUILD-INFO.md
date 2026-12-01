# Release v0.1.0-alpha.4

| 项 | 值 |
|---|---|
| 版本 | `0.1.0-alpha.4` |
| 渠道 | **alpha** |
| 构建时间 | 2026-11-26 01:33 |
| 产物 | `linker.exe`（7.7 MB） |
| SHA-256 | `27c6ff3edfcd8996c4fe0960dd8464f4d0016e2e9e8b21334f8c533a9fc782f2` |
| 目标平台 | Windows x86_64（`x86_64-pc-windows-gnu`） |
| 构建命令 | `bash scripts/build.sh` |

## 运行

双击 `linker.exe`。会弹出小控制窗口并启动本地服务，点「打开 WebUI」进入界面。

- 便携模式：日志与最近项目写在 **exe 同目录的 `data/`**。
- 关闭控制窗口 = 完全退出，服务随之停止。
- 指定数据位置：设环境变量 `LINKER_APPDATA=<绝对路径>`。

## 验证状态

本版本实际跑过：

```
cargo build --message-format=short  → 0 error / 0 warning（强制重编译）
cargo test                          → 67 passed / 0 failed（63 单元 + 3 集成 + 1 迁移）
npx vue-tsc --noEmit                → 0 error
npm run build                       → 890.71 KB JS / 63.21 KB CSS
```

**真实后端联调**（curl，127.0.0.1）：

- 标签颜色校验：`red` / `#GGG` / `#12345` → **400**；`#A1B2C3` → 200 并持久化
- 批量开启版本管理：3 个资产全部 `ok`、`failed` 为空，`versioned` 实际生效
- 批量加标签：3 个资产全部成功，标签实际落到资产上
- **批量失败路径**：2 个真实 + 1 个伪造 id → 真实项 `ok`，伪造项进 `failed` 并带 `code:"not_found"`
- 空 `assetIds` → `{ok:[],failed:[]}`，不报错

**真实浏览器视觉验证**（截图，3x 放大）：

- 标签 `#E5484D` 渲染为清晰红框红字，未设颜色的标签保持中性灰 —— 上色链路正确
- 修正了浅色标签对比度：填充对比差 21–26 → 37–45（+76%），边框 72–89 → 92–113

**真实迁移验证**（`backend/tests/migrate_smoke.rs` + 手动 v1 库）：

用真实 v1 结构建旧库（2 个标签 + 1 条资产归属），`Db::open` 触发升级，断言：
`metadata.sqlite.bak-1` 落盘、`schema_version` → 2、标签与归属关系完整保留、旧标签 `color` 为 NULL。

## 本版变更

1. **数据库 schema v1 → v2**：`tag` 表增加 `color` 列（可空）
2. **补齐迁移前备份**：此前 `DATA_FORMAT.md` §7 要求但代码没有实现。现在迁移前
   先 `wal_checkpoint(TRUNCATE)` 再复制为 `metadata.sqlite.bak-<旧版本>`，
   备份失败即中止，结构变更与版本号写入同一事务
3. **标签颜色**：`PATCH /api/tags/:id`，服务端强校验 `#RRGGBB`
4. **批量操作**：`/api/batch/enable-versioning`、`/api/batch/tags`，逐项执行并返回失败清单
5. **前端**：标签 chip 按名查色、标签编辑对话框（改名/改色/删除）、右栏批量操作区

## 已知限制

- **批量端点不做全或无**：逐项执行，部分成功是正常结果。调用方必须展示 `failed`。
- **`Ctrl+C` 复制仍未实现**：后端无 copy 端点。
- 键盘快捷键链路（`Ctrl+X`/`Ctrl+V`）无真机点击验证，只验证了其调用的后端端点。
- 浅色标签（如 `#A1B2C3`）在深色主题下即便改进后仍偏弱；极高亮色需用户自行选择更饱和的值。
- 见 `docs/PROGRESS.md` 的「已知限制」与「未验证」两节。

## 回滚

删除本目录即可。旧的 `data/` 与项目内 `.linker/` 不受影响。
