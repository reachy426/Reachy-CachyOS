# Phase 1 验证与边界

原仓基线 [`311acdccc653f31b6046ead1157cc23a2f4f1ec2`](../assets/v1/MAC_COMMIT)。旧仓 `docs/MIGRATION_PLAN.md`、`API_CONTRACT.md`、`STATE_MACHINE.md`、`FEATURE_INVENTORY.md` 提供迁移背景；与该提交的实现冲突时以代码和隔离实测为准。只读 Git 归档，旧工作树、入口、默认和服务均不改；未调用真实模型、付费 API 或设备。

| Milestone | 已交付 | 不等同于 |
|---|---|---|
| 1A | [独立 v1 schemas](../contracts/v1/)、Swift fixture 哈希与真实 fake `/api/*` 投影、gap/replay/未知字段/过期 token、严格回复和合成 WAV/NDJSON 校验 | 已接通 OpenAI SSE、真实 HTTP 网关或音频硬件 |
| 1B | [130 项设置](../assets/v1/settings.json)：48 原样、19 平台替代、40 只兼容、23 不开放；[偏好与快捷键](../assets/v1/preferences.json)、[80 个 glyph ID](../assets/v1/glyphs.json)、[数据/授权/摘要](../assets/v1/sources.json) | 上游卡片声明不等于分发授权；没有下载权重或声音资产 |
| 1C | eframe/wgpu 原生小样，按同一合成事件源绘制舞台、On/Off、字幕、节拍，扫描线、磨砂/实色、缩放、减少动效 | 窗后模糊、Mac VoiceOver 或 Linux IME/AT-SPI 验收 |
| 1D | 纯 reducer、单调时钟、每服务替身、代次/ownership、三种插话、消费 marker、取消核对、完全对象校验、回落半开/过期探针、运动包络与衰减数学测试 | SDK、真实音频、时延或物理安全已通过；不运行长期 Python sidecar |
| 1E | 私有 SQLite v1、显式导入/预览/回滚/备份，坏行、空答、打断、重复和崩溃恢复测试 | 自动导入或应用旧配置、画像、声纹/参考音频 |
| 1F | 原生 UI → typed command/reducer → fake ASR/LLM/TTS/PCM 消费 → 内存 SQLite；可操控、停、接回、设置、撤销、看错误 | 功能清单逐项对等或任何 Phase 2 放行 |

对照口径：旧 Swift `SwiftTransportRegressionTests` 验证 gap/旧阶段不重放；旧 Python fake GUI 通过本机回环验证鉴权、静音文字仍有字幕、后台退出。Rust 按 [原边界](../contracts/v1/README.md) 测试健康/显存错配、过期与恢复滞后、OOM、排队、断连、超时、鉴权、坏 JSON/PCM、取消、截断、重复、隐私撤代和陈旧 marker。Rust 探针和远端请求均为进程内替身，不开端口。12 秒硬截止使用假时钟，不是时延测量；未实现逐 provider 的首 token/块间超时或公开动作为工具的执行分支。

## 冻结差异与旧 Mac 回归

与上版 `ea91f0ce` 按键比较，不把字段排序或时间戳误算为协议变化：

| 投影 | `311acdc` 的变化 |
|---|---|
| `assets/v1/settings.json` | fake bridge 的 `/api/catalog/settings` 仍为 130 项。`LLM_MODE` 在 `LLM_PROVIDER` 前，新增选项 `gemma`（只兼容）；`TTS_REF_TEXT` 标签说明「留空仅用声纹」（不开放）。其余键值、分组、迁移分类及 47 个可导入键不变。 |
| `contracts/v1/legacy-fixtures.json` | 除基线号外，仅 Swift 的 `events.json`、`settings.json`、`state.json` 三个摘要变化。五个命令响应、4401、快照、gap 和 replay 投影一致。Swift 内置设置样例从 126 增至 130，但不含上述两项新语义；不能用它替代实时目录。 |
| `assets/v1/glyphs.json`、`preferences.json` | 80 个字形及 `GlyphCatalog.swift` 摘要未变，更新 `ConsolePreferences.swift`、`ConsoleShortcuts.swift` 摘要；登记区域字体、`savedBottomGlows`、独立模糊强度和 Mini 的 `Cmd+Shift+M`。只记元数据，不复制用户偏好。 |
| `assets/v1/sources.json` | `brain/dialogue_log.py` 只追加 JSONL 和 Markdown 归档，不给模型提供输入。`brain/chat.py` 的近期消息只在会话内存中；`brain/memory.py` 已删除，`profile` 仅兼容旧文件。[导入规则](IMPORT.md)不自动恢复上下文。 |

`verify_mac.sh` 和 `freeze_mac.py` 共用 `assets/v1/MAC_COMMIT`。前者只从该修订取 `git archive`，在临时目录及隔离 HOME、净环境运行，不读旧仓 `.env`。两个生成任务均成功、三份输出齐全且基线未变后才更新投影。冻结和契约检查都需要启用 Python 断言。两个模式分开执行：

```sh
mac=/path/to/Reachy
py="$HOME/reachy-mini-cli/.venv/bin/python"
bash scripts/verify_mac.sh "$mac" "$py" --freeze  # 只生成 settings、glyphs、legacy-fixtures
git diff -- assets/v1 contracts/v1
bash scripts/verify_mac.sh "$mac" "$py"           # 行数、fake GUI、Swift 全量
uv run --script scripts/check_contracts.py
```

同一提交两次冻结的三份 JSON 逐字节一致。换基线时，先核对差异、敏感字段及手工维护的偏好和来源，再在仓库根目录运行 `shasum -a 256 assets/v1/MAC_COMMIT assets/v1/*.json assets/v1/sqlite.sql contracts/v1/*.json > assets/v1/SHA256SUMS`，最后重跑契约检查。不要从原工作树复制 `.env`、Swift 原始夹具、聊天记录或声纹。

**2026-12-14（UTC+8），macOS 27.2.1 arm64，Swift 6.4.2，Python 3.12.16。** `311acdc` 已包含 `aa2e645` 的窗口测试就绪检查。

- 连续三份全新归档中，文件行数均通过，GUI 每次 **19/19**。另在隔离归档执行 `tests/test_lyrics_api.py`，**2/2** 通过。
- `swift test --build-system native` 每轮 **213 项 / 39 套件**，依次为 **全过、1 项失败、全过**。第二轮 `GlyphCatalogTests.swift:117` 的眼睛复位后透明度与静态图不完全相同，单独用 `--filter reachyLensEyesKeepTheOldSlotAndTheFaceProportions` 也复现。**Swift 全量尚未稳定**。旧仓未修改；全量未筛选用例，也未放宽断言。

**单独跟踪：字形像素差异。** 在临时归档另加诊断探针，不计入上述 213 项。按原测试取双眼 390 个 alpha 样本，4 个独立进程各跑 40 轮。每个进程仅首轮出现差异：重复绘制静态图和比较 0.22 s 复位图时，同样是 `(63,67)`、`(63,76)` 两点从 192 变为 191（满量程 255）。此时 `GlyphDrive.tap` 和 `sway` 均为零。现有证据指向渲染差异，不足以判定动画未复位；旧 Mac 后续需分别验证动画状态与像素稳定性。

## 12/12–12/13 新增特性：迁移范围

| Mac 特性 | 裁决 | 范围边界 |
|---|---|---|
| 托管 Gemma | macOS 专属不迁移 | 不移植 Apple Silicon 的 MLX 子进程或自动下载权重；只保留 `gemma` 标识。2D 的网关选型与许可独立评审。 |
| 歌词缓存 | Phase 2 纳入 | 2E 验收容量、清空保留限额和过期写入保护。[两个 POST 路由](../contracts/v1/README.md)是 2E 扩展，不改 v1，不搬旧缓存。 |
| 区域字体 | Phase 2 纳入 | 2A 验证简繁中、日文和拉丁混排及系统字体回退；不分发 Apple 字体，不要求复刻字体编辑器。 |
| 方形 Mini 置顶窗口 | 延后 | 等 2A 确认窗口管理能力，再决定方形缩放、还原与可选置顶；不承诺 Wayland 全局置顶。 |
| 非全屏 Live Blur | macOS 专属不迁移 | 不移植 ScreenCaptureKit 截屏链路。2A 仍须验证 KWin 真窗后模糊和明确的不透明降级。 |
| BottomGlow 工作台 | 延后 | 只登记独立 On/Off 偏好；基础舞台过性能门槛后再评估预设、动效和编辑器。 |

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

- **[2A 实机清单](PHASE_2A_CHECKLIST.md)**：先在目标 Plasma Wayland 会话测量。卡在哪一项，再针对该项比较 Qt Quick/Rust 或 Tauri，不把模拟结果作为选型依据。
- **2B/2C/2E 可独立准备**：PipeWire RT/设备切换/AEC/外录停声；Lite USB 普通用户、限速/轴次序/热插拔/归位与急停；V4L2/MPRIS 隐私门控、播放器矩阵。禁止两个控制器共用真机。
- **2D**：先通过每个权重、声线、语料及动作来源的版本/摘要/许可审查，再获准部署或调用带成本的服务；ROCm 节点预算和声学指标都未测。**2F**：到现场再跑完整故障和对等清单、安装/升级/回退。
