# Reachy-CachyOS

Phase 1 无硬件切片。原 `Reachy` macOS/CLI 工作树不动。这里没有 Linux 驱动、网络请求、真实模型、采放设备或密钥存取；Rust 原生仍是候选，不代表已过 KWin 闸门。

```sh
cargo run --locked -p reachy-console
```

**模拟接回 → 文字输入 → 发送**。字幕随模拟消费标记更新；静音仍提交、停止清队列、撤销删除上一条模拟记忆。**设置**切换独立 On/Off 图形、滤镜/实色、缩放、减少动效、插话和字幕模式。开启「允许模拟云回落」后注入 LAN OOM；不启用时显示无路，绝不请求真实服务。**合成回放**用同一份脱敏事件，不读旧用户记录。中文字体只读系统字库；找不到时可用 `REACHY_CJK_FONT` 指向已安装的 CJK 字体。

```sh
cargo fmt --all --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
uv run --script scripts/check_contracts.py
```

[Phase 1 证据、剩余闸门](docs/PHASE_1.md) · [协议](contracts/v1/README.md) · [显式导入](docs/IMPORT.md)
# Reachy-CachyOS
