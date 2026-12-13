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

`legacy-fixtures.json` 来自[固定的 Mac 提交](../../assets/v1/MAC_COMMIT)的隔离归档，不跟随工作树 HEAD。只保存 fake bridge 的命令、快照、事件投影和 Swift 夹具的摘要，不复制原始夹具。`replay.json` 是确定性合成舞台事件，不含原始音频、用户历史或采集桌面。真实传输、工具事务、真实设备音频、时延均不通过此资产验收。

## 歌词缓存：Phase 2E 扩展，不属于 v1

`311acdc` 的 `app/api_lyrics.py` 定义了以下鉴权命令。不将它们写入 `legacy.schema.json`：成功体是完整歌词状态（含 `revision` 和 `cache.{limit,count,bytes,failed}`），不是 v1 的 `accepted`，离线原型也不持久化歌词。

| Mac 路由 | 请求及语义 |
|---|---|
| `POST /api/music/lyrics/cache` | 仅接受 `{"limit":200}` 形式的严格整数，范围枚举 `0/50/100/200/500/1000/2000`；默认 200，0 清空并禁用。 |
| `POST /api/music/lyrics/cache/clear` | 无需请求体；清空条目但保留上限。 |

无凭证 401，非法上限或多余字段 422，缓存写入失败 500。2E 再为歌词状态、修订号和清空期间的在途查询建立独立契约；不扩展推理网关，不导入 Mac 缓存或歌词正文。
