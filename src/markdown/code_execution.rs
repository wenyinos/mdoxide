//! Execute fenced code from the rendered markdown preview (explicit user action only).
//!
//! Public surface:
//!
//! * [`CodeExecutionUi`] — settings snapshot used by the preview to gate the
//!   Run button and pass the working directory.
//! * [`spawn_run`] — spawn a background worker that executes a code snippet
//!   for the chosen language and streams output into a [`RunHandle`].
//! * [`RunHandle`] / [`RunState`] — shared state polled per frame by the
//!   inline output panel in [`crate::markdown::widgets::EditableCodeBlock`].
//! * [`run_snippet`] — synchronous helper retained for tests and any caller
//!   that wants the combined output as a single string.
//!
//! ANSI byte streams are parsed in the UI layer via
//! [`crate::markdown::ansi_render`] so the inline panel does not duplicate
//! terminal emulation.

use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui;

/// [`crate::markdown::MarkdownEditor`] stores the current snapshot at this id for
/// [`crate::markdown::widgets::EditableCodeBlock`].
pub(crate) fn code_execution_ctx_id() -> egui::Id {
    egui::Id::new("mdoxide_markdown_code_execution_ctx")
}

fn code_execution_toasts_id() -> egui::Id {
    egui::Id::new("mdoxide_code_exec_toasts")
}

/// Settings snapshot for gating and running fenced code blocks.
#[derive(Clone, Debug)]
pub struct CodeExecutionUi {
    /// Master toggle (`Settings.enable_code_execution`).
    pub enable: bool,
    /// Persists as [`crate::config::Settings::code_execution_consent_acknowledged`].
    pub consent_acknowledged: bool,
    pub allow_shell: bool,
    pub allow_python: bool,
    pub timeout_secs: u32,
    /// When true, render output inline below the block; otherwise fall back
    /// to the legacy toast-only completion notification.
    pub show_inline_output: bool,
    /// Working directory for the subprocess (typically the current file's folder).
    pub working_directory: Option<PathBuf>,
}

impl CodeExecutionUi {
    pub fn disabled() -> Self {
        Self {
            enable: false,
            consent_acknowledged: false,
            allow_shell: false,
            allow_python: false,
            timeout_secs: 30,
            show_inline_output: true,
            working_directory: None,
        }
    }

    pub fn from_settings(settings: &crate::config::Settings) -> Self {
        Self {
            enable: settings.enable_code_execution,
            consent_acknowledged: settings.code_execution_consent_acknowledged,
            allow_shell: settings.allow_shell,
            allow_python: settings.allow_python,
            timeout_secs: settings.code_execution_timeout_secs,
            show_inline_output: settings.code_execution_show_inline_output,
            working_directory: None,
        }
    }

    /// Full snapshot for preview / split view (file directory as cwd when available).
    pub fn from_settings_with_workdir(
        settings: &crate::config::Settings,
        working_directory: Option<PathBuf>,
    ) -> Self {
        let mut s = Self::from_settings(settings);
        s.working_directory = working_directory;
        s
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunnableKind {
    Shell,
    Python,
}

pub fn classify_language(lang: &str) -> Option<RunnableKind> {
    match lang.trim().to_ascii_lowercase().as_str() {
        "bash" | "sh" | "shell" | "zsh" | "pwsh" | "powershell" | "ps1" | "cmd" | "bat"
        | "batch" => Some(RunnableKind::Shell),
        "python" | "python3" | "py" => Some(RunnableKind::Python),
        _ => None,
    }
}

pub fn run_button_visible(ctx: &CodeExecutionUi, language: &str) -> bool {
    let allowed_lang = match classify_language(language) {
        Some(RunnableKind::Shell) => ctx.allow_shell,
        Some(RunnableKind::Python) => ctx.allow_python,
        None => return false,
    };
    if !allowed_lang {
        return false;
    }
    if ctx.enable {
        return true;
    }
    !ctx.consent_acknowledged
}

fn pending_consent_dialog_id() -> egui::Id {
    egui::Id::new("mdoxide_code_exec_pending_consent_v1")
}

/// Queue opening the consent dialog (picked up in [`crate::app::dialogs::MDOxideApp::render_dialogs`]).
pub fn push_pending_code_execution_consent(
    ctx: &egui::Context,
    pending: crate::state::PendingCodeRun,
) {
    ctx.memory_mut(|mem| {
        mem.data.insert_temp(pending_consent_dialog_id(), pending);
    });
}

pub fn take_pending_code_execution_consent(
    ctx: &egui::Context,
) -> Option<crate::state::PendingCodeRun> {
    ctx.memory_mut(|mem| {
        let id = pending_consent_dialog_id();
        let got = mem.data.get_temp::<crate::state::PendingCodeRun>(id);
        if got.is_some() {
            mem.data.remove::<crate::state::PendingCodeRun>(id);
        }
        got
    })
}

pub fn push_code_execution_toast(ctx: &egui::Context, message: String) {
    ctx.data_mut(|d| {
        let q: &mut Vec<String> =
            d.get_temp_mut_or_insert_with(code_execution_toasts_id(), Vec::new);
        q.push(message);
    });
}

/// Called from [`crate::app::MDOxideApp::update`] to surface completion toasts.
pub fn drain_code_execution_toasts(ctx: &egui::Context) -> Vec<String> {
    ctx.data_mut(|d| {
        let q: &mut Vec<String> =
            d.get_temp_mut_or_insert_with(code_execution_toasts_id(), Vec::new);
        std::mem::take(q)
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// Streaming output state
// ─────────────────────────────────────────────────────────────────────────────

/// High-level lifecycle of a single Run invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunStatus {
    Running,
    Completed {
        exit_code: Option<i32>,
    },
    Failed {
        message: String,
    },
    TimedOut,
    /// User cancelled the run via the inline output panel's Stop button.
    Cancelled,
}

impl RunStatus {
    pub fn is_running(&self) -> bool {
        matches!(self, RunStatus::Running)
    }

    /// Status glyph for UI display (Phosphor icons; running uses a separate spinner).
    #[cfg(test)]
    pub fn glyph(&self) -> &'static str {
        match self {
            RunStatus::Running => "…",
            RunStatus::Completed { exit_code: Some(0) } => crate::ui::phosphor_icons::CHECK,
            RunStatus::Completed { .. }
            | RunStatus::Failed { .. }
            | RunStatus::TimedOut
            | RunStatus::Cancelled => crate::ui::phosphor_icons::X,
        }
    }
}

/// Maximum number of concurrent background code execution runs.
pub const MAX_CONCURRENT_RUNS: usize = 4;

/// Live mutable state for a single run, shared between worker thread and UI.
pub struct RunState {
    pub status: RunStatus,
    /// Raw stdout bytes received so far. Parsed for ANSI in the UI layer.
    pub stdout: Vec<u8>,
    /// Raw stderr bytes received so far. Parsed for ANSI in the UI layer.
    pub stderr: Vec<u8>,
    /// Monotonically increasing revision bumped whenever `stdout` or `stderr` changes.
    pub output_rev: u64,
    pub started_at: Instant,
    pub finished_at: Option<Instant>,
    /// Configured timeout for this run; surfaced to the UI to format
    /// "Timed out after Ns" without re-reading settings.
    pub timeout_secs: u32,
    /// Cooperative cancellation flag polled by the worker thread. Lives
    /// behind its own `Arc` so the worker can check it without locking the
    /// outer `Mutex<RunState>` and contending with the UI thread.
    pub cancel: Arc<AtomicBool>,
}

impl RunState {
    fn new(timeout_secs: u32) -> Self {
        Self {
            status: RunStatus::Running,
            stdout: Vec::new(),
            stderr: Vec::new(),
            output_rev: 0,
            started_at: Instant::now(),
            finished_at: None,
            timeout_secs,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.finished_at
            .map(|f| f.saturating_duration_since(self.started_at))
            .unwrap_or_else(|| self.started_at.elapsed())
    }

    /// True once cancellation has been requested (worker may not have
    /// observed the flag yet).
    pub fn cancel_requested(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Cheaply-cloneable handle to live run state.
pub type RunHandle = Arc<Mutex<RunState>>;

struct ActiveRunEntry {
    id: u64,
    tab_id: Option<usize>,
    cancel: Arc<AtomicBool>,
}

#[derive(Default)]
struct ActiveRunRegistry {
    next_id: u64,
    runs: Vec<ActiveRunEntry>,
}

impl ActiveRunRegistry {
    fn try_register(&mut self, tab_id: Option<usize>, cancel: Arc<AtomicBool>) -> Option<u64> {
        if self.runs.len() >= MAX_CONCURRENT_RUNS {
            return None;
        }
        self.next_id = self.next_id.wrapping_add(1);
        let id = self.next_id;
        self.runs.push(ActiveRunEntry { id, tab_id, cancel });
        Some(id)
    }

    fn unregister(&mut self, id: u64) {
        self.runs.retain(|entry| entry.id != id);
    }

    fn cancel_for_tab(&self, tab_id: usize) {
        for entry in &self.runs {
            if entry.tab_id == Some(tab_id) {
                entry.cancel.store(true, Ordering::Relaxed);
            }
        }
    }

    fn cancel_all(&self) {
        for entry in &self.runs {
            entry.cancel.store(true, Ordering::Relaxed);
        }
    }
}

fn active_runs_registry() -> &'static Mutex<ActiveRunRegistry> {
    static REGISTRY: OnceLock<Mutex<ActiveRunRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(ActiveRunRegistry::default()))
}

struct ActiveRunGuard {
    id: u64,
}

impl Drop for ActiveRunGuard {
    fn drop(&mut self) {
        if let Ok(mut reg) = active_runs_registry().lock() {
            reg.unregister(self.id);
        }
    }
}

/// Request cancellation for all active runs associated with `tab_id`.
pub fn cancel_for_tab(tab_id: usize) {
    if let Ok(reg) = active_runs_registry().lock() {
        reg.cancel_for_tab(tab_id);
    }
}

/// Request cancellation for all active runs across all tabs (e.g. on app exit).
pub fn cancel_all() {
    if let Ok(reg) = active_runs_registry().lock() {
        reg.cancel_all();
    }
}

/// Request cancellation for an in-flight run. Idempotent; safe to call from
/// the UI thread. The worker observes the flag inside its `wait_child` loop
/// (`<= 100 ms` poll cadence) and kills the spawned child.
pub fn cancel(handle: &RunHandle) {
    if let Ok(state) = handle.lock() {
        state.cancel.store(true, Ordering::Relaxed);
    }
}

/// Spawn a code-execution worker and return a handle that the UI polls.
///
/// The worker runs to completion (or the configured timeout) and never blocks
/// the UI thread. `egui_ctx` is requested-repainted so the UI updates when the
/// worker finishes.
pub fn spawn_run(
    code: String,
    fence_lang: String,
    working_directory: Option<PathBuf>,
    timeout: Duration,
    egui_ctx: egui::Context,
) -> RunHandle {
    spawn_run_for_tab(None, code, fence_lang, working_directory, timeout, egui_ctx)
}

/// Spawn a code-execution worker associated with an optional `tab_id`.
///
/// Enforces [`MAX_CONCURRENT_RUNS`]; when the limit is reached, returns a
/// failed [`RunHandle`] immediately without spawning a subprocess.
pub fn spawn_run_for_tab(
    tab_id: Option<usize>,
    code: String,
    fence_lang: String,
    working_directory: Option<PathBuf>,
    timeout: Duration,
    egui_ctx: egui::Context,
) -> RunHandle {
    let timeout_secs = timeout.as_secs().min(u32::MAX as u64) as u32;
    let handle: RunHandle = Arc::new(Mutex::new(RunState::new(timeout_secs)));
    let cancel_flag = handle
        .lock()
        .map(|s| Arc::clone(&s.cancel))
        .unwrap_or_else(|_| Arc::new(AtomicBool::new(false)));

    let run_id = active_runs_registry()
        .lock()
        .ok()
        .and_then(|mut reg| reg.try_register(tab_id, cancel_flag));

    let Some(run_id) = run_id else {
        if let Ok(mut state) = handle.lock() {
            state.finished_at = Some(Instant::now());
            state.status = RunStatus::Failed {
                message: format!(
                    "Too many concurrent code executions (max {MAX_CONCURRENT_RUNS}). Please wait or stop an active run."
                ),
            };
        }
        egui_ctx.request_repaint();
        return handle;
    };

    let worker_handle = Arc::clone(&handle);

    thread::spawn(move || {
        let _guard = ActiveRunGuard { id: run_id };
        let result = run_snippet_inner(
            &code,
            &fence_lang,
            working_directory.as_deref(),
            timeout,
            Some(&worker_handle),
        );

        if let Ok(mut state) = worker_handle.lock() {
            state.finished_at = Some(Instant::now());
            state.status = match result {
                Ok(exit_code) => RunStatus::Completed {
                    exit_code: Some(exit_code),
                },
                Err(RunError::TimedOut) => RunStatus::TimedOut,
                Err(RunError::Cancelled) => RunStatus::Cancelled,
                Err(RunError::Spawn(msg)) | Err(RunError::Io(msg)) => {
                    RunStatus::Failed { message: msg }
                }
            };
        }
        egui_ctx.request_repaint();
    });

    handle
}

#[derive(Debug)]
enum RunError {
    Spawn(String),
    Io(String),
    TimedOut,
    Cancelled,
}

fn run_snippet_inner(
    code: &str,
    fence_lang: &str,
    working_directory: Option<&Path>,
    timeout: Duration,
    handle: Option<&RunHandle>,
) -> Result<i32, RunError> {
    let lang = fence_lang.trim().to_ascii_lowercase();
    let kind = classify_language(&lang)
        .ok_or_else(|| RunError::Spawn("Unsupported language for run.".to_string()))?;
    let cwd = working_directory.unwrap_or_else(|| Path::new("."));

    match kind {
        RunnableKind::Shell => run_shell(&lang, code, cwd, timeout, handle),
        RunnableKind::Python => run_python(code, cwd, timeout, handle),
    }
}

struct TempScript {
    path: PathBuf,
}

impl TempScript {
    /// Create a private (0600) script file without clobbering an existing path.
    fn write(suffix: &str, code: &str) -> std::io::Result<(Self, PathBuf)> {
        use std::io::Write;

        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        for attempt in 0..16u32 {
            let path = std::env::temp_dir().join(format!(
                "mdoxide_code_{}_{nanos}_{attempt}{suffix}",
                std::process::id()
            ));
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(mut file) => {
                    let guard = Self { path: path.clone() };
                    file.write_all(code.as_bytes())?;
                    return Ok((guard, path));
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(std::io::Error::new(
            ErrorKind::AlreadyExists,
            "could not allocate a unique temp script",
        ))
    }
}

impl Drop for TempScript {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Choose the interpreter list per fence + platform.
fn shell_interpreters(lang: &str) -> Vec<&'static str> {
    match lang {
        "zsh" => vec!["zsh"],
        "sh" => vec!["sh"],
        "pwsh" | "powershell" | "ps1" => vec!["pwsh", "powershell"],
        "cmd" | "bat" | "batch" => vec!["cmd"],
        // "bash" / "shell" / generic: prefer platform default, then fall back
        _ => {
            if cfg!(target_os = "windows") {
                vec!["bash", "pwsh", "powershell", "cmd", "sh"]
            } else {
                vec!["bash", "sh"]
            }
        }
    }
}

fn shell_suffix(exe: &str) -> &'static str {
    match exe {
        "pwsh" | "powershell" => ".ps1",
        "cmd" => ".bat",
        _ => ".sh",
    }
}

fn shell_args(exe: &str, script: &Path) -> Vec<std::ffi::OsString> {
    match exe {
        "pwsh" | "powershell" => vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-ExecutionPolicy".into(),
            "Bypass".into(),
            "-File".into(),
            script.as_os_str().to_owned(),
        ],
        "cmd" => vec![
            "/D".into(),
            "/S".into(),
            "/C".into(),
            script.as_os_str().to_owned(),
        ],
        _ => vec![script.as_os_str().to_owned()],
    }
}

fn run_shell(
    lang: &str,
    code: &str,
    cwd: &Path,
    timeout: Duration,
    handle: Option<&RunHandle>,
) -> Result<i32, RunError> {
    let interpreters = shell_interpreters(lang);

    let mut last_io_err: Option<String> = None;
    for exe in interpreters {
        let (_guard, path) = TempScript::write(shell_suffix(exe), code)
            .map_err(|e| RunError::Spawn(e.to_string()))?;
        let args = shell_args(exe, &path);

        let mut cmd = Command::new(exe);
        cmd.args(&args);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        cmd.current_dir(cwd);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        suppress_console_window(&mut cmd);

        match cmd.spawn() {
            Ok(child) => return wait_child(child, timeout, handle),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                last_io_err = Some(format!("Interpreter '{exe}' not found."));
                continue;
            }
            Err(e) => return Err(RunError::Spawn(format!("Failed to spawn {exe}: {e}"))),
        }
    }

    Err(RunError::Spawn(last_io_err.unwrap_or_else(|| {
        "No shell interpreter found (install Git Bash, WSL, or PowerShell).".into()
    })))
}

fn run_python(
    code: &str,
    cwd: &Path,
    timeout: Duration,
    handle: Option<&RunHandle>,
) -> Result<i32, RunError> {
    let (_guard, path) =
        TempScript::write(".py", code).map_err(|e| RunError::Spawn(e.to_string()))?;

    let candidates: &[&str] = if cfg!(windows) {
        &["python", "py", "python3"]
    } else {
        &["python3", "python"]
    };

    for exe in candidates {
        let mut cmd = Command::new(exe);
        if exe == &"py" {
            cmd.arg("-3");
        }
        cmd.arg(&path);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        cmd.current_dir(cwd);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        suppress_console_window(&mut cmd);

        match cmd.spawn() {
            Ok(child) => return wait_child(child, timeout, handle),
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(RunError::Spawn(format!("Failed to spawn {exe}: {e}"))),
        }
    }
    Err(RunError::Spawn("Python was not found in PATH.".into()))
}

#[cfg(target_os = "windows")]
fn suppress_console_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(target_os = "windows"))]
fn suppress_console_window(_cmd: &mut Command) {}

fn wait_child(
    mut child: std::process::Child,
    timeout: Duration,
    handle: Option<&RunHandle>,
) -> Result<i32, RunError> {
    // Spawn dedicated reader threads so blocking `read()` on the piped streams
    // never starves the main loop's `try_wait` / timeout check. Each thread
    // owns its pipe and pushes bytes into the shared `RunState`. Completion is
    // reported over a channel instead of blocking joins: a descendant may keep
    // the pipe open after the direct child exits.
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let mut expected_readers = 0usize;
    if let Some(pipe) = child.stdout.take() {
        let h = handle.cloned();
        let tx = done_tx.clone();
        expected_readers += 1;
        thread::spawn(move || {
            drain_pipe(pipe, h.as_ref(), false);
            let _ = tx.send(());
        });
    }
    if let Some(pipe) = child.stderr.take() {
        let h = handle.cloned();
        let tx = done_tx.clone();
        expected_readers += 1;
        thread::spawn(move || {
            drain_pipe(pipe, h.as_ref(), true);
            let _ = tx.send(());
        });
    }
    drop(done_tx);

    // Take a cheap clone of the cancel flag so the polling loop can observe
    // user-initiated stop requests without locking the outer mutex on every
    // tick.
    let cancel_flag: Option<Arc<AtomicBool>> =
        handle.and_then(|h| h.lock().ok().map(|state| Arc::clone(&state.cancel)));

    const PIPE_DRAIN_GRACE: Duration = Duration::from_millis(200);
    let start = Instant::now();
    let mut readers_done = 0usize;
    let mut exit_status: Option<std::process::ExitStatus> = None;
    let mut exited_at: Option<Instant> = None;

    loop {
        while done_rx.try_recv().is_ok() {
            readers_done += 1;
        }

        if let Some(status) = exit_status {
            if readers_done >= expected_readers {
                // Child exited and all output pipes reached EOF.
                break;
            }
            if exited_at.is_some_and(|t| t.elapsed() >= PIPE_DRAIN_GRACE) {
                // Child already exited and a descendant is still holding the pipe
                // past the grace period; finish cleanly with the child's exit code.
                break;
            }
            if cancel_flag
                .as_ref()
                .is_some_and(|c| c.load(Ordering::Relaxed))
                || start.elapsed() > timeout
            {
                return Ok(status.code().unwrap_or(-1));
            }
        } else {
            if cancel_flag
                .as_ref()
                .is_some_and(|c| c.load(Ordering::Relaxed))
            {
                kill_child_tree(&mut child);
                return Err(RunError::Cancelled);
            }

            if start.elapsed() > timeout {
                kill_child_tree(&mut child);
                return Err(RunError::TimedOut);
            }

            match child.try_wait() {
                Ok(Some(status)) => {
                    exit_status = Some(status);
                    exited_at = Some(Instant::now());
                }
                Ok(None) => {}
                Err(e) => return Err(RunError::Io(e.to_string())),
            }
        }

        thread::sleep(Duration::from_millis(20));
    }

    Ok(exit_status.and_then(|s| s.code()).unwrap_or(-1))
}

fn drain_pipe<R: Read>(mut pipe: R, handle: Option<&RunHandle>, is_stderr: bool) {
    let mut buf = [0u8; 4096];
    loop {
        match pipe.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => push_chunk(handle, &buf[..n], is_stderr),
            Err(_) => break,
        }
    }
}

/// Cap captured output so a chatty script cannot exhaust memory.
const MAX_CAPTURE_BYTES: usize = 2 * 1024 * 1024;

fn push_chunk(handle: Option<&RunHandle>, bytes: &[u8], is_stderr: bool) {
    let Some(h) = handle else { return };
    if let Ok(mut state) = h.lock() {
        let buffer = if is_stderr {
            &mut state.stderr
        } else {
            &mut state.stdout
        };
        let remaining = MAX_CAPTURE_BYTES.saturating_sub(buffer.len());
        if remaining > 0 {
            buffer.extend_from_slice(&bytes[..bytes.len().min(remaining)]);
            state.output_rev = state.output_rev.wrapping_add(1);
        }
    }
}

/// Kill the child and any descendants it spawned.
///
/// Unix children are started in their own process group (`process_group(0)`),
/// so signalling `-pid` reaches the whole tree. Call libc `kill(2)` directly
/// instead of spawning the external `kill` command: its argument parsing
/// differs across distributions (Ubuntu 22.04's procps-ng `kill` mis-parses
/// `-KILL -<pid>` and can signal the caller's own process group, which killed
/// the CI test runner). `pid > 1` keeps an unavailable id from becoming
/// `kill(0, ...)` (our own group) or `kill(-1, ...)` (all processes). Windows
/// uses `taskkill /T`.
fn kill_child_tree(child: &mut std::process::Child) {
    let pid = child.id();
    #[cfg(unix)]
    {
        kill_process_group(pid);
    }
    #[cfg(windows)]
    {
        if pid > 0 {
            let pid_arg = pid.to_string();
            let mut taskkill_cmd = Command::new("taskkill");
            taskkill_cmd.args(["/PID", pid_arg.as_str(), "/T", "/F"]);
            suppress_console_window(&mut taskkill_cmd);
            let _ = taskkill_cmd.status();
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Send SIGKILL to the process group led by `pid` via libc `kill(2)`.
///
/// Ignores `pid` values that would address the caller's own group (`0`),
/// other groups (`< 0`) or a potentially huge invalid group (`> i32::MAX`),
/// so an unavailable child id cannot signal unrelated processes.
#[cfg(unix)]
fn kill_process_group(pid: u32) {
    if pid <= 1 || pid > i32::MAX as u32 {
        return;
    }
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    const SIGKILL: i32 = 9;
    let pgid = -(pid as i32);
    // SAFETY: `kill` is the libc syscall wrapper; a valid negative pgid
    // targets the process group created by `process_group(0)`.
    unsafe {
        kill(pgid, SIGKILL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::phosphor_icons::{CHECK, X};

    #[test]
    fn classify_normalizes_case() {
        assert_eq!(classify_language("  PYTHON "), Some(RunnableKind::Python));
        assert_eq!(classify_language("Bash"), Some(RunnableKind::Shell));
        assert_eq!(classify_language("PowerShell"), Some(RunnableKind::Shell));
        assert_eq!(classify_language("ps1"), Some(RunnableKind::Shell));
        assert_eq!(classify_language("batch"), Some(RunnableKind::Shell));
        assert_eq!(classify_language("rust"), None);
    }

    #[test]
    fn visibility_respects_flags() {
        let mut s = CodeExecutionUi::disabled();
        s.enable = true;
        s.allow_shell = true;
        assert!(run_button_visible(&s, "sh"));
        s.allow_shell = false;
        assert!(!run_button_visible(&s, "sh"));
    }

    #[test]
    fn run_visible_when_disabled_until_consent() {
        let mut s = CodeExecutionUi::disabled();
        s.allow_shell = true;
        assert!(run_button_visible(&s, "bash"));
        s.consent_acknowledged = true;
        assert!(!run_button_visible(&s, "bash"));
    }

    #[test]
    fn run_hidden_when_disabled_after_consent_without_master() {
        let mut s = CodeExecutionUi::disabled();
        s.allow_shell = true;
        s.consent_acknowledged = true;
        assert!(!run_button_visible(&s, "bash"));
    }

    #[test]
    fn status_glyphs() {
        assert_eq!(RunStatus::Running.glyph(), "…");
        assert_eq!(RunStatus::Completed { exit_code: Some(0) }.glyph(), CHECK);
        assert_eq!(RunStatus::Completed { exit_code: Some(2) }.glyph(), X);
        assert_eq!(RunStatus::TimedOut.glyph(), X);
        assert_eq!(RunStatus::Cancelled.glyph(), X);
    }

    #[test]
    fn cancel_flips_state_flag() {
        let handle: RunHandle = Arc::new(Mutex::new(RunState::new(30)));
        assert!(!handle.lock().unwrap().cancel_requested());
        cancel(&handle);
        assert!(handle.lock().unwrap().cancel_requested());
        // Idempotent: a second call is a no-op.
        cancel(&handle);
        assert!(handle.lock().unwrap().cancel_requested());
    }

    #[test]
    fn run_state_records_timeout_secs() {
        let s = RunState::new(45);
        assert_eq!(s.timeout_secs, 45);
        assert!(matches!(s.status, RunStatus::Running));
    }

    #[test]
    fn cancelled_status_is_terminal() {
        let cancelled = RunStatus::Cancelled;
        assert!(!cancelled.is_running());
        assert!(!matches!(
            cancelled,
            RunStatus::Completed { exit_code: Some(0) }
        ));
    }

    #[cfg(unix)]
    #[test]
    fn pipe_drain_grace_returns_exit_code_when_descendant_holds_pipe() {
        let start = Instant::now();
        let result = run_snippet_inner(
            "sleep 30 & echo done",
            "sh",
            None,
            Duration::from_secs(5),
            None,
        );
        assert_eq!(result.expect("child exited cleanly"), 0);
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "wait_child did not apply the 200ms pipe-drain grace period: {:?}",
            start.elapsed()
        );
    }

    #[cfg(unix)]
    #[test]
    fn kill_child_tree_ignores_invalid_pids_and_kills_descendants() {
        // Guard: 0 targets the caller's own process group, negative values
        // target arbitrary groups; both must be ignored.
        kill_process_group(0);
        kill_process_group(1);
        kill_process_group(u32::MAX);

        use std::io::{BufRead, BufReader};
        use std::os::unix::process::CommandExt;

        let mut child = Command::new("sh")
            .args(["-c", "sleep 30 & echo $!; exec sleep 30"])
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn sh");
        let descendant_pid: u32 = {
            let stdout = child.stdout.take().expect("piped stdout");
            let mut line = String::new();
            BufReader::new(stdout)
                .read_line(&mut line)
                .expect("read descendant pid");
            line.trim().parse().expect("parse descendant pid")
        };

        kill_child_tree(&mut child);

        // On Linux verify the background descendant is gone (zombies count
        // as dead; they just await reaping by init).
        #[cfg(target_os = "linux")]
        {
            let start = Instant::now();
            loop {
                let stat_path = format!("/proc/{descendant_pid}/stat");
                let alive = std::fs::read_to_string(&stat_path)
                    .ok()
                    .and_then(|s| s.split_whitespace().nth(2).map(|state| state != "Z"))
                    .unwrap_or(false);
                if !alive {
                    break;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(3),
                    "descendant {descendant_pid} survived tree kill"
                );
                thread::sleep(Duration::from_millis(20));
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = descendant_pid;
    }

    #[test]
    fn active_run_registry_enforces_concurrency_limit_and_tab_cancel() {
        let mut reg = ActiveRunRegistry::default();
        let flags: Vec<Arc<AtomicBool>> = (0..=MAX_CONCURRENT_RUNS)
            .map(|_| Arc::new(AtomicBool::new(false)))
            .collect();

        let mut ids = Vec::new();
        for (i, flag) in flags.iter().take(MAX_CONCURRENT_RUNS).enumerate() {
            let tab = if i < 2 { Some(10) } else { Some(20) };
            let id = reg
                .try_register(tab, Arc::clone(flag))
                .expect("slot should be available");
            ids.push(id);
        }

        // Exceeding MAX_CONCURRENT_RUNS must be rejected.
        assert!(reg
            .try_register(Some(30), Arc::clone(&flags[MAX_CONCURRENT_RUNS]))
            .is_none());

        // Cancelling tab 10 only flips tab 10's flags.
        reg.cancel_for_tab(10);
        assert!(flags[0].load(Ordering::Relaxed));
        assert!(flags[1].load(Ordering::Relaxed));
        assert!(!flags[2].load(Ordering::Relaxed));
        assert!(!flags[3].load(Ordering::Relaxed));

        // Unregistering one slot allows a new run to register.
        reg.unregister(ids[0]);
        assert!(reg
            .try_register(Some(30), Arc::clone(&flags[MAX_CONCURRENT_RUNS]))
            .is_some());

        // cancel_all flips every remaining run.
        reg.cancel_all();
        assert!(flags[2].load(Ordering::Relaxed));
        assert!(flags[3].load(Ordering::Relaxed));
        assert!(flags[MAX_CONCURRENT_RUNS].load(Ordering::Relaxed));
    }

    #[test]
    fn push_chunk_bumps_output_rev() {
        let handle: RunHandle = Arc::new(Mutex::new(RunState::new(30)));
        assert_eq!(handle.lock().unwrap().output_rev, 0);
        push_chunk(Some(&handle), b"hello\n", false);
        assert_eq!(handle.lock().unwrap().output_rev, 1);
        push_chunk(Some(&handle), b"err\n", true);
        assert_eq!(handle.lock().unwrap().output_rev, 2);
    }
}
