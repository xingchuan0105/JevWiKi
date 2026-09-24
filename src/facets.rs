//! Six-axis closed label set + noul question templates — spec-locked,
//! copied verbatim from wiki-build.py FACETS / FACET_Q and
//! wiki-explore.py `_route_questions`.
use serde_json::{Map, Value, json};

pub const LEDE_FACET: usize = 2400;
pub const FACET_EDGE_THETA: f64 = 0.5;
pub const CHUNK_MAX: usize = 2400; // default; overridable via --chunk-max

/// axis -> [(label, description)] — order preserved for signatures.
pub const FACETS: &[(&str, &[(&str, &str)])] = &[
    ("subject", &[
        ("person", "a specific individual person"),
        ("organization", "a team, company, institution, or group"),
        ("place", "a location or geographic entity"),
        ("work", "a creative work (book, film, album, game)"),
        ("event", "a specific named event or competition"),
    ]),
    ("domain", &[
        ("politics", "government, law, policy, international affairs"),
        ("sports", "sports, games, competitions, athletes"),
        ("arts", "arts, entertainment, culture"),
        ("science", "science, technology, nature"),
        ("history", "historical events, periods, figures"),
        ("business", "economy, commerce, companies, finance"),
        ("health", "medicine, health, living things"),
        ("media", "news media, journalism, publishing"),
        ("religion", "religion, belief, mythology"),
    ]),
    ("form", &[
        ("narrative", "a story or account of events told in prose"),
        ("record", "structured data: results table, roster, stats, list"),
        ("commentary", "opinion, analysis, or evaluation"),
        ("news", "a news report of a recent event"),
        ("reference", "an encyclopedia-style reference entry"),
        ("guide", "instructions, how-to, or curated overview"),
    ]),
    ("time", &[
        ("point", "centers on a single dated event"),
        ("span", "covers a delimited period or era"),
        ("series", "one installment in a recurring series"),
        ("lifespan", "follows a person or entity across a lifetime"),
    ]),
    ("space", &[
        ("local", "a city or small area"),
        ("regional", "a region or province within a country"),
        ("national", "one country"),
        ("international", "several countries or a defined international circuit"),
        ("global", "worldwide scope"),
    ]),
    ("relation", &[
        ("enumeration", "lists members, results, or ranked entries"),
        ("comparison", "contrasts two or more things"),
        ("lineage", "succession, descent, or membership-in-a-line"),
        ("transaction", "exchanges, deals, or interactions"),
        ("contest", "competition, rivalry, or opposition"),
    ]),
];

pub fn axes() -> impl Iterator<Item = &'static str> {
    FACETS.iter().map(|(ax, _)| *ax)
}

pub fn labels() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    FACETS
        .iter()
        .flat_map(|(ax, ls)| ls.iter().map(move |(l, d)| (*ax, *l, *d)))
}

/// Doc-side: 34 noul questions, one Jev call per chunk.
pub fn facet_questions() -> Map<String, Value> {
    labels()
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
pub fn route_questions() -> Map<String, Value> {
    labels()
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

/// probs {axis:label: p} -> per-axis label sets at theta, ordered as
/// ((axis, (labels sorted)) × 6) — the signature tuple; empty axis legal.
pub fn facet_signature(
    probs: &std::collections::BTreeMap<String, f64>,
    theta: f64,
) -> Vec<(&'static str, Vec<String>)> {
    axes()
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
