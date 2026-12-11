# 协议资产 v1

`gateway.schema.json` 是推理网关 `/v1/*`；`legacy.schema.json` 是既有 Mac `/api/*` 的相容投影，不是同一个 API。用 JSON Schema 2020-12 对 `$defs` 校验；运行时另查跨帧关系、重复键、大小、权限和期限。OpenAI `response_format` 使用展开 `$ref` 后的 `reply` 子 schema，不发整个 bundle。`reply` 明确拒绝新增字段；legacy 消费者忽略未知字段与未知事件类型，不触发副作用。

| 路径 | 请求 / 成功响应 |
|---|---|
| `GET /v1/health` | `health`；200 只表示网关在线 |
| `GET /v1/resources` | `resources`；同一 `boot_id`，VRAM 字节；`free=total−used` |
| `POST /v1/asr/transcriptions` | `multipart/form-data` `file`、`model`、可选 `language=auto/zh/en/yue/ja/ko` → `asr` |
| `POST /v1/chat/completions` | OpenAI Chat Completions → 完整 `reply` JSON 字符串；流要 `finish_reason=stop` 且 `[DONE]`，无拒绝、截断或半对象 |
| `POST /v1/tts/stream` | `tts_request` → `application/x-ndjson` 多个 `tts_frame` |

HTTP 400/413/422 输入、401/403 鉴权、404 未找到、429 排队、503 未就绪或 `capacity_exhausted`、504 超时，统一 `error` envelope。实际 HTTPS 接入须保留 turn UUID、每次独立 request UUID、固定域名/窄权限 Bearer/校验证书、不继承代理或跨源跳转。此仓无 HTTP 客户端或监听器。

ASR WAV：16 kHz、单声道、PCM16LE ≤30 s，multipart ≤1 MiB；测试只从确定性整数波形生成 WAV，无个人语音。TTS：同请求/段 ID，`start → pcm(seq=0..n) → done/error`，每行 ≤16 KiB、每段 ≤480,000 样本，base64 后字节为偶数，成功至少一份非静音样本且总数匹配；Transport chunk 不是行边界，无终态 EOF 失败。`done` 不代表播完；只在输出端报告当前 generation 首非静音消费时提交（静音用等价 marker），句末以消费的句尾 marker 判定；首声硬截止 12 s，Stop 先撤代，回落先核对输出未提交。

`legacy-fixtures.json` 为只读 Mac HEAD 的 fake bridge 结果 + 明示的扩展字段；`replay.json` 是确定性合成舞台事件，不含原始音频、用户历史或采集桌面。真实传输、工具事务、真实设备音频、时延均不通过此资产验收。
