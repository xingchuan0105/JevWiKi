//! Compile pipeline: tree ingest -> chunk -> facet -> pages -> index.
//! Incremental: diff on (doc_id, body_sha256); chunk rows carry
//! `sha`/`facet_sha` so only changed chunks re-judge.
//! Spec: docs/jevwiki-mcp.md §编译增量.
use crate::chunker::{char_window, chunk_body, head_of, title_of};
use crate::facets::{self, FACET_EDGE_THETA, LEDE_FACET};
use crate::jev::{Jev, noul_probs, usage_of};
use crate::store::{self, DocFile};
use anyhow::Result;
use futures::stream::{self, StreamExt};
use rusqlite::Connection;
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Ingest,
    Chunk,
    Facet,
    Pages,
    Index,
}

impl Stage {
    pub fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "ingest" => Self::Ingest,
            "chunk" => Self::Chunk,
            "facet" => Self::Facet,
            "pages" => Self::Pages,
            "index" => Self::Index,
            _ => anyhow::bail!("bad --through stage {s}"),
        })
    }
}

pub struct BuildOpts {
    pub root: PathBuf,
    pub db: PathBuf,
    pub workers: usize,
    pub through: Stage,
    pub chunk_max: usize,
    pub taxonomy: facets::Taxonomy,
}

pub fn default_db(root: &Path) -> PathBuf {
    root.join(".jevwiki").join("wiki.sqlite")
}

fn log_line(wiki_dir: &Path, msg: &str) {
    let line = format!("## [{}] {msg}", today());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(wiki_dir.join("log.md"))
    {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
    println!("[log] {msg}");
}

/// YYYY-MM-DD from system clock — civil-from-days, no chrono dep.
fn today() -> String {
    let days = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86400) as i64;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

pub async fn build(opts: &BuildOpts, jev: &dyn Jev) -> Result<()> {
    let files = store::scan_tree(&opts.root)?;
    let con = store::open_store(&opts.db)?;
    let wiki_dir = opts.db.parent().unwrap_or(Path::new(".")).to_path_buf();
    con.execute("INSERT OR REPLACE INTO kv VALUES('chunk_max',?)",
                [opts.chunk_max.to_string()])?;

    let prior: std::collections::HashMap<String, String> = con
        .prepare("SELECT doc_id, body_sha256 FROM documents")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;

    // deleted docs: full cascade, then orphan-prune chunk_facet
    let tree_ids: std::collections::HashSet<&str> =
        files.iter().map(|f| f.doc_id.as_str()).collect();
    let mut gone = 0;
    for old in prior.keys() {
        if !tree_ids.contains(old.as_str()) {
            con.execute("DELETE FROM documents WHERE doc_id=?", [old])?;
            con.execute("DELETE FROM docs WHERE doc_id=?", [old])?;
            con.execute("DELETE FROM chunks WHERE doc_id=?", [old])?;
            con.execute("DELETE FROM doc_facet WHERE doc_id=?", [old])?;
            con.execute("DELETE FROM doc_pages WHERE doc_id=?", [old])?;
            gone += 1;
        }
    }
    con.execute(
        "DELETE FROM chunk_facet WHERE chunk_id NOT IN (SELECT chunk_id FROM chunks)",
        [],
    )?;
    println!(
        "[ingest] {} files scanned, {} removed",
        files.len(),
        gone
    );
    if opts.through == Stage::Ingest {
        ingest_all(&con, &files)?;
        return Ok(());
    }

    // upsert documents + docs rows for every scanned file (cheap);
    // re-chunk only docs whose body_sha256 moved.
    ingest_all(&con, &files)?;
    let mut n_chunks = 0usize;
    for f in &files {
        if prior.get(&f.doc_id) == Some(&f.sha256) {
            continue; // unchanged: chunks + facets already stand
        }
        n_chunks += rechunk(&con, f, opts.chunk_max)?;
    }
    println!("[chunk] {n_chunks} chunks (re)cut");
    if opts.through == Stage::Chunk {
        return Ok(());
    }

    facet(&con, jev, opts.workers, &opts.taxonomy).await?;
    if opts.through == Stage::Facet {
        return Ok(());
    }
    pages(&con)?;
    if opts.through == Stage::Pages {
        return Ok(());
    }
    render_index(&con, &wiki_dir)?;
    report(&con, &opts.taxonomy)?;
    let fails: i64 =
        con.query_row("SELECT COUNT(*) FROM failures", [], |r| r.get(0))?;
    log_line(&wiki_dir, &format!("compile | {} docs, {fails} failures", files.len()));
    Ok(())
}

fn ingest_all(con: &Connection, files: &[DocFile]) -> Result<()> {
    let tx = con.unchecked_transaction()?;
    for f in files {
        tx.execute(
            "INSERT OR REPLACE INTO documents VALUES(?,?,?,?,?,?,?,?)",
            rusqlite::params![
                f.doc_id, f.body, "", "",
                f.body.chars().count() as i64, f.sha256, f.mtime, f.size],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO docs VALUES(?,?,?)",
            rusqlite::params![
                f.doc_id,
                title_of(&f.body),
                char_window(&f.body, 0, LEDE_FACET)],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Re-cut one doc's chunks; each row carries sha256 of its text.
/// Judged-state lives on chunk_facet.sha (content-addressed), so
/// re-chunking an unchanged paragraph keeps its 34 rows valid.
fn rechunk(con: &Connection, f: &DocFile, chunk_max: usize) -> Result<usize> {
    let tx = con.unchecked_transaction()?;
    tx.execute("DELETE FROM chunks WHERE doc_id=?", [&f.doc_id])?;
    let spans = chunk_body(&f.body, chunk_max);
    for (i, (off, ln)) in spans.iter().enumerate() {
        let text = char_window(&f.body, *off, *ln);
        tx.execute(
            "INSERT INTO chunks VALUES(?,?,?,?,?,?,?)",
            rusqlite::params![
                format!("c:{}:{}", f.doc_id, i),
                f.doc_id, i as i64, *off as i64, *ln as i64,
                head_of(&text, 120),
                store::sha256_hex(&text)],
        )?;
    }
    tx.commit()?;
    Ok(spans.len())
}

/// Facet noul labeling: one Jev call per pending chunk
/// (facet_sha NULL or stale). Raw distribution stored unthresholded;
/// doc_facet recomputed as MAX aggregate afterwards.
/// Label set comes from `tax` — noul count = tax.n_labels().
async fn facet(con: &Connection, jev: &dyn Jev, workers: usize, tax: &facets::Taxonomy) -> Result<()> {
    // 体系一致性守卫：facet 行随体系语义，换体系必须清库重建，
    // 不许与既有判定混存。
    let stored: Option<String> = con
        .query_row("SELECT v FROM kv WHERE k='taxonomy'", [], |r| r.get(0))
        .ok();
    match stored.as_deref() {
        Some(t) if t != tax.id() => anyhow::bail!(
            "taxonomy changed {t} → {}: chunk_facet rows are taxonomy-bound; \
             rebuild the store or pass the built taxonomy",
            tax.id()
        ),
        _ => {}
    }
    con.execute("INSERT OR REPLACE INTO kv VALUES('taxonomy',?)", [tax.id()])?;
    for (ax, lab, desc) in tax.labels() {
        con.execute(
            "INSERT OR IGNORE INTO facet_labels VALUES(?,?,?)",
            [ax, lab, desc],
        )?;
    }

    struct Pack {
        chunk_id: String,
        sha: String,
        title: String,
        text: String,
        part: String,
    }
    let n_of: std::collections::HashMap<String, i64> = con
        .prepare("SELECT doc_id, COUNT(*) FROM chunks GROUP BY doc_id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let mut packs = Vec::new();
    {
        // pending = fewer than n_labels rows under the chunk's CURRENT sha —
        // position-reused chunk_ids with moved content re-judge;
        // unchanged paragraphs keep their prior rows.
        let mut q = con.prepare(&format!(
            "SELECT c.chunk_id, c.doc_id, c.seq, c.offset, c.len, d.title, d2.body, c.sha \
             FROM chunks c JOIN docs d ON d.doc_id=c.doc_id \
             JOIN documents d2 ON d2.doc_id=c.doc_id \
             WHERE (SELECT COUNT(*) FROM chunk_facet f \
                    WHERE f.chunk_id=c.chunk_id AND f.sha=c.sha) < {}",
            tax.n_labels()
        ))?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?, r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?, r.get::<_, Option<String>>(5)?,
                r.get::<_, String>(6)?, r.get::<_, String>(7)?))
        })?;
        for r in rows {
            let (cid, doc, seq, off, ln, title, body, sha) = r?;
            packs.push(Pack {
                chunk_id: cid,
                sha,
                title: title.unwrap_or_default(),
                text: char_window(&body, off as usize, ln as usize),
                part: format!(
                    "passage {} of {} from the document",
                    seq + 1,
                    n_of.get(&doc).copied().unwrap_or(1)),
            });
        }
    }
    println!("[facet] {} chunks pending", packs.len());

    let questions = std::sync::Arc::new(tax.facet_questions());
    let mut stream = stream::iter(packs.into_iter().map(|p| {
        let questions = questions.clone();
        async move {
            let state = json!({"title": p.title, "text": p.text, "part": p.part});
            let r = jev.call(&state, &questions).await;
            (p.chunk_id, p.sha, r)
        }
    }))
    .buffer_unordered(workers.max(1));

    let mut done = 0usize;
    let mut tx = con.unchecked_transaction()?;
    while let Some((chunk_id, sha, r)) = stream.next().await {
        match r {
            Ok(resp) => {
                let (ti, to) = usage_of(&resp);
                tx.execute("INSERT INTO usage VALUES(?,?,?,?)",
                           rusqlite::params!["facet-jev", chunk_id, ti, to])?;
                // drop any stale rows under an older sha, then write the
                // full 34-row distribution tagged with the current sha
                tx.execute("DELETE FROM chunk_facet WHERE chunk_id=?", [&chunk_id])?;
                for (k, p) in noul_probs(&resp, &questions) {
                    let (ax, lab) = k.split_once(':').unwrap();
                    tx.execute(
                        "INSERT OR REPLACE INTO chunk_facet VALUES(?,?,?,?,?)",
                        rusqlite::params![chunk_id, ax, lab, p, sha],
                    )?;
                }
            }
            Err(e) => {
                tx.execute("INSERT INTO failures VALUES(?,?,?)",
                           rusqlite::params!["facet", chunk_id,
                               e.to_string().chars().take(300).collect::<String>()])?;
                eprintln!("[fail] facet {chunk_id}: {e}");
            }
        }
        done += 1;
        if done % 100 == 0 {
            tx.commit()?;
            tx = con.unchecked_transaction()?;
            println!("[facet] {done} done");
        }
    }
    tx.commit()?;

    // derived doc-level aggregate — pages/dossier display only
    con.execute(
        "DELETE FROM doc_facet WHERE doc_id IN (SELECT DISTINCT doc_id FROM chunks)",
        [],
    )?;
    con.execute(
        "INSERT INTO doc_facet \
         SELECT c.doc_id, f.axis, f.label, MAX(f.p) \
         FROM chunk_facet f JOIN chunks c ON c.chunk_id=f.chunk_id \
         GROUP BY c.doc_id, f.axis, f.label",
        [],
    )?;
    let cov: Vec<String> = {
        let mut q = con.prepare(
            "SELECT COUNT(DISTINCT doc_id) FROM doc_facet WHERE axis=? AND p>=0.7")?;
        tax.axes()
            .map(|ax| {
                let n: i64 =
                    q.query_row([ax], |r| r.get(0)).unwrap_or(0);
                format!("{ax}={n}")
            })
            .collect()
    };
    println!("[facet] axis coverage @0.7: {}", cov.join(", "));
    Ok(())
}

/// Mechanical render: d:/x:/f: pages + has_facet (θ=0.5) + facet_of.
pub fn pages(con: &Connection) -> Result<()> {
    let tx = con.unchecked_transaction()?;
    tx.execute_batch("DELETE FROM pages; DELETE FROM links; DELETE FROM doc_pages;")?;

    let put_page = |con: &Connection, pid: &str, kind: &str, title: &str,
                    body: &str, fm: serde_json::Value| -> Result<()> {
        con.execute(
            "INSERT OR REPLACE INTO pages VALUES(?,?,?,?,?)",
            rusqlite::params![pid, kind, title, body,
                              serde_json::to_string(&fm)?],
        )?;
        Ok(())
    };

    // d: source records + has_facet edges
    {
        let mut q = con.prepare("SELECT doc_id, title, lede FROM docs ORDER BY doc_id")?;
        let docs = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?))
        })?.collect::<Result<Vec<_>, _>>()?;
        for (doc_id, title, lede) in docs {
            let pid = format!("d:{doc_id}");
            let excerpt: String = lede
                .unwrap_or_default()
                .lines()
                .filter(|l| !l.trim().is_empty() && !l.starts_with("---"))
                .collect::<Vec<_>>()
                .join("\n")
                .chars()
                .take(800)
                .collect();
            put_page(
                con, &pid, "source",
                title.as_deref().unwrap_or(&format!("doc {doc_id}")),
                &format!("{excerpt}\n\n- doc_id: {doc_id}"),
                json!({"doc_id": doc_id, "title": title}),
            )?;
            con.execute("INSERT INTO doc_pages VALUES(?,?)",
                        rusqlite::params![doc_id, pid])?;
            let mut fq = con.prepare(
                "SELECT axis, label, p FROM doc_facet WHERE doc_id=? AND p>=?")?;
            let hits = fq.query_map(rusqlite::params![doc_id, FACET_EDGE_THETA], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?))
            })?.collect::<Result<Vec<_>, _>>()?;
            for (ax, lab, p) in hits {
                con.execute(
                    "INSERT OR REPLACE INTO links VALUES(?,?,?,?,?)",
                    rusqlite::params![pid, format!("f:{ax}:{lab}"),
                                      "has_facet", "", p],
                )?;
            }
        }
    }

    // n_docs_of counts at edge theta
    let n_docs_of: std::collections::HashMap<String, i64> = con
        .prepare("SELECT axis||':'||label, COUNT(*) FROM doc_facet WHERE p>=? GROUP BY axis,label")?
        .query_map([FACET_EDGE_THETA], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let titles: std::collections::HashMap<String, String> = con
        .prepare("SELECT doc_id, title FROM docs")?
        .query_map([], |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))?
        .collect::<Result<_, _>>()?;

    // f: label pages + facet_of edges
    {
        let mut q = con.prepare(
            "SELECT axis, label, description FROM facet_labels ORDER BY axis, label")?;
        let labs = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?,
                r.get::<_, String>(2)?))
        })?.collect::<Result<Vec<_>, _>>()?;
        for (ax, lab, desc) in labs {
            let fid = format!("{ax}:{lab}");
            let mut mq = con.prepare(
                "SELECT doc_id FROM doc_facet WHERE axis=? AND label=? AND p>=? \
                 ORDER BY p DESC LIMIT 12")?;
            let members: Vec<String> = mq
                .query_map(rusqlite::params![ax, lab, FACET_EDGE_THETA], |r| r.get(0))?
                .collect::<Result<_, _>>()?;
            let listed = members
                .iter()
                .map(|m| titles.get(m).filter(|t| !t.is_empty()).cloned().unwrap_or_else(|| m.clone()))
                .collect::<Vec<_>>()
                .join(", ");
            let n = n_docs_of.get(&fid).copied().unwrap_or(0);
            put_page(
                con, &format!("f:{fid}"), "facet", &fid,
                &format!("{desc}\n\n- axis: {ax}\n- members ({n}): {}",
                         if listed.is_empty() { "—".into() } else { listed }),
                json!({"axis": ax, "label": lab, "n_docs": n}),
            )?;
            con.execute("INSERT OR REPLACE INTO links VALUES(?,?,?,?,?)",
                        rusqlite::params![format!("f:{fid}"), format!("x:{ax}"),
                                          "facet_of", "", 1.0])?;
        }
    }

    // x: axis pages — 轴集取库内 facet_labels（与已建数据自洽，
    // 不经编译期常量，taxonomy 参数化后仍成立）
    let built_axes: Vec<String> = {
        let mut q = con.prepare("SELECT DISTINCT axis FROM facet_labels ORDER BY axis")?;
        q.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?
    };
    for ax in &built_axes {
        let mut q = con.prepare("SELECT label FROM facet_labels WHERE axis=? ORDER BY label")?;
        let labs: Vec<String> = q
            .query_map([ax], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let listed = labs
            .iter()
            .map(|l| format!("{l} `f:{ax}:{l}`({})", n_docs_of.get(&format!("{ax}:{l}")).copied().unwrap_or(0)))
            .collect::<Vec<_>>()
            .join(", ");
        put_page(con, &format!("x:{ax}"), "axis", ax,
                 &format!("{ax} axis — labels: {listed}"),
                 json!({"axis": ax}))?;
    }
    tx.commit()?;
    let (np, nl): (i64, i64) = con.query_row(
        "SELECT (SELECT COUNT(*) FROM pages),(SELECT COUNT(*) FROM links)",
        [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    println!("[pages] rendered: {np} pages, {nl} links");
    Ok(())
}

fn render_index(con: &Connection, wiki_dir: &Path) -> Result<()> {
    let fp = store::corpus_fp(con)?;
    let n_docs: i64 = con.query_row("SELECT COUNT(*) FROM docs", [], |r| r.get(0))?;
    let mut out = vec![format!(
        "# LLM-Wiki 索引（corpus_fp={}…，docs={n_docs}，编译 {}）\n",
        &fp[..12], today())];
    for kind in ["source", "axis", "facet"] {
        let c: i64 = con.query_row(
            "SELECT COUNT(*) FROM pages WHERE kind=?", [kind], |r| r.get(0))?;
        out.push(format!("- {kind} pages: {c}"));
    }
    let nl: i64 = con.query_row("SELECT COUNT(*) FROM links", [], |r| r.get(0))?;
    out.push(format!("- links: {nl}"));
    out.push("\n## 分面标签（按成员数，θ=0.5）".into());
    {
        let mut q = con.prepare(
            "SELECT axis, label, COUNT(*) n FROM doc_facet WHERE p>=0.5 \
             GROUP BY axis, label ORDER BY n DESC LIMIT 25")?;
        for r in q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
        })? {
            let (ax, lab, n) = r?;
            out.push(format!("- {ax}:{lab} `f:{ax}:{lab}`（{n}）"));
        }
    }
    out.push("\n## 成本（usage 台账）".into());
    {
        let mut q = con.prepare(
            "SELECT stage, COUNT(*), SUM(in_tok), SUM(out_tok) FROM usage \
             GROUP BY stage ORDER BY stage")?;
        for r in q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
        })? {
            let (s, c, ti, to) = r?;
            out.push(format!("- {s}: {c} 调，in={ti}，out={to}"));
        }
    }
    let fails: i64 = con.query_row("SELECT COUNT(*) FROM failures", [], |r| r.get(0))?;
    if fails > 0 {
        out.push(format!("- failures: {fails}（详见 log.md / failures 表）"));
    }
    let text: String = out.join("\n").chars().take(8192).collect();
    std::fs::write(wiki_dir.join("index.md"), text)?;
    con.execute("INSERT OR REPLACE INTO kv VALUES('corpus_fp',?)", [fp])?;
    Ok(())
}

fn report(con: &Connection, tax: &facets::Taxonomy) -> Result<()> {
    let (n, nc): (i64, i64) = con.query_row(
        "SELECT (SELECT COUNT(*) FROM docs),(SELECT COUNT(*) FROM chunks)",
        [], |r| Ok((r.get(0)?, r.get(1)?)))?;
    println!("\n===== spike report =====");
    println!("docs: {n}  chunks: {nc}  ({:.1}/doc)", nc as f64 / n.max(1) as f64);
    {
        let mut q = con.prepare(
            "SELECT stage, COUNT(*), SUM(in_tok), SUM(out_tok) FROM usage \
             GROUP BY stage ORDER BY stage")?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
        })?;
        for r in rows {
            let (s, c, ti, to) = r?;
            println!("  {s:15} calls={c:5} in_tok={ti:8} out_tok={to:7}  \
                      in/chunk={:.0}", ti as f64 / nc.max(1) as f64);
        }
    }
    let cov: Vec<String> = tax
        .axes()
        .map(|ax| {
            let c: i64 = con.query_row(
                "SELECT COUNT(DISTINCT doc_id) FROM doc_facet \
                 WHERE axis=? AND p>=0.7", [ax], |r| r.get(0))?;
            Ok(format!("{ax}={c}"))
        })
        .collect::<Result<_>>()?;
    println!("facet coverage @0.7: {}", cov.join(", "));
    {
        let mut q = con.prepare(
            "SELECT axis, label, COUNT(*) c FROM doc_facet WHERE p>=0.5 \
             GROUP BY axis, label ORDER BY c DESC LIMIT 15")?;
        let tops = q.query_map([], |r| {
            Ok(format!("{}:{}({})", r.get::<_, String>(0)?,
                       r.get::<_, String>(1)?, r.get::<_, i64>(2)?))
        })?.collect::<Result<Vec<_>, _>>()?;
        println!("  top labels @0.5: {}", tops.join(", "));
    }
    // distinct facet signatures @0.7
    let mut per_doc: std::collections::HashMap<String, std::collections::BTreeMap<String, f64>> =
        Default::default();
    {
        let mut q = con.prepare(
            "SELECT doc_id, axis||':'||label, p FROM doc_facet")?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?))
        })?;
        for r in rows {
            let (d, k, p) = r?;
            per_doc.entry(d).or_default().insert(k, p);
        }
    }
    let mut sigs: std::collections::HashMap<String, i64> = Default::default();
    for probs in per_doc.values() {
        *sigs.entry(format!("{:?}", tax.facet_signature(probs, 0.7)))
            .or_insert(0) += 1;
    }
    println!("facet signatures @0.7: {} distinct / {} docs; top cell={}",
             sigs.len(), per_doc.len(),
             sigs.values().max().copied().unwrap_or(0));
    {
        let mut q =
            con.prepare("SELECT edge_kind, COUNT(*) FROM links GROUP BY edge_kind")?;
        let rows = q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
        })?;
        for r in rows {
            let (k, c) = r?;
            println!("  edge {k}: {c}");
        }
    }
    println!("======================\n");
    Ok(())
}
