# JevWiKi

**Compile a folder of documents into a wiki that agents can navigate —
judgment-tagged, evidence-first, served over MCP.**

[中文文档](README.zh-CN.md)

JevWiKi turns a directory tree of Markdown or text files into a local knowledge
base for AI agents. Each passage is tagged by **Jev**, a judgment model from
TypeSafe, across six axes and 34 closed labels — no embeddings, no vector
database. Every answer must cite verbatim quotes from the corpus. One Rust
binary, one SQLite file.

## Features

- **Facet tags instead of embeddings.** Documents split into passages (≤2400
  characters, configurable); Jev scores each passage on a fixed label scheme.
  Questions are scored on the same axes and matched by soft inner product.
- **Evidence, not vibes.** Retrieval returns segment coordinates
  `(doc_id, offset, len)`; answers are validated against verbatim quotes held
  in a session ledger. Claims without a quote do not pass the gate.
- **MCP server.** `jevwiki serve` speaks stdio MCP and exposes 11 tools,
  a navigation prompt, and index/log resources. Mount it in pi, Claude
  Desktop, or any MCP host.
- **Incremental builds.** Content hashes decide what to re-tag; unchanged
  passages cost nothing.
- **Local first.** One SQLite store under `<corpus>/.jevwiki/`; the only
  network call is the Jev judgment API.

## One-prompt install

Paste this into your coding agent (pi, Claude Code, Devin, …) and it will
set JevWiKi up for you:

```text
Install the JevWiKi MCP server for me:

1. Clone https://github.com/xingchuan0105/JevWiKi and run `cargo build --release`
   inside the repo.
2. Ask me for my TypeSafe API key and write it to `.env` in the repo root
   as `TYPESAFE_API_KEY=...`.
3. Ask me which directory holds my documents, then compile the wiki with
   `./target/release/jevwiki build --root <docs>`.
4. Register the server in your MCP configuration and reload:
   command  <repo>/target/release/jevwiki
   args     serve --root <docs> --db <docs>/.jevwiki/wiki.sqlite
   env      JEVWIKI_ENV=<repo>/.env
5. Confirm the `wiki_route` tool shows up, then show me the 11-tool list.
```

## Quickstart

### 1. Get a Jev key

JevWiKi needs `TYPESAFE_API_KEY` for tagging and routing. Request API access
from TypeSafe at [typesafe.ai](https://typesafe.ai), then write the key into a
`.env` file:

```bash
echo 'TYPESAFE_API_KEY=sk-…' > .env        # jevwiki reads <root>/.env,
                                         # JEVWIKI_ENV, or ./.env
```

Without this key `serve` refuses to start and `build` stops before the
tagging stage — the product does not run in a degraded mode.

### 2. Build

```bash
cargo build --release

./target/release/jevwiki build --root /path/to/docs
```

This scans `**/*.{md,markdown,txt}` under `docs/`, writes
`docs/.jevwiki/wiki.sqlite`, and renders `index.md`/`log.md` beside it.
Re-running `build` re-tags only passages whose content changed.

Useful flags: `--through ingest|chunk|facet|pages|index` to stop a stage
early (stages before `facet` need no key), `--chunk-max N` to change the
passage size, `--workers N` for parallel tagging, `--db PATH` to place the
store elsewhere (`JEVWIKI_DB` also works).

### 3. Serve over MCP

```bash
./target/release/jevwiki serve --root /path/to/docs
```

Register it in your MCP client. Example `mcp.json` (pi, Claude Desktop and
compatible hosts share this shape):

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

A companion skill that teaches agents the query-decomposition discipline
lives at [`.devin/skills/jevwiki-subquery/`](.devin/skills/jevwiki-subquery/SKILL.md).

## How it works

### Compile — tag every passage

```
ingest  scan the tree; doc_id = relative path without extension
chunk   split on paragraph/sentence boundaries, ≤ --chunk-max chars (2400)
facet   one Jev call per new/changed passage → 34 label probabilities
        stored raw in chunk_facet, keyed by content hash
pages   doc_facet = per-label MAX over passages; facet/source/axis pages
        and links rendered mechanically
index   index.md + log.md for humans and agents
```

Tagging cost is fixed: one Jev request per passage, about 2.4K input tokens
each. Changing `--chunk-max` invalidates every passage hash and retags the
corpus — the build prints the chunk count so the cost is visible first.

### Navigate — judge the question on the same axes

`wiki_route` re-asks the 34 labels in *expected-answer* form ("is this label
a primary characteristic of the document that would answer the question?"),
then scores passages by `Σ qprob·chunkp·idf(label)` — a soft match, so a
borderline label disagreement does not veto a passage. Candidates carry
segment coordinates that `read` consumes directly; `rg` is the literal-scan
fallback for names and numbers the tags cannot express.

The recommended loop is `wiki_route → read → note → answer`, with
`wiki_facet`/`wiki_page`/`wiki_links`/`wiki_doc`/`wiki_index` for browsing
the compiled graph. Evidence rules: quotes must appear verbatim in `read` or
`rg` output (≥20 chars after whitespace folding); the `answer` tool validates
claims against the ledger and is a gate, not the delivery channel.

## The facet scheme

Six axes, 34 closed labels. Every axis may fire zero or more labels; there is
no forced choice.

| Axis | Question asked | Labels |
|---|---|---|
| `subject` | who/what the passage is about | person, organization, place, work, event |
| `domain` | field of discourse | politics, sports, arts, science, history, business, health, media, religion |
| `form` | genre | narrative, record, commentary, news, reference, guide |
| `time` | temporal shape | point, span, series, lifespan |
| `space` | geographic scope | local, regional, national, international, global |
| `relation` | how things relate | enumeration, comparison, lineage, transaction, contest |

Each label carries a short description and a yes/no criterion ("central to
this passage" vs "absent or incidental"), asked as a `noul` judgment. Raw
probabilities are stored unthresholded; `theta` (default 0.5) is applied at
query time.

## MCP tools

| Tool | Purpose |
|---|---|
| `wiki_route` | facet-route a question to ranked passage coordinates |
| `wiki_facet` | posting list for one `axis:label` |
| `wiki_page` | read a compiled page (`d:`/`f:`/`x:` prefixes) |
| `wiki_links` | page neighbourhood, in/out edges |
| `wiki_doc` | source record: title, lede, doc facets, chunk map |
| `wiki_index` | the compiled `index.md` |
| `rg` | literal regex scan over the corpus |
| `read` | the canonical evidence source: `(doc_id, offset, len)` → text |
| `ledger` | session evidence table |
| `note` | pin a verbatim quote to a constraint |
| `answer` | validation gate for the final answer |

## Repository layout

```
src/            Rust crate: chunker / facets / jev / store / compiler /
                navigate / session / mcp / main
prompts/        navigator system prompt (system/subquery/steer/closeout)
docs/           llm-wiki.md (semantic spec), jevwiki-mcp.md (MCP design)
tests/          anchor tests (cargo test)
.devin/skills/  jevwiki-subquery: query-decomposition skill for agents
```

## Development

```bash
cargo test                                    # 9 anchors
cargo build --release
```

`docs/llm-wiki.md` is the semantic source of truth — behavior changes land
there first. Requires Rust 1.85+ (edition 2024).

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE),
at your option.
