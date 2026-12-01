# Linker 发布版本

按渠道分目录，每个版本一个子文件夹，内含 `linker.exe` 与 `BUILD-INFO.md`（版本号、
SHA-256、构建时间、已验证项、已知限制）。

```text
releases/
├── alpha/          # 内部自测版本：功能在跑，但未充分验证
│   └── v0.1.0-alpha.1/
│       ├── linker.exe
│       └── BUILD-INFO.md
├── beta/           # 候选版本：主要功能稳定，等待真实使用反馈
└── release/        # 正式版本：通过 MVP 验收
```

## 渠道定义

| 渠道 | 含义 | 进入条件 |
|---|---|---|
| **alpha** | 开发中构建 | 编译通过 + 自动化测试全绿。功能可能仍有缺口，仅供自测 |
| **beta** | 候选发布 | 主要流程经真实资产副本使用确认；关键安全与数据完整性测试通过；性能基线已测量 |
| **release** | 正式发布 | 通过 `docs/ACCEPTANCE.md` 的 MVP 门槛；设计者确认核心交互 |

**当前最新：`alpha/v0.1.0-alpha.8`**（2026-12-01，黑框/最近项目修复、断开提示、复制、关系网络图）

## 归档新版本

```bash
bash scripts/build.sh                  # 构建 release
bash scripts/release.sh alpha 0.1.0-alpha.2   # 归档到 alpha
```

归档脚本会复制 exe、计算 SHA-256、生成 `BUILD-INFO.md` 并更新本索引。
