use crate::models::{AiAnnotation, AutomationConfig, RuleRunRecord, WorkflowRule};
use anyhow::Result;
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

pub struct WitStore {
    conn: Mutex<Connection>,
}

impl WitStore {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS recent_repos (
                path TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                last_opened INTEGER NOT NULL,
                watch_enabled INTEGER NOT NULL DEFAULT 1
            );

            CREATE TABLE IF NOT EXISTS workflow_rules (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS rule_runs (
                id TEXT PRIMARY KEY,
                rule_id TEXT NOT NULL,
                repo_path TEXT NOT NULL,
                started_at INTEGER NOT NULL,
                json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_runs_started ON rule_runs(started_at DESC);

            CREATE TABLE IF NOT EXISTS ai_annotations (
                id TEXT PRIMARY KEY,
                repo_path TEXT NOT NULL,
                commit_sha TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_ai_repo_commit ON ai_annotations(repo_path, commit_sha);

            CREATE TABLE IF NOT EXISTS seen_remote_refs (
                repo_path TEXT NOT NULL,
                ref_name TEXT NOT NULL,
                sha TEXT NOT NULL,
                updated_at INTEGER NOT NULL,
                PRIMARY KEY (repo_path, ref_name)
            );
            ",
        )?;

        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    // ---- Automation Settings ----

    pub fn get_automation_config(&self) -> AutomationConfig {
        let conn = self.conn.lock().unwrap();
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'automation_config'",
                [],
                |row| row.get(0),
            )
            .optional()
            .ok()
            .flatten();

        val.and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_automation_config(&self, cfg: &AutomationConfig) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(cfg)?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('automation_config', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    // ---- Recent / Watched Repositories ----

    pub fn upsert_recent_repo(&self, path: &str, name: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO recent_repos (path, name, last_opened, watch_enabled)
             VALUES (?1, ?2, ?3, 1)
             ON CONFLICT(path) DO UPDATE SET name = excluded.name, last_opened = excluded.last_opened",
            params![path, name, now],
        )?;
        Ok(())
    }

    pub fn list_recent_repos(&self) -> Vec<(String, String, i64, bool)> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT path, name, last_opened, watch_enabled FROM recent_repos ORDER BY last_opened DESC LIMIT 30",
        ) {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)? != 0,
                ))
            })
            .ok();
        match rows {
            Some(iter) => iter.filter_map(|x| x.ok()).collect(),
            None => Vec::new(),
        }
    }

    pub fn remove_recent_repo(&self, path: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM recent_repos WHERE path = ?1", params![path])?;
        Ok(())
    }

    // ---- Workflow Rules ----

    pub fn list_rules(&self) -> Vec<WorkflowRule> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare("SELECT json FROM workflow_rules ORDER BY updated_at DESC") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).ok();
        match rows {
            Some(iter) => iter
                .filter_map(|r| r.ok())
                .filter_map(|j| serde_json::from_str::<WorkflowRule>(&j).ok())
                .collect(),
            None => Vec::new(),
        }
    }

    pub fn get_rule(&self, id: &str) -> Option<WorkflowRule> {
        let conn = self.conn.lock().unwrap();
        let raw: Option<String> = conn
            .query_row("SELECT json FROM workflow_rules WHERE id = ?1", params![id], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        raw.and_then(|j| serde_json::from_str(&j).ok())
    }

    pub fn upsert_rule(&self, rule: &WorkflowRule) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(rule)?;
        conn.execute(
            "INSERT INTO workflow_rules (id, json, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json, updated_at = excluded.updated_at",
            params![rule.id, json, rule.updated_at],
        )?;
        Ok(())
    }

    pub fn delete_rule(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM workflow_rules WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ---- Rule Run History ----

    pub fn save_run(&self, run: &RuleRunRecord) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(run)?;
        conn.execute(
            "INSERT INTO rule_runs (id, rule_id, repo_path, started_at, json)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            params![run.id, run.rule_id, run.repo_path, run.started_at, json],
        )?;
        // Prune old runs beyond 500 to keep DB tiny
        let _ = conn.execute(
            "DELETE FROM rule_runs WHERE id NOT IN (SELECT id FROM rule_runs ORDER BY started_at DESC LIMIT 500)",
            [],
        );
        Ok(())
    }

    pub fn list_runs(&self, limit: usize) -> Vec<RuleRunRecord> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare("SELECT json FROM rule_runs ORDER BY started_at DESC LIMIT ?1") {
            Ok(s) => s,
            Err(_) => return Vec::new(),
        };
        let rows = stmt.query_map(params![limit as i64], |r| r.get::<_, String>(0)).ok();
        match rows {
            Some(iter) => iter
                .filter_map(|r| r.ok())
                .filter_map(|j| serde_json::from_str::<RuleRunRecord>(&j).ok())
                .collect(),
            None => Vec::new(),
        }
    }

    // ---- AI Annotations ----

    pub fn save_annotation(&self, ann: &AiAnnotation) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(ann)?;
        conn.execute(
            "INSERT INTO ai_annotations (id, repo_path, commit_sha, created_at, json)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            params![ann.id, ann.repo_path, ann.commit_sha, ann.created_at, json],
        )?;
        Ok(())
    }

    pub fn list_annotations(&self, repo_path: Option<&str>, commit_sha: Option<&str>) -> Vec<AiAnnotation> {
        let conn = self.conn.lock().unwrap();
        let mut results = Vec::new();
        match (repo_path, commit_sha) {
            (Some(rp), Some(sha)) => {
                if let Ok(mut stmt) = conn.prepare(
                    "SELECT json FROM ai_annotations WHERE repo_path = ?1 AND commit_sha = ?2 ORDER BY created_at DESC",
                ) {
                    if let Ok(rows) = stmt.query_map(params![rp, sha], |r| r.get::<_, String>(0)) {
                        for j in rows.flatten() {
                            if let Ok(a) = serde_json::from_str(&j) {
                                results.push(a);
                            }
                        }
                    }
                }
            }
            (Some(rp), None) => {
                if let Ok(mut stmt) = conn.prepare(
                    "SELECT json FROM ai_annotations WHERE repo_path = ?1 ORDER BY created_at DESC LIMIT 200",
                ) {
                    if let Ok(rows) = stmt.query_map(params![rp], |r| r.get::<_, String>(0)) {
                        for j in rows.flatten() {
                            if let Ok(a) = serde_json::from_str(&j) {
                                results.push(a);
                            }
                        }
                    }
                }
            }
            _ => {
                if let Ok(mut stmt) =
                    conn.prepare("SELECT json FROM ai_annotations ORDER BY created_at DESC LIMIT 200")
                {
                    if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                        for j in rows.flatten() {
                            if let Ok(a) = serde_json::from_str(&j) {
                                results.push(a);
                            }
                        }
                    }
                }
            }
        }
        results
    }

    pub fn delete_annotation(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM ai_annotations WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ---- Remote Ref Watermarks (for deduplicating RemoteFetch triggers) ----

    pub fn get_seen_remote_refs(&self, repo_path: &str) -> HashMap<String, String> {
        let conn = self.conn.lock().unwrap();
        let mut map = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT ref_name, sha FROM seen_remote_refs WHERE repo_path = ?1",
        ) {
            if let Ok(rows) = stmt.query_map(params![repo_path], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            }) {
                for pair in rows.flatten() {
                    map.insert(pair.0, pair.1);
                }
            }
        }
        map
    }

    pub fn set_seen_remote_ref(&self, repo_path: &str, ref_name: &str, sha: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let now = Utc::now().timestamp();
        conn.execute(
            "INSERT INTO seen_remote_refs (repo_path, ref_name, sha, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(repo_path, ref_name) DO UPDATE SET sha = excluded.sha, updated_at = excluded.updated_at",
            params![repo_path, ref_name, sha, now],
        )?;
        Ok(())
    }
}
