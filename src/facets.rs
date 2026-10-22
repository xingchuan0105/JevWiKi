//! Facet taxonomy — closed axis/label scheme loaded from a data file.
//!
//! 默认体系 `data/facets/default.json`（六轴 34 标签）随二进制内嵌；
//! `--taxonomy <path>` / `JEVWIKI_TAXONOMY` 可替换为外部体系文件。
//! store 的 `kv.taxonomy` 记录构建所用 `name@version`——构建与查询
//! 必须用同一体系，不一致即拒绝（facet 行随体系语义，混用即脏数据）。
use serde::Deserialize;
use serde_json::{Map, Value, json};

pub const LEDE_FACET: usize = 2400;
pub const FACET_EDGE_THETA: f64 = 0.5;
pub const CHUNK_MAX: usize = 2400; // default; overridable via --chunk-max

const DEFAULT_JSON: &str = include_str!("../data/facets/default.json");

#[derive(Debug, Clone, Deserialize)]
pub struct Taxonomy {
    pub name: String,
    pub version: u32,
    axes: Vec<Axis>,
}

#[derive(Debug, Clone, Deserialize)]
struct Axis {
    name: String,
    labels: Vec<Label>,
}

#[derive(Debug, Clone, Deserialize)]
struct Label {
    label: String,
    description: String,
}

impl Taxonomy {
    /// 内嵌默认体系（六轴 34 标签，与历史编译期常量逐字一致）。
    pub fn default() -> Self {
        serde_json::from_str(DEFAULT_JSON).expect("bundled taxonomy must parse")
    }

    /// 外部体系文件：{name, version, axes:[{name, labels:[{label, description}]}]}。
    /// 拒绝畸形体系：轴名须唯一、各轴至少一标签、axis:label 对全局唯一
    /// ——重复键会使签名前缀匹配/问题表静默混轴，并被 kv.taxonomy 烙进 store。
    pub fn load(path: &std::path::Path) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let tax: Self = serde_json::from_str(&text)?;
        anyhow::ensure!(
            !tax.axes.is_empty() && tax.axes.iter().all(|a| !a.labels.is_empty()),
            "taxonomy {path:?}: empty axes or axis with no labels"
        );
        let mut axes = std::collections::HashSet::new();
        let mut pairs = std::collections::HashSet::new();
        for a in &tax.axes {
            anyhow::ensure!(
                axes.insert(a.name.as_str()),
                "taxonomy {path:?}: duplicate axis '{}'", a.name
            );
            for l in &a.labels {
                anyhow::ensure!(
                    pairs.insert(format!("{}:{}", a.name, l.label)),
                    "taxonomy {path:?}: duplicate label '{}:{}'", a.name, l.label
                );
            }
        }
        Ok(tax)
    }

    /// 体系标识 `name@version`——写入 kv.taxonomy，构建/查询一致性凭据。
    pub fn id(&self) -> String {
        format!("{}@v{}", self.name, self.version)
    }

    /// 标签总数——chunk 判定完成度的期望行数（取代历史硬编码 34）。
    pub fn n_labels(&self) -> usize {
        self.axes.iter().map(|a| a.labels.len()).sum()
    }

    /// axis names，顺序按体系文件（签名元组序保持体系序）。
    pub fn axes(&self) -> impl Iterator<Item = &str> {
        self.axes.iter().map(|a| a.name.as_str())
    }

    /// (axis, label, description) 三元组。
    pub fn labels(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.axes
            .iter()
            .flat_map(|a| a.labels.iter().map(move |l| {
                (a.name.as_str(), l.label.as_str(), l.description.as_str())
            }))
    }

    /// 单轴标签名。
    pub fn labels_of<'a>(&'a self, axis: &str) -> impl Iterator<Item = &'a str> {
        self.axes
            .iter()
            .filter(move |a| a.name == axis)
            .flat_map(|a| a.labels.iter().map(|l| l.label.as_str()))
    }

    /// Doc-side: noul questions per chunk, one Jev call packs all labels.
    pub fn facet_questions(&self) -> Map<String, Value> {
        self.labels()
            .map(|(ax, lab, desc)| {
                (format!("{ax}:{lab}"), json!({
                    "type": "noul",
                    "instructions": format!(
                        "Is '{lab}' ({desc}) a PRIMARY characteristic of this \
                         passage — central to what it is about, not merely \
                         mentioned?"),
                    "criteria": {
                        "true": format!("'{lab}' is central to this passage"),
                        "false": format!("'{lab}' is absent or only incidental"),
                    }
                }))
            })
            .collect()
    }

    /// Query-side: expected-answer wording, same label set.
    pub fn route_questions(&self) -> Map<String, Value> {
        self.labels()
            .map(|(ax, lab, desc)| {
                (format!("{ax}:{lab}"), json!({
                    "type": "noul",
                    "instructions": format!(
                        "Is '{lab}' ({desc}) a PRIMARY characteristic of the \
                         document that would answer this question?"),
                    "criteria": {
                        "true": "central to the answering document",
                        "false": "absent or incidental to it",
                    }
                }))
            })
            .collect()
    }

    /// probs {axis:label: p} -> per-axis label sets at theta, ordered per
    /// taxonomy axis order — the signature tuple; empty axis legal.
    pub fn facet_signature<'a>(
        &'a self,
        probs: &std::collections::BTreeMap<String, f64>,
        theta: f64,
    ) -> Vec<(&'a str, Vec<String>)> {
        self.axes()
            .map(|ax| {
                let mut labs: Vec<String> = probs
                    .iter()
                    .filter(|(k, p)| **p >= theta && k.starts_with(&format!("{ax}:")))
                    .map(|(k, _)| k.split_once(':').unwrap().1.to_string())
                    .collect();
                labs.sort();
                (ax, labs)
            })
            .collect()
    }
}
