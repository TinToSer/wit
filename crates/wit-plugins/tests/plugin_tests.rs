use wit_plugins::{CompareRequest, ComparatorOutput, PluginManager};

#[tokio::test]
async fn test_plugin_matching_and_semantic_comparators() {
    let tmp = tempfile::tempdir().unwrap();
    let mgr = PluginManager::new(vec![tmp.path().to_path_buf()]);

    // PNG magic bytes should rank Visual Image Comparator #1
    let png_matches = mgr.match_for_file("assets/logo.png", "image/png", "89504E470D0A1A0A");
    assert_eq!(png_matches[0].id, "builtin.image-diff");

    // JSON should match semantic diff above text fallback
    let json_matches = mgr.match_for_file("config.json", "application/json", "");
    assert_eq!(json_matches[0].id, "builtin.json-semantic");

    // Semantic JSON diff ignores key ordering & reports exact field changes
    let out = mgr
        .run_compare(CompareRequest {
            plugin_id: "builtin.json-semantic".into(),
            file_path: "config.json".into(),
            left_label: "HEAD".into(),
            right_label: "WORKTREE".into(),
            left_bytes: br#"{"b": 2, "a": 1, "nested": {"ok": true}}"#.to_vec(),
            right_bytes: br#"{"a": 1, "b": 3, "c": "added", "nested": {"ok": true}}"#.to_vec(),
            base_bytes: None,
        })
        .await
        .unwrap();

    match out {
        ComparatorOutput::SemanticTree { entries, .. } => {
            assert_eq!(entries.len(), 2);
            assert!(entries.iter().any(|e| e.path == "$.b" && e.kind == "modified"));
            assert!(entries.iter().any(|e| e.path == "$.c" && e.kind == "added"));
        }
        _ => panic!("Expected SemanticTree output"),
    }

    // Hex comparator detects exact differing byte count
    let hex = mgr
        .run_compare(CompareRequest {
            plugin_id: "builtin.hex-diff".into(),
            file_path: "firmware.bin".into(),
            left_label: "v1".into(),
            right_label: "v2".into(),
            left_bytes: vec![0x00, 0x01, 0x02, 0x03],
            right_bytes: vec![0x00, 0xFF, 0x02, 0xAA],
            base_bytes: None,
        })
        .await
        .unwrap();
    match hex {
        ComparatorOutput::Hex { diff_byte_count, .. } => assert_eq!(diff_byte_count, 2),
        _ => panic!("Expected Hex output"),
    }
}
