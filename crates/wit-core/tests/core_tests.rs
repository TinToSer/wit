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
