# Agent rules — jevwiki

## 规范优先

`docs/llm-wiki.md` 是本模块的 source of truth。改行为先改规范
（接口、语义、worked example、锚点），再改实现；
`tests/anchors.rs` 里的锚点数字必须与规范一致。

## 结构不变式

- 判定单元是 chunk（段落/符号切分，≤2400 字符），不是文档；
  `doc_facet` 是 chunk_facet 的 MAX 派生聚合，仅供页面展示。
- `route`/`facet` 返回段坐标（doc_id/offset/len），`read` 直接消费。
- 证据只从 `read`/`rg` 输出逐字引用（台账 quote ≥20 字符、空白折叠
  比对）；wiki 页面是导航层，不作证据。
- 无页级 FTS5、无 `wiki_search`——已删除，不要复活。
- 语料不入仓；`<root>/.jevwiki/`（wiki.sqlite、index.md、log.md）
  是派生产物，可重建。

## 运行与成本

- Rust crate。锚点：`cargo test`；发布构建：`cargo build --release`。
- Jev 调用按"每 chunk 一调"计费输入 token（固定开销 ~2.4K tok/调）
  ——改动 chunk 粒度前先看规范 §成本。
- `serve` 与 `build` 的 facet 阶段需要 `TYPESAFE_API_KEY`，无降级模式。
- golden set 题面/答案不入提示词与产品侧文件。
