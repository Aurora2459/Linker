# Release v0.1.0-alpha.8

| 项 | 值 |
|---|---|
| 版本 | `0.1.0-alpha.8` |
| 渠道 | **alpha** |
| 产物 | `linker.exe`（7.8 MB） |
| SHA-256 | `f7597004c173daee50817aabd6e370f9d1209b2f9eca6727ce38904312bac8ec` |
| 目标平台 | Windows x86_64（`x86_64-pc-windows-gnu`） |

## 验证状态

```
cargo test               → 68 passed / 0 failed
cargo clippy -D warnings → 0 问题
npx vue-tsc --noEmit     → 0 error
```

**本版实测**：

| 项 | 证据 |
|---|---|
| 启动不再弹控制台黑框 | PE 头 `subsystem = 2`（GUI），此前为 3（CUI） |
| 最近项目不再为空 | 打开项目后 `data/recent.json` 实际写入路径与名称 |
| 复制（Ctrl+C） | 源保留、副本字节一致；同名 → 409 不覆盖；目录递归复制成功 |
| 关系网络图 | 3 节点 2 边，缩略图随缩放加载，连接度影响节点大小（截图确认） |
| 图 API | `/api/graph` 返回 nodes/edges，kind/degree/label/origin 均正确 |

## 本版变更

1. **修复启动黑框**：`main.rs` 缺 `#![windows_subsystem = "windows"]`
2. **修复最近项目为空**：`remember_project()` 只在测试里调用过，生产代码从未调用
3. **新增断开提示**：后端失联时 WebUI 弹遮罩提示 + 重试按钮（复用 SSE 通道）
4. **补 Ctrl+C 复制**：新增 `POST /api/fs/copy`，副本以新身份登记，不继承历史
5. **关系网络图（N-01）**：力导向布局、缩略图随缩放、右键选版本、`GET /api/graph`

## 已知限制

- 关系图用简单力导向 + 同步迭代；节点数很多时布局会变慢（未测规模上限）
- 缩略图只在缩放 ≥0.85 时加载，更小时显示为点
- 断开提示依赖 SSE 重连，服务恢复后自动消失
- 见 `docs/PROGRESS.md` 的「已知限制」与「未验证」两节。
