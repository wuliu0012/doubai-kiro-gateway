# 豆白 Kiro Gateway

基于 **kiro2cc-proxy + kiro.cache** 的 Rust 改版。

**改版编写者：豆白。**

本项目及本改版新增代码采用 **[MIT License](LICENSE)**。来自 kiro.cache 的移植部分同时保留其 [BSD-3-Clause 许可声明](LICENSE.kiro-cache)，来源说明见 [NOTICE.md](NOTICE.md)。

以 2cc 为主体，保留协议转换、流式回复、账号管理与控制台，并将 kiro.cache 的会话复用和前缀稳定思路移植到原生请求处理流程。

## 来源与署名

- 主体源码来自 [TsinHzl/kiro2cc-proxy](https://github.com/TsinHzl/kiro2cc-proxy)，基线提交 `ec6929c1d1ee05545facdb0ba789dda7e77fc328`，保留其 MIT 许可证及原作者声明。
- 缓存会话管理参考并移植自 [wnddd839/kiro.cache](https://github.com/wnddd839/kiro.cache) 的 `sessionpin`、`normalize` 和历史延续判断，参考版本 v0.4.0，保留 BSD-3-Clause 许可证及原作者声明。
- 豆白负责本仓库的原生缓存会话改版、5.5 精确型号修复、OpenAI reasoning effort 透传修复、验证和说明整理。

完整来源及许可证说明见 [NOTICE.md](NOTICE.md)。上游原始说明见 [UPSTREAM_README.md](UPSTREAM_README.md)。

## 本改版的主要变化

| 部分 | 行为 |
| --- | --- |
| 稳定会话 | 识别 `X-Session-Id`、`X-Conversation-Id`、`prompt_cache_key` 和 metadata，把客户端窗口映射到稳定的上游 conversation ID。 |
| 历史延续 | 追加消息继续复用；编辑、回退、压缩历史，或替换系统提示、工具集时轮换会话。缓存断点位置和历史 thinking 块变化不作为正文编辑。 |
| 前缀规范化 | 按名称排序工具，递归规范化 JSON 对象键顺序，移除动态 billing header 系统块。消息内容和数组顺序保留。 |
| 参数锁定 | 同一线程保留首轮思考参数。通过新的会话标识显式切换配置，避免每轮参数漂移。 |
| 精确型号 | `claude-sonnet-5.5` 和 `claude-opus-5.5` 精确发送为 5.5，修复被旧的 5 系列匹配规则覆盖的问题。 |
| OpenAI 强度 | Chat Completions 和 Responses 中 Claude 5.5 的 low/medium/high 透传为原生 `output_config.effort`，使用 adaptive，避免低强度落到默认 high。 |

账号粘性与故障处理沿用 2cc。会话表在进程内保存，容量 1024、闲置过期时间 24 小时，只存储路由状态及历史指纹；进程重启后会重建会话。

支持 Anthropic Messages、OpenAI Chat Completions 和 OpenAI Responses。实际可用模型及参数以所用账号的上游模型目录为准。

## 构建与运行

需要 Rust stable、Node.js 与 npm，以及系统的 OpenSSL 开发依赖。此版本曾使用 Rust 1.100.1 构建。

Ubuntu/Debian 构建依赖示例：

```sh
sudo apt-get install build-essential pkg-config libssl-dev
```

先构建原版控制台资源，再构建 Rust 程序：

```sh
cd admin-ui
npm install
npm run build
cd ../user-ui
npm install
npm run build
cd ..
cargo build --locked --release
```

复制示例配置，在本机设置自己的管理密钥：

```sh
cp config.example.json config.json
./target/release/kiro2cc-proxy --config ./config.json --credentials ./credentials.json
```

首次使用按上游控制台流程导入自己的合法账号授权。运行配置、授权凭据和用量账本应仅保存在自己的部署环境。

对于当前这组 Claude 5.5 模型，可在账号配置的 `endpoint` 中将 `runtime` 放在首位，使首选上游与精确 5.5 模型相匹配。2cc 仍按自己的规则处理后续端点回退。请结合所用账号的模型目录验证可用性。

在客户端请求中保持同一会话的 `X-Session-Id` 稳定。显式切换思考强度时使用新的会话标识。Claude 5.5 的“最低强度”使用 `low`。

本仓库提供源码；安装此改版请采用本页构建步骤。仓库中保留的上游安装脚本可能仍指向上游发行版。

## 验证

构建控制台后，可运行与本改版相关的回归测试：

```sh
cargo test --locked --test native_cache
```

覆盖历史追加、编辑回退、系统提示替换、窗口隔离、缓存断点移动、精确 5.5 型号，以及 OpenAI 原生 effort 透传。测试使用合成内容，不会调用模型。

该版本已验证 Sonnet 5.5、Opus 5.5 的 OpenAI 流式短答，以及一次原长窗口的 Opus 回复恢复。所有这些结果仅代表当时的测试条件。

## 如何判断 credit 是否真的节省

请查看上游 `meteringEvent` 对应的实际计费，并在需要时与账户用量增量交叉核对。

| 字段 | 含义 |
| --- | --- |
| `creditsUsed` | 上游提供的计费；为空时，该记录缺少可核对的上游 credit 值。 |
| `estimatedCost` | 依据本地 token 定价计算的美元估值。 |
| `creditsSaved` | 上游控制台沿用的本地估价对照差额，使用历史换算率；应作为估算阅读。 |
| `cacheReadInputTokens` | 可能由网关估算，需结合来源与实际计费核对。 |

控制台在缺少 `creditsUsed` 时会回退显示估值。显示的缓存百分比、绿色“省”字样和真实账户少扣的 credit 属于不同指标。

建议使用同模型、同账号、同输入输出的合成样本进行冷请求与重复请求对照，并用账户用量增量复核。费用下降比例可按（冷请求计费－重复请求计费）÷冷请求计费计算，仅代表该组测试条件。长对话、输出长度、推理工作量、会话间隔和上游策略都会影响最终费用。

## 已知边界

- 会话与前缀稳定为上游复用提供条件，实际命中及折扣由上游决定。
- 当前 5.5 模型目录曾报告 1M 输入、64K 输出，调用前应核对当前目录，并将 `max_tokens` 配置在支持范围内。
- 上游空回复、中途断流与额度状态仍可能发生，应保留错误信息并先核对计费，再决定是否重试。
- 模型名修复前以“5.5”标签记录的旧 2cc 数据，可能实际调用的是 5，比较历史结果时需核对真实型号。

本项目延续上游项目的使用范围与许可约束。使用者需自行确认账号授权及服务条款。
