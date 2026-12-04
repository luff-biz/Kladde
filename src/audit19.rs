// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 19, part 0: unit tests for the control audit of the correction round.
//! Each failed before its fix (logs in .tmp/before19-*.txt; see README).

#[cfg(test)]
mod tests {
    use std::time::Duration;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a19-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fifo(p: &std::path::Path) {
        let c = std::ffi::CString::new(p.to_str().unwrap()).unwrap();
        // SAFETY: mkfifo on a path we own
        assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    }

    fn within<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        rx.recv_timeout(Duration::from_secs(secs)).ok()
    }

    // 0d: "<<" that is no heredoc start: here-string, $[ ], ${x:-…}, backticks
    #[test]
    fn p0d_no_heredoc_in_other_constructs() {
        let d = tmp("q");
        for first in ["cat <<< hallo", "echo $[1<<2]", "echo ${x:-<<EOF}", "echo `echo <<`"] {
            let cmd = format!("{first}\nprintf '[%s]' $(FILE_NAME)");
            let (s, e) = crate::runner::expand(&cmd, |_| "a b*".into());
            assert!(s.contains("printf '[%s]' \"${KLADDE_FILE_NAME}\""), "{first:?}: {s}");
            let out = std::process::Command::new("sh").arg("-c").arg(&s).envs(e).current_dir(&d).output().unwrap();
            let out = String::from_utf8_lossy(&out.stdout).to_string();
            assert!(out.ends_with("[a b*]"), "{first:?} → {out:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    // 0f: the terminal's output never goes to a pipe of Kladde++ (a full pipe blocked it)
    #[test]
    fn p0f_terminal_output_goes_nowhere() {
        let d = tmp("term");
        let r = within(10, move || {
            let mut c = crate::runner::spawn_terminal(&d, crate::runner::Where::Direct, "head -c 2000000 /dev/zero >&2; head -c 2000000 /dev/zero; exit 0").unwrap();
            let piped = c.stderr.is_some() || c.stdout.is_some();
            let status = c.wait().map(|s| s.success()).unwrap_or(false);
            (piped, status)
        });
        assert_eq!(r, Some((false, true)), "the terminal wrote into a pipe of Kladde++ (or blocked on it)");
    }

    // 0i: reading a FIFO that took the file's place never blocks; capped reads
    #[test]
    fn p0i_regular_files_only_and_capped() {
        let d = tmp("fifo");
        let f = d.join("swap.txt");
        fifo(&f);
        let f2 = f.clone();
        let r = within(3, move || crate::safeopen::read_regular(&f2, 1024).is_err());
        assert_eq!(r, Some(true), "reading a FIFO blocked or succeeded");
        let g = gtk::gio::File::for_path(&f);
        let r = within(3, move || {
            let ctx = gtk::glib::MainContext::new();
            ctx.with_thread_default(|| ctx.block_on(crate::safeopen::read_capped(&g, 1024, Duration::from_secs(10)))).unwrap().is_err()
        });
        assert_eq!(r, Some(true), "read_capped on a FIFO blocked or succeeded");
        let big = d.join("big.txt");
        std::fs::write(&big, vec![b'a'; 5000]).unwrap();
        assert!(crate::safeopen::read_regular(&big, 4000).is_err());
        assert_eq!(crate::safeopen::read_regular(&big, 5000).map(|(b, _)| b.len()), Ok(5000));
        // "In Dateien suchen" never reads a FIFO or more than its limit
        let r = within(3, move || crate::searchcore::read_file_for_search(&f, 16).is_none());
        assert_eq!(r, Some(true), "search read blocked on a FIFO");
        assert!(crate::searchcore::read_file_for_search(&big, 4000).is_none());
        let _ = std::fs::remove_dir_all(&d);
    }
}
