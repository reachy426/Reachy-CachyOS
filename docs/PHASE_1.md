# Phase 1 验证与边界

原仓基线 `ea91f0ce6a4219f009770845295a8f660616b4bb`；迁移说明来自旧仓 `docs/MIGRATION_PLAN.md`、`API_CONTRACT.md`、`STATE_MACHINE.md`、`FEATURE_INVENTORY.md`。旧 Mac 入口、默认、文件和服务未改。只读取基线的 Git archive；脚本给 fake bridge 独立 HOME 和净环境。未调用模型、付费 API 或设备。

| Milestone | 已交付 | 不等同于 |
|---|---|---|
| 1A | [独立 v1 schemas](../contracts/v1/)、Swift fixture 哈希与真实 fake `/api/*` 投影、gap/replay/未知字段/过期 token、严格回复和合成 WAV/NDJSON 校验 | 已接通 OpenAI SSE、真实 HTTP 网关或音频硬件 |
| 1B | [130 项设置](../assets/v1/settings.json)：48 原样、19 平台替代、40 只兼容、23 不开放；[偏好与快捷键](../assets/v1/preferences.json)、[80 个 glyph ID](../assets/v1/glyphs.json)、[数据/授权/摘要](../assets/v1/sources.json) | 上游卡片声明不等于分发授权；没有下载权重或声音资产 |
| 1C | eframe/wgpu 原生小样，按同一合成事件源绘制舞台、On/Off、字幕、节拍，扫描线、磨砂/实色、缩放、减少动效 | 窗后模糊、Mac VoiceOver 或 Linux IME/AT-SPI 验收 |
| 1D | 纯 reducer、单调时钟、每服务替身、代次/ownership、三种插话、消费 marker、取消核对、完全对象校验、回落半开/过期探针、运动包络与衰减数学测试 | SDK、真实音频、时延或物理安全已通过；不运行长期 Python sidecar |
| 1E | 私有 SQLite v1、显式导入/预览/回滚/备份，坏行、空答、打断、重复和崩溃恢复测试 | 自动导入或应用旧配置、画像、声纹/参考音频 |
| 1F | 原生 UI → typed command/reducer → fake ASR/LLM/TTS/PCM 消费 → 内存 SQLite；可操控、停、接回、设置、撤销、看错误 | 功能清单逐项对等或任何 Phase 2 放行 |

对照口径：旧 Swift `SwiftTransportRegressionTests` 验证 gap/旧阶段不重放；旧 Python fake GUI 验证鉴权、静音文字仍有字幕、后台退出。Rust 按 [原边界](../contracts/v1/README.md) 测试健康/显存错配、过期与恢复滞后、OOM、排队、断连、超时、鉴权、坏 JSON/PCM、取消、截断、重复、隐私撤代和陈旧 marker。所有探针/远端请求为进程内替身，不开端口，不测 loopback 传输。12 秒硬截止使用假时钟，不是时延测量；未实现逐 provider 的首 token/块间超时或公开动作为工具的执行分支。

## 旧 Mac 回归

```sh
bash scripts/verify_mac.sh /path/to/Reachy /absolute/path/to/legacy-python
# 如需刷新投影：--freeze（会更新此仓中的三份 JSON；检查生成 diff）
```

本机隔离运行：`check_file_size.py` 通过；`gui_smoke.py` **19/19**；Swift fixture/transport 筛选 **15/15**。同一未改基线的 Swift 全量两次各跑 **181 项**：首轮 `FlareTurnTests.swift:120–121` 中间帧数与结束帧失败；第二轮该用例过，但 `StageTextFocusTests.swift:39` 未拿到 `NSTextView` first responder。全量闸门仍未通过，原因未定位。

## 原生证据

macOS 27.2.1 / Apple M5 Pro，`wgpu` 实际报告 `Metal / Bgra8Unorm`。只读回本 App 渲染目标，不调用桌面录屏或取其他窗像素。

- [On：1120×760 points / 2240×1520 px](../evidence/stage-on.png)。固定合成回放 1610 ms、Frost 和舞台扫描线。
- [Off：640×735 points / 1280×1470 px](../evidence/stage-off.png)。125% App 缩放、实色底材、减少动效。回放测试核对同一 tick 去动效不丢字幕，打断清字幕/节拍。
- Rust **22 项测试**、`fmt`、`clippy -D warnings`、Schema 检查和 SQLite CLI 预览/导入/备份/回滚通过。快照不是原生 IME、读屏或性能测量。截图 SHA-256 见 [证据清单](../evidence/SHA256SUMS)，静态资产见 [资产清单](../assets/v1/SHA256SUMS)。

```sh
cargo run --locked -p reachy-console -- --snapshot /path/to/new-on.png on
cargo run --locked -p reachy-console -- --snapshot /path/to/new-off.png off
```

## Phase 2 待验

- **2A 不锁栈**：目标 CachyOS/Plasma Wayland 验证透明 surface + compositor blur（真实动态棋盘、前景锐利、无桌面采样），不支持明确不透明；Fcitx5/IBus 合成/候选/Enter、Tab 导航和 AT-SPI；同场景采集 CPU/PSS/帧间与 KWin 差值。对症比较 Qt Quick/Rust 或 Tauri，而非补一层假 blur。
- **2B/2C/2E 可独立准备**：PipeWire RT/设备切换/AEC/外录停声；Lite USB 普通用户、限速/轴次序/热插拔/归位与急停；V4L2/MPRIS 隐私门控、播放器矩阵。禁止两个控制器共用真机。
- **2D**：先通过每个权重、声线、语料及动作来源的版本/摘要/许可审查，再获准部署或调用带成本的服务；ROCm 节点预算和声学指标都未测。**2F**：到现场再跑完整故障和对等清单、安装/升级/回退。
