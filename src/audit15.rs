// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 15: unit tests for the "Ausführen" security audit. They failed
//! before the fixes (see README → Round 15).

#[cfg(test)]
mod tests {
    use crate::runner::{expand, start, Event, Spec, Where, OUTPUT_LIMIT};
    use std::time::{Duration, Instant};

    fn run(script: String, env: Vec<(String, String)>, dir: &std::path::Path) -> (String, String) {
        let (tx, rx) = std::sync::mpsc::channel();
        let _r = start(&Spec { script, env, dir: Some(dir.to_path_buf()) }, Where::Direct, OUTPUT_LIMIT, move |e| {
            let _ = tx.send(e);
        })
        .unwrap();
        let (mut out, mut err) = (String::new(), String::new());
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(10) {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(Event::Out(s)) => out.push_str(&s),
                Ok(Event::Err(s)) => err.push_str(&s),
                Ok(Event::Exit { .. }) => break,
                _ => {}
            }
        }
        (out, err)
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = crate::testdir::root().join(format!("kladde-a15-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        d
    }

    // 5: a file name with a leading "-" never becomes an option
    #[test]
    fn p5_leading_dash_is_no_option() {
        let d = tmp("dash");
        std::fs::write(d.join("-ovictim.txt"), "b\na\n").unwrap();
        std::fs::write(d.join("victim.txt"), "unverändert\n").unwrap();
        let (script, env) = expand("sort $(FILE_NAME); echo $(NAME_PART)", |v| match v {
            "FILE_NAME" => "-ovictim.txt".into(),
            "NAME_PART" => "-n".into(),
            _ => String::new(),
        });
        let (out, _) = run(script, env, &d);
        assert_eq!(std::fs::read_to_string(d.join("victim.txt")).unwrap(), "unverändert\n");
        assert_eq!(out, "a\nb\n./-n\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    // 8: $'…', comments and heredocs
    #[test]
    fn p8_quoting_ansi_c_comments_heredocs() {
        let d = tmp("quote");
        let val = |_: &str| "a b".to_string();
        // $'…': escapes still work after the variable
        let (s, e) = expand("printf '%s|' $'x\\t$(FILE_NAME)\\ty'", val);
        assert_eq!(run(s, e, &d).0, "x\ta b\ty|");
        // a comment is left alone
        let (s, _) = expand("echo hi # $(FILE_NAME)", val);
        assert_eq!(s, "echo hi # $(FILE_NAME)");
        // heredoc body: the value as it is (no extra quotes); quoted delimiter: no expansion
        let (s, e) = expand("cat <<EOF\n[$(FILE_NAME)]\nEOF\ncat <<'END'\n[$(FILE_NAME)]\nEND\necho \"$(FILE_NAME)\"", val);
        assert_eq!(run(s, e, &d).0, "[a b]\n[$(FILE_NAME)]\na b\n");
        let _ = std::fs::remove_dir_all(&d);
    }

    // 3: the Flatpak permission is not shipped
    #[test]
    fn p3_manifest_without_flatpak_permission() {
        let m = include_str!("../flatpak/app.kladde.Kladde.json");
        assert!(!m.contains("org.freedesktop.Flatpak"), "the manifest must not grant --talk-name=org.freedesktop.Flatpak");
    }
}
