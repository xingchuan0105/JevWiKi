//! jevwiki — Rust port of the llm-wiki compile/navigate track.
//! Spec: docs/jevwiki-mcp.md (delta) + docs/llm-wiki.md (semantics).
pub mod chunker;
pub mod compiler;
pub mod facets;
pub mod jev;
pub mod mcp;
pub mod navigate;
pub mod session;
pub mod store;

/// Port of envx.load_env: JEVWIKI_ENV file, else <root>/.env, else ./.env.
/// `TYPESAFE_API_KEY` from the process env always wins.
pub fn load_env(docs_root: &std::path::Path) -> anyhow::Result<String> {
    if let Ok(k) = std::env::var("TYPESAFE_API_KEY") {
        return Ok(k);
    }
    let mut tried = Vec::new();
    let mut candidates = Vec::new();
    if let Ok(p) = std::env::var("JEVWIKI_ENV") {
        candidates.push(std::path::PathBuf::from(p));
    }
    candidates.push(docs_root.join(".env"));
    candidates.push(std::path::PathBuf::from(".env"));
    for path in candidates {
        tried.push(path.display().to_string());
        if let Ok(text) = std::fs::read_to_string(&path) {
            for line in text.lines() {
                if let Some(v) = line.trim().strip_prefix("TYPESAFE_API_KEY=") {
                    return Ok(v.trim().trim_matches('"').trim_matches('\'').into());
                }
            }
        }
    }
    anyhow::bail!(
        "TYPESAFE_API_KEY 未配置（查找：环境变量、{}）",
        tried.join("、")
    )
}
