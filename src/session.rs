//! Session-scoped evidence ledger — port of wiki-answer-eval.py's
//! _do_note/_do_ledger/_do_answer. Verbatim quote checking is the
//! mechanical enforcement point for evidence discipline.
use serde_json::Value;

pub const QUOTE_MIN: usize = 20;
const LEDGER_VIEW: usize = 30;
const OUT_CAP: usize = 8000;

pub struct Entry {
    pub eid: String,
    pub op: String,
    pub args: Value,
    pub doc_ids: Vec<String>,
    pub content: String,
}

pub struct Note {
    pub nid: String,
    pub eid: String,
    pub quote: String,
    pub supports: String,
    pub doc_ids: Vec<String>,
}

#[derive(Default)]
pub struct Session {
    pub ledger: Vec<Entry>,
    pub notes: Vec<Note>,
}

/// Whitespace fold: Python `" ".join(s.split())` — split on the Python
/// isspace set (unicode whitespace + \x1c-\x1f), join single space.
fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for c in s.chars() {
        if crate::chunker::py_space(c) {
            in_ws = true;
        } else {
            if in_ws && !out.is_empty() {
                out.push(' ');
            }
            out.push(c);
            in_ws = false;
        }
    }
    out
}

impl Session {
    /// Register an evidence-producing op output; returns the eid.
    pub fn register(&mut self, op: &str, args: &Value, doc_ids: Vec<String>,
                    content: String) -> String {
        let eid = format!("e{}", self.ledger.len() + 1);
        self.ledger.push(Entry {
            eid: eid.clone(),
            op: op.into(),
            args: args.clone(),
            doc_ids,
            content,
        });
        eid
    }

    /// note(eid, quote, supports) — verbatim, whitespace-folded, ≥20 chars.
    /// Falls back to (doc_id fragment + quote) unique lookup when the eid
    /// doesn't resolve, matching the harness semantics.
    pub fn note(&mut self, eid: &str, quote: &str, supports: &str) -> String {
        let mut ent = self.ledger.iter().find(|e| e.eid == eid);
        if ent.is_none() {
            let want = eid.rsplit(':').next().unwrap_or(eid).trim_start_matches('d');
            let fq = fold(quote);
            let cands: Vec<&Entry> = self
                .ledger
                .iter()
                .filter(|e| {
                    e.doc_ids.iter().any(|d| d == want)
                        && fold(&e.content).contains(&fq)
                })
                .collect();
            match cands.len() {
                1 => ent = Some(cands[0]),
                0 => {
                    return format!(
                        "error: no ledger entry {eid} — eid 印在每条工具输出首行（[eN op docs=…]）")
                }
                _ => {
                    return format!(
                        "error: ambiguous — use eid: {}",
                        cands.iter().map(|c| c.eid.as_str()).collect::<Vec<_>>().join(", "))
                }
            }
        }
        let ent = ent.unwrap();
        if quote.chars().count() < QUOTE_MIN {
            return "error: quote <20 chars — 证据须为逐字原文片段".into();
        }
        if !fold(&ent.content).contains(&fold(quote)) {
            return format!(
                "error: quote not verbatim in {} — 必须从该条目原文逐字复制，不得凭记忆改写",
                ent.eid);
        }
        let nid = format!("n{}", self.notes.len() + 1);
        self.notes.push(Note {
            nid: nid.clone(),
            eid: ent.eid.clone(),
            quote: quote.into(),
            supports: supports.into(),
            doc_ids: ent.doc_ids.clone(),
        });
        format!("ok {nid}")
    }

    /// ledger() — recent entries + all notes, harness render format.
    pub fn render_ledger(&self) -> String {
        let mut rows = vec!["EVIDENCE (eid op(args) docs :: excerpt)".to_string()];
        for e in self.ledger.iter().rev().take(LEDGER_VIEW).rev() {
            let args = e
                .args
                .as_object()
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| format!("{k}={v}"))
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default();
            let docs: Vec<&str> =
                e.doc_ids.iter().take(6).map(|s| s.as_str()).collect();
            let excerpt: String = e.content.chars().take(100).collect();
            rows.push(format!(
                "{} {}({}) docs={:?} :: {:?}",
                e.eid, e.op, &args[..args.len().min(80)], docs, excerpt));
        }
        rows.push("NOTES (nid <- eid :: quote)".into());
        for n in &self.notes {
            let q: String = n.quote.chars().take(100).collect();
            rows.push(format!(
                "{} <- {} docs={:?} supports={:?} :: {:?}",
                n.nid, n.eid, n.doc_ids, n.supports, q));
        }
        rows.join("\n").chars().take(OUT_CAP).collect()
    }

    /// answer(conclusion, claims) — validation gate: every claim hangs
    /// note_ids or inline evidence{eid,quote} (same verbatim check,
    /// auto-registered on pass).
    pub fn answer(&mut self, args: &Value) -> Result<String, String> {
        let concl = args["conclusion"].as_str().unwrap_or("").trim().to_string();
        if concl.is_empty() {
            return Err("error: conclusion required".into());
        }
        let claims: Vec<Value> = match &args["claims"] {
            Value::Array(a) => a.clone(),
            _ => Vec::new(),
        };
        let mut rendered_claims: Vec<(String, String, Vec<String>)> = Vec::new();
        for c in &claims {
            // tolerate bare-string claims: {"text": str(c)}
            let text = c["text"].as_str()
                .or_else(|| c.as_str())
                .unwrap_or("")
                .to_string();
            let mut refs: Vec<String> = c["note_ids"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_default();
            if let Some(evs) = c["evidence"].as_array() {
                for ev in evs {
                    let out = self.note(
                        ev["eid"].as_str().unwrap_or(""),
                        ev["quote"].as_str().unwrap_or(""),
                        &text.chars().take(80).collect::<String>(),
                    );
                    if out.starts_with("error") {
                        return Err(format!("claim evidence rejected: {out}"));
                    }
                    refs.push(out.split_whitespace().last().unwrap_or("").into());
                }
            }
            if refs.is_empty() {
                return Err(format!(
                    "error: claim lacks note_ids/evidence: {:?}",
                    &text.chars().take(60).collect::<String>()));
            }
            let known: std::collections::HashSet<&str> =
                self.notes.iter().map(|n| n.nid.as_str()).collect();
            let missing: Vec<&String> =
                refs.iter().filter(|r| !known.contains(r.as_str())).collect();
            if !missing.is_empty() {
                return Err(format!("error: unknown note_ids {missing:?}"));
            }
            let kind = c["kind"].as_str().unwrap_or("quoted").to_string();
            rendered_claims.push((kind, text, refs));
        }
        let mut lines = vec![concl];
        for (kind, text, refs) in rendered_claims {
            lines.push(format!("- [{kind}] {text} ({})", refs.join(", ")));
        }
        Ok(lines.join("\n"))
    }
}
