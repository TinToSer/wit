use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::broadcast;
use wit_automation::*;
use wit_core::GitEngine;

#[tokio::test]
async fn test_rule_matching_placeholders_and_program_execution() {
    let tmp = tempfile::tempdir().unwrap();
    let db_path = tmp.path().join("test.db");
    let store = Arc::new(WitStore::open(&db_path).unwrap());
    let (tx, _rx) = broadcast::channel(32);
    let executor = RuleExecutor::new(GitEngine::new(), store.clone(), tx);

    let rule = WorkflowRule {
        id: "r1".into(),
        name: "Detect SQL migration drop".into(),
        description: "Test rule".into(),
        enabled: true,
        repo_path: None,
        trigger: TriggerKind::RemoteFetch,
        conditions: RuleConditions {
            branch_globs: vec!["main".into(), "release/*".into()],
            file_globs: vec!["migrations/*.sql".into()],
            commit_message_regex: None,
            author_regex: None,
            diff_pattern_regex: Some("(?i)DROP TABLE".into()),
            schedule_interval_secs: None,
        },
        actions: vec![WorkflowAction::Notify {
            title_template: "Alert {{branch}}".into(),
            body_template: "Commit {{commit.short_sha}} changed {{files.changed}}".into(),
            severity: "warning".into(),
        }],
        shortcut: None,
        created_at: 1,
        updated_at: 1,
    };
    store.upsert_rule(&rule).unwrap();
    assert_eq!(store.list_rules().len(), 1);

    let ctx = EventContext {
        repo_name: "demo".into(),
        repo_path: tmp.path().to_string_lossy().to_string(),
        trigger: TriggerKind::RemoteFetch,
        branch: "origin/release/v2".into(),
        remote: Some("origin".into()),
        commit_sha: Some("1234567890abcdef1234567890abcdef12345678".into()),
        commit_short_sha: Some("1234567".into()),
        commit_author: Some("Alice".into()),
        commit_email: Some("alice@wit.dev".into()),
        commit_subject: Some("migrate schema; echo unsafe".into()),
        commit_message: Some("migrate schema; echo unsafe".into()),
        changed_files: vec!["migrations/001_cleanup.sql".into()],
        diff_text: "+DROP TABLE legacy_users;\n".into(),
        matched_pattern: None,
        matched_lines: Vec::new(),
    };

    let sim = executor.simulate_or_execute(&rule, ctx.clone(), true, false).await;
    assert!(sim.condition_report.matched);
    assert_eq!(sim.condition_report.matched_diff_lines.len(), 1);
    assert_eq!(sim.planned_actions[0].command_preview, "Alert origin/release/v2");

    let run = executor.execute_rule(&rule, &ctx, false).await;
    assert_eq!(run.status, "success");
    assert_eq!(store.list_runs(10).len(), 1);

    // Ensure non-matching branch fails condition cleanly
    let mut non_match = ctx;
    non_match.branch = "feature/experiment".into();
    let rep = executor.evaluate_conditions(&rule, &non_match);
    assert!(!rep.matched);

    // Verify safe placeholder map does not alter or execute shell metacharacters
    let vars = template::build_placeholder_map(&non_match, "r", None);
    let expanded = template::expand_template("msg={{commit.subject}}", &vars);
    assert_eq!(expanded, "msg=migrate schema; echo unsafe");
    let _unused: HashMap<String, String> = vars;
}
