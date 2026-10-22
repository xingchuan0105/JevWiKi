//! Navigator ops — the 8 retrieval ops returning serde_json::Value,
//! output shape identical to scripts/wiki-explore.py.
//! Spec: docs/llm-wiki.md §运行期 ops + docs/jevwiki-mcp.md §MCP 接口面.
use crate::chunker::char_window;
use crate::facets;
use crate::jev::{Jev, noul_probs};
use anyhow::Result;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value, json};

const RG_BYTE_BUDGET: usize = 64_000;
const READ_AUTO_LIMIT: usize = 16_000;

/// serde_json pretty-print with indent=1 to match json.dumps(indent=1).
pub fn json_out(v: &Value) -> String {
    use serde::Serialize;
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    v.serialize(&mut ser).expect("json serialize");
    String::from_utf8(buf).expect("utf8")
}

fn err(s: impl Into<String>) -> Value {
    json!({"error": s.into()})
}

fn obj(pairs: Vec<(&str, Value)>) -> Value {
    Value::Object(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

pub fn op_page(con: &Connection, page_id: &str) -> Result<Value> {
    let r = con
        .query_row(
            "SELECT kind, title, body, frontmatter FROM pages WHERE page_id=?",
            [page_id],
            |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?))
            })
        .optional()?;
    let Some((kind, title, body, fm)) = r else {
        return Ok(err(format!("no page {page_id}")));
    };
    Ok(obj(vec![
        ("page_id", json!(page_id)),
        ("kind", json!(kind)),
        ("title", json!(title)),
        ("body", json!(body)),
        ("frontmatter", serde_json::from_str(&fm.unwrap_or_default())
            .unwrap_or_else(|_| json!({}))),
    ]))
}

pub fn op_links(con: &Connection, page_id: &str, dir: &str) -> Result<Value> {
    let mut out = Map::new();
    out.insert("page_id".into(), json!(page_id));
    if matches!(dir, "out" | "both") {
        let mut q = con.prepare(
            "SELECT dst, edge_kind, anchor, weight FROM links \
             WHERE src=? ORDER BY weight DESC")?;
        let rows = q.query_map([page_id], |r| {
            Ok(json!({"dst": r.get::<_,String>(0)?, "kind": r.get::<_,String>(1)?,
                      "anchor": r.get::<_,String>(2)?, "weight": r.get::<_,f64>(3)?}))
        })?.collect::<Result<Vec<_>, _>>()?;
        out.insert("out".into(), json!(rows));
    }
    if matches!(dir, "in" | "both") {
        let mut q = con.prepare(
            "SELECT src, edge_kind, anchor, weight FROM links \
             WHERE dst=? ORDER BY weight DESC")?;
        let rows = q.query_map([page_id], |r| {
            Ok(json!({"src": r.get::<_,String>(0)?, "kind": r.get::<_,String>(1)?,
                      "anchor": r.get::<_,String>(2)?, "weight": r.get::<_,f64>(3)?}))
        })?.collect::<Result<Vec<_>, _>>()?;
        out.insert("in".into(), json!(rows));
    }
    Ok(Value::Object(out))
}

pub fn op_doc(con: &Connection, doc_id: &str) -> Result<Value> {
    let r = con
        .query_row(
            "SELECT d.title, d.lede, p.page_id FROM docs d \
             LEFT JOIN doc_pages p ON p.doc_id=d.doc_id WHERE d.doc_id=?",
            [doc_id],
            |r| {
                Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<String>>(2)?))
            })
        .optional()?;
    let Some((title, lede, page)) = r else {
        return Ok(err(format!("doc {doc_id} not in wiki (not ingested?)")));
    };
    let mut q = con.prepare(
        "SELECT axis, label, p FROM doc_facet WHERE doc_id=? AND p>=0.5 \
         ORDER BY axis, p DESC")?;
    let facets_v: Vec<Value> = q.query_map([doc_id], |r| {
        Ok(json!({"axis": r.get::<_,String>(0)?, "label": r.get::<_,String>(1)?,
                  "p": r.get::<_,f64>(2)?}))
    })?.collect::<Result<_,_>>()?;
    let mut q = con.prepare(
        "SELECT chunk_id, seq, offset, len FROM chunks WHERE doc_id=? ORDER BY seq")?;
    let chunks_v: Vec<Value> = q.query_map([doc_id], |r| {
        Ok(json!({"chunk_id": r.get::<_,String>(0)?, "seq": r.get::<_,i64>(1)?,
                  "offset": r.get::<_,i64>(2)?, "len": r.get::<_,i64>(3)?}))
    })?.collect::<Result<_,_>>()?;
    Ok(obj(vec![
        ("doc_id", json!(doc_id)),
        ("source_page", page.map(Value::from).unwrap_or(Value::Null)),
        ("title", title.map(Value::from).unwrap_or(Value::Null)),
        ("lede", json!(char_window(&lede.unwrap_or_default(), 0, 800))),
        ("facets", json!(facets_v)),
        ("chunks", json!(chunks_v)),
    ]))
}

pub fn op_facet(con: &Connection, axis_label: &str, theta: f64, limit: i64) -> Result<Value> {
    let (axis, label) = axis_label.split_once(':').unwrap_or((axis_label, ""));
    let mut q = con.prepare(
        "SELECT f.chunk_id, f.p, c.doc_id, c.seq, c.offset, c.len, c.head \
         FROM chunk_facet f JOIN chunks c ON c.chunk_id=f.chunk_id \
         WHERE f.axis=? AND f.label=? AND f.p>=? \
         ORDER BY f.p DESC LIMIT ?")?;
    let rows: Vec<(String, f64, String, i64, i64, i64, Option<String>)> = q
        .query_map(rusqlite::params![axis, label, theta, limit], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?,
                r.get(4)?, r.get(5)?, r.get(6)?))
        })?
        .collect::<Result<_, _>>()?;
    let total: i64 = con.query_row(
        "SELECT COUNT(*) FROM chunk_facet WHERE axis=? AND label=? AND p>=?",
        rusqlite::params![axis, label, theta], |r| r.get(0))?;
    let titles = titles_map(con)?;
    let chunks: Vec<Value> = rows
        .into_iter()
        .map(|(cid, p, d, s, o, ln, h)| {
            json!({"chunk_id": cid, "doc_id": d, "seq": s, "offset": o,
                   "len": ln, "p": p,
                   "title": titles.get(&d).cloned().unwrap_or(Value::Null),
                   "head": h})
        })
        .collect();
    Ok(obj(vec![
        ("facet", json!(axis_label)),
        ("theta", json!(theta)),
        ("n_chunks", json!(total)),
        ("chunks", json!(chunks)),
    ]))
}

fn titles_map(con: &Connection) -> Result<Map<String, Value>> {
    let mut q = con.prepare("SELECT doc_id, title FROM docs")?;
    let m: Map<String, Value> = q
        .query_map([], |r| {
            Ok((r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?.map(Value::from).unwrap_or(Value::Null)))
        })?
        .collect::<Result<_, _>>()?;
    Ok(m)
}

/// Query-side facet tagging — expected-answer wording. Async part.
/// Label scheme comes from `tax` (must equal the store's built taxonomy).
pub async fn route_query_probs(
    jev: &dyn Jev,
    question: &str,
    tax: &facets::Taxonomy,
) -> Result<std::collections::BTreeMap<String, f64>> {
    let questions = tax.route_questions();
    let state = json!({
        "question": question,
        "scheme": format!("The labels form a closed {}-axis facet scheme \
                   covering the whole corpus; judge each label \
                   independently — an axis may legitimately have \
                   no label.", tax.axes().count())
    });
    let resp = jev.call(&state, &questions).await?;
    Ok(noul_probs(&resp, &questions).into_iter().collect())
}

/// Soft match: score = Σ qprob·chunkp·idf over fired labels. Sync part.
pub fn route_score(
    con: &Connection,
    question: &str,
    qprobs: &std::collections::BTreeMap<String, f64>,
    theta: f64,
    limit: i64,
    tax: &facets::Taxonomy,
) -> Result<Value> {
    let mut cons = Map::new();
    for ax in tax.axes() {
        let hit: Vec<&str> = tax
            .labels_of(ax)
            .filter(|l| qprobs.get(&format!("{ax}:{l}")).copied().unwrap_or(0.0) >= theta)
            .collect();
        if !hit.is_empty() {
            cons.insert(ax.into(), json!(hit));
        }
    }
    let fired: Vec<&String> =
        qprobs.iter().filter(|(_, v)| **v >= theta).map(|(k, _)| k).collect();
    let mut scored: std::collections::HashMap<String, f64> = Default::default();
    if !fired.is_empty() {
        let n_chunks: i64 =
            con.query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))?;
        let mut idf: std::collections::HashMap<String, f64> = Default::default();
        {
            let mut q = con.prepare(
                "SELECT axis, label, COUNT(*) FROM chunk_facet \
                 WHERE p>=? GROUP BY axis, label")?;
            let rows = q.query_map([theta], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?))
            })?;
            for r in rows {
                let (ax, lab, n) = r?;
                idf.insert(format!("{ax}:{lab}"),
                           (n_chunks as f64 / n.max(1) as f64).ln());
            }
        }
        let ors = fired
            .iter()
            .map(|_| "(axis=? AND label=?)")
            .collect::<Vec<_>>()
            .join(" OR ");
        let sql = format!(
            "SELECT chunk_id, axis||':'||label, p FROM chunk_facet \
             WHERE p>=? AND ({ors})");
        let mut params: Vec<rusqlite::types::Value> = vec![theta.into()];
        for k in &fired {
            let (ax, lab) = k.split_once(':').unwrap();
            params.push(ax.to_string().into());
            params.push(lab.to_string().into());
        }
        let mut q = con.prepare(&sql)?;
        let rows = q.query_map(rusqlite::params_from_iter(params), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?))
        })?;
        for r in rows {
            let (cid, k, p) = r?;
            *scored.entry(cid).or_insert(0.0) +=
                qprobs.get(&k).copied().unwrap_or(0.0)
                    * p
                    * idf.get(&k).copied().unwrap_or(0.0);
        }
    }
    let mut top: Vec<(String, f64)> = scored.into_iter().collect();
    top.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let pool_size = top.len(); // full candidate pool, pre-truncation
    top.truncate(limit as usize);
    // chunk meta + titles
    let meta: std::collections::HashMap<String, (String, i64, i64, i64, Option<String>)> = {
        let mut q = con.prepare(
            "SELECT chunk_id, doc_id, seq, offset, len, head FROM chunks")?;
        q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?,
                (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
        })?
        .collect::<Result<_, _>>()?
    };
    let titles = titles_map(con)?;
    let candidates: Vec<Value> = top
        .iter()
        .enumerate()
        .filter_map(|(i, (cid, s))| {
            meta.get(cid).map(|(d, seq, o, ln, h)| {
                json!({"rank": i + 1, "chunk_id": cid,
                       "doc_id": d, "seq": seq, "offset": o, "len": ln,
                       "score": (s * 1000.0).round() / 1000.0,
                       "title": titles.get(d).cloned().unwrap_or(Value::Null),
                       "head": h})
            })
        })
        .collect();
    let qf: Map<String, Value> = qprobs
        .iter()
        .filter(|(_, v)| **v >= 0.3)
        .map(|(k, v)| (k.clone(), json!(v)))
        .collect();
    Ok(obj(vec![
        ("question", json!(question)),
        ("theta", json!(theta)),
        ("query_facets", Value::Object(qf)),
        ("constraints", Value::Object(cons)),
        ("pool_size", json!(pool_size)),
        ("candidates", json!(candidates)),
    ]))
}

/// Regex scan, per-line; per_doc counts complete even when hits elided.
/// char_offset in Unicode scalars. doc_ids empty/None = corpus-wide.
pub fn op_rg(con: &Connection, pattern: &str, doc_ids: Option<&[String]>) -> Result<Value> {
    let rx = match regex::Regex::new(pattern) {
        Ok(r) => r,
        Err(e) => return Ok(err(format!("rg: {e}"))),
    };
    let rows: Vec<(String, String)> = if let Some(ids) = doc_ids.filter(|d| !d.is_empty()) {
        let mut v = Vec::new();
        for d in ids {
            if let Some(b) = con
                .query_row("SELECT body FROM documents WHERE doc_id=?", [d],
                           |r| r.get::<_, String>(0))
                .optional()?
            {
                v.push((d.clone(), b));
            }
        }
        v
    } else {
        con.prepare("SELECT doc_id, body FROM documents")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?
    };
    let mut hits: Vec<Value> = Vec::new();
    let mut per_doc = Map::new();
    let mut elided = 0i64;
    let mut used = 0usize;
    for (did, body) in rows {
        let mut pos = 0usize; // char position
        for (i, line) in body.split('\n').enumerate() {
            if i > 0 {
                pos += 1; // the newline scalar
            }
            for m in rx.find_iter(line) {
                let cur = per_doc.get(&did).and_then(|v| v.as_i64()).unwrap_or(0) + 1;
                per_doc.insert(did.clone(), json!(cur));
                if used < RG_BYTE_BUDGET {
                    hits.push(json!({
                        "doc_id": did,
                        "char_offset": pos + line[..m.start()].chars().count(),
                        "line": line,
                    }));
                    used += line.len();
                } else {
                    elided += 1;
                }
            }
            pos += line.chars().count();
        }
    }
    Ok(obj(vec![
        ("hits", json!(hits)),
        ("per_doc", Value::Object(per_doc)),
        ("elided", json!(elided)),
    ]))
}

/// Markdown table(s) following a line containing 'classification';
/// prefer the one with a Time/Retired column. Port of corpus.py.
fn classification_table(body: &str) -> Vec<String> {
    let mut tables: Vec<Vec<String>> = Vec::new();
    let mut cur: Option<Vec<String>> = None;
    for ln in body.lines() {
        let t = ln.trim();
        if t.to_lowercase().contains("classification") {
            if let Some(c) = cur.take() {
                tables.push(c);
            }
            cur = Some(Vec::new());
            continue;
        }
        if let Some(c) = &mut cur {
            if t.starts_with('|') {
                if t.contains("---") {
                    continue;
                }
                let cells: Vec<String> = t
                    .split('|')
                    .map(|c| c.trim().to_string())
                    .filter(|c| !c.is_empty())
                    .collect();
                if !cells.is_empty() && c.len() < 15 {
                    c.push(cells.join(" | "));
                }
            } else if !t.is_empty() {
                tables.push(std::mem::take(c));
                cur = None;
            }
        }
    }
    if let Some(c) = cur {
        tables.push(c);
    }
    let tables: Vec<Vec<String>> = tables.into_iter().filter(|t| !t.is_empty()).collect();
    for tb in &tables {
        if tb.iter().any(|r| r.contains("Retired")) {
            return tb.clone();
        }
    }
    tables.into_iter().next().unwrap_or_default()
}

/// {doc_id, offset, text, table, heading, url, char_len};
/// limit=0 → auto capped at 16000 chars.
pub fn op_read(con: &Connection, doc_id: &str, offset: usize, limit: usize) -> Result<Value> {
    let r = con
        .query_row(
            "SELECT body, heading, url FROM documents WHERE doc_id=?",
            [doc_id],
            |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?))
            })
        .optional()?;
    let Some((body, heading, url)) = r else {
        return Ok(err(format!("doc {doc_id} not found")));
    };
    let char_len = body.chars().count();
    let limit = if limit == 0 {
        char_len.saturating_sub(offset.min(char_len)).min(READ_AUTO_LIMIT)
    } else {
        limit
    };
    Ok(obj(vec![
        ("doc_id", json!(doc_id)),
        ("offset", json!(offset)),
        ("text", json!(char_window(&body, offset, limit))),
        ("table", json!(classification_table(&body))),
        ("heading", json!(heading)),
        ("url", json!(url)),
        ("char_len", json!(char_len)),
    ]))
}

/// doc_ids referenced by an op result — for ledger registration.
pub fn result_doc_ids(op: &str, args_doc: Option<&str>, out: &Value) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let mut push = |d: &str| {
        let d = d.strip_prefix("d:").unwrap_or(d).to_string();
        if !d.is_empty() && !ids.contains(&d) {
            ids.push(d);
        }
    };
    if let Some(d) = args_doc {
        push(d);
    }
    // direct per-op extraction (no regex scrape):
    match op {
        "wiki_route" => {
            if let Some(cs) = out["candidates"].as_array() {
                for c in cs {
                    if let Some(d) = c["doc_id"].as_str() {
                        push(d);
                    }
                }
            }
        }
        "wiki_facet" => {
            if let Some(cs) = out["chunks"].as_array() {
                for c in cs {
                    if let Some(d) = c["doc_id"].as_str() {
                        push(d);
                    }
                }
            }
        }
        "wiki_links" => {
            for side in ["in", "out"] {
                if let Some(es) = out[side].as_array() {
                    for e in es {
                        for f in ["src", "dst"] {
                            if let Some(p) = e[f].as_str() {
                                if let Some(d) = p.strip_prefix("d:") {
                                    push(d);
                                }
                            }
                        }
                    }
                }
            }
        }
        "wiki_doc" | "read" => {
            if let Some(d) = out["doc_id"].as_str() {
                push(d);
            }
        }
        "wiki_page" => {
            if let Some(d) = out["frontmatter"]["doc_id"].as_str() {
                push(d);
            }
        }
        "rg" => {
            if let Some(m) = out["per_doc"].as_object() {
                for d in m.keys() {
                    push(d);
                }
            }
        }
        _ => {}
    }
    ids
}
