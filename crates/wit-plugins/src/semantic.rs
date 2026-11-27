use crate::models::{ComparatorOutput, HexDiffRow, SemanticDiffEntry, TableDiffRow};
use serde_json::Value;

/// Built-in semantic diff for JSON / YAML / TOML structured data files.
pub fn compare_structured(file_path: &str, left: &[u8], right: &[u8]) -> anyhow::Result<ComparatorOutput> {
    let ext = std::path::Path::new(file_path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let left_val = parse_structured_value(&ext, left)?;
    let right_val = parse_structured_value(&ext, right)?;

    let mut entries = Vec::new();
    diff_json_values("$", &left_val, &right_val, &mut entries);

    let added = entries.iter().filter(|e| e.kind == "added").count();
    let removed = entries.iter().filter(|e| e.kind == "removed").count();
    let modified = entries.iter().filter(|e| e.kind == "modified" || e.kind == "type_changed").count();

    let summary = if entries.is_empty() {
        "Semantically identical (formatting/key-order changes only)".to_string()
    } else {
        format!(
            "{} semantic change(s): +{} added, -{} removed, ~{} modified",
            entries.len(),
            added,
            removed,
            modified
        )
    };

    Ok(ComparatorOutput::SemanticTree { summary, entries })
}

fn parse_structured_value(ext: &str, bytes: &[u8]) -> anyhow::Result<Value> {
    if bytes.is_empty() {
        return Ok(Value::Null);
    }
    let text = std::str::from_utf8(bytes)?;
    match ext {
        "yaml" | "yml" => Ok(serde_yaml::from_str(text)?),
        "toml" => {
            let tv: toml::Value = toml::from_str(text)?;
            Ok(serde_json::to_value(tv)?)
        }
        _ => Ok(serde_json::from_str(text)?),
    }
}

fn diff_json_values(path: &str, left: &Value, right: &Value, out: &mut Vec<SemanticDiffEntry>) {
    if left == right {
        return;
    }
    match (left, right) {
        (Value::Object(lm), Value::Object(rm)) => {
            let mut keys: Vec<&String> = lm.keys().chain(rm.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let child_path = format!("{}.{}", path, k);
                match (lm.get(k), rm.get(k)) {
                    (Some(lv), Some(rv)) => diff_json_values(&child_path, lv, rv, out),
                    (Some(lv), None) => out.push(SemanticDiffEntry {
                        path: child_path,
                        kind: "removed".into(),
                        left_value: Some(lv.clone()),
                        right_value: None,
                    }),
                    (None, Some(rv)) => out.push(SemanticDiffEntry {
                        path: child_path,
                        kind: "added".into(),
                        left_value: None,
                        right_value: Some(rv.clone()),
                    }),
                    (None, None) => {}
                }
            }
        }
        (Value::Array(la), Value::Array(ra)) => {
            let max_len = la.len().max(ra.len());
            for i in 0..max_len {
                let child_path = format!("{}[{}]", path, i);
                match (la.get(i), ra.get(i)) {
                    (Some(lv), Some(rv)) => diff_json_values(&child_path, lv, rv, out),
                    (Some(lv), None) => out.push(SemanticDiffEntry {
                        path: child_path,
                        kind: "removed".into(),
                        left_value: Some(lv.clone()),
                        right_value: None,
                    }),
                    (None, Some(rv)) => out.push(SemanticDiffEntry {
                        path: child_path,
                        kind: "added".into(),
                        left_value: None,
                        right_value: Some(rv.clone()),
                    }),
                    (None, None) => {}
                }
            }
        }
        (lv, rv) => {
            let same_type = std::mem::discriminant(lv) == std::mem::discriminant(rv);
            out.push(SemanticDiffEntry {
                path: path.to_string(),
                kind: if same_type { "modified" } else { "type_changed" }.into(),
                left_value: Some(lv.clone()),
                right_value: Some(rv.clone()),
            });
        }
    }
}

/// Built-in Hex / Binary byte comparator (bounded window to guarantee low memory footprint).
pub fn compare_hex(left: &[u8], right: &[u8]) -> ComparatorOutput {
    const MAX_INSPECT: usize = 64 * 1024; // 64 KB visual hex window
    let total_max = left.len().max(right.len());
    let inspect_len = total_max.min(MAX_INSPECT);
    let truncated = total_max > MAX_INSPECT;

    let mut rows = Vec::new();
    let mut diff_byte_count = 0usize;

    for offset in (0..inspect_len).step_by(16) {
        let mut left_hex = Vec::with_capacity(16);
        let mut right_hex = Vec::with_capacity(16);
        let mut changed_indices = Vec::new();

        for i in 0..16 {
            let idx = offset + i;
            if idx >= inspect_len {
                break;
            }
            let lb = left.get(idx).copied();
            let rb = right.get(idx).copied();
            if lb != rb {
                diff_byte_count += 1;
                changed_indices.push(i);
            }
            left_hex.push(lb);
            right_hex.push(rb);
        }

        // Include first 32 rows or any row with differences to keep payload super compact
        if !changed_indices.is_empty() || offset < 512 {
            rows.push(HexDiffRow {
                offset,
                left_hex,
                right_hex,
                changed_indices,
            });
        }
    }

    ComparatorOutput::Hex {
        left_size: left.len(),
        right_size: right.len(),
        diff_byte_count,
        rows,
        truncated,
    }
}

/// Built-in CSV / TSV table diff comparator.
pub fn compare_csv_table(file_path: &str, left: &[u8], right: &[u8]) -> ComparatorOutput {
    let delim = if file_path.ends_with(".tsv") { '\t' } else { ',' };
    let left_rows = parse_delimited(&String::from_utf8_lossy(left), delim);
    let right_rows = parse_delimited(&String::from_utf8_lossy(right), delim);

    let headers = right_rows
        .first()
        .or_else(|| left_rows.first())
        .cloned()
        .unwrap_or_default();

    let max_rows = left_rows.len().max(right_rows.len()).min(1000);
    let mut rows = Vec::new();

    for i in 1..max_rows {
        let l = left_rows.get(i).cloned().unwrap_or_default();
        let r = right_rows.get(i).cloned().unwrap_or_default();
        if l.is_empty() && !r.is_empty() {
            rows.push(TableDiffRow {
                row_index: i,
                kind: "added".into(),
                left_cells: l,
                right_cells: r,
                changed_cols: Vec::new(),
            });
        } else if !l.is_empty() && r.is_empty() {
            rows.push(TableDiffRow {
                row_index: i,
                kind: "removed".into(),
                left_cells: l,
                right_cells: r,
                changed_cols: Vec::new(),
            });
        } else {
            let max_c = l.len().max(r.len());
            let mut changed_cols = Vec::new();
            for c in 0..max_c {
                if l.get(c).map(|s| s.as_str()).unwrap_or("") != r.get(c).map(|s| s.as_str()).unwrap_or("") {
                    changed_cols.push(c);
                }
            }
            let kind = if changed_cols.is_empty() { "unchanged" } else { "modified" };
            rows.push(TableDiffRow {
                row_index: i,
                kind: kind.into(),
                left_cells: l,
                right_cells: r,
                changed_cols,
            });
        }
    }

    ComparatorOutput::Table { headers, rows }
}

fn parse_delimited(text: &str, delim: char) -> Vec<Vec<String>> {
    text.lines()
        .take(1001)
        .map(|line| {
            let mut cells = Vec::new();
            let mut cur = String::new();
            let mut in_quotes = false;
            for ch in line.chars() {
                if ch == '"' {
                    in_quotes = !in_quotes;
                } else if ch == delim && !in_quotes {
                    cells.push(cur.trim().to_string());
                    cur.clear();
                } else {
                    cur.push(ch);
                }
            }
            cells.push(cur.trim().to_string());
            cells
        })
        .collect()
}
