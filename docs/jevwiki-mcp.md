---
module: jevwiki-mcp
provides: Rust 单二进制 MCP server——把递归文档树编译为段级分面 wiki
          store，stdio 挂载桌面 agent，暴露 11 个检索/证据工具
depends_on: [docs/llm-wiki.md（语义母规范）]
---

# jevwiki-mcp — Rust MCP 轨

把 llm-wiki 的"编译期分面判定 + 段坐标检索 + 证据台账"产品化为桌面
agent 可挂载的 MCP server：单静态二进制、stdio JSON-RPC、单 sqlite
store。语料面从"上游 corpus.sqlite（fused 轨共享）"改为**就地编译
仓库内文档树**；其余判定语义原样继承 llm-wiki.md——本文件只写
delta 与 MCP 接口面，与母规范冲突处以 §语义继承表 为准。

约束不变：无 embedding、无页级 FTS5、无 `wiki_search`；证据只从
`read`/`rg` 输出逐字引用；判定单元是 chunk 不是文档。

## 语义继承表

| 项 | 处置 |
|---|---|
| 六轴闭集 34 noul / 段落-符号切分规则 / doc_facet MAX 派生 / has_facet θ=0.5 | 原样继承（常数锁定值照抄） |
| route 软匹配（Σ qprob·chunkp·idf，expected-answer 措辞）/ rg byte-budget / read 窗口 | 原样继承 |
| note 逐字校验（≥20 字符、空白折叠）/ answer claims 挂证据 | 原样继承，宿主从 harness 改为 server 会话态 |
| 语料源 / doc_id / 库布局 / corpus_fp | 变更（§语料模型、§存储模型） |
| chunk 粒度上限 | 变更：2400 降为默认值，build 期可调（§编译增量） |
| judge op | 不移植：其消费者在 eval harness，Python 轨保留 |
| TYPESAFE_API_KEY | 变更：serve 与 build-facet 启动必备，无降级面 |
| chunk 续跑判定 | 修正（§编译增量） |
| eid 戳 | 变更：无轮次概念，省 `rR` 字段 |

## 交付形态与进程模型

单 crate `jevwiki`（lib + bin），`cargo build --release` 出静态二进制。
子命令：

```
jevwiki build --root <docs_dir> [--db <path>] [--workers N] [--through stage]
              [--chunk-max N=2400]
jevwiki serve --root <docs_dir> [--db <path>]          # stdio MCP
jevwiki <op> …     # route/facet/page/links/doc/index/rg/read
                   # 8 个共有 op 与 wiki-explore.py 输出逐字节同形，
                   # harness/调试零改复用，不经 MCP；judge 不移植
```

- `build` 是唯一写者：编译管线 ingest→chunk→facet→pages→index，
  全量或增量（§编译增量）。不作为 MCP 工具暴露——编译时长与 token
  成本不适配请求-响应模型。
- `serve` 是 MCP server：stdio 传输（桌面 agent 的标准挂载面），
  store 以 `mode=ro` 打开；启动即退出条件 = store 缺失（报
  "run jevwiki build first"）。单进程单会话——台账是进程内态。
- dev ops 与 serve 共享同一 `navigate` 模块：同一 op 同一 JSON。

crate 选型（全部静态链接、无系统依赖）：

| 依赖 | 选型 | 理由 |
|---|---|---|
| MCP | `rmcp`（官方 rust-sdk） | 协议版本/握手/能力协商由 SDK 跟踪；`mcp` 模块是薄 adapter，SDK 可换 |
| sqlite | `rusqlite` bundled | 静态内嵌，挂载方零配置 |
| HTTP | `reqwest` + rustls | Jev 客户端；固化 envx 教训：浏览器 UA、429/5xx 指数退避、硬墙超时 |
| regex | `regex` | rg 逐行扫；不支持 look-around——与 Python re 差异写进接口说明 |
| async | `tokio` | rmcp 运行时 + facet 并发扇出 |
| 其余 | clap / serde_json / sha2 / anyhow+thiserror | — |

## 语料模型（delta：递归文档树）

`docs_root` 递归遍历，收 `.md`/`.markdown`/`.txt`；dotfile 与 dotdir
跳过（store 所在 `.jevwiki/` 由此豁免）；不跟 symlink。

- **doc_id = 相对路径去扩展名**，`/` 分隔：`docs/adr/0001.md` →
  `adr/0001`。平铺目录是其特例（无 `/`）。doc_id 是身份主键——
  重命名 = 删旧增新，不作 rename 追踪。
- chunk_id `c:<doc_id>:<seq>` 不变式保持（doc_id 含 `/` 合法）。
- 页面/边命名不变：`d:adr/0001`、`f:domain:sports`、`x:subject`。
- corpus_fp = `sha256` over 排序后 `doc_id:body_sha256` 逐行拼接——
  树语料下"纯改名"也改指纹（母规范的 `n:Σlen` 口径只适用平铺集）。

## 存储模型（delta：单库）

store = `<root>/.jevwiki/wiki.sqlite`（`--db`/`JEVWIKI_DB` 可改）。
corpus.sqlite 与 wiki.sqlite **并库**：`documents` 表并入 wiki DDL
——fused 轨共享前提在本轨不存在，单库消除"两库 doc_id 漂移"面。
build 期 `PRAGMA journal_mode=WAL`（serve 只读并发不受写阻塞）。

```
documents(doc_id PK, body, heading, url, char_len, body_sha256, mtime)
docs/chunks/chunk_facet/doc_facet/facet_labels/pages/links/doc_pages/
usage/failures/kv   -- 同 llm-wiki.md §DDL，一处增列见下
```

`chunks` 增 `sha` 列（chunk 文本 sha256）、`chunk_facet` 增 `sha`
列（判定时的文本哈希）——判定态挂内容不挂位置，见 §编译增量。
index.md / log.md 写在 `.jevwiki/` 同目录，渲染规则不变。

## 编译增量（手动 build + 续跑）

**编译参数**：`--chunk-max`（默认 2400 字符——母规范锁定值降为
默认）持久化进 `kv.chunk_max`，index.md/report 回显。切分规则不变
（段落归并→块内寻界：换行→句读→硬切），`CHUNK_MIN_KEEP` 仍是
0.4 窗口比例常数、随 chunk_max 缩放。调粒度 = 全体 chunk sha
失效 → facet 层全量重判，成本 = n_chunks ×（~2.4K tok 固定开销 +
chunk 文本）——对接 AGENTS.md 成本条款，调参前先报估算。

build 幂等，按 `(doc_id, body_sha256)` 对 tree 与 documents 表 diff：

- 新增/变更文档：重切 chunk、补判 facet；`pages`/`links`/`doc_pages`
  /`doc_facet` 阶段末全量重投影（机械层，零成本）。
- 消失文档：连带删 documents/docs/chunks/chunk_facet/doc_facet/
  doc_pages 行，links 中孤儿边随 pages 重投影消失。
- **chunk 级续跑修正**：Python 版的缺陷是"chunk_id 位置复用但内容
  已变"时旧 facet 行滞留（pending 只数行数）。本轨判定态按内容编址
  ——pending = `chunk_facet` 在该 chunk 当前 `sha` 下不足 34 行；
  补判时先删该 chunk_id 全部旧 sha 行再写新行。未变 chunk 的行
  保留（重切不动其 sha），token 只花在真变更上。
- facet 并发：tokio + Semaphore 扇出 Jev 调用，结果经 mpsc 回单
  写者任务落库——等价 Python 版"worker 只 HTTP、写库单线程"。
- usage/failures/log.md 台账保留；build 结束打印 spike report
  （coverage@0.7 / 签名数 / 成本汇总），格式沿用。

## MCP 接口面

### tools（11 个）

输出形状 = 现 op JSON 原样（structuredContent + 同形 text 镜像）。
取证类工具（wiki_\*、rg、read）输出首行印 eid 戳
`[eN <op> docs=<id,…|->]`——eid 登记从结构化结果取 doc_ids，
不用正则回刮。

| tool | 参数 | 语义 | 模型成本 |
|---|---|---|---|
| `wiki_route` | question, theta=0.5, limit=50 | expected-answer 六轴判定 → 段级内积+idf 候选（doc_id/offset/len/head/rank） | 1 Jev 调/题 |
| `wiki_facet` | axis_label, theta=0.5, limit=50 | 标签 posting list，段级条目 | 0 |
| `wiki_page` | page_id | f:/x:/d: 页 | 0 |
| `wiki_links` | page_id, dir=both | has_facet/facet_of 双向边 | 0 |
| `wiki_doc` | doc_id | 源记录+分面档案+分块清单 | 0 |
| `wiki_index` | — | index.md | 0 |
| `rg` | pattern, doc_ids? | 逐行正则扫；hits 受 64KB byte_budget 截断、per_doc 计数完整 | 0 |
| `read` | doc_id, offset=0, limit=4000 | 字符窗口（limit=0 → auto≤16000）；唯一证据源 | 0 |
| `ledger` | — | 台账条目+已登记 notes | 0 |
| `note` | eid, quote, supports | 逐字引文登记（§会话态台账校验） | 0 |
| `answer` | conclusion, claims[] | 交付校验闸：每 claim 挂 note_ids 或内联 evidence{eid,quote} | 0 |

**错误规约**：参数错/未命中/工具语义失败 → 正常返回
`{"error": "..."}`（模型可自纠，与现 op 一致）；server 内部故障 →
`isError=true`。

**凭据必备**：`TYPESAFE_API_KEY` 是启动前提——route 是首选入口，
缺了它 server 只剩兜底通道。`serve` 启动即校验、`build` 进入
facet 阶段前校验；缺失 → 非零退出 + 指向 `.env`/`JEVWIKI_ENV`
的报错，不设降级运行面。

**stale 标记**：serve 启动重算 tree fp（mtime+size 短路未变文件，
仅对变更文件重哈希）比对 `kv.corpus_fp`；不一致
则置 stale，所有工具输出带 `"stale": true` 顶层字段，stderr 打一行
提示重跑 build。不自动重编。

### prompts / resources

- MCP prompt `navigator`：返回 `prompts/wiki-nav.md` system 节
  （分面分工 + 证据纪律 + 信任编译结构），answer 语义按本轨调整
  ——让挂载方一键取用导航纪律，而非各 host 自抄。
- resources（可选 v1）：`jevwiki://index`、`jevwiki://log` 只读暴露
  index.md/log.md。

steer/closeout 是 harness 轮次机制，不进 server——挂载方的编排
自行承担。

## 会话态台账

```
Session { ledger: Vec<Entry>, notes: Vec<Note> }
Entry { eid, op, args, doc_ids, content }   -- content=完整输出，逐字校验基底
Note  { nid, eid, quote, supports, doc_ids }
```

- 取证类工具调用后自动登记 Entry，eid 顺序整数（`e1`,`e2`,…）。
- `note(eid, quote, supports)`：quote ≥20 字符且为 eid 条目
  content 的**空白折叠逐字子串**，否则结构化 error——机械挡住
  记忆冒充证据。eid 解析失败时允许按 doc_id+quote 唯一反查
  （沿用 harness 语义），歧义报候选清单。
- `answer(conclusion, claims)`：每 claim 须挂已登记 note_ids 或
  内联 `evidence[{eid,quote}]`（走同一逐字校验，通过即补登记）；
  全过则返回 ok+渲染文本。**answer 是校验闸不是交付通道**——
  面向用户的交付由 agent 自身输出完成；盲区结论零 claim 合法。
- `ledger()` 返回近 30 条 Entry 摘要 + 全部 notes（沿用
  `_do_ledger` 渲染格式）。
- 台账是工作记忆：进程退出即弃，不落库；stdio 单连接单 Session，
  未来 streamable-HTTP 传输落地时按 session id 分键。

## 模块分解

```
src/
  main.rs      clap 子命令 → compiler / mcp / navigate
  store.rs     DDL + 查询（sqlite seam，测试面）
  chunker.rs   段落/符号切分（纯函数，确定性）
  facets.rs    六轴闭集 + doc/query 双侧 noul 模板（spec 锁定常量）
  jev.rs       Jev HTTP 客户端（UA/退避/硬墙）
  compiler.rs  ingest→chunk→facet→pages→index 编排
  navigate.rs  8 个检索 op → serde_json::Value
  session.rs   台账/notes/answer 校验
  mcp.rs       rmcp adapter：tools/list·call + prompts + resources
tests/anchors.rs
```

深度取向：`navigate`/`session` 是厚实现薄接口——`mcp` 只做
JSON-RPC ↔ 函数调用翻译，换 SDK 或加传输层不动语义；`store` 是
唯一 sqlite 接触面，op 测试直接打 `navigate` 不绕协议层。

## 锚点

母规范四锚点原样移植（同 fixture 同数字，`tests/anchors.rs`）：
title_of、has_facet 边派生、θ 签名、chunk 连续覆盖/块界。
新增：

**Input:** tree `docs/adr/0001.md`、`docs/README.txt`、
`docs/.jevwiki/wiki.sqlite`。
**Expected:** doc_id 恰为 `adr/0001`、`README`；`.jevwiki` 不被
收编；chunk_id = `c:adr/0001:0`…
**Enforced by:** `anchors.rs::test_doc_id_tree`

**Input:** 文档 body 在 chunk 0 区间内改一词，chunk 1 不动；重跑
build。
**Expected:** `c:d:0` 的 chunk_facet 34 行作废重判（sha 不匹配）；
`c:d:1` 行保留零调用；删除文档后其 chunks/facets/pages 边清空。
**Enforced by:** `anchors.rs::test_incremental_sha`

**Input:** `build --chunk-max 64`。
**Expected:** 全部 span ≤64 字符、块界规则不变；`kv.chunk_max=64`
回显于 index.md；改回 2400 重 build → 全体 sha 失效重判。
**Enforced by:** `anchors.rs::test_chunk_max_param`

**Input:** ledger 条目含 `"…turn four\n  saw contact…"`；note 提交
quote `"turn four saw contact"`（空白差异）与 `<20` 字符引文。
**Expected:** 前者登记成功（空白折叠比对），后者 error；answer 的
claim 挂不存在的 note_id → error 列出缺失 id。
**Enforced by:** `anchors.rs::test_ledger_verbatim`

**Input:** MCP `tools/list`。
**Expected:** 恰为上表 11 个工具，名称/必填参数一致。
**Enforced by:** `anchors.rs::test_tool_surface`

## 挂载 worked example

```bash
jevwiki build --root ./docs          # ./docs/.jevwiki/wiki.sqlite
jevwiki serve --root ./docs          # stdio，等 MCP 客户端
```

```json
// claude_desktop_config.json / 等价 host 配置
{"mcpServers": {"jevwiki": {
  "command": "/usr/local/bin/jevwiki",
  "args": ["serve", "--root", "/path/to/repo/docs"],
  "env": {"TYPESAFE_API_KEY": "…"}}}}
```

首轮调用序列（导航纪律同 wiki-nav）：
`wiki_route(q)` → `read(doc_id, offset, len)` → `note(eN, quote, …)`
→ `answer(conclusion, claims)`；词面定名用 `rg(pattern, doc_ids)`。

## Open questions

- watch 自动重编：build 接口已幂等+增量，notify 监听是增量工程
  非结构前提，roadmap；
- streamable HTTP transport（多会话/远程挂载）：Session 已按连接
  分键预留，stdio 先行；
- harness 走 MCP client 对照跑：现 dev ops 与 wiki-explore.py 输出
  同形，harness 零改可跑；MCP 路径评测另立；
- route 措辞鲁棒性、e: 实体层：原样继承母规范 open questions；
- CJK 大语料下 rg 全库扫的单线程耗时：docs 树规模远小于 10 万篇
  语料，暂不计；若成为问题，tantivy 是已否过的方案，不再复活。
