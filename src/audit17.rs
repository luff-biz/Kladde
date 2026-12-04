// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 17: unit tests for the findings of the security audit of round 15.
//! Each failed before its fix (logs in .tmp/before17-*.txt; see README).

#[cfg(test)]
mod tests {
    use crate::runner::{expand, start, Event, Spec, Where, OUTPUT_LIMIT};
    use std::time::{Duration, Instant};

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a17-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        d
    }

    /// Runs a script; (stdout, stderr, time until Exit or None when no Exit came).
    fn run(script: String, env: Vec<(String, String)>, dir: &std::path::Path, max: Duration) -> (String, String, Option<Duration>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let t = Instant::now();
        let _r = start(&Spec { script, env, dir: Some(dir.to_path_buf()) }, Where::Direct, OUTPUT_LIMIT, move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
        let (mut out, mut err, mut took) = (String::new(), String::new(), None);
        while t.elapsed() < max {
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(Event::Out(s)) => out.push_str(&s),
                Ok(Event::Err(s)) => err.push_str(&s),
                Ok(Event::Exit { .. }) => {
                    took = Some(t.elapsed());
                    break;
                }
                _ => {}
            }
        }
        (out, err, took)
    }

    // 3: "<<" inside $(( )) and (( )) is a shift, not a heredoc
    #[test]
    fn p3_shift_in_arithmetic_is_no_heredoc() {
        let d = tmp("arith");
        let name = |_: &str| "a b*".to_string();
        for cmd in ["echo $((1<<2))\nprintf '[%s]' $(FILE_NAME)", "x=1; (( x <<= 3 )); echo $x\nprintf '[%s]' $(FILE_NAME)"] {
            let (s, e) = expand(cmd, name);
            assert!(s.contains("printf '[%s]' \"${KLADDE_FILE_NAME}\""), "one argument expected: {s}");
            let (out, err, _) = run(s, e, &d, Duration::from_secs(10));
            // (( )) is bash; under dash it is a subshell – only the second line matters
            assert!(out.ends_with("[a b*]"), "{cmd:?} → {out:?} {err:?}");
        }
        // a real heredoc after arithmetic still is one
        let (s, e) = expand("echo $((2<<1))\ncat <<EOF\n<$(FILE_NAME)>\nEOF", name);
        assert_eq!(run(s, e, &d, Duration::from_secs(10)).0, "4\n<a b*>\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A copy of `sleep` with a name of its own (no clash with other checks).
    fn sleeper(d: &std::path::Path, tag: &str) -> std::path::PathBuf {
        let p = d.join(format!("kladde-a17-{tag}-{}", std::process::id()));
        let sleep = ["/usr/bin/sleep", "/bin/sleep"].into_iter().find(|p| std::path::Path::new(p).exists()).unwrap();
        std::fs::copy(sleep, &p).unwrap();
        p
    }
    fn running(p: &std::path::Path) -> bool {
        std::process::Command::new("pgrep").arg("-f").arg(p).output().is_ok_and(|o| o.status.success())
    }
    fn end(p: &std::path::Path) {
        let _ = std::process::Command::new("pkill").arg("-KILL").arg("-f").arg(p).status();
    }

    // 4: a detached process that keeps the output open doesn't hold back "finished"
    #[test]
    fn p4_exit_is_reported_although_a_detached_process_keeps_the_output() {
        let d = tmp("detached");
        let s = sleeper(&d, "detached");
        let script = format!("setsid '{}' 6 & echo started", s.display());
        let (out, _, took) = run(script, vec![], &d, Duration::from_secs(10));
        let still = running(&s);
        end(&s);
        assert_eq!(out, "started\n");
        assert!(took.is_some_and(|t| t < Duration::from_secs(3)), "exit reported after {took:?} (the detached process holds stdout)");
        // (setsid survives the command – documented in the README)
        assert!(still, "the setsid process should still run");
        let _ = std::fs::remove_dir_all(&d);
    }

    // 4: `prog &` ends with the command (the watcher ends the whole group)
    #[test]
    fn p4_background_job_ends_with_the_command() {
        let d = tmp("bg");
        let s = sleeper(&d, "bg");
        let script = format!("'{}' 30 & echo started", s.display());
        let (out, _, took) = run(script, vec![], &d, Duration::from_secs(10));
        let t = Instant::now();
        while running(&s) && t.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(50));
        }
        let still = running(&s);
        end(&s);
        assert_eq!(out, "started\n");
        assert!(took.is_some());
        assert!(!still, "a background job outlived the command");
        let _ = std::fs::remove_dir_all(&d);
    }
}
