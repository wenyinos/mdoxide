//! Pseudo-terminal (PTY) handling for terminal emulation.
//!
//! This module provides cross-platform PTY management using the `portable-pty` crate.
//! It handles spawning shell processes and communicating with them.

use portable_pty::{native_pty_system, CommandBuilder, PtyPair, PtySize};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

/// Maximum bytes buffered between the PTY reader thread and the UI consumer.
/// Once full, the reader blocks (backpressure) instead of growing memory.
const MAX_PENDING_PTY_BYTES: usize = 4 * 1024 * 1024;
/// Maximum bytes returned per `read()` call so a backlog drains quickly.
const MAX_READ_BYTES: usize = 64 * 1024;
/// Maximum queued write chunks for the bounded PTY writer thread.
const MAX_WRITE_QUEUE_ITEMS: usize = 256;

struct PtyQueue {
    buf: VecDeque<u8>,
    closed: bool,
}

use serde::{Deserialize, Serialize};

/// Which Windows shell binary we are launching (for UTF-8 startup args).
#[cfg(windows)]
enum WindowsLaunchShell {
    PowerShell,
    Cmd,
    Wsl,
}

/// Configure the child console for UTF-8 so PSReadLine/cmd echo CJK paste/input
/// correctly instead of `?` while the shell still receives valid UTF-8 bytes.
#[cfg(windows)]
fn apply_windows_utf8_init(cmd: &mut CommandBuilder, shell: WindowsLaunchShell) {
    match shell {
        WindowsLaunchShell::PowerShell => {
            cmd.args([
                "-NoLogo",
                "-NoExit",
                "-Command",
                "[Console]::InputEncoding = [Console]::OutputEncoding = (New-Object System.Text.UTF8Encoding $false); \
                 $OutputEncoding = [Console]::OutputEncoding; chcp 65001 | Out-Null",
            ]);
        }
        WindowsLaunchShell::Cmd => {
            cmd.args(["/K", "chcp 65001>nul"]);
        }
        WindowsLaunchShell::Wsl => {
            // WSL defaults to UTF-8; leave locale to the distro profile.
        }
    }
}

#[cfg(windows)]
fn is_windows_powershell_available() -> bool {
    std::path::Path::new("C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe").exists()
}

/// Shell type for terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellType {
    /// PowerShell (Windows)
    PowerShell,
    /// Command Prompt (Windows)
    Cmd,
    /// Windows Subsystem for Linux
    Wsl,
    /// Default system shell (Unix)
    Default,
}

/// PTY wrapper for terminal communication.
pub struct TerminalPty {
    /// Bounded channel sender to the background PTY writer thread
    write_tx: Option<SyncSender<Vec<u8>>>,
    /// Bounded output queue shared with the reader thread.
    queue: Arc<(Mutex<PtyQueue>, Condvar)>,
    /// PTY pair (kept for resize operations)
    pty_pair: PtyPair,
    /// Whether the child process is still running
    child_running: bool,
    /// Child process handle
    child: Box<dyn portable_pty::Child + Send>,
}

impl TerminalPty {
    /// Create a new PTY with the given size, shell type, and optional working directory.
    pub fn new(
        cols: u16,
        rows: u16,
        shell_type: ShellType,
        working_dir: Option<std::path::PathBuf>,
    ) -> Result<Self, String> {
        // Get the native PTY system
        let pty_system = native_pty_system();

        // Create PTY pair with specified size
        let pair = pty_system
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Failed to open PTY: {}", e))?;

        // Build the shell command based on platform and type
        let cmd = Self::build_shell_command(shell_type, working_dir);

        // Spawn the shell process
        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("Failed to spawn shell: {}", e))?;

        // Get writer for the master side and offload writes to a bounded background thread
        let mut writer = pair
            .master
            .take_writer()
            .map_err(|e| format!("Failed to get PTY writer: {}", e))?;
        let (write_tx, write_rx) = mpsc::sync_channel::<Vec<u8>>(MAX_WRITE_QUEUE_ITEMS);
        thread::spawn(move || {
            while let Ok(chunk) = write_rx.recv() {
                if let Err(e) = writer.write_all(&chunk) {
                    log::debug!("PTY write error: {}", e);
                    break;
                }
                if let Err(e) = writer.flush() {
                    log::debug!("PTY flush error: {}", e);
                    break;
                }
            }
            log::debug!("PTY writer thread exiting");
        });

        // Get reader for the master side
        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| format!("Failed to get PTY reader: {}", e))?;

        // Create bounded output queue for communication
        let queue = Arc::new((
            Mutex::new(PtyQueue {
                buf: VecDeque::new(),
                closed: false,
            }),
            Condvar::new(),
        ));
        let reader_queue = Arc::clone(&queue);

        // Spawn background thread to read from PTY
        thread::spawn(move || {
            let (lock, cv) = &*reader_queue;
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => {
                        // EOF - process has exited
                        break;
                    }
                    Ok(n) => {
                        let mut state = match lock.lock() {
                            Ok(g) => g,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        while !state.closed && state.buf.len() + n > MAX_PENDING_PTY_BYTES {
                            state = match cv.wait(state) {
                                Ok(g) => g,
                                Err(poisoned) => poisoned.into_inner(),
                            };
                        }
                        if state.closed {
                            break;
                        }
                        state.buf.extend(&buf[..n]);
                        drop(state);
                        cv.notify_all();
                    }
                    Err(e) => {
                        log::debug!("PTY read error: {}", e);
                        break;
                    }
                }
            }
            let mut state = match lock.lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            state.closed = true;
            drop(state);
            cv.notify_all();
            log::debug!("PTY reader thread exiting");
        });

        Ok(Self {
            write_tx: Some(write_tx),
            queue,
            pty_pair: pair,
            child_running: true,
            child,
        })
    }

    /// Get the process ID of the child process.
    pub fn pid(&self) -> u32 {
        self.child.process_id().unwrap_or(0)
    }

    /// Build the shell command for the specified shell type.
    fn build_shell_command(
        #[cfg_attr(not(windows), allow(unused_variables))] shell_type: ShellType,
        working_dir: Option<std::path::PathBuf>,
    ) -> CommandBuilder {
        #[cfg(windows)]
        let mut cmd = Self::build_windows_shell_command(shell_type);

        #[cfg(not(windows))]
        let mut cmd = Self::build_unix_shell_command();

        // Set working directory: use provided path, fall back to current dir, then home
        if let Some(dir) = working_dir {
            cmd.cwd(dir);
        } else if let Ok(cwd) = std::env::current_dir() {
            cmd.cwd(cwd);
        } else if let Some(home) = dirs::home_dir() {
            cmd.cwd(home);
        }

        // Set TERM environment variable for proper terminal behavior
        cmd.env("TERM", "xterm-256color");

        // Set COLORTERM for true color support
        cmd.env("COLORTERM", "truecolor");

        cmd
    }

    #[cfg(windows)]
    fn build_windows_shell_command(shell_type: ShellType) -> CommandBuilder {
        let (mut cmd, win_shell) = match shell_type {
            ShellType::PowerShell => (
                CommandBuilder::new("powershell.exe"),
                WindowsLaunchShell::PowerShell,
            ),
            ShellType::Cmd => {
                let shell = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
                (CommandBuilder::new(shell), WindowsLaunchShell::Cmd)
            }
            ShellType::Wsl => (CommandBuilder::new("wsl.exe"), WindowsLaunchShell::Wsl),
            ShellType::Default => {
                if is_windows_powershell_available() {
                    (
                        CommandBuilder::new("powershell.exe"),
                        WindowsLaunchShell::PowerShell,
                    )
                } else {
                    let shell = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".to_string());
                    (CommandBuilder::new(shell), WindowsLaunchShell::Cmd)
                }
            }
        };
        apply_windows_utf8_init(&mut cmd, win_shell);
        cmd
    }

    #[cfg(not(windows))]
    fn build_unix_shell_command() -> CommandBuilder {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".to_string());
        let mut cmd = CommandBuilder::new(&shell);

        // Add -l flag for login shell behavior (loads profile)
        if shell.contains("bash") || shell.contains("zsh") {
            cmd.arg("-l");
        }

        cmd
    }

    /// Write data to the PTY (send to shell via bounded background writer).
    pub fn write(&mut self, data: &[u8]) -> Result<(), String> {
        if data.is_empty() {
            return Ok(());
        }
        let Some(ref tx) = self.write_tx else {
            return Err("PTY writer closed".to_string());
        };
        match tx.try_send(data.to_vec()) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err("PTY write queue is full".to_string()),
            Err(TrySendError::Disconnected(_)) => Err("PTY writer disconnected".to_string()),
        }
    }

    /// Read available data from the PTY (non-blocking).
    /// Returns Ok(Some(data)) if data is available, Ok(None) if no data.
    pub fn read(&mut self) -> Result<Option<Vec<u8>>, String> {
        let (lock, cv) = &*self.queue;
        let mut state = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if state.buf.is_empty() {
            if state.closed {
                self.child_running = false;
                return Err("PTY reader disconnected".to_string());
            }
            return Ok(None);
        }
        let n = state.buf.len().min(MAX_READ_BYTES);
        let data: Vec<u8> = state.buf.drain(..n).collect();
        drop(state);
        cv.notify_all();
        Ok(Some(data))
    }

    /// Check if the child process is still running.
    pub fn is_running(&self) -> bool {
        self.child_running
    }

    /// Resize the PTY.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), String> {
        self.pty_pair
            .master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| format!("Failed to resize PTY: {}", e))
    }
}

impl Drop for TerminalPty {
    fn drop(&mut self) {
        // Drop writer channel so the background writer thread exits cleanly.
        self.write_tx.take();

        // Wake the reader thread and tell it to stop waiting for buffer space.
        {
            let (lock, cv) = &*self.queue;
            if let Ok(mut state) = lock.lock() {
                state.closed = true;
                cv.notify_all();
            }
        }
        // Attempt graceful child process cleanup
        if self.child_running {
            match self.child.kill() {
                Ok(()) => log::debug!("Terminal child process killed on drop"),
                Err(e) => log::debug!("Terminal child process may have already exited: {}", e),
            }
        }
        // Reap child process with a bounded timeout after kill
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    log::debug!("Terminal child exited with status: {:?}", status);
                    break;
                }
                Ok(None) => {
                    if std::time::Instant::now() >= deadline {
                        log::debug!("Terminal child still running after kill timeout");
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => {
                    log::debug!("Could not check terminal child status: {}", e);
                    break;
                }
            }
        }
        log::debug!("TerminalPty dropped, resources released");
    }
}
