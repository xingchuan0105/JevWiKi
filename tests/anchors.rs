//! Anchors — the four inherited from tests/test_anchors.py plus the
//! MCP-track deltas (tree doc_id, sha-invalidation, chunk_max param,
//! ledger verbatim, tool surface). Spec: docs/jevwiki-mcp.md §锚点.
use jevwiki::chunker::{self, chunk_body, title_of};
use jevwiki::compiler::{self, BuildOpts, Stage};
use jevwiki::facets::{self, Taxonomy};
use jevwiki::jev::MockJev;
use jevwiki::session::Session;
use jevwiki::store;
use rusqlite::{Connection, OptionalExtension};
use serde_json::json;
use std::sync::Arc;

const BODY_A: &str = "---\ntitle: Oliver Mtukudzi\ndate: 2018-01-24\nauthor: Reuters\n---\n\
     name: Oliver Mtukudzi\nbirth_place: Harare\n\n\
     Oliver Mtukudzi was a Zimbabwean musician.\n\n\
     He died in 2018 after his final concert in Harare.\n\n\
     Category: Zimbabwean musicians\n";
const BODY_B: &str = "---\ntitle: 2020 Portuguese Grand Prix\ndate: 2020-10-25\n---\n\
     The race was held at Portimão.\n\n\
     | Pos | Driver | Time/Retired |\n| 1 | Lewis Hamilton | 1:29:56 |\n";
const BODY_C: &str = "Fans still talk about Oliver Mtukudzi and his Tuku Music \
     on forums with no structure at all.\n";

#[test]
fn test_wiki_title_of() {
    assert_eq!(title_of(BODY_A), "Oliver Mtukudzi");
    assert_eq!(title_of(BODY_B), "2020 Portuguese Grand Prix");
    assert!(title_of(BODY_C).starts_with("Fans"));
}

fn tmpdir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// docs + facet_labels + doc_facet fixture identical to test_anchors.py
/// test_wiki_facet_edges, then compiler::pages() renders edges/pages.
fn seed_facets(con: &Connection) {
    for (doc_id, body) in [("A", BODY_A), ("B", BODY_B), ("C", BODY_C)] {
        con.execute(
            "INSERT INTO docs VALUES(?,?,?)",
            rusqlite::params![doc_id, title_of(body),
                chunker::char_window(body, 0, facets::LEDE_FACET)],
        )
        .unwrap();
    }
    for (ax, lab, desc) in Taxonomy::default().labels() {
        con.execute("INSERT OR IGNORE INTO facet_labels VALUES(?,?,?)",
                    [ax, lab, desc])
            .unwrap();
    }
    for (doc, hits) in [
        ("A", vec![("subject:person", 0.9), ("domain:arts", 0.8),
                   ("form:reference", 0.7), ("time:lifespan", 0.6)]),
        ("B", vec![("subject:event", 0.98), ("domain:sports", 0.99),
                   ("form:reference", 0.9), ("time:point", 0.8),
                   ("relation:contest", 0.7)]),
        ("C", vec![("subject:person", 0.6), ("domain:arts", 0.75),
                   ("form:commentary", 0.8)]),
    ] {
        for (k, p) in hits {
            let (ax, lab) = k.split_once(':').unwrap();
            con.execute("INSERT INTO doc_facet VALUES(?,?,?,?)",
                        rusqlite::params![doc, ax, lab, p])
                .unwrap();
        }
    }
}

#[test]
fn test_wiki_facet_edges() {
    let td = tmpdir();
    let con = store::open_store(&td.path().join("w.sqlite")).unwrap();
    seed_facets(&con);
    compiler::pages(&con).unwrap();
    // shared facet -> A and C both edge into f:subject:person
    let a_c: std::collections::HashSet<String> = con
        .prepare("SELECT src FROM links WHERE dst='f:subject:person' \
                  AND edge_kind='has_facet'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(a_c, ["d:A", "d:C"].into_iter().map(String::from).collect());
    // axis page exists; each subject label links facet_of -> x:subject
    let n: i64 = con
        .query_row(
            "SELECT COUNT(*) FROM links WHERE edge_kind='facet_of' \
             AND dst='x:subject'",
            [], |r| r.get(0))
        .unwrap();
    assert_eq!(n as usize, Taxonomy::default().labels_of("subject").count());
    assert!(con
        .query_row("SELECT 1 FROM pages WHERE page_id='f:domain:sports'",
                   [], |_| Ok(()))
        .optional()
        .unwrap()
        .is_some());
    let n: i64 = con
        .query_row("SELECT COUNT(*) FROM doc_pages", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 3);
}

#[test]
fn test_wiki_facet_threshold() {
    let probs = [
        ("subject:person", 0.9), ("subject:event", 0.61),
        ("subject:work", 0.2), ("domain:arts", 0.8), ("domain:media", 0.3),
    ]
    .into_iter()
    .map(|(k, p)| (k.to_string(), p))
    .collect();
    let tax = Taxonomy::default();
    let sig = tax.facet_signature(&probs, 0.5);
    let d: std::collections::HashMap<_, _> = sig.into_iter().collect();
    assert_eq!(d["subject"], vec!["event", "person"]);
    assert_eq!(d["domain"], vec!["arts"]);
    assert!(d["time"].is_empty()); // absent axis legal
    assert_eq!(d.len(), 6);
    let sig7: std::collections::HashMap<_, _> =
        tax.facet_signature(&probs, 0.7).into_iter().collect();
    assert_eq!(sig7["subject"], vec!["person"]);
}

#[test]
fn test_wiki_chunk_spans() {
    for body in [BODY_A, BODY_B, BODY_C] {
        let spans = chunk_body(body, facets::CHUNK_MAX);
        assert!(!spans.is_empty());
        let cs: Vec<char> = body.chars().collect();
        let mut pos = 0usize;
        for (off, ln) in &spans {
            assert!(*ln <= facets::CHUNK_MAX);
            assert!(!cs[*off..*off + ln].iter().collect::<String>().trim().is_empty());
            // inter-chunk gap is whitespace only
            assert!(cs[pos..*off].iter().all(|c| chunker::py_space(*c)));
            pos = off + ln;
        }
        assert!(cs[pos..].iter().all(|c| chunker::py_space(*c)));
    }
    // oversize paragraph (no blank line) split at sentence marks
    let big: String = ("段".repeat(300) + "。").repeat(20);
    let cs: Vec<char> = big.chars().collect();
    let spans = chunk_body(&big, facets::CHUNK_MAX);
    assert!(spans.len() > 1);
    for (off, ln) in &spans[..spans.len() - 1] {
        assert_eq!(cs[off + ln - 1], '。');
    }
    // table-like block: newline boundary preferred over hard split
    let tbl: String = (0..200)
        .map(|i| format!("| row {i:03} | value |"))
        .collect::<Vec<_>>()
        .join("\n");
    let cs: Vec<char> = tbl.chars().collect();
    let spans = chunk_body(&tbl, facets::CHUNK_MAX);
    assert!(spans.len() > 1);
    for (off, ln) in &spans[..spans.len() - 1] {
        assert_eq!(cs[off + ln - 1], '\n');
    }
}

// ---------- MCP-track deltas ----------

#[tokio::test]
async fn test_doc_id_tree() {
    let td = tmpdir();
    let root = td.path().join("docs");
    std::fs::create_dir_all(root.join("adr")).unwrap();
    std::fs::write(root.join("adr/0001.md"), BODY_A).unwrap();
    std::fs::write(root.join("README.txt"), BODY_C).unwrap();
    std::fs::create_dir_all(root.join(".jevwiki")).unwrap();
    std::fs::write(root.join(".jevwiki/wiki.sqlite"), "not a db").unwrap();
    let opts = BuildOpts {
        root: root.clone(),
        db: td.path().join("store.sqlite"),
        workers: 1,
        through: Stage::Chunk,
        chunk_max: facets::CHUNK_MAX,
        taxonomy: Taxonomy::default(),
    };
    compiler::build(&opts, &MockJev(Arc::new(|_| 0.9)))
        .await
        .unwrap();
    let con = store::open_store_ro(&opts.db).unwrap();
    let mut ids: Vec<String> = con
        .prepare("SELECT doc_id FROM documents ORDER BY doc_id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    ids.sort();
    assert_eq!(ids, vec!["README", "adr/0001"]);
    let cid: String = con
        .query_row(
            "SELECT chunk_id FROM chunks WHERE doc_id='adr/0001' ORDER BY seq LIMIT 1",
            [], |r| r.get(0))
        .unwrap();
    assert!(cid.starts_with("c:adr/0001:"));
}

#[tokio::test]
async fn test_incremental_sha() {
    let td = tmpdir();
    let root = td.path().join("docs");
    std::fs::create_dir_all(&root).unwrap();
    // two chunks: para1 500ch + para2 2250ch — merged would exceed 2400
    let body = format!("{}\n\n{}", "首段内容。".repeat(100), "次段不同。".repeat(450));
    std::fs::write(root.join("d.md"), &body).unwrap();
    let db = td.path().join("s.sqlite");
    let opts = |cm| BuildOpts {
        root: root.clone(),
        db: db.clone(),
        workers: 4,
        through: Stage::Facet,
        chunk_max: cm,
        taxonomy: Taxonomy::default(),
    };
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    // MockJev: p=0.9 on subject:person, 0.1 elsewhere; counts calls
    let mk = || {
        let c = calls.clone();
        MockJev(Arc::new(move |k: &str| {
            c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if k == "subject:person" { 0.9 } else { 0.1 }
        }) as Arc<dyn Fn(&str) -> f64 + Send + Sync>)
    };
    compiler::build(&opts(facets::CHUNK_MAX), &mk()).await.unwrap();
    let calls_first = calls.load(std::sync::atomic::Ordering::SeqCst);
    let con = store::open_store(&db).unwrap();
    let n_chunks: i64 = con
        .query_row("SELECT COUNT(*) FROM chunks WHERE doc_id='d'", [], |r| r.get(0))
        .unwrap();
    assert!(n_chunks >= 2, "want >=2 chunks, got {n_chunks}");
    let pending_sql = "SELECT COUNT(*) FROM chunks c WHERE \
        (SELECT COUNT(*) FROM chunk_facet f \
         WHERE f.chunk_id=c.chunk_id AND f.sha=c.sha) < 34";
    let pending: i64 = con.query_row(pending_sql, [], |r| r.get(0)).unwrap();
    assert_eq!(pending, 0, "all chunks judged under current sha");

    // edit inside chunk 0 only → that chunk re-judged, others stand
    let body2 = body.replacen("首", "改", 1);
    std::fs::write(root.join("d.md"), &body2).unwrap();
    let c0_sha_before: String = con
        .query_row("SELECT sha FROM chunks WHERE chunk_id='c:d:0'", [], |r| r.get(0))
        .unwrap();
    compiler::build(&opts(facets::CHUNK_MAX), &mk()).await.unwrap();
    let c0_sha_after: String = con
        .query_row("SELECT sha FROM chunks WHERE chunk_id='c:d:0'", [], |r| r.get(0))
        .unwrap();
    assert_ne!(c0_sha_before, c0_sha_after);
    let stale_pending: i64 = con.query_row(pending_sql, [], |r| r.get(0)).unwrap();
    assert_eq!(stale_pending, 0);
    // exactly one chunk re-judged: the edited c:d:0; c:d:1 kept its rows
    // (mock closure fires once per label → 1 call = 34 probes)
    let calls_second =
        calls.load(std::sync::atomic::Ordering::SeqCst) - calls_first;
    assert_eq!(calls_second, 34, "only the edited chunk re-judges");
    let c1_rows: i64 = con
        .query_row("SELECT COUNT(*) FROM chunk_facet WHERE chunk_id='c:d:1'",
                   [], |r| r.get(0))
        .unwrap();
    assert_eq!(c1_rows, 34);

    // delete the doc → cascade empties
    std::fs::remove_file(root.join("d.md")).unwrap();
    compiler::build(&opts(facets::CHUNK_MAX), &mk()).await.unwrap();
    let left: i64 = con
        .query_row("SELECT COUNT(*) FROM chunks WHERE doc_id='d'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn test_chunk_max_param() {
    let td = tmpdir();
    let root = td.path().join("docs");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("d.md"), &"段".repeat(200)).unwrap();
    let opts = BuildOpts {
        root: root.clone(),
        db: td.path().join("s.sqlite"),
        workers: 1,
        through: Stage::Chunk,
        chunk_max: 64,
        taxonomy: Taxonomy::default(),
    };
    compiler::build(&opts, &MockJev(Arc::new(|_| 0.5))).await.unwrap();
    let con = store::open_store(&opts.db).unwrap();
    let max_len: i64 = con
        .query_row("SELECT MAX(len) FROM chunks", [], |r| r.get(0))
        .unwrap();
    assert!(max_len <= 64);
    let kv: String = con
        .query_row("SELECT v FROM kv WHERE k='chunk_max'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kv, "64");
}

#[test]
fn test_ledger_verbatim() {
    let mut s = Session::default();
    let eid = s.register(
        "read",
        &json!({"doc_id": "d"}),
        vec!["d".into()],
        "…turn four\n  saw contact on lap one…".into(),
    );
    assert_eq!(eid, "e1");
    // whitespace-folded verbatim quote registers
    let ok = s.note("e1", "turn four saw contact on lap one", "c1");
    assert!(ok.starts_with("ok"), "{ok}");
    // <20 chars rejected
    assert!(s.note("e1", "too short", "c2").starts_with("error"));
    // not verbatim rejected
    assert!(s.note("e1", "words never present in the entry text", "c3").starts_with("error"));
    // unknown note_id in answer claims rejected with the missing id
    let err = s
        .answer(&json!({"conclusion": "c", "claims": [
            {"text": "x", "note_ids": ["n99"]}]}))
        .unwrap_err();
    assert!(err.contains("n99"), "{err}");
    // inline evidence validates verbatim and registers
    let ok = s
        .answer(&json!({"conclusion": "c", "claims": [
            {"text": "contact on lap one happened",
             "kind": "quoted",
             "evidence": [{"eid": "e1", "quote": "saw contact on lap one"}]}]}))
        .unwrap();
    assert!(ok.contains("contact"), "{ok}");
}

/// Taxonomy 参数化：外部体系文件驱动 noul 数与 kv 记录；
/// 换体系对既有 store 拒建（chunk_facet 行随体系语义）。
#[tokio::test]
async fn test_taxonomy_parameterized() {
    let td = tmpdir();
    let root = td.path().join("docs");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("d.md"), &"段".repeat(200)).unwrap();

    let mini_path = td.path().join("mini.json");
    std::fs::write(&mini_path, r#"{
        "name": "mini", "version": 9,
        "axes": [
            {"name": "kind", "labels": [
                {"label": "alpha", "description": "the a kind"},
                {"label": "beta", "description": "the b kind"}]},
            {"name": "scope", "labels": [
                {"label": "tiny", "description": "small scope"}]}
        ]
    }"#).unwrap();
    let mini = Taxonomy::load(&mini_path).unwrap();
    assert_eq!(mini.id(), "mini@v9");
    assert_eq!(mini.n_labels(), 3);
    assert_eq!(mini.facet_questions().len(), 3);

    // 畸形体系：重复 axis:label 对 → 拒载（防签名前缀混轴烙进 store）
    let dup_path = td.path().join("dup.json");
    std::fs::write(&dup_path, r#"{"name":"dup","version":1,"axes":[
        {"name":"a","labels":[{"label":"x","description":"d"}]},
        {"name":"a","labels":[{"label":"x","description":"d"}]}]}"#).unwrap();
    assert!(Taxonomy::load(&dup_path).is_err());

    let opts = BuildOpts {
        root: root.clone(),
        db: td.path().join("s.sqlite"),
        workers: 1,
        through: Stage::Facet,
        chunk_max: facets::CHUNK_MAX,
        taxonomy: mini,
    };
    compiler::build(&opts, &MockJev(Arc::new(|_| 0.8)))
        .await
        .unwrap();
    let con = store::open_store_ro(&opts.db).unwrap();
    let kv: String = con
        .query_row("SELECT v FROM kv WHERE k='taxonomy'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kv, "mini@v9");
    let n: i64 = con
        .query_row("SELECT COUNT(*) FROM chunk_facet", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 3); // 1 chunk × 3 labels（n_labels 取代历史硬编码 34）

    // 换体系构建同一 store → 拒（须清库重建）
    let opts2 = BuildOpts { taxonomy: Taxonomy::default(), ..opts };
    let err = compiler::build(&opts2, &MockJev(Arc::new(|_| 0.5)))
        .await
        .unwrap_err();
    assert!(err.to_string().contains("taxonomy changed"), "{err}");
}

#[test]
fn test_tool_surface() {
    let mut names = jevwiki::mcp::tool_names();
    names.sort();
    assert_eq!(
        names,
        ["answer", "ledger", "note", "read", "rg", "wiki_doc",
         "wiki_facet", "wiki_index", "wiki_links", "wiki_page",
         "wiki_route"]
    );
}
