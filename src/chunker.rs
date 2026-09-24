//! Deterministic paragraph/symbol splitter — char-offset port of
//! wiki-build.py `chunk_body`/`_split_oversize`/`title_of`.
//! Offsets/lengths are Unicode scalar (char) positions throughout.

/// Python `str.isspace()`/`re \s` parity: Unicode White_Space plus the
/// \x1c-\x1f information separators that Python counts as whitespace.
pub fn py_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

const SENT_END: [char; 7] = ['。', '！', '？', '!', '?', '；', ';'];

/// Paragraph spans: a paragraph starts at a non-space char and ends just
/// before a blank-line boundary (`\n[ \t]*\n`) or EOS. Manual scan — Rust
/// `regex` has no lookahead, so `PARA_RE` is reimplemented, not ported.
fn para_spans(cs: &[char]) -> Vec<(usize, usize)> {
    let n = cs.len();
    let mut spans = Vec::new();
    let mut i = 0;
    while i < n {
        while i < n && py_space(cs[i]) {
            i += 1;
        }
        if i >= n {
            break;
        }
        let start = i;
        let mut end = n;
        let mut j = i;
        while j < n {
            if cs[j] == '\n' {
                let mut k = j + 1;
                while k < n && (cs[k] == ' ' || cs[k] == '\t') {
                    k += 1;
                }
                if k < n && cs[k] == '\n' {
                    end = j;
                    break;
                }
            }
            j += 1;
        }
        spans.push((start, end));
        i = end;
    }
    spans
}

/// One block > chunk_max: prefer the last newline inside the window,
/// then the last sentence-ending symbol, else a hard char split.
fn split_oversize(cs: &[char], start: usize, end: usize, max: usize) -> Vec<(usize, usize)> {
    let keep_w = (max as f64 * 0.4) as usize; // CHUNK_MIN_KEEP
    let mut spans = Vec::new();
    let mut pos = start;
    while end - pos > max {
        let win_end = pos + max;
        let keep = pos + keep_w;
        let mut br = (keep..win_end).rev().find(|&i| cs[i] == '\n').map(|i| i + 1);
        if br.is_none() {
            br = (keep..win_end)
                .rev()
                .find(|&i| SENT_END.contains(&cs[i]))
                .map(|i| i + 1)
                .or(Some(win_end));
        }
        let br = br.unwrap();
        spans.push((pos, br));
        pos = br;
        while pos < end && py_space(cs[pos]) {
            pos += 1;
        }
    }
    if pos < end {
        spans.push((pos, end));
    }
    spans
}

/// body -> [(offset, len)] char spans. Deterministic: same body always
/// yields the same spans.
pub fn chunk_body(body: &str, chunk_max: usize) -> Vec<(usize, usize)> {
    let cs: Vec<char> = body.chars().collect();
    let mut spans = Vec::new();
    let mut cur: Option<(usize, usize)> = None;
    for (s, e) in para_spans(&cs) {
        if e - s > chunk_max {
            if let Some(c) = cur.take() {
                spans.push(c);
            }
            spans.extend(split_oversize(&cs, s, e, chunk_max));
        } else if let Some(c) = cur {
            if e - c.0 <= chunk_max {
                cur = Some((c.0, e));
            } else {
                spans.push(c);
                cur = Some((s, e));
            }
        } else {
            cur = Some((s, e));
        }
    }
    if let Some(c) = cur {
        spans.push(c);
    }
    spans
        .into_iter()
        .filter(|(s, e)| e > s)
        .map(|(s, e)| (s, e - s))
        .collect()
}

/// Display-only title: frontmatter `title:` else first non-empty line
/// (leading '#' stripped). Never structural.
pub fn title_of(body: &str) -> String {
    let head: String = body.chars().take(2000).collect();
    for line in head.lines() {
        if let Some(rest) = line.strip_prefix("title:") {
            let t: String = rest.trim().chars().take(160).collect();
            if !t.is_empty() {
                return t;
            }
        }
    }
    for line in body.lines() {
        let s = line.trim().trim_start_matches('#').trim();
        if !s.is_empty() {
            return s.chars().take(160).collect();
        }
    }
    String::new()
}

/// Char window of body: `body[offset..offset+limit]` in scalars.
pub fn char_window(body: &str, offset: usize, limit: usize) -> String {
    body.chars().skip(offset).take(limit).collect()
}

/// whitespace-collapsed prefix, used for chunk `head`.
pub fn head_of(text: &str, n: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(n)
        .collect()
}
