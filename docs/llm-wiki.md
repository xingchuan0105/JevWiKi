---
module: llm-wiki
provides: 无 embedding 的 Jev 编译 wiki：段落级六轴分面打标 + 标签页/轴页/源记录 + 双向链接 + index/log；wiki-* 检索 ops（route 直出段坐标）
depends_on: [corpus]
---

# LLM-Wiki — 无向量编译索引轨（独立轨）

桌面 agent 约束：embedding 模型的部署配置成本在商业上不成立，运行期语义由
**编译期 Jev 分面判定**承担。本轨把语料编译成"机器可导航 wiki"：
分面标签页 + 源记录页 + 双向链接——组织骨架取 Ranganathan/FAST 分面
分类谱系（每轴一个对任何文档都成立的通用问题、闭集标签、空槽合法），
不取 AtlasNav 四视图（向量签名通道）。无收割层：结构不依赖任何抽取
启发式，任何可成文的文档都可定位。

前沿对齐（调研 2026-09-22）：LLM-Wiki（2605.25480，compiled wiki+双向链接+
Error Book，超 HippoRAG2/LightRAG/GraphRAG 2–8 F1）；SearchWiki（2608.29953，
三层类型化 wiki+RL 导航策略）；WikiLoop（2607.26604，Builder↔Navigator 效用
闭环，sufficiency-before-efficiency）；microsoft/llmwiki（桌面产品形态）。
注意：上述增益均在 HotpotQA 系基准，AuthTrace 为作者自家集——幅度待复现。

## 编译管线（Builder）

```
100,195 docs (corpus.sqlite, 只读)
   │
   ▼ 导入层（纯代码，零模型）
ingest: 每篇 → docs(doc_id, title, lede≤2400)
        title 仅供显示（frontmatter `title:`，否则首行，再否则空）——
        非结构依赖
   │
   ▼ 分块层（纯代码，零模型）
chunk:  每篇 → chunks(chunk_id, doc_id, seq, offset, len, head)
        段落归并 + 符号断句，≤2400 字符/块；offset/len 是 body
        字符坐标——route 命中后 read(doc_id, offset, len) 直用
   │
   ▼ 分面层（Jev noul 直判，零聚合轮）
facet:  每 chunk 1 调 Jev（34 条 noul 打包）→ 六轴标签分布 →
        chunk_facet(chunk_id, axis, label, p) 全存不落阈；
        state 吃 {title, text=chunk 原文, part=seq/n}；
        doc_facet = chunk_facet 按 doc 取 max 的派生聚合
        （供页面/d档案展示，非独立判定）
   │
   ▼ 页面层（全机械）
pages:  轴页 x: / 标签页 f:（posting list 机械投影）/ 源记录 d:
        页间边 = has_facet（分面归属，θ=0.5 物化）+ facet_of（标签→轴）
   │
   ▼ 索引层
wiki.sqlite: pages(page_id, kind, title, body, frontmatter) 
             links(src_page, dst_page, anchor, edge_kind)
             chunks(chunk_id, doc_id, seq, offset, len, head)
             chunk_facet(chunk_id, axis, label, p)
             doc_facet(doc_id, axis, label, p)  # 派生聚合
             doc_pages(doc_id → page_id)   # 回跳原文
index.md / log.md: 人读入口 + 编译流水（Error Book 形态）
```

**穷尽语义**：分面判定天然穷尽——每篇文档必得六轴分布（全空也是
合法坐标）。与 atlas 收割的本质差异：atlas 是字段抽样画像，wiki
是全量归档结构——且本轨无任何"从文档抽字段"的前置阶段。

## 编译细则（spike 锁定）

### ingest（每篇文档，纯代码）

`docs(doc_id, title, lede)`：title 是 frontmatter `title:` 或首个
非空行（纯显示字段，抽取失败不损任何结构）；lede = body 前 2400
字符原样截取（含 frontmatter——它是合法判定信号）。无实体候选、
无年份锚、无类型猜测——收割层整体移除。

### chunk（段落/符号分块，纯代码，确定性）

判定单元是 **chunk 不是文档**——整篇打标被文档多数派稀释（一篇
长文只有 lede 可见），段级坐标让 route 直接给出 `read` 区间。
分块规则：先按空行切块，贪心归并至 ≤2400 字符；单块超限时在块内
寻界——优先最后一个换行，其次最后一个句读符号（。！？!?；;），
再否则 2400 字符硬切；每块去首尾空白。chunk_id = `c:<doc_id>:<seq>`，
确定性可重算——同一份 body 永远切出同一批 chunk_id，facet 行随
chunk_id 续跑。

### facet（六轴分面打标，Jev noul 直判，无聚合轮）

组织骨架 = **分面分类**（Ranganathan/FAST 谱系，非 AtlasNav 谱系——
后者四视图是向量签名通道，本轨取的是"每个分面一个通用问题"的轴集）。
每个 chunk 在六个轴上各自得到一组标签：轴内标签可多选（noul 逐题
独立判定），轴为空集 = 该分面不适用（合法槽位空缺，非判定失败）。

**判定语义**：每轴每标签一条 noul "is '<label>' a PRIMARY
characteristic of this passage — central, not merely mentioned"——
多标签归属语义是"各标签独立为真"，不是归一化分布（实测：碰撞文档
subject 轴 person 0.92 ∧ event 0.96 同真，choice 归一会压成 0.65/0.35）。
判定输入 = {文档 title, chunk 原文, part=seq/n}——无任何前置抽取，
任何可成文的文档都可判。

**存储**：`chunk_facet(chunk_id, axis, label, p)` 存原始概率不落阈；
`doc_facet` 是按 doc 取 `MAX(p)` 的**派生聚合**（重算于 facet 阶段
末，供 d: 档案与标签页成员列展示），不再是独立判定产物。

**分面体系（闭集，数据文件参数化）**——轴集/标签/描述来自体系文件
`data/facets/*.json`（`{name, version, axes:[{name, labels:[{label,
description}]}]}`），非编译期常量。默认 `default.json`（六轴 34 标签，
`default@v1`）随二进制内嵌；`--taxonomy <path>` / `JEVWIKI_TAXONOMY`
换外部体系（CPQ 等技术语料须换轴集）。store 的 `kv.taxonomy` 记录
构建所用 `name@version`：构建与查询须同体系，不一致即拒绝——
facet 行随体系语义，混用即脏数据；换体系须清库重建。
每 chunk noul 条数 = `taxonomy.n_labels()`，1 调打完。

默认体系 `default@v1`（六轴 34 标签，语义与历史编译期常量逐字一致）：

| axis | 通用问题 | 标签集 |
|---|---|---|
| subject | 文档中心是什么实体形态 | person · organization · place · work · event |
| domain | 属于哪个知识域 | politics · sports · arts · science · history · business · health · media · religion |
| form | 文本是什么体裁 | narrative · record · commentary · news · reference · guide |
| time | 时间结构 | point · span · series · lifespan |
| space | 地理适用范围 | local · regional · national · international · global |
| relation | 主导关系形态 | enumeration · comparison · lineage · transaction · contest |

成员资格/θ 是查询期旋钮（实测 θ 扫描：0.5→噪音签名 ~5 标签/篇、
0.7→3.5 标签/篇为合理工作点、0.95→三成文档全空——以上为文档级
打标时代的口径，chunk 粒度下绝对数会变、θ 语义不变）。**签名 =
六轴标签集全元组**（chunk 与 doc 各有一套）；格子不预物化，收窄
靠查询期轴交集（posting list ∩）。

**全量实测（100,195 篇，2026-09-23）**：θ=0.7 下不同签名 19,474 格、
平均 5.1 篇/格、88% 文档有孪生；θ=0.5 → 36,745 格，θ=0.85 → 8,090 格。
头部格：空签名 4,599（低置信/薄文档区）、form:guide 1,684、
subject:work∩domain:arts 1,253。Chao1 对 300 篇抽样估 ~1.6K 格，
低估 12 倍——长尾远比小样可见的肥，以全量值为准。

轴覆盖率 @0.7（全量）：domain 76.5%、subject 61.8%、form 61.9%、
relation 33.3%、time 20.8%、space 20.7%——与 300 篇抽样逐点重合，
稀疏轴确为真稀疏（多数文档本就无地理/时间主轴），稀疏轴即
高选择性过滤器（time:point 一上就砍掉 ~79% 语料）。

### pages（全机械写页，零模型）

| 页型 | page_id | 正文来源 | 成本 |
|---|---|---|---|
| 源记录 | `d:<doc_id>` | 标题 + lede 摘要块 + doc_id | 0 |
| 轴页 | `x:<axis>` | 机械（六轴之一：标签清单 + 各标签成员数） | 0 |
| 标签页 | `f:<axis>:<label>` | 机械 posting list（成员按 p 降序，头部列名） | 0 |

分面页全部机械生成——标签集闭集、posting list 是 `doc_facet` 的
SQL 投影，无需 LLM 命名。

### links（分面归属 = 双向链接）

`links(src, dst, edge_kind, anchor, weight)`：

| edge_kind | src→dst | 含义 |
|---|---|---|
| `has_facet` | d:→f: | 分面归属（weight=p；物化阈值 θ=0.5，全分布仍存 doc_facet） |
| `facet_of` | f:→x: | 标签所属轴 |

双向读 = links 表两向查询，不存反向冗余行。`doc_pages(doc_id→d:page)` 回跳。

### wiki.sqlite DDL 与索引

```sql
docs(doc_id PK, title, lede)                  -- 显示字段，非结构依赖
facet_labels(axis, label, description, PK(axis,label))   -- 闭集标签表
chunks(chunk_id PK, doc_id, seq, offset, len, head)  -- 字符坐标 + 首部摘要
chunk_facet(chunk_id, axis, label, p, PK(chunk_id,axis,label)) -- 段级全分布,不落阈
doc_facet(doc_id, axis, label, p, PK(doc_id,axis,label)) -- chunk_facet 的 MAX 派生
pages(page_id PK, kind, title, body, frontmatter)   -- frontmatter JSON
links(src, dst, edge_kind, anchor, weight, PK(src,dst,edge_kind))
doc_pages(doc_id PK, page_id)
usage(stage, unit, in_tok, out_tok)           -- 成本台账，spike 报告源
failures(stage, unit, error)                  -- 失败流水
kv(k PK, v)                                   -- corpus_fp 等
```

**无页级词法索引**：pages_fts/FTS5 已删——页面是编译产物而非
证据载体，词面定位由 `rg`（原文扫描）承担，语义定位由 chunk 级
route 承担；中间再叠一层页 BM25 只增加一条弱通道（E2E-149 实测
页 FTS 对 CJK 题面召回 47%，且命中也不产证据）。

### index.md / log.md

`index.md` 机械渲染（≤8KB）：语料 fp + 页/边/分面统计 + 各轴 top
标签（按成员数）+ 编译成本摘要。`log.md` = 编译流水
Error Book：`## [YYYY-MM-DD] <stage> | <摘要>`——失败的 Jev
调用、轴覆盖率异常都入流水。

### Spike 门（已全量执行，2026-09-23；文档级打标时代的记录）

当时打标单元是整篇 title+lede；段级打标为 2026-09-23 晚结构调整
（动因：E2E-149 实测页 FTS 层召回弱、且文档级坐标无法定位到段）。
全量编译结果：100,195/100,195 篇打标完成（8 篇 Cloudflare 1010
封禁——裸 Python-urllib 指纹被风控标记，加浏览器 UA 头后补判成功；
已固化进 `http_json`）。成本台账：facet-jev 100,187 调、
327M input tokens、3,266 tok/篇（≈$14，全轨唯一模型调用）。
pages 渲染 100,235 页 / 487,509 边（has_facet 487,475 + facet_of 34）。

- 分面健康度：轴覆盖率与签名分布见 §facet 全量实测——θ=0.7 确认
  为工作点（88% 孪生率、5.1 篇/格、头部格规模温和）；
- 路由全量冒烟（618 题，软匹配版）：query 点亮 {sports, event|place,
  point, record, enumeration} → 候选池 56,558 → 分面内积+idf 加权
  金标 79680 排 **#41**（纯 qp·dp 内积 #124；硬交集版曾因边际
  标签 enumeration 双端判定不一致把金标误杀出池）→ rg 在候选头部
  精确锁定。**软匹配排名 + rg 定名的分工在全量规模成立**；
- 语料画像（θ=0.5 头部标签）：arts 35K / person 31K / enumeration
  30K / commentary 30K / narrative 29K / history 25K / work 24K——
  主体为文艺娱乐+历史人物+名录型内容；
- `wiki-explore.py` 导航路径（search→page→links→doc→facet→route）
  均实测可用（search 为页 FTS，已随结构调整删除）。

## 运行期 ops（Navigator）

    wiki_page(page_id)                        # 读页（标签页/轴页/源记录）
    wiki_links(page_id, dir="both")           # 双向链接跟随
    wiki_facet(axis, label, theta=0.5)        # 标签 posting list（p≥θ，
                                              # chunk 粒度：doc+offset+len）
    wiki_route(question, theta=0.5, limit=50) # 分面路由：query 打六轴 →
                                              # chunk 级内积+idf 候选（带
                                              # doc_id/offset/len/head——
                                              # read 直用，扁平区段加深
                                              # limit 再翻）
    wiki_doc(doc_id)                          # 源记录 → 原文 doc
    wiki_index()                              # index.md 导航入口
    judge(targets, questions)                 # sufficiency 判定（齐不齐）
    rg(pattern, doc_ids=None) / read(doc_id, offset, limit)
                                              # 原文兜底——rg 全库扫只回
                                              # 前 50 篇；带 doc_ids 在候选
                                              # 区内逐篇核验（标准用法）；
                                              # read 吃 route 给的段坐标
    # 以下为 eval harness 本地 op（wiki-answer-eval.py），非 wiki-explore
    ledger()                                  # 证据台账（自动登记+出处戳）
    note(eid, quote, supports)                # 逐字引文登记（机械校验）
    answer(conclusion, claims)                # claims 挂 note_ids 或内联
                                              # evidence{eid,quote}

**分面路由**（AtlasNav 路由器的符号化对应物）：query 走与编译期同构的
六轴 noul 判定（1 调/题，~1K tokens ≈ $0.00004），但措辞为
**expected-answer**——判的是"能回答此问题的文档长什么样"，不是
"这段文字关于什么"（618 题问"哪场大奖赛"，query 的 form 轴应点亮
record/reference 而非 news）。路由规则：**软匹配非硬交集**——
score(chunk) = Σ qprob·chunkp·idf（34 维分面向量内积，按标签稀有度
idf 加权，idf 分母为 chunk 总数）；硬交集被否（实测：编译侧与查询侧
对边际标签判定不可能逐点一致，每多一条硬约束多一个误杀面）。约束集
仅用于展示与候选池定义（≥1 个 θ 命中标签）；候选按段返回
（chunk_id/doc_id/offset/len/head），read 直接落到段上，候选内
再由 rg 命中强度做名称级锁定。

**协议条款**：sufficiency-before-efficiency——召回相不施加成本压力，
证据集齐后才谈效率（WikiLoop 奖励设计的同形条款）。对偶条款：
**信任编译结构**——标签体系是语料的穷尽坐标系（轴可空缺即合法），
交集候选即完整答案域；证据置信度足够时直接作答，不回头对全语料
做过度核查。

## Navigator 评测（wiki-answer-eval，618 题 × 20 轮）

harness：`scripts/wiki-answer-eval.py`（判题机底座 `scripts/evalbase.py`）+
`prompts/wiki-nav.md`。核心机制是**证据台账**：每次检索/read 自动
登记 `{eid, 轮次, 指令, 参数, doc_id, 原文}`，eid 盖在每条工具输出
首行；`note(eid, quote, supports)` 登记证据——quote 必须是该条目
原文的逐字片段（空白折叠比对），机械挡住记忆冒充证据；
`answer(conclusion, claims)` 每条 claim 挂 note_ids 或内联
evidence{eid,quote}，谱系取 verified-quote grounding（Menick et al.
2022）与 attributed QA——**证据统一存放、原语调取、出处机械可验**。

| 配置 | 结果 | 轨迹要点 |
|---|---|---|
| mimo-v2.6-pro 无 thinking | INCORRECT ×2 | 一轮记忆冒充证据答 Hungarian GP（Tur1 充 Turn4、Latifi 硬伤自知仍交）；一轮 wiki_search 空转 8 轮未 read |
| mimo-v2.6-pro + thinking | **PASS**（r10 交卷，41 调用，918s，22 notes 全过校验） | route→read 金标→scoped rg 验字面缺席→语义桥接取 88958 的 Turn 4 逐字→claims 分层交付 |
| deepseek-v4.1-flash max thinking | 空卷 ×3 | 穷举式探索（50+ 调用、多 route/facet）但 deadline 先于轮次耗尽；一轮已得正确答案，末轮一条引文空白差异被校验打回，无重试余量 |

**教训分解**（每轮失败修掉一层 harness 缺陷）：

- **候选窗口深度**：分面内积排序头部扁平（#1=9.42 vs #109=8.23），
  query 措辞微差金标就掉出 top-50——route 加深 limit+标名次后
  金标可见；
- **出处纪律**：无台账时模型把记忆当证据、引文张冠李戴——逐字
  校验 + claims schema 后此类失败归零；
- **收口预算**：note→answer 是两步，closeout 只给 1 轮必然空卷——
  收口放宽到 6 轮 + answer 内联 evidence 一步交付；
- **线索改写面**：判别线索"turn four"在金标 79680 里无字面锚点
  （原文写 "on the first lap…contact"）——题面措辞是改写的，需
  语义对应物匹配，这是 BrowseComp 题的固有性质；
- **硬墙超时**：MiMo 服务端偶发挂连接（零流量 >15min）——socket
  超时对慢滴漏无效，chat 调用须套硬墙 deadline（daemon 线程 join）。

**横向结论**：同 harness 下区分度在"何时停止搜索"不在"搜多广"。
MiMo+thinking 是直取式（r10 即闭合全部约束）；DeepSeek 是穷举式，
证据质量不差但预算内走不完核验闭环。

**已知未决**：route 排序对 query 措辞敏感（同义改写摆幅
#41↔#109）——台账纪律+深窗口掩盖了它，没根除；候选评分的
鲁棒化留作后续项。

### E2E-149 移植评测（2026-09-23，产品 golden set）

**评测跑在文档级打标 + 页 FTS 的旧版编译产物上**。段级打标版
已编译（10 篇 → 73 chunks、0 失败、facet-jev 73 调/34 万 tok），
冒烟 3/3 PASS（e2e:088 由 PARTIAL 转 PASS——段级坐标帮模型
同时拿到行口径与去重口径）；段级 route 回放：此前页-FTS 失手
的 69 题中 66 题候选含金标段。全量对照重跑待做。
把同一编译管线搬到产品 full-149 评测面：语料 =
`golden_set_realistic.json` 的 10 份文档（`.txt` 抽取版，独立
data-dir `data/`，`JEVWIKI_DATA` env 选路），题集 =
149 题（`expected_answer`+`must_include`→reference；
`source_chunks` 子串反查→gold_doc_ids；`prior_turns` 并入题面）。
Navigator = mimo-v2.6-pro + thinking，8 shard 并发。

**结果：PASS 132/149（88.6%）**；纯 rag 模式 125/135（92.6%）。
单题 p50=56s / 11 调用，导航 tokens ~9.4M。

**失败分类（17 题非 PASS）**：

- **能力边界（8 题 REFUSAL_WRONG）**：纯 web/时间/天气/通用知识
  题（HTTP 状态码、复利、AI 芯片趋势、票房预测口径等）——wiki
  臂无对应通道，诚实盲区拒答被 judge 记 REFUSAL_WRONG；属题集
  覆盖差异非检索失败；
- **该拒未拒（3 题）**：e2e:042/045（INCORRECT）、e2e:112
  （PARTIAL）——should_answer=false 陷阱题，模型用记忆/部分
  证据作答（证据纪律破口，台账没挡住）；
- **空卷（2 题 INCORRECT）**：e2e:099/106 deadline 耗尽未交付
  （跨文档长核验场景收口音轨不够）；
- **其余 PARTIAL（4 题）**：e2e:088（IPD 计数缺去重口径）、
  e2e:105（cross-doc 论证)、e2e:110（自我介绍缺产品名）、
  e2e:137（预制菜规模口径偏差）。

**harness 修正（两处，均因 golden set 与 BrowseComp 语料差异暴露）**：

1. `judge_messages` 硬编码 `expected_should_answer=true`——golden
   set 的 11 道拒答陷阱题需要真旗标；`wiki-answer-eval.py` 加本地
   `_judge_messages`（fixture 带 `should_answer`），首轮误判的
   6 条 REFUSAL_WRONG 重判后归 PASS；
2. unscoped `rg` 走 `vgi grep`（tantivy-passage BM25）——该索引在
   新 data-dir 未建且其 tokenizer 对 CJK 分词无效（"云南白药"也
   0 命中），63/149 题的轨迹里都出现过该错误，模型把工具报错
   误读成"字面缺席"是 e2e:030/069 两题拒答的直接原因。已改走
   `vgi rg` 字面扫描（10 篇语料代价可忽略），两题重跑均转 PASS
   （gold_read=True）。

**对比**：产品 full-149 历史最佳 PASS 141（Wafer DeepSeek
plan+合成、qwen Worker、web 通道）。wiki 臂在只有文档侧工具的
条件下拿到 132，差值集中在能力边界题而非语料内检索。

## 独立空间（与缝合怪轨互不干扰）

| 资源 | fused 轨 | wiki 轨 |
|---|---|---|
| corpus.sqlite / tantivy-passage | 只读复用 | 只读复用 |
| atlas.sqlite / zvec-* | 只读复用 | **不依赖**（本轨去向量化） |
| 新增产物 | `.vgi/tantivy-docs/` | `.vgi/wiki/`（wiki.sqlite + index.md/log.md） |
| harness 臂 | SAC=5，改 `challenge20-answer-eval.py` | **初期独立脚本** `scripts/wiki-build.py`（编译）+ `scripts/wiki-explore.py`（导航试跑）；合入 harness 放第二阶段，避免与 fused 窗口在同一文件上冲突 |
| 提示词 | `prompts/sac-fused.md` | `prompts/wiki-nav.md`（第二阶段） |
| 依赖 | Jev（judge/route）+ 向量 API | **仅 Jev + 编译用 LLM**——无 embedding 配置 |

## 两轨共享、不得分叉的件

- `vgi` 二进制与 CLI（wiki 轨如需新子命令，加 `vgi wiki-*` 命名空间，
  不动现有命令语义）；
- `doc_id` 身份与 corpus_fp——wiki 页必须能回跳 doc_id；
- `.env` 凭据装载路径（vgi-search/src/env.rs 的既有机制）；
- harness 的事件总线/出处闸/判官——第二阶段合入时原样复用；
- Challenge-20 题集与 evidence_ids——两轨同一评测面。

## 关键设计决策（已拍板待实现）

1. **分面分类为组织骨架**：六轴通用问题（subject/domain/form/time/
   space/relation）、闭集标签、noul 逐标签多选、全分布入 `chunk_facet`
   不落阈；格子不物化，收窄 = 查询期轴交集。谱系取 Ranganathan/FAST
   分面法，不取 AtlasNav 四视图（后者是向量签名通道）；
2. **无收割层**：结构不依赖任何抽取启发式（frontmatter/大写串/
   infobox 在脏语料上失效）——分面判定只吃原文（chunk 原文 +
   文档 title），编译期零 LLM，唯一模型调用是 Jev；
3. **链接即边**：分面归属即双向链接（has_facet/facet_of），不依赖
   相似度计算；开放实体层（e: 页）如需回归，是后续增量不是结构前提；
4. **查询路由 = 同构分面判定**：query 也打六轴（expected-answer 措辞），
   Jev 单题成本 ~$0.00004，替代 AtlasNav 的自训路由器；
5. **段级坐标为判定单元**：chunk 打标（≤2400 字符段落/符号块）替代
   整篇 title+lede 打标——整篇判定被多数派稀释且只能定位到文档，
   段级坐标让 route 直出 read 区间；doc_facet 是 chunk_facet 的
   派生聚合，非独立判定；
6. **降级通道**：交集为空或 wiki 未覆盖时，rg 全语料扫描是合法兜底——
   wiki 是增益层不是唯一入口。

## Worked example — 三篇分面归属

    A: frontmatter {title: "Oliver Mtukudzi"}；音乐家生平稿
    B: frontmatter {title: "2020 Portuguese Grand Prix"}；维基赛果页
    C: 无 frontmatter；正文提及 "Oliver Mtukudzi" 的论坛帖

编译后（分面归属为假定 Jev 输出，锚点只核机械语义）：

- title_of(A) = "Oliver Mtukudzi"（frontmatter）；title_of(C) =
  首行文本（无 frontmatter 不影响分面判定）
- 假定 facet 判定（p≥0.5 命中，θ 不落库只用于物化边）：
  A→{subject:person, domain:arts, form:reference, time:lifespan}；
  B→{subject:event, domain:sports, form:reference, time:point,
     relation:contest}；
  C→{subject:person, domain:arts, form:commentary}
- 页面：x:subject…x:relation 六轴页；f:subject:person、f:domain:arts、
  f:form:reference、f:time:lifespan 等命中标签页；d:A、d:B、d:C
- 边：d:A —has_facet→ f:subject:person(p=0.9)，d:C —has_facet→
  f:subject:person(p=0.6)；f:domain:arts —facet_of→ x:domain
- `wiki_links("f:subject:person")` in 向 = {d:A, d:C}（has_facet，
  共享标签即同区）；
  `wiki_links("f:domain:arts")` in 向 = {d:A, d:C} +
  facet_of 出边至 x:domain；
  `wiki_links("d:A")` out 向 = 其全部分面标签页
- 分块演示：A 切为 chunks c:A:0（frontmatter+生平首段）、
  c:A:1（卒年+Category）——判定在段上进行；doc_facet 取
  chunk_facet 的 max 聚合，故 has_facet 边仍是文档级
- 路由演示：query"津巴布韦音乐家的生平"→ 判定得 {subject:person,
  domain:arts, time:lifespan} → chunk 级内积排序 → c:A:0 携
  {doc_id:A, offset, len} 返回 → read(A, offset, len) 直取该段

## Anchor

**Input:** 上例三篇 body。  
**Expected:** title_of 如上；f:subject:person 的 has_facet 入边恰为
{d:A, d:C}；facet_of 边数 = subject 标签数；chunk_body(A) 各块
offset/len 切片恰为 body 的连续非空覆盖、每块 ≤2400 字符、块界
落在段落/符号边界。  
**Enforced by:** `test_anchors.py::test_wiki_title_of`、
`test_wiki_facet_edges`、`test_wiki_chunk_spans`

**Input:** facet 判定 subject 轴 {person:0.9, event:0.61, work:0.2}，
domain 轴 {arts:0.8, media:0.3}，time 轴全 <0.5。  
**Expected:** θ=0.5 → subject={person,event}、domain={arts}、time=∅
（空轴合法）；签名 = 六轴集合元组；`chunk_facet` 存全部 34 行原始 p，
物化边 `has_facet` 只建 p≥0.5 的行（经 doc_facet 聚合）。  
**Enforced by:** `test_anchors.py::test_wiki_facet_threshold`

## Open questions

- ~~编译成本~~：已实测，全量 327M input tok ≈ $14，纯 Jev；
- ~~θ 工作点~~：0.7 确认（全量签名分布见 §facet）；物化边 θ=0.5；
- ~~轴有效性~~：全量确认稀疏轴为真稀疏（与抽样逐点重合）；
- ~~空签名区归因~~（已抽查，2026-09-23）：4,600 篇分解为
  ①抓取残骸/占位壳 ~1,714 篇（body<500ch,"this is a placeholder"/
  Incapsula 拦截页——正确置空）；②阈值边际 ~2,300 篇（max-p 落在
  0.5–0.7，查询期降 θ 即召回，非判定失败）；③标签集缺口——
  长文档近失标签集中在 form:guide/reference/commentary 与
  relation:enumeration，且有真文档无轴可归（Hegel's Dialectics
  max-p=0.66——domain 轴无 philosophy/humanities 标签位）；
  结论：空区主要=正确置空+θ 边际，真缺口在 domain 轴词汇；
- 开放实体层：e: 页/实体边如需回归，只能是 LLM 生成槽值（不依赖
  抽取），成本与归并规则另立项——当前无实体层是已知取舍
  （rg 兜底承担名称级定位，618 题全量验证通过）；
- ~~Navigator 协议~~（已落地，2026-09-23）：`prompts/wiki-nav.md` +
  `scripts/wiki-answer-eval.py`——证据台账/逐字引文/结构化 claims/
  steer 纠偏/closing 收口，618 题 20 轮评测见 §Navigator 评测；
- route 候选评分对 query 措辞的鲁棒性（#41↔#109 摆幅）：扁平头部
  + 措辞敏感，可考虑约束加权或多 query 变体投票；chunk 粒度下头部
  集中同文档相邻段，是否要段→doc 二次聚合再看实测；
- E2E-149 段级打标重跑：旧跑分 132/149 是文档级坐标 + 页 FTS 时代的
  数字，新编译产物上的对照值待测；
- 模型策略差异：MiMo 直取 vs DeepSeek 穷举——stop 纪律是区分度，
  多题批量评测前需确认 deadline/轮次配比；
- ~~评测桥接~~：`wiki-answer-eval.py` 已接 Challenge-20 fixture 与
  native judge（独立脚本形态，非 SAC 臂）。
