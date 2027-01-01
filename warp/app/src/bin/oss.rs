// On Windows, we don't want to display a console window when the application is running in release
// builds. See https://doc.rust-lang.org/reference/runtime.html#the-windows_subsystem-attribute.
#![cfg_attr(feature = "release_bundle", windows_subsystem = "windows")]

use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::Result;
use warp_core::AppId;
use warp_core::channel::{Channel, ChannelConfig, ChannelState, OzConfig, WarpServerConfig};

/// True when this build targets the embedded warp-server stack (compile-time
/// `embedded_warp_stack` feature, or `WARP_EMBEDDED=1` at runtime). Mirrors
/// `ChannelState::is_embedded_warp_stack`.
fn embedded_enabled() -> bool {
    cfg!(feature = "embedded_warp_stack")
        || std::env::var("WARP_EMBEDDED").ok().as_deref() == Some("1")
}

fn gateway_port() -> u16 {
    std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080)
}

fn port_open(port: u16) -> bool {
    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    TcpStream::connect_timeout(&addr, Duration::from_millis(250)).is_ok()
}

/// Locate the bundled `warp-server` sidecar: `$WARP_SERVER_BIN`, then
/// `Contents/Resources/warp-server` next to the running binary, then a dev
/// build under `server/target/{release,debug}` in an ancestor directory.
fn find_sidecar() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("WARP_SERVER_BIN") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;
    let bundled = exe_dir.join("../Resources/warp-server");
    if bundled.is_file() {
        return Some(bundled);
    }
    let sibling = exe_dir.join("warp-server");
    if sibling.is_file() {
        return Some(sibling);
    }
    let mut dir = exe_dir.to_path_buf();
    while dir.pop() {
        for profile in ["release", "debug"] {
            let p = dir.join("server/target").join(profile).join("warp-server");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn embedded_data_dir() -> PathBuf {
    if let Ok(d) = std::env::var("WARP_DATA_DIR") {
        return PathBuf::from(d);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    #[cfg(target_os = "macos")]
    {
        PathBuf::from(home).join("Library/Application Support/WarpOss/embedded-server")
    }
    #[cfg(not(target_os = "macos"))]
    {
        PathBuf::from(home).join(".local/share/warp-oss/embedded-server")
    }
}

fn sidecar_pidfile(data_dir: &std::path::Path) -> PathBuf {
    data_dir.join("warp-server.pid")
}

#[cfg(unix)]
fn pid_alive(pid: u32) -> bool {
    // SAFETY: signal 0 only probes existence; no signal is delivered.
    unsafe { libc::kill(pid as libc::pid_t, 0) == 0 }
}

#[cfg(not(unix))]
fn pid_alive(_pid: u32) -> bool {
    false
}

/// True when `pid` currently runs a `warp-server` binary. Guards against pid
/// reuse killing an unrelated process that recycled a stale pidfile entry.
fn pid_is_warp_server(pid: u32) -> bool {
    let out = Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "command="])
        .output();
    match out {
        Ok(out) => String::from_utf8_lossy(&out.stdout).contains("warp-server"),
        Err(_) => false,
    }
}

/// Kill a sidecar left behind by a previous GUI run. The GUI only kills its
/// sidecar on a clean `warp::run()` return, so a crash or SIGKILL orphans the
/// server: it keeps holding the gateway port (so the next GUI "adopts" it and
/// never respawns) and the data-dir DB lock, and can spin indefinitely
/// serving nobody. A pidfile this binary wrote itself is the only thing we
/// kill — an externally managed stack never writes one and is adopted as
/// before.
fn kill_stale_sidecar(data_dir: &std::path::Path) {
    let pidfile = sidecar_pidfile(data_dir);
    let Ok(content) = std::fs::read_to_string(&pidfile) else {
        return;
    };
    let _ = std::fs::remove_file(&pidfile);
    let Ok(pid) = content.trim().parse::<u32>() else {
        return;
    };
    if pid == std::process::id() || !pid_alive(pid) || !pid_is_warp_server(pid) {
        return;
    }
    eprintln!("warp-oss: killing stale embedded warp-server (pid {pid}) from previous run");
    #[cfg(unix)]
    {
        // SAFETY: pid verified alive and running warp-server above.
        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGTERM);
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while pid_alive(pid) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        if pid_alive(pid) {
            // SAFETY: pid verified alive and running warp-server above.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGKILL);
            }
        }
    }
}

/// Spawn the bundled warp-server sidecar unless something already serves the
/// gateway port (externally managed stack). Waits (bounded) for the port to
/// accept connections so first paint does not race server startup.
fn spawn_embedded_server() -> Option<Child> {
    if !embedded_enabled() {
        return None;
    }
    let data_dir = embedded_data_dir();
    kill_stale_sidecar(&data_dir);
    let port = gateway_port();
    if port_open(port) {
        eprintln!("warp-oss: embedded server already on port {port}, not spawning sidecar");
        return None;
    }
    let bin = find_sidecar()?;
    if let Err(e) = std::fs::create_dir_all(&data_dir) {
        eprintln!(
            "warp-oss: cannot create embedded data dir {}: {e}",
            data_dir.display()
        );
        return None;
    }
    let log_path = data_dir.join("warp-server.log");
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();
    let mut cmd = Command::new(&bin);
    cmd.current_dir(&data_dir)
        .env("WARP_EMBEDDED", "1")
        .env("PORT", port.to_string())
        .env("WARP_DATA_DIR", &data_dir)
        .env(
            "WARP_SERVER_TOKEN",
            std::env::var("WARP_SERVER_TOKEN").unwrap_or_else(|_| "dev-embedded-token".into()),
        )
        .env(
            "SERVER_ROOT_URL",
            std::env::var("SERVER_ROOT_URL").unwrap_or_else(|_| format!("http://127.0.0.1:{port}")),
        )
        .stdin(Stdio::null());
    if let Some(log) = log {
        let err = log.try_clone().ok();
        cmd.stdout(log);
        if let Some(err) = err {
            cmd.stderr(err);
        }
    }
    match cmd.spawn() {
        Ok(child) => {
            eprintln!(
                "warp-oss: spawned embedded warp-server {} (pid {}, data {}, log {})",
                bin.display(),
                child.id(),
                data_dir.display(),
                log_path.display()
            );
            let _ = std::fs::write(sidecar_pidfile(&data_dir), child.id().to_string());
            let deadline = Instant::now() + Duration::from_secs(60);
            while Instant::now() < deadline {
                if port_open(port) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            Some(child)
        }
        Err(e) => {
            eprintln!(
                "warp-oss: failed to spawn warp-server {}: {e}",
                bin.display()
            );
            None
        }
    }
}

// Simple wrapper around warp::run() for Warp OSS builds.
fn main() -> Result<()> {
    let mut config = ChannelConfig {
        app_id: AppId::new("dev", "warp", "WarpOss"),
        logfile_name: "warp-oss.log".into(),
        server_config: WarpServerConfig::production(),
        oz_config: OzConfig::production(),
        telemetry_config: None,
        crash_reporting_config: None,
        autoupdate_config: None,
        mcp_static_config: None,
    };
    ChannelState::apply_embedded_warp_stack_to_config(&mut config);
    let mut state = ChannelState::new(Channel::Oss, config);
    if cfg!(debug_assertions) {
        state = state.with_additional_features(warp_features::DEBUG_FLAGS);
    }
    ChannelState::set(state);

    let mut embedded_server = spawn_embedded_server();
    let result = warp::run();
    if let Some(child) = embedded_server.as_mut() {
        let _ = child.kill();
        let _ = child.wait();
        let _ = std::fs::remove_file(sidecar_pidfile(&embedded_data_dir()));
    }
    result
}

// If we're not using an external plist, embed the following as the Info.plist.
#[cfg(all(not(feature = "extern_plist"), target_os = "macos"))]
embed_plist::embed_info_plist_bytes!(r#"
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE plist PUBLIC "-//Apple Computer//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
    <plist version="1.0">
    <dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>English</string>
    <key>CFBundleDisplayName</key>
    <string>WarpOss</string>
    <key>CFBundleExecutable</key>
    <string>warp-oss</string>
    <key>CFBundleIdentifier</key>
    <string>dev.warp.WarpOss</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>WarpOss</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.developer-tools</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>UIDesignRequiresCompatibility</key>
    <true/>
    <key>CFBundleURLTypes</key>
    <array><dict><key>CFBundleURLName</key><string>Custom App</string><key>CFBundleURLSchemes</key><array><string>warposs</string></array></dict></array>
    <key>NSHumanReadableCopyright</key>
    <string>© 2026, Denver Technologies, Inc</string>
    </dict>
    </plist>
"#.as_bytes());
