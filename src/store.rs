//! Single-file store: documents + wiki tables in one sqlite DB
//! (spec §存储模型). The only sqlite touch surface.
use anyhow::Result;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const DDL: &str = "
CREATE TABLE IF NOT EXISTS documents(
  doc_id TEXT PRIMARY KEY, body TEXT NOT NULL, heading TEXT NOT NULL DEFAULT '',
  url TEXT NOT NULL DEFAULT '', char_len INTEGER NOT NULL,
  body_sha256 TEXT NOT NULL, mtime INTEGER NOT NULL DEFAULT 0,
  size INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS docs(
  doc_id TEXT PRIMARY KEY, title TEXT, lede TEXT);
CREATE TABLE IF NOT EXISTS facet_labels(
  axis TEXT, label TEXT, description TEXT, PRIMARY KEY(axis, label));
CREATE TABLE IF NOT EXISTS chunks(
  chunk_id TEXT PRIMARY KEY, doc_id TEXT, seq INTEGER,
  offset INTEGER, len INTEGER, head TEXT, sha TEXT);
CREATE TABLE IF NOT EXISTS chunk_facet(
  chunk_id TEXT, axis TEXT, label TEXT, p REAL, sha TEXT,
  PRIMARY KEY(chunk_id, axis, label));
CREATE TABLE IF NOT EXISTS doc_facet(
  doc_id TEXT, axis TEXT, label TEXT, p REAL,
  PRIMARY KEY(doc_id, axis, label));
CREATE TABLE IF NOT EXISTS pages(
  page_id TEXT PRIMARY KEY, kind TEXT, title TEXT, body TEXT,
  frontmatter TEXT);
CREATE TABLE IF NOT EXISTS links(
  src TEXT, dst TEXT, edge_kind TEXT, anchor TEXT, weight REAL,
  PRIMARY KEY(src, dst, edge_kind));
CREATE TABLE IF NOT EXISTS doc_pages(doc_id TEXT PRIMARY KEY, page_id TEXT);
CREATE TABLE IF NOT EXISTS usage(
  stage TEXT, unit TEXT, in_tok INTEGER, out_tok INTEGER);
CREATE TABLE IF NOT EXISTS failures(stage TEXT, unit TEXT, error TEXT);
CREATE TABLE IF NOT EXISTS kv(k TEXT PRIMARY KEY, v TEXT);
";

pub fn open_store(path: &Path) -> Result<Connection> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let con = Connection::open(path)?;
    con.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")?;
    con.execute_batch(DDL)?;
    Ok(con)
}

pub fn open_store_ro(path: &Path) -> Result<Connection> {
    if !path.exists() {
        anyhow::bail!("no wiki store at {} — run jevwiki build first", path.display());
    }
    let con = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    )?;
    Ok(con)
}

pub fn sha256_hex(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

/// A scanned document file.
pub struct DocFile {
    pub doc_id: String,
    pub path: PathBuf,
    pub body: String,
    pub sha256: String,
    pub mtime: i64,
    pub size: i64,
}

/// Recursive walk of docs_root: .md/.markdown/.txt, dotfiles and
/// dotdirs skipped (store dir `.jevwiki` exempted by the dot rule),
/// symlinks not followed. doc_id = relative path minus extension,
/// '/'-separated.
pub fn scan_tree(root: &Path) -> Result<Vec<DocFile>> {
    let mut out = Vec::new();
    walk(root, root, &mut out)?;
    out.sort_by(|a, b| a.doc_id.cmp(&b.doc_id));
    Ok(out)
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<DocFile>) -> Result<()> {
    for ent in std::fs::read_dir(dir)? {
        let ent = ent?;
        let name = ent.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let ft = ent.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let path = ent.path();
        if ft.is_dir() {
            walk(root, &path, out)?;
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "md" | "markdown" | "txt") {
            continue;
        }
        let rel = path.strip_prefix(root).unwrap_or(&path);
        let doc_id = rel
            .with_extension("")
            .to_string_lossy()
            .replace('\\', "/");
        let meta = ent.metadata()?;
        let body = std::fs::read_to_string(&path)?;
        out.push(DocFile {
            doc_id,
            path,
            sha256: sha256_hex(&body),
            mtime: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
            size: meta.len() as i64,
            body,
        });
    }
    Ok(())
}

/// corpus_fp = sha256 over sorted `doc_id:body_sha256` lines — rename
/// of a same-length file still moves the fingerprint.
pub fn corpus_fp(con: &Connection) -> Result<String> {
    let mut rows: Vec<String> = con
        .prepare("SELECT doc_id, body_sha256 FROM documents ORDER BY doc_id")?
        .query_map([], |r| Ok(format!("{}:{}", r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<Result<_, _>>()?;
    rows.sort();
    Ok(sha256_hex(&rows.join("\n")))
}

/// Cheap tree fingerprint for serve-side staleness: mtime+size
/// short-circuit unchanged files, rehash only the changed ones.
pub fn tree_fp(root: &Path, con: &Connection) -> Result<String> {
    let stored: std::collections::HashMap<String, (String, i64, i64)> = {
        let mut m = std::collections::HashMap::new();
        let mut q = con.prepare("SELECT doc_id, body_sha256, mtime, size FROM documents")?;
        for r in q.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, (r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)))
        })? {
            let (k, v) = r?;
            m.insert(k, v);
        }
        m
    };
    let mut lines = Vec::new();
    // reuse scan_tree's filtering but hash lazily
    fn walk_lazy(
        root: &Path,
        dir: &Path,
        stored: &std::collections::HashMap<String, (String, i64, i64)>,
        lines: &mut Vec<String>,
    ) -> Result<()> {
        for ent in std::fs::read_dir(dir)? {
            let ent = ent?;
            let name = ent.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || ent.file_type()?.is_symlink() {
                continue;
            }
            let path = ent.path();
            if ent.file_type()?.is_dir() {
                walk_lazy(root, &path, stored, lines)?;
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if !matches!(ext.as_str(), "md" | "markdown" | "txt") {
                continue;
            }
            let doc_id = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .with_extension("")
                .to_string_lossy()
                .replace('\\', "/");
            let meta = ent.metadata()?;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let size = meta.len() as i64;
            let sha = match stored.get(&doc_id) {
                Some((s, m, z)) if *m == mtime && *z == size => s.clone(),
                _ => sha256_hex(&std::fs::read_to_string(&path)?),
            };
            lines.push(format!("{doc_id}:{sha}"));
        }
        Ok(())
    }
    walk_lazy(root, root, &stored, &mut lines)?;
    lines.sort();
    Ok(sha256_hex(&lines.join("\n")))
}
