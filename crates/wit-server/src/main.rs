mod routes;
mod state;

use clap::Parser;
use state::AppState;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::sync::broadcast;
use tracing::info;
use tracing_subscriber::EnvFilter;
use wit_automation::{AutomationDaemon, LiveEvent, WitStore};
use wit_core::GitEngine;
use wit_plugins::PluginManager;

#[derive(Parser, Debug)]
#[command(name = "wit", version, about = "wit — High-performance Web Git Client")]
struct Cli {
    /// Host interface to bind
    #[arg(long, default_value = "127.0.0.1")]
    host: String,

    /// TCP port to listen on
    #[arg(short, long, default_value_t = 4747)]
    port: u16,

    /// Optional Git repository path to open immediately
    #[arg(short, long)]
    repo: Option<PathBuf>,

    /// Data directory for SQLite state and user plugins
    #[arg(long)]
    data_dir: Option<PathBuf>,

    /// Enable Automation Mode on startup
    #[arg(long, default_value_t = false)]
    automation: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("wit=info,info")),
        )
        .compact()
        .init();

    let cli = Cli::parse();

    let data_dir = cli.data_dir.unwrap_or_else(|| {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("wit")
    });
    std::fs::create_dir_all(&data_dir)?;

    let user_plugins_dir = data_dir.join("plugins");
    std::fs::create_dir_all(&user_plugins_dir)?;

    let mut plugin_dirs = vec![user_plugins_dir];
    if let Ok(cwd) = std::env::current_dir() {
        let local_plugins = cwd.join("plugins");
        if local_plugins.exists() {
            plugin_dirs.push(local_plugins);
        }
    }

    let db_path = data_dir.join("wit.db");
    let store = Arc::new(WitStore::open(&db_path)?);
    if cli.automation {
        let mut cfg = store.get_automation_config();
        cfg.enabled = true;
        let _ = store.save_automation_config(&cfg);
    }

    let git = GitEngine::new();
    let plugins = Arc::new(PluginManager::new(plugin_dirs));
    let (events_tx, _) = broadcast::channel::<LiveEvent>(256);
    let daemon = AutomationDaemon::new(git.clone(), store.clone(), events_tx.clone());

    // Resolve default repository (CLI --repo or current working dir if inside a git repo)
    let candidate_repo = cli.repo.or_else(|| std::env::current_dir().ok());
    let mut default_repo = None;
    if let Some(ref p) = candidate_repo {
        if let Ok(info) = git.inspect_repo(p).await {
            let _ = store.upsert_recent_repo(&info.path, &info.name);
            let pb = PathBuf::from(&info.path);
            daemon.watch_repo(pb.clone());
            default_repo = Some(pb);
        }
    }

    // Also watch previously opened repositories
    for (rpath, _, _, watch_enabled) in store.list_recent_repos() {
        if watch_enabled {
            let pb = PathBuf::from(&rpath);
            if pb.exists() {
                daemon.watch_repo(pb);
            }
        }
    }

    daemon.start_background_loop();

    let started_at = Instant::now();

    // Lightweight self-process telemetry broadcaster (updates every 3s, measures ONLY our own PID!)
    {
        let tx = events_tx.clone();
        let store_c = store.clone();
        let daemon_c = daemon.clone();
        tokio::spawn(async move {
            let pid = Pid::from_u32(std::process::id());
            let mut sys = System::new();
            let refresh = ProcessRefreshKind::nothing().with_memory().with_cpu();
            loop {
                tokio::time::sleep(Duration::from_secs(3)).await;
                sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), false, refresh);
                if let Some(proc_info) = sys.process(pid) {
                    let rss_mb = (proc_info.memory() as f64) / (1024.0 * 1024.0);
                    let cpu_percent = proc_info.cpu_usage();
                    let _ = tx.send(LiveEvent::SystemStats {
                        rss_mb: (rss_mb * 10.0).round() / 10.0,
                        cpu_percent: (cpu_percent * 10.0).round() / 10.0,
                        automation_enabled: store_c.get_automation_config().enabled,
                        watched_repos: daemon_c.watched_count(),
                        uptime_secs: started_at.elapsed().as_secs(),
                    });
                }
            }
        });
    }

    let dev_web_dist = std::env::current_dir()
        .ok()
        .map(|d| d.join("web").join("dist"))
        .filter(|d| d.exists());

    let state = AppState {
        git,
        plugins,
        store,
        daemon,
        events: events_tx,
        started_at,
        default_repo,
        dev_web_dist,
    };

    let app = routes::build_router(state);
    let addr: SocketAddr = format!("{}:{}", cli.host, cli.port).parse()?;
    info!("wit server listening at http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}
