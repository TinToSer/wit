use std::path::Path;
use wit_core::diff::{build_partial_patch, compute_file_diff};
use wit_core::graph::compute_graph_layout;
use wit_core::{CloneMode, CloneRequest, CommitNode, CommitQuery, GitEngine};

#[test]
fn test_diff_and_word_spans() {
    let old = b"fn hello() {\n    let x = 1;\n    println!(\"old\");\n}\n";
    let new = b"fn hello() {\n    let x = 2;\n    println!(\"new\");\n}\n";
    let diff = compute_file_diff("src/main.rs", None, "HEAD", "WORKTREE", old, new, 3);
    assert!(!diff.is_binary);
    assert_eq!(diff.stats.additions, 2);
    assert_eq!(diff.stats.deletions, 2);
    assert_eq!(diff.hunks.len(), 1);
    let patch = build_partial_patch("src/main.rs", &diff.hunks[0], None, false);
    assert!(patch.contains("-    let x = 1;"));
    assert!(patch.contains("+    let x = 2;"));
}

#[test]
fn test_graph_layout_merge_commit() {
    let mk = |sha: &str, parents: Vec<&str>| CommitNode {
        sha: sha.into(),
        short_sha: sha[..7.min(sha.len())].into(),
        parents: parents.into_iter().map(String::from).collect(),
        author_name: "Dev".into(),
        author_email: "dev@wit.local".into(),
        author_time: 1000,
        committer_name: "Dev".into(),
        committer_time: 1000,
        subject: "test".into(),
        body: String::new(),
        refs: Vec::new(),
        lane: 0,
        color_idx: 0,
        edges: Vec::new(),
        max_lanes: 1,
    };
    let mut commits = vec![
        mk("aaaaaaa1", vec!["bbbbbbb2", "ccccccc3"]),
        mk("ccccccc3", vec!["ddddddd4"]),
        mk("bbbbbbb2", vec!["ddddddd4"]),
        mk("ddddddd4", vec![]),
    ];
    let lanes = compute_graph_layout(&mut commits);
    assert!(lanes >= 2);
    assert_eq!(commits[0].lane, 0);
    assert_eq!(commits[1].lane, 1);
}

#[tokio::test]
async fn test_full_git_lifecycle_and_clone_modes() {
    let tmp = tempfile::tempdir().unwrap();
    let origin_dir = tmp.path().join("origin");
    let engine = GitEngine::new();

    let info = engine.init_repo(&origin_dir, Some("main")).await.unwrap();
    assert_eq!(info.head_branch.as_deref(), Some("main"));

    engine
        .run_git(&origin_dir, &["config", "user.name", "Wit Tester"])
        .await
        .unwrap();
    engine
        .run_git(&origin_dir, &["config", "user.email", "test@wit.dev"])
        .await
        .unwrap();
    engine
        .run_git(&origin_dir, &["config", "uploadpack.allowFilter", "true"])
        .await
        .unwrap();

    tokio::fs::write(origin_dir.join("hello.txt"), "line1\nline2\n")
        .await
        .unwrap();
    engine.stage_files(&origin_dir, &[]).await.unwrap();
    let sha1 = engine
        .commit(&origin_dir, "feat: initial commit", false, false, false)
        .await
        .unwrap();
    assert_eq!(sha1.len(), 40);

    tokio::fs::write(origin_dir.join("hello.txt"), "line1\nline2 updated\nline3\n")
        .await
        .unwrap();
    let st = engine.status(&origin_dir).await.unwrap();
    assert_eq!(st.unstaged.len(), 1);

    engine.stage_files(&origin_dir, &["hello.txt".into()]).await.unwrap();
    let sha2 = engine
        .commit(&origin_dir, "fix: update hello", false, false, false)
        .await
        .unwrap();
    assert_ne!(sha1, sha2);

    let graph = engine
        .commit_graph(&origin_dir, &CommitQuery::default())
        .await
        .unwrap();
    assert_eq!(graph.commits.len(), 2);

    // Clone with FullData
    let full_dest = tmp.path().join("clone_full");
    let (tx1, _rx1) = tokio::sync::mpsc::channel(32);
    let url = format!("file:///{}", origin_dir.to_string_lossy().replace('\\', "/"));
    engine
        .clone_repo(
            "job1".into(),
            CloneRequest {
                url: url.clone(),
                destination: full_dest.to_string_lossy().to_string(),
                mode: CloneMode::FullData,
                treeless: false,
                depth: None,
                branch: None,
                recurse_submodules: false,
            },
            tx1,
        )
        .await
        .unwrap();
    let full_info = engine.inspect_repo(Path::new(&full_dest)).await.unwrap();
    assert!(!full_info.is_partial_clone);

    // Clone with TreeOnly (--filter=blob:none)
    let tree_dest = tmp.path().join("clone_tree");
    let (tx2, _rx2) = tokio::sync::mpsc::channel(32);
    engine
        .clone_repo(
            "job2".into(),
            CloneRequest {
                url,
                destination: tree_dest.to_string_lossy().to_string(),
                mode: CloneMode::TreeOnly,
                treeless: false,
                depth: None,
                branch: None,
                recurse_submodules: false,
            },
            tx2,
        )
        .await
        .unwrap();
    let tree_info = engine.inspect_repo(Path::new(&tree_dest)).await.unwrap();
    assert!(tree_info.is_partial_clone);
    assert_eq!(tree_info.partial_filter.as_deref(), Some("blob:none"));
}

#[tokio::test]
async fn test_v02_compare_history_insights_patch_exec_and_traversal_guard() {
    let tmp = tempfile::tempdir().unwrap();
    let repo_dir = tmp.path().join("repo");
    let engine = GitEngine::new();

    engine.init_repo(&repo_dir, Some("main")).await.unwrap();
    engine
        .run_git(&repo_dir, &["config", "user.name", "Wit Tester"])
        .await
        .unwrap();
    engine
        .run_git(&repo_dir, &["config", "user.email", "tester@wit.dev"])
        .await
        .unwrap();

    tokio::fs::create_dir_all(repo_dir.join("src")).await.unwrap();
    tokio::fs::write(repo_dir.join("src/main.rs"), "fn main() {\n    println!(\"v1\");\n}\n")
        .await
        .unwrap();
    engine.stage_files(&repo_dir, &[]).await.unwrap();
    let sha1 = engine
        .commit(&repo_dir, "feat: add main.rs", false, false, false)
        .await
        .unwrap();

    tokio::fs::write(
        repo_dir.join("src/main.rs"),
        "fn main() {\n    println!(\"v2\");\n    println!(\"more\");\n}\n",
    )
    .await
    .unwrap();
    tokio::fs::write(repo_dir.join("README.md"), "# Wit Test\n")
        .await
        .unwrap();
    engine.stage_files(&repo_dir, &[]).await.unwrap();
    let sha2 = engine
        .commit(&repo_dir, "feat: upgrade main and docs", false, false, false)
        .await
        .unwrap();

    // Compare two refs
    let cmp = engine.compare_refs(&repo_dir, &sha1, &sha2).await.unwrap();
    assert_eq!(cmp.ahead_commits.len(), 1);
    assert_eq!(cmp.behind_commits.len(), 0);
    assert_eq!(cmp.files.len(), 2);
    assert!(cmp.stats.additions >= 2);

    // File history time-travel
    let hist = engine.file_history(&repo_dir, "src/main.rs", 20).await.unwrap();
    assert_eq!(hist.len(), 2);
    assert_eq!(hist[0].sha, sha2);
    assert_eq!(hist[1].sha, sha1);

    // Repository insights & pulse
    let insights = engine.repo_insights(&repo_dir).await.unwrap();
    assert_eq!(insights.total_commits, 2);
    assert_eq!(insights.total_contributors, 1);
    assert_eq!(insights.total_files, 2);
    assert!(!insights.heatmap.is_empty());
    assert_eq!(insights.file_churn[0].path, "src/main.rs");
    assert_eq!(insights.file_churn[0].touches, 2);
    assert!(insights.languages.iter().any(|l| l.language == "Rust"));

    // Patch export (single commit + range)
    let single_patch = engine.export_patch(&repo_dir, &sha2, None).await.unwrap();
    assert!(single_patch.contains("feat: upgrade main and docs"));
    assert!(single_patch.contains("+    println!(\"v2\");"));
    let range_patch = engine.export_patch(&repo_dir, &sha2, Some(&sha1)).await.unwrap();
    assert!(range_patch.contains("diff --git a/src/main.rs b/src/main.rs"));

    // Safe console exec (no shell)
    let exec_res = engine
        .exec_safe_git(&repo_dir, &["status".into(), "-sb".into()])
        .await
        .unwrap();
    assert_eq!(exec_res.exit_code, 0);
    assert!(exec_res.stdout.contains("## main"));

    // Path traversal guard must reject escaping repo root
    let err_blob = engine.read_blob(&repo_dir, "WORKTREE", "../outside.txt").await;
    assert!(err_blob.is_err());
    let err_discard = engine
        .discard_files(&repo_dir, &["../../etc/passwd".into()], true)
        .await;
    assert!(err_discard.is_err());
}
