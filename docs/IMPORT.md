# 显式导入 v1（不影响旧 Mac）

**Mac 基线 [`311acdc`](../assets/v1/MAC_COMMIT)**：`brain/dialogue_log.py` 只追加本地 JSONL 和 Markdown 镜像，日志不是模型输入。`HybridChat` 在会话内维护最近至多 36 条消息，不在冷启动时回读归档。显式导入只是保存历史数据，不会让模型记起这些对话。

默认 UI 只用内存 SQLite。持久化工具不扫描 HOME、`.env`、Keychain、声纹或音频。先选定**只读的源副本**，确认里面没有不该保留的内容；工具不会为对话/画像清除其中的自然语言隐私。它只打印计数、最多 64 条损坏行号、批次 ID 和摘要，不打印行内容。目标明文 SQLite，不是加密保险库。

```sh
# 先预览；仅在内存 SQLite 执行，不创建持久库。
cargo run --locked -q -p reachy-core --bin reachy-store -- preview dialogue /path/to/copied.jsonl
# 父目录必须存在；工具创建 0700 专用目录和 0600 数据库。
cargo run --locked -q -p reachy-core --bin reachy-store -- import /path/to/private-db dialogue /path/to/copied.jsonl
cargo run --locked -q -p reachy-core --bin reachy-store -- backup /path/to/private-db /path/to/private-db/before-update.sqlite3
# 仅在需要回滚时执行，用导入报告中的完整 batch 字段替换最后一个参数。
cargo run --locked -q -p reachy-core --bin reachy-store -- rollback /path/to/private-db 'dialogue:<sha256>'
```

- `dialogue`：只读 UTF-8 JSONL，不导入 Markdown 镜像。每行 ≤64 KiB，必须有行尾。按标准化后的 `ts,turn,engine,user,reply,status` 去重，不能单用会话内 `turn`。空答、打断分开登记，不补成模型答案。未带全局 ID 的相同重复记录无法分辨成两个独立事件。
- `profile`：仅兼容历史 `{"profile":"..."}` 文本（≤600 字符）；原 `brain/memory.py` 已在 `41e0588` 删除，当前基线不生成该画像。作为本地版本保存，不作模型或命令输入。
- `env`：只收 [47 个可导入的数值、布尔、枚举键](../assets/v1/settings.json)，拒绝不合法范围，不执行 shell。`LLM_MODE=gemma` 只作为兼容元数据，`TTS_REF_TEXT` 留空表示 Mac 克隆仅用声纹，并非授权导入。路由、设备路径、参考音频和文本、声纹、密钥均不导入，不改变进程环境。批次摘要只哈希规范化后的允许项，不保存原配置文件哈希。
- 一个最多 16 MiB 的源文件 = 一个原子批次。关闭/中断进程会放弃未提交事务；再次执行源文件可重跑，不需清库。预览按空库计数；已导入批次不会重复写入。回滚只删该批次实际插入的轮和设置版本，不动原件；后续批次去重跳过的轮不属于后续批次。回滚后可重新导入。建议清理前先备份。
- 备份用 SQLite Backup API，目标必须在私有目录，拒绝覆写；不要复制正在写的数据库。恢复时先停写，保留当前库作回退，在另一个 0700 目录将备份以 `reachy.sqlite3` 打开（0600），确认后才切换。持久化路径不读取 UI 记忆。
