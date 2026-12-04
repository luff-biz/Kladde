// SPDX-License-Identifier: GPL-3.0-or-later
//! Developer checks of round 16 in the picture mode (debug builds,
//! KLADDE_SCREENSHOT_ROUND16; run inside tools/isolated.sh).
//! Part 0: line endings kept through commands and undo (0a), monitoring (0d).

use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::editor::Editor;

fn check(name: &str, ok: bool, detail: impl AsRef<str>) {
    eprintln!("kladde-r16: {name} {} {}", if ok { "PASS" } else { "FAIL" }, detail.as_ref());
}

fn dir() -> std::path::PathBuf {
    let d = std::env::var("KLADDE_ISOLATED").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("r16");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn run(ed: &Rc<Editor>, action: &str) {
    let _ = gtk::prelude::WidgetExt::activate_action(&ed.window, &format!("win.{action}"), None);
}

/// One case: file bytes, what to select, the steps (actions), the expected bytes after saving.
struct Case {
    name: &'static str,
    bytes: Vec<u8>,
    /// (start line, end line) selected (whole lines), None: cursor in line 0
    select: Option<(i32, i32)>,
    cursor_line: i32,
    steps: Vec<&'static str>,
    expect: Vec<u8>,
}

fn cases() -> Vec<Case> {
    let mixed = b"a\r\nb\nc\r\nd".to_vec();
    vec![
        Case { name: "delete-line+undo", bytes: mixed.clone(), select: None, cursor_line: 1, steps: vec!["delete-line", "undo"], expect: mixed.clone() },
        Case { name: "delete-line+undo+redo", bytes: mixed.clone(), select: None, cursor_line: 1, steps: vec!["delete-line", "undo", "redo"], expect: b"a\r\nc\r\nd".to_vec() },
        Case { name: "join-lines+undo", bytes: mixed.clone(), select: None, cursor_line: 0, steps: vec!["join-lines", "undo"], expect: mixed.clone() },
        Case { name: "trim-trailing", bytes: b"a  \r\nb \nc\r\nd ".to_vec(), select: None, cursor_line: 0, steps: vec!["trim-trailing"], expect: b"a\r\nb\nc\r\nd".to_vec() },
        Case { name: "trim-trailing+undo", bytes: b"a  \r\nb \nc\r\nd ".to_vec(), select: None, cursor_line: 0, steps: vec!["trim-trailing", "undo"], expect: b"a  \r\nb \nc\r\nd ".to_vec() },
        Case { name: "remove-empty-lines", bytes: b"a\r\n\nb\n\r\nc".to_vec(), select: None, cursor_line: 0, steps: vec!["remove-empty-lines"], expect: b"a\r\nb\nc".to_vec() },
        Case { name: "sort-lines (ending goes with its line)", bytes: b"b\r\na\nc".to_vec(), select: None, cursor_line: 0, steps: vec!["sort-lines"], expect: b"a\nb\r\nc".to_vec() },
        Case { name: "sort-lines+undo", bytes: b"b\r\na\nc".to_vec(), select: None, cursor_line: 0, steps: vec!["sort-lines", "undo"], expect: b"b\r\na\nc".to_vec() },
        Case { name: "uppercase over lines+undo", bytes: mixed.clone(), select: Some((0, 3)), cursor_line: 0, steps: vec!["uppercase", "undo"], expect: mixed.clone() },
        Case { name: "uppercase over lines", bytes: mixed.clone(), select: Some((0, 3)), cursor_line: 0, steps: vec!["uppercase"], expect: b"A\r\nB\nC\r\nD".to_vec() },
        Case { name: "move-line-down (takes its ending)", bytes: b"a\r\nb\nc\r\nd".to_vec(), select: None, cursor_line: 1, steps: vec!["move-line-down"], expect: b"a\r\nc\r\nb\nd".to_vec() },
        Case { name: "move-line-down+undo", bytes: mixed.clone(), select: None, cursor_line: 1, steps: vec!["move-line-down", "undo"], expect: mixed.clone() },
        Case { name: "U+2029 kept by trim+sort", bytes: "b \u{2029}a\nc".as_bytes().to_vec(), select: None, cursor_line: 0, steps: vec!["trim-trailing"], expect: "b\u{2029}a\nc".as_bytes().to_vec() },
        Case { name: "lone CR kept by duplicate", bytes: b"a\rb\nc".to_vec(), select: None, cursor_line: 2, steps: vec!["duplicate-line"], expect: b"a\rb\nc\nc".to_vec() },
    ]
}

pub fn round16_checks(ed: &Rc<Editor>) {
    // the picture waits until all checks (also git and 100 000 lines) are done (round 18, 0k)
    crate::hold_screenshot(true);
    let all = cases();
    run_case(ed.clone(), all, 0);
}

fn run_case(ed: Rc<Editor>, mut rest: Vec<Case>, n: usize) {
    if rest.is_empty() {
        monitor_cr(&ed);
        return;
    }
    let c = rest.remove(0);
    let path = dir().join(format!("eol-{n}.txt"));
    let _ = std::fs::write(&path, &c.bytes);
    let ed2 = ed.clone();
    ed.open_file(gio::File::for_path(&path), move |r| {
        let Ok(d) = r else {
            check(&format!("0a-{}", c.name), false, "not opened");
            return;
        };
        ed2.select_doc(&d);
        match c.select {
            Some((a, b)) => {
                let s = d.buffer.iter_at_line(a).unwrap();
                let mut e = d.buffer.iter_at_line(b).unwrap();
                e.forward_to_line_end();
                d.buffer.select_range(&s, &e);
            }
            None => d.buffer.place_cursor(&d.buffer.iter_at_line(c.cursor_line).unwrap_or(d.buffer.end_iter())),
        }
        for s in &c.steps {
            run(&ed2, s);
        }
        d.buffer.set_modified(true);
        let (ed3, p2) = (ed2.clone(), path.clone());
        ed2.save_doc(&d, move |ok| {
            let got = std::fs::read(&p2).unwrap_or_default();
            check(&format!("0a-{}", c.name), ok && got == c.expect, format!("{:?} expected {:?}", String::from_utf8_lossy(&got), String::from_utf8_lossy(&c.expect)));
            run_case(ed3, rest, n + 1);
        });
    });
}

/// 0d: a CR that comes more than a second before its LF makes no extra line;
/// a rewrite with the same size and the same mtime is noticed (inode/ctime).
fn monitor_cr(ed: &Rc<Editor>) {
    let p = dir().join("late-cr.log");
    let _ = std::fs::write(&p, "eins\r");
    let ed2 = ed.clone();
    let p2 = p.clone();
    ed.open_file(gio::File::for_path(&p), move |r| {
        let Ok(d) = r else { return };
        ed2.select_doc(&d);
        run(&ed2, "monitor");
        let (ed3, d3, p3) = (ed2.clone(), d.clone(), p2.clone());
        glib::timeout_add_local_once(Duration::from_millis(2500), move || {
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&p3) {
                let _ = f.write_all(b"\nzwei\r\n");
            }
            let (ed4, d4, p4) = (ed3.clone(), d3.clone(), p3.clone());
            glib::timeout_add_local_once(Duration::from_millis(2500), move || {
                let lines = d4.buffer.line_count();
                check("0d-late-cr-no-extra-line", lines == 3, format!("{lines} lines {:?}", d4.text()));
                // same size, same mtime, other content (rewritten in place, mtime set back)
                let meta = std::fs::metadata(&p4).unwrap();
                let mtime = meta.modified().unwrap();
                let len = meta.len() as usize;
                let _ = std::fs::write(&p4, "X".repeat(len));
                let f = std::fs::File::options().write(true).open(&p4).unwrap();
                let _ = f.set_modified(mtime);
                drop(f);
                let (ed5, d5) = (ed4.clone(), d4.clone());
                glib::timeout_add_local_once(Duration::from_millis(2500), move || {
                    check("0d-same-size-same-mtime-rewrite", d5.text().starts_with("XXXX"), format!("{:?}", d5.text()));
                    run(&ed5, "monitor");
                    eprintln!("kladde-r16: part0 done");
                    crate::checks16::after_part0(&ed5);
                });
            });
        });
    });
}

/// Paket A checks run after part 0 (checks16a.rs).
pub fn after_part0(ed: &Rc<Editor>) {
    crate::checks16a::run_all(ed);
}
