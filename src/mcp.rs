//! rmcp adapter — thin JSON-RPC translation over `navigate`/`session`.
//! stdio transport; one process = one client = one Session.
//! No stdout writes on this path: protocol owns the fd.
use crate::facets;
use crate::jev::HttpJev;
use crate::navigate::{self, json_out};
use crate::session::Session;
use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::*;
use rmcp::{ErrorData, ServerHandler, ServiceExt, tool, tool_handler, tool_router};
use rusqlite::Connection;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const NAV_MD: &str = include_str!("../prompts/wiki-nav.md");

/// 服务端 op 墙钟：wiki_route 的 Jev 调用单次交互预算。超时即取消
/// in-flight 请求并回 "error: op timeout"——对齐基线子进程
/// `timeout=180` 的 fail-fast 面，防止内部退避把客户端轮次耗干。
/// `JEVWIKI_OP_WALL_MS` 可压短以便测试。
fn op_wall() -> std::time::Duration {
    let ms = std::env::var("JEVWIKI_OP_WALL_MS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(180_000);
    std::time::Duration::from_millis(ms)
}

/// `## system` section of prompts/wiki-nav.md + the MCP-side note that
/// `answer` is a validation gate, not the delivery channel.
fn navigator_prompt() -> String {
    let mut sec = String::new();
    let mut in_sys = false;
    for line in NAV_MD.lines() {
        if line == "## system" {
            in_sys = true;
            continue;
        }
        if in_sys && line.starts_with("## ") {
            break;
        }
        if in_sys {
            sec.push_str(line);
            sec.push('\n');
        }
    }
    format!(
        "{}\n\n[MCP 注] `answer` 是校验闸不是交付通道：校验通过后，\
         由你向用户交付结论文本。",
        sec.trim())
}

#[derive(Clone)]
pub struct WikiServer {
    conn: Arc<Mutex<Connection>>, // never held across an await
    session: Arc<Mutex<Session>>,
    jev: Arc<HttpJev>,
    tax: Arc<facets::Taxonomy>,
    stale: bool,
    index_md: PathBuf,
    log_md: PathBuf,
    tool_router: ToolRouter<Self>,
}

impl WikiServer {
    pub fn new(
        conn: Connection,
        jev_key: String,
        stale: bool,
        wiki_dir: PathBuf,
        tax: facets::Taxonomy,
    ) -> Self {
        Self {
            conn: Arc::new(Mutex::new(conn)),
            session: Arc::new(Mutex::new(Session::default())),
            jev: Arc::new(HttpJev::new(jev_key)),
            tax: Arc::new(tax),
            stale,
            index_md: wiki_dir.join("index.md"),
            log_md: wiki_dir.join("log.md"),
            tool_router: Self::tool_router(),
        }
    }

    /// stamp eid onto an evidence op output; returns the wire result.
    fn stamp(&self, op: &str, args: &Value, mut v: Value) -> CallToolResult {
        if self.stale {
            if let Some(m) = v.as_object_mut() {
                m.insert("stale".into(), json!(true));
            }
        }
        let text = if v.is_string() {
            v.as_str().unwrap().to_string()
        } else {
            json_out(&v)
        };
        let ids = navigate::result_doc_ids(
            op,
            args.get("doc_id").and_then(Value::as_str),
            &v,
        );
        let eid = self
            .session
            .lock()
            .unwrap()
            .register(op, args, ids.clone(), text.clone());
        let head = format!(
            "[{eid} {op} docs={}]\n",
            if ids.is_empty() { "-".into() } else { ids[..ids.len().min(6)].join(",") });
        let mut r = CallToolResult::success(vec![ContentBlock::text(format!("{head}{text}"))]);
        if v.is_object() {
            r.structured_content = Some(v);
        }
        r
    }

    fn text(s: impl Into<String>) -> Result<CallToolResult, ErrorData> {
        Ok(CallToolResult::success(vec![ContentBlock::text(s.into())]))
    }
}

fn int_err(e: anyhow::Error) -> ErrorData {
    ErrorData::internal_error(e.to_string(), None)
}

// ---------- tool arg shapes ----------

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct RouteArgs {
    /// 自然语言问题
    pub question: String,
    /// 标签点亮阈值（默认 0.5）
    pub theta: Option<f64>,
    /// 候选条数（默认 50；扁平区段加深到 200 再翻）
    pub limit: Option<i64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct FacetArgs {
    /// axis:label，如 domain:sports
    pub axis_label: String,
    pub theta: Option<f64>,
    pub limit: Option<i64>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct PageArgs {
    /// f:/x:/d: 前缀 page_id
    pub page_id: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct LinksArgs {
    pub page_id: String,
    /// in | out | both（默认 both）
    pub dir: Option<String>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct DocArgs {
    pub doc_id: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct RgArgs {
    /// 正则 pattern（Rust regex 语法：无 look-around）
    pub pattern: String,
    /// 候选区内逐篇核验；缺省=全库扫
    pub doc_ids: Option<Vec<String>>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct ReadArgs {
    pub doc_id: String,
    /// 字符 offset（默认 0）
    pub offset: Option<usize>,
    /// 字符窗口（默认 4000；0=auto ≤16000）
    pub limit: Option<usize>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct NoteArgs {
    /// 台账条目号，印在每条取证工具输出首行 [eN …]
    pub eid: String,
    /// 该条目内容里的逐字片段（≥20 字符，空白折叠比对）
    pub quote: String,
    /// 该引文支撑的题面约束
    pub supports: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct EvidenceArg {
    pub eid: String,
    pub quote: String,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct ClaimArg {
    pub text: String,
    /// quoted | derived（推导型断言列全前提 note_ids）
    pub kind: Option<String>,
    pub note_ids: Option<Vec<String>>,
    /// 内联登记：quote 为该 eid 条目逐字片段
    pub evidence: Option<Vec<EvidenceArg>>,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct AnswerArgs {
    pub conclusion: String,
    pub claims: Vec<ClaimArg>,
}

#[tool_router(router = tool_router)]
impl WikiServer {
    #[tool(name = "wiki_route", description = "分面路由首选入口：把问题判成六轴分面坐标，返回 query_facets/constraints/candidates——候选是段级坐标（chunk_id/doc_id/offset/len/head，内积+idf 排序，带名次），read(doc_id, offset, len) 直取该段。排序扁平，头部不中就把 limit 加深到 200 再翻候选。")]
    async fn wiki_route(
        &self,
        Parameters(a): Parameters<RouteArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let theta = a.theta.unwrap_or(0.5);
        let limit = a.limit.unwrap_or(50);
        let args = json!({"question": a.question, "theta": theta, "limit": limit});
        let v = match tokio::time::timeout(
            op_wall(),
            navigate::route_query_probs(&*self.jev, &a.question, &self.tax),
        )
        .await
        {
            Ok(Ok(qprobs)) => {
                let con = self.conn.lock().unwrap();
                navigate::route_score(&con, &a.question, &qprobs, theta, limit, &self.tax)
                    .map_err(int_err)?
            }
            Ok(Err(e)) => return Err(int_err(e)),
            Err(_) => json!("error: op timeout"),
        };
        Ok(self.stamp("wiki_route", &args, v))
    }

    #[tool(name = "wiki_facet", description = "标签 posting list：axis:label 形如 domain:sports，返回段级条目（doc_id/offset/len/head）。")]
    async fn wiki_facet(
        &self,
        Parameters(a): Parameters<FacetArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let theta = a.theta.unwrap_or(0.5);
        let limit = a.limit.unwrap_or(50);
        let v = {
            let con = self.conn.lock().unwrap();
            navigate::op_facet(&con, &a.axis_label, theta, limit).map_err(int_err)?
        };
        let args = json!({"axis_label": a.axis_label, "theta": theta, "limit": limit});
        Ok(self.stamp("wiki_facet", &args, v))
    }

    #[tool(name = "wiki_page", description = "读 wiki 页（f:/x:/d: 前缀 page_id）。")]
    async fn wiki_page(
        &self,
        Parameters(a): Parameters<PageArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let v = {
            let con = self.conn.lock().unwrap();
            navigate::op_page(&con, &a.page_id).map_err(int_err)?
        };
        Ok(self.stamp("wiki_page", &json!({"page_id": a.page_id}), v))
    }

    #[tool(name = "wiki_links", description = "沿 has_facet/facet_of 边走，dir=in|out|both。")]
    async fn wiki_links(
        &self,
        Parameters(a): Parameters<LinksArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let dir = a.dir.unwrap_or_else(|| "both".into());
        let v = {
            let con = self.conn.lock().unwrap();
            navigate::op_links(&con, &a.page_id, &dir).map_err(int_err)?
        };
        Ok(self.stamp(
            "wiki_links",
            &json!({"page_id": a.page_id, "dir": dir}),
            v,
        ))
    }

    #[tool(name = "wiki_doc", description = "文档的分面坐标档案（title+全标签分布+分块清单）。")]
    async fn wiki_doc(
        &self,
        Parameters(a): Parameters<DocArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let doc_id = a.doc_id.strip_prefix("d:").unwrap_or(&a.doc_id).to_string();
        let v = {
            let con = self.conn.lock().unwrap();
            navigate::op_doc(&con, &doc_id).map_err(int_err)?
        };
        Ok(self.stamp("wiki_doc", &json!({"doc_id": doc_id}), v))
    }

    #[tool(name = "wiki_index", description = "index.md 导航入口（语料 fp + 页/边统计 + 头部标签）。")]
    async fn wiki_index(&self) -> Result<CallToolResult, ErrorData> {
        let mut text = std::fs::read_to_string(&self.index_md)
            .unwrap_or_else(|_| "error: no index.md — run jevwiki build".into());
        if self.stale {
            text = format!("stale: true\n{text}");
        }
        let v = json!(text);
        Ok(self.stamp("wiki_index", &json!({}), v))
    }

    #[tool(name = "rg", description = "词面探针：pattern 的逐行命中。不带 doc_ids 时全库扫、hits 受 64KB 截断（per_doc 计数完整）——泛词基本无效；带 doc_ids 时在候选篇内逐篇核验，是 route 收窄后的标准用法。0=字面缺席。")]
    async fn rg(
        &self,
        Parameters(a): Parameters<RgArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let ids: Option<Vec<String>> = a.doc_ids.map(|ds| {
            ds.iter()
                .map(|d| d.strip_prefix("d:").unwrap_or(d).to_string())
                .collect()
        });
        let v = {
            let con = self.conn.lock().unwrap();
            navigate::op_rg(&con, &a.pattern, ids.as_deref()).map_err(int_err)?
        };
        let args = json!({"pattern": a.pattern, "doc_ids": ids});
        Ok(self.stamp("rg", &args, v))
    }

    #[tool(name = "read", description = "读原文窗口，证据只能从这里出。route/facet 返回的段坐标直接喂给它。")]
    async fn read(
        &self,
        Parameters(a): Parameters<ReadArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let doc_id = a.doc_id.strip_prefix("d:").unwrap_or(&a.doc_id).to_string();
        let offset = a.offset.unwrap_or(0);
        let limit = a.limit.unwrap_or(4000);
        let v = {
            let con = self.conn.lock().unwrap();
            navigate::op_read(&con, &doc_id, offset, limit).map_err(int_err)?
        };
        let args = json!({"doc_id": doc_id, "offset": offset, "limit": limit});
        Ok(self.stamp("read", &args, v))
    }

    #[tool(name = "ledger", description = "证据台账：每次检索/read 自动登记的条目表——eid/指令/参数/doc_id/摘要，附已登记 notes。拿不准出处先回查它。")]
    async fn ledger(&self) -> Result<CallToolResult, ErrorData> {
        let s = self.session.lock().unwrap().render_ledger();
        Self::text(s)
    }

    #[tool(name = "note", description = "把台账条目的原文登记为某约束的支撑：eid 印在每条取证工具输出首行（[eN op docs=…]），quote 必须是该条目内容里的逐字片段（≥20 字符）。")]
    async fn note(
        &self,
        Parameters(a): Parameters<NoteArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let out = self
            .session
            .lock()
            .unwrap()
            .note(&a.eid, &a.quote, &a.supports);
        Self::text(out)
    }

    #[tool(name = "answer", description = "交付校验闸：conclusion + claims，每条 claim 须挂 note_ids（台账已登记）或 evidence[{eid,quote}]（内联登记，quote 为该 eid 逐字片段）；校验通过后由你向用户交付。盲区结论可零 claim。")]
    async fn answer(
        &self,
        Parameters(a): Parameters<AnswerArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        let args = serde_json::to_value(&a).map_err(|e| int_err(e.into()))?;
        match self.session.lock().unwrap().answer(&args) {
            Ok(rendered) => Self::text(format!("ok\n{rendered}")),
            Err(e) => Self::text(e),
        }
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for WikiServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_prompts()
                .enable_resources()
                .build(),
        )
        .with_instructions(
            "jevwiki：分面 wiki 检索轨。首选 wiki_route 拿段坐标 → read 取证 \
             → note 登记 → answer 校验交付；rg 在候选区内定名。",
        )
    }

    fn list_prompts(
        &self,
        _r: Option<PaginatedRequestParams>,
        _c: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> impl Future<Output = Result<ListPromptsResult, rmcp::ErrorData>> + Send + '_ {
        std::future::ready(Ok(ListPromptsResult {
            prompts: vec![Prompt::new(
                "navigator",
                Some("分面 wiki 导航纪律：分面定区、词面定名、逐字证据、信任编译结构"),
                None,
            )],
            ..Default::default()
        }))
    }

    fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        _c: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> impl Future<Output = Result<GetPromptResponse, rmcp::ErrorData>> + Send + '_ {
        let r = if request.name == "navigator" {
            Ok(GetPromptResult::new(vec![PromptMessage::new_text(
                Role::User,
                navigator_prompt(),
            )])
            .into())
        } else {
            Err(ErrorData::invalid_params(
                format!("unknown prompt {}", request.name),
                None,
            ))
        };
        std::future::ready(r)
    }

    fn list_resources(
        &self,
        _r: Option<PaginatedRequestParams>,
        _c: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> impl Future<Output = Result<ListResourcesResult, rmcp::ErrorData>> + Send + '_ {
        std::future::ready(Ok(ListResourcesResult {
            resources: vec![
                Resource::new("jevwiki://index", "index"),
                Resource::new("jevwiki://log", "log"),
            ],
            ..Default::default()
        }))
    }

    fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _c: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> impl Future<Output = Result<ReadResourceResponse, rmcp::ErrorData>> + Send + '_ {
        let path = match request.uri.as_str() {
            "jevwiki://index" => Some(self.index_md.clone()),
            "jevwiki://log" => Some(self.log_md.clone()),
            _ => None,
        };
        let r = match path {
            Some(p) => match std::fs::read_to_string(&p) {
                Ok(text) => Ok(ReadResourceResult::new(vec![
                    ResourceContents::text(text, &request.uri),
                ])
                .into()),
                Err(e) => Err(ErrorData::internal_error(e.to_string(), None)),
            },
            None => Err(ErrorData::invalid_params(
                format!("unknown resource {}", request.uri),
                None,
            )),
        };
        std::future::ready(r)
    }
}

/// Run the stdio server until the client disconnects.
pub async fn serve(server: WikiServer) -> anyhow::Result<()> {
    let running = server.serve(rmcp::transport::stdio()).await?;
    running.waiting().await?;
    Ok(())
}

/// Wire-level tool names — the test_tool_surface anchor reads this.
pub fn tool_names() -> Vec<String> {
    WikiServer::tool_router()
        .list_all()
        .into_iter()
        .map(|t| t.name.to_string())
        .collect()
}
