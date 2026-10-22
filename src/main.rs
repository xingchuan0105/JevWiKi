//! jevwiki — build/serve/dev-ops CLI.
//! Spec: docs/jevwiki-mcp.md.
use anyhow::Result;
use clap::{Parser, Subcommand};
use jevwiki::{compiler, facets, jev, load_env, mcp, navigate, store};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "jevwiki", version)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(clap::Args, Clone)]
struct RootArgs {
    /// 文档树根（递归收 .md/.markdown/.txt）
    #[arg(long, default_value = ".")]
    root: PathBuf,
    /// store 路径（默认 <root>/.jevwiki/wiki.sqlite，或 JEVWIKI_DB）
    #[arg(long)]
    db: Option<PathBuf>,
    /// 分面体系文件（默认内嵌 default；或 JEVWIKI_TAXONOMY）
    #[arg(long)]
    taxonomy: Option<PathBuf>,
}

impl RootArgs {
    fn db(&self) -> PathBuf {
        self.db
            .clone()
            .or_else(|| std::env::var("JEVWIKI_DB").ok().map(PathBuf::from))
            .unwrap_or_else(|| compiler::default_db(&self.root))
    }

    fn taxonomy(&self) -> Result<facets::Taxonomy> {
        match self
            .taxonomy
            .clone()
            .or_else(|| std::env::var("JEVWIKI_TAXONOMY").ok().map(PathBuf::from))
        {
            Some(p) => facets::Taxonomy::load(&p),
            None => Ok(facets::Taxonomy::default()),
        }
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// 编译文档树 → wiki store（增量续跑）
    Build {
        #[command(flatten)]
        root: RootArgs,
        #[arg(long, default_value_t = 2)]
        workers: usize,
        /// 跑到该阶段即停
        #[arg(long, default_value = "index")]
        through: String,
        /// chunk 字符上限（默认 2400；调了全体重判）
        #[arg(long, default_value_t = 2400)]
        chunk_max: usize,
    },
    /// stdio MCP server（需 TYPESAFE_API_KEY）
    Serve {
        #[command(flatten)]
        root: RootArgs,
    },
    // ---- dev ops：与 wiki-explore.py 同形，不经 MCP ----
    Route {
        #[command(flatten)]
        root: RootArgs,
        question: String,
        #[arg(long, default_value_t = 0.5)]
        theta: f64,
        #[arg(long, default_value_t = 50)]
        limit: i64,
    },
    Facet {
        #[command(flatten)]
        root: RootArgs,
        /// axis:label，如 domain:sports
        axis_label: String,
        #[arg(long, default_value_t = 0.5)]
        theta: f64,
        #[arg(long, default_value_t = 50)]
        limit: i64,
    },
    Page {
        #[command(flatten)]
        root: RootArgs,
        page_id: String,
    },
    Links {
        #[command(flatten)]
        root: RootArgs,
        page_id: String,
        #[arg(long, default_value = "both")]
        dir: String,
    },
    Doc {
        #[command(flatten)]
        root: RootArgs,
        doc_id: String,
    },
    Index {
        #[command(flatten)]
        root: RootArgs,
    },
    Rg {
        #[command(flatten)]
        root: RootArgs,
        pattern: String,
        doc_ids: Vec<String>,
    },
    Read {
        #[command(flatten)]
        root: RootArgs,
        doc_id: String,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long, default_value_t = 4000)]
        limit: usize,
    },
}

/// 查询侧体系必须与 store 构建时一致——facet 行随体系语义。
fn check_taxonomy(con: &rusqlite::Connection, tax: &facets::Taxonomy) -> Result<()> {
    let stored: Option<String> = con
        .query_row("SELECT v FROM kv WHERE k='taxonomy'", [], |r| r.get(0))
        .ok();
    if let Some(t) = stored {
        anyhow::ensure!(
            t == tax.id(),
            "store built with taxonomy {t}, got {} — pass the built taxonomy or rebuild",
            tax.id()
        );
    }
    Ok(())
}

fn print_v(v: serde_json::Value) {
    if let Some(s) = v.as_str() {
        println!("{s}");
    } else {
        println!("{}", navigate::json_out(&v));
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Build { root, workers, through, chunk_max } => {
            let opts = compiler::BuildOpts {
                db: root.db(),
                root: root.root.clone(),
                workers,
                through: compiler::Stage::parse(&through)?,
                chunk_max,
                taxonomy: root.taxonomy()?,
            };
            // TYPESAFE_API_KEY 必备于 facet 阶段（spec §凭据必备）；
            // 机械层阶段（--through ingest|chunk）不校验
            let key = if opts.through >= compiler::Stage::Facet {
                load_env(&opts.root)?
            } else {
                String::new() // never called below facet
            };
            let jev = jev::HttpJev::new(key);
            compiler::build(&opts, &jev).await
        }
        Cmd::Serve { root } => {
            let key = load_env(&root.root)?; // 启动必备，不设降级面
            let tax = root.taxonomy()?;
            let db = root.db();
            let con = store::open_store_ro(&db)?;
            check_taxonomy(&con, &tax)?;
            let stored_fp: Option<String> = con
                .query_row("SELECT v FROM kv WHERE k='corpus_fp'", [], |r| r.get(0))
                .ok();
            let stale = match stored_fp {
                Some(fp) => store::tree_fp(&root.root, &con)? != fp,
                None => true,
            };
            if stale {
                eprintln!("[jevwiki] docs tree changed since last build — stale=true");
            }
            let wiki_dir = db.parent().unwrap_or(&root.root).to_path_buf();
            mcp::serve(mcp::WikiServer::new(con, key, stale, wiki_dir, tax)).await
        }
        Cmd::Route { root, question, theta, limit } => {
            let key = load_env(&root.root)?;
            let tax = root.taxonomy()?;
            let con = store::open_store_ro(&root.db())?;
            check_taxonomy(&con, &tax)?;
            let jev = jev::HttpJev::new(key);
            let qprobs = navigate::route_query_probs(&jev, &question, &tax).await?;
            print_v(navigate::route_score(&con, &question, &qprobs, theta, limit, &tax)?);
            Ok(())
        }
        Cmd::Facet { root, axis_label, theta, limit } => {
            let con = store::open_store_ro(&root.db())?;
            print_v(navigate::op_facet(&con, &axis_label, theta, limit)?);
            Ok(())
        }
        Cmd::Page { root, page_id } => {
            let con = store::open_store_ro(&root.db())?;
            print_v(navigate::op_page(&con, &page_id)?);
            Ok(())
        }
        Cmd::Links { root, page_id, dir } => {
            let con = store::open_store_ro(&root.db())?;
            print_v(navigate::op_links(&con, &page_id, &dir)?);
            Ok(())
        }
        Cmd::Doc { root, doc_id } => {
            let con = store::open_store_ro(&root.db())?;
            print_v(navigate::op_doc(&con, &doc_id)?);
            Ok(())
        }
        Cmd::Index { root } => {
            let p = root.db().parent().unwrap().join("index.md");
            print!("{}", std::fs::read_to_string(&p)?);
            Ok(())
        }
        Cmd::Rg { root, pattern, doc_ids } => {
            let con = store::open_store_ro(&root.db())?;
            let ids: Vec<String> = doc_ids
                .iter()
                .map(|d| d.strip_prefix("d:").unwrap_or(d).to_string())
                .collect();
            print_v(navigate::op_rg(
                &con,
                &pattern,
                if ids.is_empty() { None } else { Some(&ids) },
            )?);
            Ok(())
        }
        Cmd::Read { root, doc_id, offset, limit } => {
            let con = store::open_store_ro(&root.db())?;
            print_v(navigate::op_read(&con, &doc_id, offset, limit)?);
            Ok(())
        }
    }
}
