use crate::models::EventContext;
use chrono::Utc;
use std::collections::HashMap;

/// Builds the full dictionary of `{{placeholder}}` variables for safe argv/template expansion.
pub fn build_placeholder_map(
    ctx: &EventContext,
    rule_name: &str,
    diff_temp_file: Option<&str>,
) -> HashMap<String, String> {
    let mut map = HashMap::new();
    map.insert("repo.name".into(), ctx.repo_name.clone());
    map.insert("repo.path".into(), ctx.repo_path.clone());
    map.insert("branch".into(), ctx.branch.clone());
    map.insert("remote".into(), ctx.remote.clone().unwrap_or_default());
    map.insert("commit.sha".into(), ctx.commit_sha.clone().unwrap_or_default());
    map.insert(
        "commit.short_sha".into(),
        ctx.commit_short_sha.clone().unwrap_or_default(),
    );
    map.insert(
        "commit.author".into(),
        ctx.commit_author.clone().unwrap_or_default(),
    );
    map.insert(
        "commit.email".into(),
        ctx.commit_email.clone().unwrap_or_default(),
    );
    map.insert(
        "commit.subject".into(),
        ctx.commit_subject.clone().unwrap_or_default(),
    );
    map.insert(
        "commit.message".into(),
        ctx.commit_message.clone().unwrap_or_default(),
    );
    map.insert("files.changed".into(), ctx.changed_files.join(","));
    map.insert(
        "files.changed_lines".into(),
        ctx.changed_files.join("\n"),
    );
    map.insert(
        "files.changed_json".into(),
        serde_json::to_string(&ctx.changed_files).unwrap_or_else(|_| "[]".into()),
    );
    map.insert("files.count".into(), ctx.changed_files.len().to_string());
    map.insert(
        "diff.temp_file".into(),
        diff_temp_file.unwrap_or_default().to_string(),
    );
    let preview: String = ctx.diff_text.chars().take(6000).collect();
    map.insert("diff.preview".into(), preview);
    map.insert(
        "match.pattern".into(),
        ctx.matched_pattern.clone().unwrap_or_default(),
    );
    map.insert("match.lines".into(), ctx.matched_lines.join("\n"));
    map.insert("rule.name".into(), rule_name.to_string());
    map.insert("timestamp".into(), Utc::now().to_rfc3339());
    map
}

/// Replaces `{{key}}` tokens using exact string lookup — never invokes a shell!
pub fn expand_template(template: &str, vars: &HashMap<String, String>) -> String {
    let mut out = template.to_string();
    for (k, v) in vars {
        let token = format!("{{{{{}}}}}", k);
        if out.contains(&token) {
            out = out.replace(&token, v);
        }
    }
    out
}

pub fn available_placeholders() -> Vec<(&'static str, &'static str)> {
    vec![
        ("{{repo.name}}", "Repository directory name"),
        ("{{repo.path}}", "Absolute path to the repository"),
        ("{{branch}}", "Branch name (e.g. main or origin/main)"),
        ("{{remote}}", "Remote name (if triggered by remote fetch)"),
        ("{{commit.sha}}", "Full 40-char commit SHA"),
        ("{{commit.short_sha}}", "Short 7-char commit SHA"),
        ("{{commit.author}}", "Commit author name"),
        ("{{commit.email}}", "Commit author email"),
        ("{{commit.subject}}", "Commit first-line subject"),
        ("{{commit.message}}", "Full commit message"),
        ("{{files.changed}}", "Comma-separated list of changed files"),
        ("{{files.changed_json}}", "JSON array of changed file paths"),
        ("{{files.count}}", "Number of changed files"),
        ("{{diff.temp_file}}", "Temp file path containing the full patch diff"),
        ("{{diff.preview}}", "First 6,000 characters of the unified diff"),
        ("{{match.pattern}}", "Diff regex pattern that matched"),
        ("{{match.lines}}", "Specific diff lines matching the pattern"),
        ("{{rule.name}}", "Name of the workflow rule"),
        ("{{timestamp}}", "ISO-8601 UTC timestamp"),
    ]
}
