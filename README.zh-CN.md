# JevWiKi

**把一目录文档编译成可供 agent 导航的 wiki——判定打标、证据优先、经 MCP 提供。**

[English](README.md)

JevWiKi 将目录树里的 Markdown/文本文件编译成本地知识库，供 AI agent 检索。
每个段落由 **Jev**（TypeSafe 的判定模型）在六根轴、34 个闭集标签上打分——
不走向量，不用向量数据库。每条结论必须逐字引用语料原文。交付物是一个
Rust 二进制加一个 SQLite 文件。

## 特性

- **分面标签替代向量**。文档切成段落（≤2400 字符，可调），Jev 按固定
  标签体系逐段打分；问题在同套轴上判定后与段落做软匹配。
- **证据而非印象**。检索返回段坐标 `(doc_id, offset, len)`；答案须经
  会话台账里的逐字引文校验，无引文的断言过不了闸。
- **MCP 服务**。`jevwiki serve` 走 stdio MCP，暴露 11 个工具、导航
  prompt 与 index/log 资源。可挂载 pi、Claude Desktop 或任意 MCP host。
- **增量编译**。内容哈希决定重判范围，未变段落零开销。
- **本地优先**。store 落在 `<语料>/.jevwiki/`；唯一的网络调用是 Jev
  判定接口。

## 一句话安装

把下面这段复制给你的编码 agent（pi、Claude Code、Devin 等），它会替你
装好 JevWiKi：

```text
帮我安装 JevWiKi MCP 服务：

1. 克隆 https://github.com/xingchuan0105/JevWiKi，在仓库内执行
   `cargo build --release`。
2. 向我要 TypeSafe API key，写入仓库根的 `.env`，格式
   `TYPESAFE_API_KEY=...`。
3. 向我要文档目录，执行 `./target/release/jevwiki build --root <docs>`
   完成编译。
4. 把服务注册进你的 MCP 配置并重新加载：
   command  <repo>/target/release/jevwiki
   args     serve --root <docs> --db <docs>/.jevwiki/wiki.sqlite
   env      JEVWIKI_ENV=<repo>/.env
5. 确认工具列表里出现 `wiki_route`，把 11 个工具列给我看。
```

## 快速开始

### 1. 获取 Jev key

打标与路由需要 `TYPESAFE_API_KEY`。在 [typesafe.ai](https://typesafe.ai)
申请 API 权限，把 key 写进 `.env`：

```bash
echo 'TYPESAFE_API_KEY=sk-…' > .env        # 读取顺序：进程环境、
                                         # JEVWIKI_ENV、<root>/.env、./.env
```

缺 key 时 `serve` 拒绝启动，`build` 停在打标阶段之前——没有降级模式。

### 2. 编译

```bash
cargo build --release

./target/release/jevwiki build --root /path/to/docs
```

扫描 `docs/` 下的 `**/*.{md,markdown,txt}`，store 写入
`docs/.jevwiki/wiki.sqlite`，旁挂渲染 `index.md`/`log.md`。再次 `build`
只重判内容变化的段落。

可用参数：`--through ingest|chunk|facet|pages|index` 分阶段停止（facet
之前不需 key）；`--chunk-max N` 改段落粒度；`--workers N` 并行打标；
`--db PATH` 换 store 位置（亦支持 `JEVWIKI_DB`）。

### 3. 经 MCP 挂载

```bash
./target/release/jevwiki serve --root /path/to/docs
```

在 MCP 客户端注册。`mcp.json` 示例（pi、Claude Desktop 及兼容 host
通用此形）：

```json
{
  "mcpServers": {
    "jevwiki": {
      "command": "/abs/path/to/jevwiki",
      "args": ["serve",
               "--root", "/path/to/docs",
               "--db",   "/path/to/docs/.jevwiki/wiki.sqlite"],
      "env": { "JEVWIKI_ENV": "/abs/path/to/.env" }
    }
  }
}
```

配套 skill（教 agent 子查询拆解纪律）在
[`.devin/skills/jevwiki-subquery/`](.devin/skills/jevwiki-subquery/SKILL.md)。

## 工作原理

### 编译——逐段打标

```
ingest  扫描文档树；doc_id = 去扩展名的相对路径
chunk   按段落/句界切分，≤ --chunk-max 字符（默认 2400）
facet   每个新增/变更段落一调 Jev → 34 个标签概率原始落库，
        按内容哈希编址
pages   doc_facet = 段落标签的逐标签 MAX；facet/source/axis 页面
        与 links 机械渲染
index   生成 index.md 与 log.md
```

打标成本固定：每段一调 Jev，约 2.4K 输入 token。调整 `--chunk-max` 会使
全部段落哈希失效并重判——build 先打印段落数，成本可见。

### 导航——问题在同套轴上判定

`wiki_route` 把 34 个标签换成*应答侧*措辞重问（"该标签是否为能回答此问
的文档的主要特征"），再按 `Σ qprob·chunkp·idf(label)` 给段落打分——软匹
配，边界标签分歧不会一票否决。候选带段坐标，`read` 直接消费；`rg` 是
字面扫描兜底，承接标签表达不了的专名与数字。

推荐回路：`wiki_route → read → note → answer`；`wiki_facet`/`wiki_page`/
`wiki_links`/`wiki_doc`/`wiki_index` 用于浏览编译图。证据规则：引文须逐
字出自 `read` 或 `rg` 输出（空白折叠后 ≥20 字符）；`answer` 工具按台账
校验断言——它是校验闸，不是交付通道。

## 标签体系

六根轴、34 个闭集标签。每轴可点亮零或多个标签，不强制单选。

| 轴 | 判定内容 | 标签 |
|---|---|---|
| `subject` | 段落主体 | person, organization, place, work, event |
| `domain` | 话语领域 | politics, sports, arts, science, history, business, health, media, religion |
| `form` | 体裁 | narrative, record, commentary, news, reference, guide |
| `time` | 时间形态 | point, span, series, lifespan |
| `space` | 空间范围 | local, regional, national, international, global |
| `relation` | 关系形态 | enumeration, comparison, lineage, transaction, contest |

每个标签带一句描述与是/否判据（"该段的核心特征"对"未出现或仅捎带"），
以 `noul` 判定形式发出。原始概率不截断落库；阈值 `theta`（默认 0.5）
在查询侧生效。

## MCP 工具

| 工具 | 用途 |
|---|---|
| `wiki_route` | 分面路由：问题 → 排序后的段坐标 |
| `wiki_facet` | 单 `axis:label` 的 posting list |
| `wiki_page` | 读编译页面（`d:`/`f:`/`x:` 前缀） |
| `wiki_links` | 页面邻域，in/out 边 |
| `wiki_doc` | 源记录：标题、lede、文档分面、chunk 分布 |
| `wiki_index` | 编译产物 index.md |
| `rg` | 语料字面正则扫描 |
| `read` | 唯一证据源：`(doc_id, offset, len)` → 原文 |
| `ledger` | 会话证据台账 |
| `note` | 把逐字引文钉到约束上 |
| `answer` | 终答校验闸 |

## 仓库布局

```
src/            Rust crate：chunker / facets / jev / store / compiler /
                navigate / session / mcp / main
prompts/        导航 system prompt（system/subquery/steer/closeout 四节）
docs/           llm-wiki.md（语义规范）、jevwiki-mcp.md（MCP 设计）
tests/          锚点测试（cargo test）
.devin/skills/  jevwiki-subquery：agent 子查询拆解 skill
```

## 开发

```bash
cargo test                                    # 9 个锚点
cargo build --release
```

`docs/llm-wiki.md` 是语义 source of truth——改行为先改它。需要
Rust 1.85+（edition 2024）。

## 许可

双许可：[MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE)，任选其一。
