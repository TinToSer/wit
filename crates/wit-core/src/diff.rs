use crate::models::{DiffHunk, DiffLine, DiffLineKind, DiffStats, FileDiff, WordSpan};
use imara_diff::{Algorithm, intern::InternedInput};
use std::ops::Range;

const MAX_TEXT_DIFF_BYTES: usize = 4 * 1024 * 1024; // 4 MB safety ceiling to keep RAM minimal

pub fn is_likely_binary(data: &[u8]) -> bool {
    let check_len = data.len().min(8192);
    data[..check_len].contains(&0)
}

pub fn magic_hex_prefix(data: &[u8]) -> String {
    let take = data.len().min(16);
    data[..take]
        .iter()
        .map(|b| format!("{:02X}", b))
        .collect::<Vec<_>>()
        .join("")
}

pub fn guess_mime(path: &str, data: &[u8]) -> String {
    if data.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return "image/png".into();
    }
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return "image/jpeg".into();
    }
    if data.starts_with(b"GIF8") {
        return "image/gif".into();
    }
    if data.starts_with(b"RIFF") && data.len() >= 12 && &data[8..12] == b"WEBP" {
        return "image/webp".into();
    }
    if data.starts_with(b"%PDF-") {
        return "application/pdf".into();
    }
    mime_guess::from_path(path)
        .first_or_octet_stream()
        .essence_str()
        .to_string()
}

pub fn compute_file_diff(
    path: &str,
    old_path: Option<String>,
    old_ref: &str,
    new_ref: &str,
    old_bytes: &[u8],
    new_bytes: &[u8],
    context_lines: usize,
) -> FileDiff {
    let mime_type = guess_mime(path, if !new_bytes.is_empty() { new_bytes } else { old_bytes });
    let is_binary = is_likely_binary(old_bytes) || is_likely_binary(new_bytes);

    if is_binary {
        return FileDiff {
            path: path.to_string(),
            old_path,
            is_binary: true,
            old_size: old_bytes.len(),
            new_size: new_bytes.len(),
            mime_type,
            hunks: Vec::new(),
            stats: DiffStats::default(),
            old_ref: old_ref.to_string(),
            new_ref: new_ref.to_string(),
            truncated: false,
        };
    }

    let truncated = old_bytes.len() > MAX_TEXT_DIFF_BYTES || new_bytes.len() > MAX_TEXT_DIFF_BYTES;
    let old_slice = &old_bytes[..old_bytes.len().min(MAX_TEXT_DIFF_BYTES)];
    let new_slice = &new_bytes[..new_bytes.len().min(MAX_TEXT_DIFF_BYTES)];

    let old_text = String::from_utf8_lossy(old_slice);
    let new_text = String::from_utf8_lossy(new_slice);

    let (hunks, additions, deletions) = compute_hunks(&old_text, &new_text, context_lines);

    FileDiff {
        path: path.to_string(),
        old_path,
        is_binary: false,
        old_size: old_bytes.len(),
        new_size: new_bytes.len(),
        mime_type,
        hunks,
        stats: DiffStats {
            additions,
            deletions,
            files_changed: if additions > 0 || deletions > 0 { 1 } else { 0 },
        },
        old_ref: old_ref.to_string(),
        new_ref: new_ref.to_string(),
        truncated,
    }
}

pub fn compute_hunks(old_text: &str, new_text: &str, context: usize) -> (Vec<DiffHunk>, usize, usize) {
    let input = InternedInput::new(old_text, new_text);
    let mut changes: Vec<(Range<u32>, Range<u32>)> = Vec::new();

    imara_diff::diff(Algorithm::Histogram, &input, |before: Range<u32>, after: Range<u32>| {
        changes.push((before, after));
    });

    if changes.is_empty() {
        return (Vec::new(), 0, 0);
    }

    let old_lines: Vec<&str> = input.before.iter().map(|&t| input.interner[t]).collect();
    let new_lines: Vec<&str> = input.after.iter().map(|&t| input.interner[t]).collect();

    // Group nearby changes into unified hunks
    let mut groups: Vec<Vec<(Range<u32>, Range<u32>)>> = Vec::new();
    let ctx = context as u32;
    for ch in changes {
        if let Some(last_group) = groups.last_mut() {
            let prev = last_group.last().unwrap();
            let gap_before = ch.0.start.saturating_sub(prev.0.end);
            let gap_after = ch.1.start.saturating_sub(prev.1.end);
            if gap_before <= ctx * 2 && gap_after <= ctx * 2 {
                last_group.push(ch);
                continue;
            }
        }
        groups.push(vec![ch]);
    }

    let mut total_adds = 0usize;
    let mut total_dels = 0usize;
    let mut hunks = Vec::with_capacity(groups.len());

    for (hunk_idx, group) in groups.into_iter().enumerate() {
        let first = group.first().unwrap();
        let last = group.last().unwrap();

        let old_start = first.0.start.saturating_sub(ctx);
        let new_start = first.1.start.saturating_sub(ctx);
        let old_end = (last.0.end + ctx).min(old_lines.len() as u32);
        let new_end = (last.1.end + ctx).min(new_lines.len() as u32);

        let mut lines = Vec::new();
        let mut cur_old = old_start;
        let mut cur_new = new_start;

        for (before, after) in group {
            // Leading context
            while cur_old < before.start && cur_new < after.start {
                lines.push(DiffLine {
                    kind: DiffLineKind::Context,
                    old_line: Some(cur_old + 1),
                    new_line: Some(cur_new + 1),
                    content: trim_line_end(old_lines[cur_old as usize]),
                    word_spans: Vec::new(),
                });
                cur_old += 1;
                cur_new += 1;
            }

            let del_start_idx = lines.len();
            for o in before.start..before.end {
                total_dels += 1;
                lines.push(DiffLine {
                    kind: DiffLineKind::Delete,
                    old_line: Some(o + 1),
                    new_line: None,
                    content: trim_line_end(old_lines[o as usize]),
                    word_spans: Vec::new(),
                });
            }
            let add_start_idx = lines.len();
            for n in after.start..after.end {
                total_adds += 1;
                lines.push(DiffLine {
                    kind: DiffLineKind::Add,
                    old_line: None,
                    new_line: Some(n + 1),
                    content: trim_line_end(new_lines[n as usize]),
                    word_spans: Vec::new(),
                });
            }

            // Compute paired word-level diff spans for modified line pairs
            let del_count = add_start_idx - del_start_idx;
            let add_count = lines.len() - add_start_idx;
            let pair_count = del_count.min(add_count).min(32);
            for p in 0..pair_count {
                let d_content = lines[del_start_idx + p].content.clone();
                let a_content = lines[add_start_idx + p].content.clone();
                let (d_spans, a_spans) = compute_word_spans(&d_content, &a_content);
                lines[del_start_idx + p].word_spans = d_spans;
                lines[add_start_idx + p].word_spans = a_spans;
            }

            cur_old = before.end;
            cur_new = after.end;
        }

        // Trailing context
        while cur_old < old_end && cur_new < new_end {
            lines.push(DiffLine {
                kind: DiffLineKind::Context,
                old_line: Some(cur_old + 1),
                new_line: Some(cur_new + 1),
                content: trim_line_end(old_lines[cur_old as usize]),
                word_spans: Vec::new(),
            });
            cur_old += 1;
            cur_new += 1;
        }

        let old_count = old_end - old_start;
        let new_count = new_end - new_start;
        let display_old_start = if old_count == 0 { old_start } else { old_start + 1 };
        let display_new_start = if new_count == 0 { new_start } else { new_start + 1 };
        let header = format!(
            "@@ -{},{} +{},{} @@",
            display_old_start, old_count, display_new_start, new_count
        );

        hunks.push(DiffHunk {
            index: hunk_idx,
            old_start: display_old_start,
            old_lines: old_count,
            new_start: display_new_start,
            new_lines: new_count,
            header,
            lines,
        });
    }

    (hunks, total_adds, total_dels)
}

fn trim_line_end(s: &str) -> String {
    s.trim_end_matches(&['\r', '\n'][..]).to_string()
}

fn tokenize_words(s: &str) -> Vec<(usize, usize, &str)> {
    let mut tokens = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let c = s[i..].chars().next().unwrap();
        if c.is_alphanumeric() || c == '_' {
            i += c.len_utf8();
            while i < bytes.len() {
                let nc = s[i..].chars().next().unwrap();
                if nc.is_alphanumeric() || nc == '_' {
                    i += nc.len_utf8();
                } else {
                    break;
                }
            }
        } else if c.is_whitespace() {
            i += c.len_utf8();
            while i < bytes.len() {
                let nc = s[i..].chars().next().unwrap();
                if nc.is_whitespace() {
                    i += nc.len_utf8();
                } else {
                    break;
                }
            }
        } else {
            i += c.len_utf8();
        }
        tokens.push((start, i, &s[start..i]));
    }
    tokens
}

fn compute_word_spans(old_line: &str, new_line: &str) -> (Vec<WordSpan>, Vec<WordSpan>) {
    if old_line.len() > 2000 || new_line.len() > 2000 {
        return (Vec::new(), Vec::new());
    }
    let old_toks = tokenize_words(old_line);
    let new_toks = tokenize_words(new_line);
    let old_joined = old_toks.iter().map(|t| t.2).collect::<Vec<_>>().join("\n");
    let new_joined = new_toks.iter().map(|t| t.2).collect::<Vec<_>>().join("\n");

    let input = InternedInput::new(old_joined.as_str(), new_joined.as_str());
    let mut old_changed = vec![false; old_toks.len()];
    let mut new_changed = vec![false; new_toks.len()];

    imara_diff::diff(Algorithm::Myers, &input, |before: Range<u32>, after: Range<u32>| {
        for idx in before {
            if let Some(slot) = old_changed.get_mut(idx as usize) {
                *slot = true;
            }
        }
        for idx in after {
            if let Some(slot) = new_changed.get_mut(idx as usize) {
                *slot = true;
            }
        }
    });

    (
        collapse_spans(&old_toks, &old_changed),
        collapse_spans(&new_toks, &new_changed),
    )
}

fn collapse_spans(toks: &[(usize, usize, &str)], flags: &[bool]) -> Vec<WordSpan> {
    let mut spans: Vec<WordSpan> = Vec::new();
    for (i, &(start, end, _)) in toks.iter().enumerate() {
        let changed = flags.get(i).copied().unwrap_or(false);
        if let Some(last) = spans.last_mut() {
            if last.changed == changed && last.end == start {
                last.end = end;
                continue;
            }
        }
        spans.push(WordSpan { start, end, changed });
    }
    spans
}

/// Build a valid unified diff patch for staging/unstaging a specific hunk or subset of line indices within a hunk.
pub fn build_partial_patch(
    path: &str,
    hunk: &DiffHunk,
    selected_line_indices: Option<&[usize]>,
    reverse: bool,
) -> String {
    let mut patch_lines: Vec<String> = Vec::new();
    let mut old_count = 0u32;
    let mut new_count = 0u32;

    for (idx, line) in hunk.lines.iter().enumerate() {
        let is_selected = match selected_line_indices {
            Some(sel) => sel.contains(&idx),
            None => true,
        };

        match line.kind {
            DiffLineKind::Context => {
                patch_lines.push(format!(" {}", line.content));
                old_count += 1;
                new_count += 1;
            }
            DiffLineKind::Delete => {
                if is_selected {
                    if reverse {
                        patch_lines.push(format!("+{}", line.content));
                        new_count += 1;
                    } else {
                        patch_lines.push(format!("-{}", line.content));
                        old_count += 1;
                    }
                } else if !reverse {
                    // Unselected deletion stays as context in forward patch
                    patch_lines.push(format!(" {}", line.content));
                    old_count += 1;
                    new_count += 1;
                }
            }
            DiffLineKind::Add => {
                if is_selected {
                    if reverse {
                        patch_lines.push(format!("-{}", line.content));
                        old_count += 1;
                    } else {
                        patch_lines.push(format!("+{}", line.content));
                        new_count += 1;
                    }
                } else if reverse {
                    // Unselected addition stays as context when reversing
                    patch_lines.push(format!(" {}", line.content));
                    old_count += 1;
                    new_count += 1;
                }
            }
        }
    }

    let (old_start, new_start) = if reverse {
        (hunk.new_start, hunk.old_start)
    } else {
        (hunk.old_start, hunk.new_start)
    };

    let mut out = String::new();
    out.push_str(&format!("--- a/{}\n", path));
    out.push_str(&format!("+++ b/{}\n", path));
    out.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        old_start, old_count, new_start, new_count
    ));
    for pl in patch_lines {
        out.push_str(&pl);
        out.push('\n');
    }
    out
}
