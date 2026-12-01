# Release v0.1.0-alpha.6

| 项 | 值 |
|---|---|
| 版本 | `0.1.0-alpha.6` |
| 渠道 | **alpha** |
| 构建时间 | 2026-11-27 22:23 |
| 产物 | `linker.exe`（7.7 MB） |
| SHA-256 | `f4925aee1442bc2e5c23ddf574d6915c403986205bfbf5c300c7c13b48806b92` |
| 目标平台 | Windows x86_64（`x86_64-pc-windows-gnu`） |
| 构建命令 | `bash scripts/build.sh` |

## 运行

双击 `linker.exe`。会弹出小控制窗口并启动本地服务，点「打开 WebUI」进入界面。

- 便携模式：日志与最近项目写在 **exe 同目录的 `data/`**。
- 关闭控制窗口 = 完全退出，服务随之停止。
- 指定数据位置：设环境变量 `LINKER_APPDATA=<绝对路径>`。

## 验证状态

```
cargo test              → 67 passed / 0 failed
npx vue-tsc --noEmit    → 0 error
npm run build           → 901.02 KB JS / 64.69 KB CSS
```

**模板解析器用真实文档验证**（纯函数，5 种情况）：

| 情况 | 结果 |
|---|---|
| front-matter 声明识别 | ✅ `linker-template: true` → true |
| 单块单选 + 自定义输入 | ✅ 输出 `这是测试选项：我的答案`，块被替换 |
| 多块 + 多选 | ✅ 两块独立解析，多选输出 `红色、绿色` |
| front-matter 剔除 | ✅ 成品不含 `linker-template` |
| 无残留标记 | ✅ 成品不含 `[标签` |

**读取链路验证**：`GET /api/edit/:id` 返回完整 UTF-8 内容，
`kind === 'markdown'` 确认右键菜单会显示入口。

## 本版变更

1. **标签凸显时无关项变灰**：`opacity: 0.4`，hover/选中/聚焦恢复
2. **点击关联真正跳转**：导航到目标目录 + 选中 + 打开标签页（此前只换右栏）
3. **标签颜色入口**：创建标签时直接弹出颜色对话框；`tag-settings` 提升为全局 ModalKind
4. **标签筛选图标**：字体符号换成内联 SVG 标签图形
5. **Markdown 模板填充**（新功能）：见 `docs/TEMPLATE-FILL.md`

## 已知限制

- **模板填充的对话框 UI 未做真机点击验证**：浏览器自动化无法触发右键菜单，
  已验证的部分是解析器（纯函数，用真实文档）与读取链路（API 返回正确 UTF-8）。
  对话框的选择/预览/复制交互需要人工过一遍。
- 模板语法不支持嵌套块；同名块会互相干扰。
- `Ctrl+C` 复制仍未实现（后端无 copy 端点）。
- 见 `docs/PROGRESS.md` 的「已知限制」与「未验证」两节。

## 回滚

删除本目录即可。旧的 `data/` 与项目内 `.linker/` 不受影响。
