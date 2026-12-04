// SPDX-License-Identifier: GPL-3.0-or-later
//! stdio <-> Unix socket bridge for MCP clients, plus the socket security
//! helpers shared with the server (std + libc only, no GTK needed).

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

/// Largest single JSON-RPC message (one line) accepted in either direction.
pub const MAX_MESSAGE: usize = 16 * 1024 * 1024;

/// `$XDG_RUNTIME_DIR/app/app.kladde.Kladde/mcp.sock` – the same place inside and
/// outside the Flatpak sandbox. In debug builds `KLADDE_MCP_SOCKET` (an absolute
/// path) overrides it for tests. Without `XDG_RUNTIME_DIR` there is no MCP at
/// all: never a shared fallback such as /tmp.
pub fn socket_path() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        if let Some(p) = std::env::var_os("KLADDE_MCP_SOCKET").map(PathBuf::from) {
            return p.is_absolute().then_some(p);
        }
    }
    let base = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    if !base.is_absolute() {
        return None;
    }
    Some(base.join("app").join("app.kladde.Kladde").join("mcp.sock"))
}

pub fn my_uid() -> u32 {
    // SAFETY: getuid never fails and has no side effects.
    unsafe { libc::getuid() }
}

/// Creates the socket folder with mode 0700 and makes sure only we can use it.
pub fn ensure_private_dir(dir: &Path) -> std::io::Result<()> {
    // write-check(runtime): the bridge's private folder in the runtime folder
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let meta = std::fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Socket-Ordner ist kein echter Ordner"));
    }
    if meta.uid() != my_uid() {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Socket-Ordner gehört einem anderen Benutzer"));
    }
    if meta.mode() & 0o077 != 0 {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// The user id and process id at the other end of a Unix socket (SO_PEERCRED).
pub fn peer_cred(stream: &UnixStream) -> Option<(u32, i32)> {
    let mut cred = libc::ucred { pid: 0, uid: u32::MAX, gid: u32::MAX };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: valid fd, cred/len point to properly sized, writable memory.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut libc::ucred as *mut libc::c_void,
            &mut len,
        )
    };
    (rc == 0).then_some((cred.uid, cred.pid))
}

/// One line from the other side.
pub enum Line {
    Text(String),
    /// longer than `MAX_MESSAGE`; the rest of the line was skipped
    TooLarge,
}

/// Reads one line (without the newline). `Ok(None)` at end of input. A line
/// longer than `MAX_MESSAGE` is skipped up to its end and reported as `TooLarge`.
pub fn read_line_limited<R: BufRead>(reader: &mut R) -> std::io::Result<Option<Line>> {
    let mut buf = Vec::new();
    let n = reader.by_ref().take(MAX_MESSAGE as u64 + 1).read_until(b'\n', &mut buf)?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > MAX_MESSAGE {
        // skip the remainder of this line without keeping it in memory
        if buf.last() != Some(&b'\n') {
            loop {
                let chunk = reader.fill_buf()?;
                if chunk.is_empty() {
                    break;
                }
                match chunk.iter().position(|b| *b == b'\n') {
                    Some(i) => {
                        reader.consume(i + 1);
                        break;
                    }
                    None => {
                        let len = chunk.len();
                        reader.consume(len);
                    }
                }
            }
        }
        return Ok(Some(Line::TooLarge));
    }
    while buf.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
        buf.pop();
    }
    Ok(Some(Line::Text(String::from_utf8_lossy(&buf).into_owned())))
}

fn connect(path: &Path) -> Option<UnixStream> {
    let s = UnixStream::connect(path).ok()?;
    // only talk to an editor that runs as the same user
    match peer_cred(&s) {
        Some((uid, _)) if uid == my_uid() => Some(s),
        _ => None,
    }
}

const TOO_LARGE: &str = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Message too large (more than 16 MB)"}}"#;
const ANSWER_TOO_LARGE: &str = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":"Answer from the editor too large (more than 16 MB)"}}"#;

/// Connects stdin/stdout to the running editor. It never starts the editor:
/// MCP works only while Kladde++ runs with the interface switched on.
pub fn run_bridge() -> i32 {
    let Some(path) = socket_path() else {
        eprintln!("kladde --mcp: XDG_RUNTIME_DIR is not set – the MCP interface is not available");
        return 1;
    };
    let Some(stream) = connect(&path) else {
        eprintln!(
            "kladde --mcp: Kladde++ does not answer at {}. Start Kladde++ and switch the MCP interface on (Einstellungen → Allgemein).",
            path.display()
        );
        return 1;
    };
    let Ok(mut to_editor) = stream.try_clone() else { return 1 };
    let stdout = std::sync::Arc::new(std::sync::Mutex::new(std::io::stdout()));
    let out2 = stdout.clone();
    let writer = std::thread::spawn(move || {
        let mut input = BufReader::new(std::io::stdin());
        loop {
            match read_line_limited(&mut input) {
                Ok(Some(Line::Text(line))) => {
                    if to_editor.write_all(line.as_bytes()).is_err() || to_editor.write_all(b"\n").is_err() {
                        break;
                    }
                    let _ = to_editor.flush();
                }
                Ok(Some(Line::TooLarge)) => {
                    // answer the client instead of silently dropping the request
                    if let Ok(mut o) = out2.lock() {
                        let _ = writeln!(o, "{TOO_LARGE}");
                        let _ = o.flush();
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    eprintln!("kladde --mcp: {e}");
                    break;
                }
            }
        }
        let _ = to_editor.shutdown(std::net::Shutdown::Write);
    });
    let mut reader = BufReader::new(stream);
    loop {
        match read_line_limited(&mut reader) {
            Ok(Some(Line::Text(line))) => {
                let Ok(mut out) = stdout.lock() else { break };
                if writeln!(out, "{line}").is_err() {
                    break;
                }
                let _ = out.flush();
            }
            Ok(Some(Line::TooLarge)) => {
                eprintln!("kladde --mcp: an answer from the editor was larger than 16 MB and was dropped");
                if let Ok(mut o) = stdout.lock() {
                    let _ = writeln!(o, "{ANSWER_TOO_LARGE}");
                    let _ = o.flush();
                }
            }
            Ok(None) | Err(_) => break,
        }
    }
    // the editor closed the connection ("Trennen", editor quit): end now
    // instead of waiting for the client's next line on stdin
    drop(writer);
    if let Ok(mut o) = stdout.lock() {
        let _ = o.flush();
    }
    eprintln!("kladde --mcp: the editor closed the connection");
    std::process::exit(0)
}
