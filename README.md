# Reachy-CachyOS

Phase 1 无硬件切片。Mac 冻结基线为 [`311acdc`](assets/v1/MAC_COMMIT)，只读已提交的 Git 归档，不改原 `Reachy` macOS/CLI 工作树。原型不接 Linux 驱动、网络服务、真实模型、采放设备或密钥；Rust 原生仍是候选，不代表已过 KWin 闸门。

## 项目计划

| 阶段 | 目标 |
| --- | --- |
| Phase 1 · 离线原型 | 冻结 v1 协议和设置，用模拟服务跑通原生界面、对话、字幕、打断及 SQLite 显式导入与回滚，不改动原 Reachy。 |
| Phase 2A · 桌面验收 | 在 CachyOS / Plasma Wayland 上验证窗口效果、输入、无障碍和性能，再决定是否沿用 `eframe/wgpu`。 |
| Phase 2B–2E · 实际接入 | 分别验证 PipeWire 音频、Reachy Lite USB、模型与声线、V4L2 摄像头与 MPRIS 媒体集成。真实模型部署前先审查来源、版本和许可。 |
| Phase 2F · 整体验收 | 在目标环境验证功能对等、故障恢复，以及安装、升级和回退。 |

## 项目进度（下一步工作）

- **本仓已通过：** Phase 1 离线原型的 22 项 Rust 测试、格式检查、Clippy、协议与资产摘要校验。Mac 对话日志只作归档，不作为模型输入。
- **Mac 对照：** `311acdc` 三次隔离回归的 GUI 均为 19/19；Swift 全量每轮 213 项，三轮中两轮全过，一轮出现字形像素断言失败。[复测记录与新增特性范围](docs/PHASE_1.md)列明尚未稳定的项目。
- **下一步：[Phase 2A 实机清单](docs/PHASE_2A_CHECKLIST.md)。** 在 CachyOS / Plasma Wayland 验证 KWin 窗后模糊与不透明回退、Fcitx5、Tab 导航和 AT-SPI；按同场景对照 CPU、PSS、帧间隔，再决定 UI 技术栈。尚无 Linux 实机结果。

## 运行原型

```sh
cargo run --locked -p reachy-console
```

**模拟接回 → 文字输入 → 发送**。字幕随模拟消费标记更新；静音仍提交、停止清队列、撤销删除上一条模拟记忆。**设置**切换独立 On/Off 图形、滤镜/实色、缩放、减少动效、插话和字幕模式。开启「允许模拟云回落」后注入 LAN OOM；不启用时显示无路，绝不请求真实服务。**合成回放**用同一份脱敏事件，不读旧用户记录。中文字体只读系统字库；找不到时可用 `REACHY_CJK_FONT` 指向已安装的 CJK 字体。

## 验证

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
uv run --script scripts/check_contracts.py
```

[Phase 1 证据、剩余闸门](docs/PHASE_1.md) · [协议](contracts/v1/README.md) · [显式导入](docs/IMPORT.md)
