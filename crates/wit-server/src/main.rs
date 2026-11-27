mod routes;
mod state;

use clap::Parser;
use state::AppState;
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::sync::broadcast;
use tracing_subscriber::EnvFilter;
use wit_automation::{AutomationDaemon, LiveEvent, WitStore};
use wit_core::GitEngine;
use wit_plugins::PluginManager;

#[derive(Parser, Debug)]
#[command(name = "wit", version, about = "wit — High-Performance Web Git Client")]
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

    /// Automatically open the Web UI in the default browser
    #[arg(long, default_value_t = false)]
    open: bool,

    /// Suppress the ASCII startup banner
    #[arg(long, default_value_t = false)]
    no_banner: bool,
}

#[cfg(windows)]
fn enable_windows_ansi() {
    use std::ffi::c_void;
    const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5; // -11i32 as u32
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    unsafe extern "system" {
        fn GetStdHandle(nStdHandle: u32) -> *mut c_void;
        fn GetConsoleMode(hConsoleHandle: *mut c_void, lpMode: *mut u32) -> i32;
        fn SetConsoleMode(hConsoleHandle: *mut c_void, dwMode: u32) -> i32;
        fn SetConsoleOutputCP(wCodePageID: u32) -> i32;
    }
    unsafe {
        let _ = SetConsoleOutputCP(65001); // UTF-8
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode: u32 = 0;
        if GetConsoleMode(handle, &mut mode) != 0 {
            let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
}

#[cfg(not(windows))]
fn enable_windows_ansi() {}

fn print_startup_banner(
    url: &str,
    repo: Option<&PathBuf>,
    automation_enabled: bool,
    plugin_count: usize,
    watched_repos: usize,
) {
    enable_windows_ansi();

    const CYAN: &str = "\x1b[38;2;56;189;248m";
    const VIOLET: &str = "\x1b[38;2;167;139;250m";
    const EMERALD: &str = "\x1b[38;2;52;211;153m";
    const AMBER: &str = "\x1b[38;2;251;191;36m";
    const BOLD: &str = "\x1b[1m";
    const DIM: &str = "\x1b[2m";
    const RESET: &str = "\x1b[0m";

    let ver = env!("CARGO_PKG_VERSION");
    let repo_display = repo
        .map(|p| truncate_mid(&p.to_string_lossy(), 44))
        .unwrap_or_else(|| "None (open or clone in Web UI)".to_string());
    let auto_display = if automation_enabled {
        format!("{EMERALD}ACTIVE{RESET} {DIM}(auto-fetch + FS watcher){RESET}")
    } else {
        format!("{AMBER}STANDBY{RESET} {DIM}(toggle in UI or --automation){RESET}")
    };

    let mut out = std::io::stdout().lock();
    let _ = writeln!(out);
    let _ = writeln!(out, "  {CYAN}{BOLD}██╗    ██╗{VIOLET}██╗{EMERALD}████████╗{RESET}");
    let _ = writeln!(out, "  {CYAN}{BOLD}██║    ██║{VIOLET}██║{EMERALD}╚══██╔══╝{RESET}   {BOLD}wit v{ver}{RESET} {DIM}— High-Performance Web Git Client{RESET}");
    let _ = writeln!(out, "  {CYAN}{BOLD}██║ █╗ ██║{VIOLET}██║{EMERALD}   ██║   {RESET}   {DIM}Rust · gitoxide · imara-diff · wasmi · Svelte 5{RESET}");
    let _ = writeln!(out, "  {CYAN}{BOLD}██║███╗██║{VIOLET}██║{EMERALD}   ██║   {RESET}");
    let _ = writeln!(out, "  {CYAN}{BOLD}╚███╔███╔╝{VIOLET}██║{EMERALD}   ██║   {RESET}   {EMERALD}●{RESET} {DIM}100% Free Commercial MIT · Minimal RAM/CPU{RESET}");
    let _ = writeln!(out, "  {CYAN}{BOLD} ╚══╝╚══╝ {VIOLET}╚═╝{EMERALD}   ╚═╝   {RESET}");
    let _ = writeln!(out);
    let _ = writeln!(out, "  {DIM}──────────────────────────────────────────────────────────────────{RESET}");
    let _ = writeln!(out, "  {CYAN}│{RESET}  {BOLD}Web UI      {CYAN}➜{RESET}  {CYAN}{BOLD}{url}{RESET}");
    let _ = writeln!(out, "  {VIOLET}│{RESET}  {BOLD}Repository  {VIOLET}➜{RESET}  {repo_display}");
    let _ = writeln!(out, "  {EMERALD}│{RESET}  {BOLD}Automation  {EMERALD}➜{RESET}  {auto_display}");
    let _ = writeln!(out, "  {AMBER}│{RESET}  {BOLD}Plugins     {AMBER}➜{RESET}  {plugin_count} file comparator(s) loaded · watching {watched_repos} repo(s)");
    let _ = writeln!(out, "  {DIM}│{RESET}  {BOLD}Shortcuts   {DIM}➜  Ctrl+K Command Palette · Ctrl+C to stop server{RESET}");
    let _ = writeln!(out, "  {DIM}──────────────────────────────────────────────────────────────────{RESET}");
    let _ = writeln!(out);
    let _ = out.flush();
}

fn truncate_mid(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    let keep = (max_chars.saturating_sub(3)) / 2;
    let start: String = chars[..keep].iter().collect();
    let end: String = chars[chars.len() - keep..].iter().collect();
    format!("{}...{}", start, end)
}

fn open_in_browser(url: &str) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("wit=warn,warn")),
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

    // Lightweight self-process telemetry broadcaster (updates every 3s, measures ONLY our own PID)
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

    let plugin_count = plugins.list().len();
    let watched_repos = daemon.watched_count();
    let automation_enabled = store.get_automation_config().enabled;

    let state = AppState {
        git,
        plugins,
        store,
        daemon,
        events: events_tx,
        started_at,
        default_repo: default_repo.clone(),
        dev_web_dist,
    };

    let app = routes::build_router(state);
    let addr: SocketAddr = format!("{}:{}", cli.host, cli.port).parse()?;
    let url = format!("http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;

    if !cli.no_banner {
        print_startup_banner(
            &url,
            default_repo.as_ref(),
            automation_enabled,
            plugin_count,
            watched_repos,
        );
    }

    if cli.open {
        open_in_browser(&url);
    }

    axum::serve(listener, app).await?;
    Ok(())
}
