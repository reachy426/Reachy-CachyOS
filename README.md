# Reachy-CachyOS

Phase 1 无硬件切片。原 `Reachy` macOS/CLI 工作树不动。这里没有 Linux 驱动、网络请求、真实模型、采放设备或密钥存取；Rust 原生仍是候选，不代表已过 KWin 闸门。

## 项目计划

| 阶段 | 目标 |
| --- | --- |
| Phase 1 · 离线原型 | 冻结 v1 协议和设置，用模拟服务跑通原生界面、对话、字幕、打断及 SQLite 显式导入与回滚，不改动原 Reachy。 |
| Phase 2A · 桌面验收 | 在 CachyOS / Plasma Wayland 上验证窗口效果、输入、无障碍和性能，再决定是否沿用 `eframe/wgpu`。 |
| Phase 2B–2E · 实际接入 | 分别验证 PipeWire 音频、Reachy Lite USB、模型与声线、V4L2 摄像头与 MPRIS 媒体集成。真实模型部署前先审查来源、版本和许可。 |
| Phase 2F · 整体验收 | 在目标环境验证功能对等、故障恢复，以及安装、升级和回退。 |

## 项目进度（下一步工作）

- **已跑通：** Phase 1 离线原型。已有 macOS 舞台截图；22 项 Rust 测试、格式检查、Clippy 和协议校验通过。旧 macOS 的 Swift 全量回归尚未通过，CachyOS 实机尚未验收。
- **下一步优先做 Phase 2A：** 在目标环境验证 KWin 透明窗口与真实背景模糊（不支持时回退为不透明）、中文输入法的合成与候选确认、Tab 导航及 AT-SPI 读屏；记录 CPU、PSS 和帧间隔，再据结果决定是否比较其他 UI 技术栈。
- **可并行准备：** 整理 PipeWire、Lite USB、V4L2/MPRIS 的实机测试清单；排查旧 macOS 的 Swift 全量回归失败。当前不把模拟结果计为真机通过。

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
