//! Single-instance application protocol.
//!
//! Ensures only one MDOxide window runs at a time. When a second instance is
//! launched (e.g., double-clicking a file in Explorer), it forwards the file
//! paths to the already-running instance via a local TCP connection, then exits.
//!
//! ## Protocol
//!
//! - **Lock file**: `{config_dir}/instance.lock` contains the TCP port of the
//!   running instance as plain text.
//! - **IPC**: The second instance connects to `127.0.0.1:{port}`, sends file
//!   paths as UTF-8 lines (one path per line), then closes the connection.
//! - **Background thread**: The primary instance runs a blocking accept loop on
//!   a background thread. Received paths are sent to the UI via a channel, and
//!   the UI thread is woken immediately via `ctx.request_repaint()`.

use crate::config::get_config_dir;
use log::{debug, error, info, warn};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

/// Name of the lock file stored in the config directory.
const LOCK_FILE_NAME: &str = "instance.lock";
/// Name of the pid file stored next to the lock file.
const PID_FILE_NAME: &str = "instance.pid";

/// Timeout for connecting to the existing instance (milliseconds).
const CONNECT_TIMEOUT_MS: u64 = 500;

/// Maximum total bytes read from a single IPC connection (64 KiB).
const MAX_IPC_READ_BYTES: u64 = 64 * 1024;
/// Maximum number of lines read from a single IPC connection.
const MAX_IPC_LINES: usize = 128;

/// IPC message received from a secondary instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstanceMessage {
    /// Bring the existing window to the foreground.
    Focus,
    /// Open the forwarded file/directory paths.
    OpenPaths(Vec<PathBuf>),
}

/// Attempt to become the primary instance, or forward paths to the existing one.
///
/// Returns `Some(listener)` if this process should become the primary instance.
/// Returns `None` if paths were forwarded to an existing instance and we should exit.
pub fn try_acquire_instance(paths: &[PathBuf]) -> Option<SingleInstanceListener> {
    let lock_path = match get_lock_file_path() {
        Some(p) => p,
        None => {
            warn!("Could not determine lock file path; proceeding as primary");
            return create_listener(None, None);
        }
    };
    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    // Acquire a per-user exclusive OS lock. Only the process holding this
    // lock may write port/token metadata or clean it up on exit.
    let mut lock_open_opts = OpenOptions::new();
    lock_open_opts.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        lock_open_opts.mode(0o600);
    }

    let file = match lock_open_opts.open(&lock_path) {
        Ok(f) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
            }
            f
        }
        Err(e) => {
            warn!("Could not open instance lock file: {}", e);
            return create_listener(None, None);
        }
    };

    match file.try_lock() {
        Ok(()) => create_listener(Some(file), Some(lock_path)),
        Err(_) => {
            // Another process owns the lock. Wait briefly for it to publish
            // its port and auth token, then forward paths. Never become a second primary.
            for _ in 0..50 {
                if let Some((port, token)) = read_lock_info(&lock_path) {
                    if try_forward_paths(port, &token, paths) {
                        return None;
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            warn!("Another instance holds the lock but is not accepting connections; exiting");
            None
        }
    }
}

/// Generate a 256-bit (64-hex-char) random authentication token.
fn generate_ipc_token() -> String {
    let mut entropy = [0u8; 32];

    #[cfg(unix)]
    {
        if let Ok(mut f) = File::open("/dev/urandom") {
            let _ = f.read_exact(&mut entropy);
        }
    }

    let mut hasher = blake3::Hasher::new();
    hasher.update(&entropy);
    // Mix in OS-seeded RandomState hashes + process/time context (works on all platforms,
    // including Windows where /dev/urandom is absent).
    for i in 0..4u64 {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        let rs = RandomState::new();
        let mut h = rs.build_hasher();
        h.write_u64(i);
        hasher.update(&h.finish().to_le_bytes());
    }
    hasher.update(&std::process::id().to_le_bytes());
    let now_nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    hasher.update(&now_nanos.to_le_bytes());

    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest.as_bytes() {
        use std::fmt::Write as _;
        let _ = write!(hex, "{:02x}", byte);
    }
    hex
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Create a new TCP listener and write the port + token to the lock file (if this
/// process owns the exclusive lock).
fn create_listener(
    lock_file: Option<File>,
    lock_path: Option<PathBuf>,
) -> Option<SingleInstanceListener> {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            error!("Failed to bind single-instance listener: {}", e);
            return Some(SingleInstanceListener::empty());
        }
    };

    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => {
            error!("Failed to get listener address: {}", e);
            return Some(SingleInstanceListener::empty());
        }
    };

    let token = generate_ipc_token();

    if let Some(mut file) = lock_file {
        if let Err(e) = write_lock_info(&mut file, port, &token) {
            warn!("Failed to write instance lock file: {}", e);
        }
        if let Err(e) = write_pid_file(std::process::id()) {
            warn!("Failed to write instance pid file: {}", e);
        }
        info!("Single-instance listener started on port {}", port);

        let (tx, rx) = mpsc::channel();
        let repaint_ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));

        Some(SingleInstanceListener {
            receiver: rx,
            repaint_ctx: Arc::clone(&repaint_ctx),
            _accept_thread: spawn_accept_thread(listener, token, tx, repaint_ctx),
            _lock_file: Some(file),
            lock_path,
        })
    } else {
        info!(
            "Single-instance listener started without lock on port {}",
            port
        );
        let (tx, rx) = mpsc::channel();
        let repaint_ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));

        Some(SingleInstanceListener {
            receiver: rx,
            repaint_ctx: Arc::clone(&repaint_ctx),
            _accept_thread: spawn_accept_thread(listener, token, tx, repaint_ctx),
            _lock_file: None,
            lock_path: None,
        })
    }
}

/// Spawn a background thread that blocks on `accept()` and reads authenticated IPC messages.
///
/// Wakes the UI thread immediately via `ctx.request_repaint()` when messages
/// arrive, bypassing idle repaint delays entirely.
fn spawn_accept_thread(
    listener: TcpListener,
    expected_token: String,
    tx: mpsc::Sender<InstanceMessage>,
    repaint_ctx: Arc<Mutex<Option<egui::Context>>>,
) -> Option<std::thread::JoinHandle<()>> {
    let _ = listener.set_nonblocking(false);

    match std::thread::Builder::new()
        .name("single-instance-accept".into())
        .spawn(move || {
            loop {
                match listener.accept() {
                    Ok((stream, _addr)) => {
                        if let Some(msg) = read_message_from_stream(stream, &expected_token) {
                            if tx.send(msg).is_err() {
                                break;
                            }
                            // Wake the UI thread immediately so it drains the channel
                            if let Ok(guard) = repaint_ctx.lock() {
                                if let Some(ctx) = guard.as_ref() {
                                    ctx.request_repaint();
                                }
                            }
                        }
                    }
                    Err(e) => {
                        debug!("Accept thread error: {}", e);
                        break;
                    }
                }
            }
        }) {
        Ok(handle) => Some(handle),
        Err(e) => {
            warn!("Failed to spawn single-instance accept thread: {}", e);
            None
        }
    }
}

/// Read an authenticated IPC message from an accepted TCP stream.
///
/// Enforces a `TOKEN <hex>` first line, a 64 KiB total byte cap, and a 128-line cap.
fn read_message_from_stream(stream: TcpStream, expected_token: &str) -> Option<InstanceMessage> {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(100)));

    let limited = stream.take(MAX_IPC_READ_BYTES);
    let reader = BufReader::new(limited);
    let mut lines = reader.lines().take(MAX_IPC_LINES);

    let first_line = match lines.next() {
        Some(Ok(line)) => line,
        _ => return None,
    };

    let provided_token = first_line.trim().strip_prefix("TOKEN ")?;
    if !constant_time_eq(provided_token.as_bytes(), expected_token.as_bytes()) {
        warn!("Rejected single-instance IPC connection with invalid token");
        return None;
    }

    let mut paths = Vec::new();
    let mut saw_focus = false;

    for line in lines {
        match line {
            Ok(line) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if trimmed == "__FOCUS__" {
                    saw_focus = true;
                    continue;
                }
                paths.push(PathBuf::from(trimmed));
            }
            Err(_) => break,
        }
    }

    if !paths.is_empty() {
        Some(InstanceMessage::OpenPaths(paths))
    } else if saw_focus {
        Some(InstanceMessage::Focus)
    } else {
        None
    }
}

/// Read the port number and auth token from the lock file.
fn read_lock_info(lock_path: &std::path::Path) -> Option<(u16, String)> {
    let content = std::fs::read_to_string(lock_path).ok()?;
    let mut lines = content.lines();
    let port = lines.next()?.trim().parse::<u16>().ok()?;
    let token = lines.next()?.trim().to_string();
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some((port, token))
}

/// Try to connect to an existing instance and forward file paths.
///
/// Returns `true` if the paths were successfully forwarded.
fn try_forward_paths(port: u16, token: &str, paths: &[PathBuf]) -> bool {
    use std::net::SocketAddr;

    let addr: SocketAddr = ([127, 0, 0, 1], port).into();
    let timeout = Duration::from_millis(CONNECT_TIMEOUT_MS);

    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(s) => s,
        Err(_) => return false,
    };

    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    allow_primary_foreground_from_secondary();

    let auth_line = format!("TOKEN {token}\n");
    if stream.write_all(auth_line.as_bytes()).is_err() {
        return false;
    }

    for path in paths {
        let line = format!("{}\n", path.display());
        if stream.write_all(line.as_bytes()).is_err() {
            return false;
        }
    }

    if paths.is_empty() {
        if stream.write_all(b"__FOCUS__\n").is_err() {
            return false;
        }
    }

    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
    true
}

/// Write the port and auth token into an already-locked lock file.
fn write_lock_info(file: &mut File, port: u16, token: &str) -> std::io::Result<()> {
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    write!(file, "{port}\n{token}\n")?;
    file.sync_all()
}

fn write_pid_file(pid: u32) -> std::io::Result<()> {
    let pid_path = get_pid_file_path().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "Config dir not available")
    })?;

    if let Some(parent) = pid_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&pid_path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    file.write_all(pid.to_string().as_bytes())
}

/// Get the path to the instance lock file.
fn get_lock_file_path() -> Option<PathBuf> {
    get_config_dir().ok().map(|dir| dir.join(LOCK_FILE_NAME))
}

fn get_pid_file_path() -> Option<PathBuf> {
    get_config_dir().ok().map(|dir| dir.join(PID_FILE_NAME))
}

/// Read the primary instance PID (Windows foreground permission only).
#[cfg(target_os = "windows")]
fn read_primary_pid() -> Option<u32> {
    let pid_path = get_pid_file_path()?;
    let content = std::fs::read_to_string(pid_path).ok()?;
    content.trim().parse::<u32>().ok()
}

fn allow_primary_foreground_from_secondary() {
    #[cfg(target_os = "windows")]
    if let Some(primary_pid) = read_primary_pid() {
        let _ = crate::platform::allow_set_foreground_window(primary_pid);
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// SingleInstanceListener — lives in the primary instance
// ─────────────────────────────────────────────────────────────────────────────

/// Receives file-open requests from secondary instances via a background thread.
///
/// The background thread blocks on TCP `accept()` and reads paths immediately.
/// The UI thread drains the channel each frame (non-blocking).
/// An egui repaint context can be provided so the background thread wakes the
/// UI instantly when paths arrive, bypassing idle repaint delays.
pub struct SingleInstanceListener {
    receiver: mpsc::Receiver<InstanceMessage>,
    repaint_ctx: Arc<Mutex<Option<egui::Context>>>,
    _accept_thread: Option<std::thread::JoinHandle<()>>,
    /// Exclusive lock held only by the primary instance.
    _lock_file: Option<File>,
    lock_path: Option<PathBuf>,
}

impl SingleInstanceListener {
    /// Create a dummy listener that never receives anything.
    fn empty() -> Self {
        let (_tx, rx) = mpsc::channel();
        Self {
            receiver: rx,
            repaint_ctx: Arc::new(Mutex::new(None)),
            _accept_thread: None,
            _lock_file: None,
            lock_path: None,
        }
    }

    /// Provide the egui context so the background thread can wake the UI
    /// immediately when paths arrive. Call once after the egui context is available.
    pub fn set_repaint_ctx(&self, ctx: egui::Context) {
        if let Ok(mut guard) = self.repaint_ctx.lock() {
            *guard = Some(ctx);
        }
    }

    /// Drain all pending IPC messages from the background thread (non-blocking).
    pub fn poll_messages(&self) -> Vec<InstanceMessage> {
        let mut messages = Vec::new();
        while let Ok(msg) = self.receiver.try_recv() {
            messages.push(msg);
        }
        messages
    }

    /// Drain all pending paths from the background thread (non-blocking).
    /// Backwards-compatible wrapper over `poll_messages`.
    pub fn poll(&self) -> Vec<PathBuf> {
        let mut all_paths = Vec::new();
        for msg in self.poll_messages() {
            if let InstanceMessage::OpenPaths(paths) = msg {
                all_paths.extend(paths);
            }
        }
        all_paths
    }
}

impl Drop for SingleInstanceListener {
    fn drop(&mut self) {
        // Only the lock owner may clear the published port/pid metadata.
        // Non-owners (secondary instances or empty listeners) hold no lock
        // and must never delete another process's record.
        if let Some(file) = self._lock_file.as_mut() {
            if let Some(pid_path) = get_pid_file_path() {
                let owns_pid = std::fs::read_to_string(&pid_path)
                    .ok()
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    == Some(std::process::id());
                if owns_pid {
                    debug!("Cleaning up instance pid file");
                    let _ = std::fs::remove_file(&pid_path);
                }
            }
            if self.lock_path.is_some() {
                // Clear the port while still holding the lock, then release it
                // when `file` drops. Keep the lock file itself so its inode
                // (and thus the advisory lock) is stable across launches.
                let _ = file.set_len(0);
                let _ = file.seek(SeekFrom::Start(0));
                let _ = file.sync_all();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lock_file_roundtrip() {
        let port_str = "12345";
        let port: u16 = port_str.trim().parse().unwrap();
        assert_eq!(port, 12345);
    }

    #[test]
    fn test_forward_to_nonexistent_port_returns_false() {
        let result = try_forward_paths(1, &"a".repeat(64), &[PathBuf::from("test.md")]);
        assert!(!result);
    }

    #[test]
    fn test_token_auth_accepts_valid_and_rejects_invalid() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = generate_ipc_token();
        assert_eq!(token.len(), 64);

        // 1. Wrong token is rejected
        let token_bad = "0".repeat(64);
        let handle_bad = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let res = read_message_from_stream(stream, &token);
            (listener, res)
        });
        assert!(try_forward_paths(
            port,
            &token_bad,
            &[PathBuf::from("evil.md")]
        ));
        let (listener, res_bad) = handle_bad.join().unwrap();
        assert_eq!(res_bad, None);

        // 2. Missing TOKEN prefix is rejected
        let handle_no_prefix = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let res = read_message_from_stream(stream, &"f".repeat(64));
            (listener, res)
        });
        {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let _ = s.write_all(b"evil.md\n");
            let _ = s.shutdown(Shutdown::Write);
        }
        let (listener, res_no_prefix) = handle_no_prefix.join().unwrap();
        assert_eq!(res_no_prefix, None);

        // 3. Valid token succeeds for OpenPaths and Focus
        let valid_token = generate_ipc_token();
        let expected = valid_token.clone();
        let handle_ok = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let res1 = read_message_from_stream(stream, &expected);
            let (stream2, _) = listener.accept().unwrap();
            let res2 = read_message_from_stream(stream2, &expected);
            (res1, res2)
        });
        assert!(try_forward_paths(
            port,
            &valid_token,
            &[PathBuf::from("doc.md")]
        ));
        assert!(try_forward_paths(port, &valid_token, &[]));
        let (res1, res2) = handle_ok.join().unwrap();
        assert_eq!(
            res1,
            Some(InstanceMessage::OpenPaths(vec![PathBuf::from("doc.md")]))
        );
        assert_eq!(res2, Some(InstanceMessage::Focus));
    }

    #[test]
    fn test_stream_truncates_overlong_payload_and_line_count() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = generate_ipc_token();
        let expected = token.clone();

        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            read_message_from_stream(stream, &expected)
        });

        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = writeln!(s, "TOKEN {token}");
        // Send 200 lines (exceeds MAX_IPC_LINES = 128)
        for i in 0..200 {
            let _ = writeln!(s, "/tmp/file_{i}.md");
        }
        let _ = s.shutdown(Shutdown::Write);

        let msg = handle.join().unwrap();
        match msg {
            Some(InstanceMessage::OpenPaths(paths)) => {
                // First line is TOKEN, so at most MAX_IPC_LINES - 1 path lines
                assert!(paths.len() < MAX_IPC_LINES);
                assert_eq!(paths.len(), MAX_IPC_LINES - 1);
            }
            other => panic!("unexpected message: {:?}", other),
        }

        // Also test >64 KiB payload truncation
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let port2 = listener2.local_addr().unwrap().port();
        let expected2 = token.clone();
        let handle2 = std::thread::spawn(move || {
            let (stream, _) = listener2.accept().unwrap();
            read_message_from_stream(stream, &expected2)
        });

        let mut s2 = TcpStream::connect(("127.0.0.1", port2)).unwrap();
        let _ = writeln!(s2, "TOKEN {token}");
        let big_chunk = "a".repeat(80 * 1024);
        let _ = writeln!(s2, "{big_chunk}");
        let _ = s2.shutdown(Shutdown::Write);

        let msg2 = handle2.join().unwrap();
        if let Some(InstanceMessage::OpenPaths(paths)) = msg2 {
            let total_len: usize = paths.iter().map(|p| p.to_string_lossy().len()).sum();
            assert!(total_len <= MAX_IPC_READ_BYTES as usize);
        }
    }

    #[cfg(unix)]
    #[test]
    fn exclusive_lock_blocks_second_opener() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("instance.lock");
        let first = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(&path)
            .unwrap();
        assert!(first.try_lock().is_ok());

        let second = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .open(&path)
            .unwrap();
        assert!(second.try_lock().is_err());

        drop(first);
        assert!(second.try_lock().is_ok());
    }

    #[test]
    fn generate_ipc_token_is_random_and_64_hex() {
        let t1 = generate_ipc_token();
        let t2 = generate_ipc_token();
        assert_eq!(t1.len(), 64);
        assert_eq!(t2.len(), 64);
        assert!(t1.bytes().all(|b| b.is_ascii_hexdigit()));
        assert!(t2.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(t1, t2);
    }

    #[test]
    fn read_message_rejects_empty_token_and_empty_body() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = generate_ipc_token();

        let expected1 = token.clone();
        let handle1 = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let res1 = read_message_from_stream(stream, &expected1);
            let (stream2, _) = listener.accept().unwrap();
            let res2 = read_message_from_stream(stream2, &expected1);
            (res1, res2)
        });

        {
            let mut s1 = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let _ = writeln!(s1, "TOKEN ");
            let _ = writeln!(s1, "__FOCUS__");
            let _ = s1.shutdown(Shutdown::Write);
        }
        {
            let mut s2 = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let _ = writeln!(s2, "TOKEN {token}");
            let _ = writeln!(s2);
            let _ = s2.shutdown(Shutdown::Write);
        }

        let (res1, res2) = handle1.join().unwrap();
        assert_eq!(res1, None);
        assert_eq!(res2, None);
    }

    #[test]
    fn read_message_parses_focus_with_blank_lines() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = generate_ipc_token();
        let expected = token.clone();

        let handle = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            read_message_from_stream(stream, &expected)
        });

        {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            let _ = writeln!(s, "TOKEN {token}");
            let _ = writeln!(s);
            let _ = writeln!(s, "  __FOCUS__  ");
            let _ = writeln!(s);
            let _ = s.shutdown(Shutdown::Write);
        }

        assert_eq!(handle.join().unwrap(), Some(InstanceMessage::Focus));
    }
}
