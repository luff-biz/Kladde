// SPDX-License-Identifier: GPL-3.0-or-later
//! Round 30 (Korrekturrunde K, audit of round J): unit tests.
//! cargo test --bin kladde-gtk audit30 -- --test-threads=1
#![cfg(test)]

use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};

fn base(n: &str) -> PathBuf {
    let b = crate::testdir::root().join(format!("kladde-audit30-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&b);
    std::fs::create_dir_all(&b).unwrap();
    std::fs::set_permissions(&b, std::fs::Permissions::from_mode(0o700)).unwrap();
    b
}

fn ct(p: &Path) -> String {
    match crate::textio::config_target(p) {
        Ok(t) => format!("OK {}", t.display()),
        Err(e) => format!("ERR {e}"),
    }
}

/// 9: config_target follows only links whose whole way is safe; a missing
/// folder of the target is named as such.
#[test]
fn k9_config_target_whole_way() {
    let b = base("ct");
    let cfg = b.join("cfg");
    let repo = b.join("repo");
    let open = b.join("open777");
    for d in [&cfg, &repo, &open] {
        std::fs::create_dir_all(d).unwrap();
    }
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
    std::fs::write(repo.join("s.json"), "{}").unwrap();
    std::fs::write(open.join("s.json"), "{}").unwrap();
    std::fs::write(cfg.join("plain.json"), "{}").unwrap();
    let tmp_link = crate::testdir::root().join(format!("kladde-audit30-link-{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp_link);
    type Mk = Box<dyn Fn(&Path)>;
    let cases: Vec<(&str, PathBuf, Mk, &str)> = vec![
        ("a plain file", cfg.join("plain.json"), Box::new(|_| {}), "OK"),
        ("b own link -> own file in 0700", cfg.join("b"), Box::new({ let t = repo.join("s.json"); move |p| symlink(&t, p).unwrap() }), "OK"),
        ("c own link -> new file in 0700", cfg.join("c"), Box::new({ let t = repo.join("new.json"); move |p| symlink(&t, p).unwrap() }), "OK"),
        ("d own link -> new file in /tmp", cfg.join("d"), Box::new(|p| symlink("/tmp/kladde-audit30-nonexistent.json", p).unwrap()), "ERR"),
        ("e own link -> own file in a 0777 folder", cfg.join("e"), Box::new({ let t = open.join("s.json"); move |p| symlink(&t, p).unwrap() }), "ERR"),
        ("f chain own -> own -> file", cfg.join("f"), Box::new({ let r = repo.clone(); let c = cfg.clone(); move |p| { symlink(r.join("s.json"), c.join("f2")).unwrap(); symlink(c.join("f2"), p).unwrap(); } }), "OK"),
        ("g link -> root's link /etc/localtime", cfg.join("g"), Box::new(|p| symlink("/etc/localtime", p).unwrap()), "ERR"),
        ("h link -> root's file /etc/hostname", cfg.join("h"), Box::new(|p| symlink("/etc/hostname", p).unwrap()), "ERR"),
        ("i link -> a folder", cfg.join("i"), Box::new({ let r = repo.clone(); move |p| symlink(&r, p).unwrap() }), "ERR"),
        ("j loop", cfg.join("j"), Box::new({ let c = cfg.clone(); move |p| { symlink(c.join("j2"), p).unwrap(); symlink(p, c.join("j2")).unwrap(); } }), "ERR"),
        ("k relative", cfg.join("k"), Box::new(|p| symlink("../repo/s.json", p).unwrap()), "OK"),
        ("l own link in /tmp -> own file", cfg.join("l"), Box::new({ let r = repo.clone(); let t = tmp_link.clone(); move |p| { symlink(r.join("s.json"), &t).unwrap(); symlink(&t, p).unwrap(); } }), "OK"),
        ("m link -> /tmp itself", cfg.join("m"), Box::new(|p| symlink("/tmp", p).unwrap()), "ERR"),
        ("n link -> /var/tmp/new", cfg.join("n"), Box::new(|p| symlink("/var/tmp/kladde-audit30-x.json", p).unwrap()), "ERR"),
        ("o link -> new file in a missing folder", cfg.join("o"), Box::new({ let r = repo.clone(); move |p| symlink(r.join("nodir/x.json"), p).unwrap() }), "ERR fehlt"),
        ("p link -> through a link in a 0777 folder", cfg.join("p"), Box::new({ let o = open.clone(); let r = repo.clone(); move |p| { symlink(&r, o.join("viar")).unwrap(); symlink(o.join("viar/s.json"), p).unwrap(); } }), "ERR"),
    ];
    let mut wrong = Vec::new();
    for (name, p, mk, want) in cases {
        mk(&p);
        let got = ct(&p);
        let ok = match want.split_once(' ') {
            Some((w, word)) => got.starts_with(w) && got.contains(word),
            None => got.starts_with(want),
        };
        if !ok {
            wrong.push(format!("{name}: want {want}, got {got}"));
        }
    }
    let _ = std::fs::remove_file(&tmp_link);
    let _ = std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o700));
    assert!(wrong.is_empty(), "{wrong:#?}");
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
    // through a safe link: the link stays, the target is written with its permissions
    std::fs::set_permissions(repo.join("s.json"), std::fs::Permissions::from_mode(0o640)).unwrap();
    crate::textio::atomic_write_config(&cfg.join("b"), b"NEW", true).unwrap();
    assert!(std::fs::symlink_metadata(cfg.join("b")).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(repo.join("s.json")).unwrap(), "NEW");
    // refused: nothing written
    assert!(crate::textio::atomic_write_config(&cfg.join("p"), b"BAD", true).is_err());
    assert_eq!(std::fs::read_to_string(repo.join("s.json")).unwrap(), "NEW");
    let _ = std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o700));
    let _ = std::fs::remove_dir_all(&b);
}

/// 1: one lock per configuration folder – also through a link to it; free
/// again when its holder is gone.
#[test]
fn k1_folder_lock() {
    use crate::instance::{lock_file, Lock};
    let b = base("lock");
    let cfg = b.join("config/kladde");
    let (l1, f1) = lock_file(&cfg);
    assert_eq!(l1, Lock::Taken);
    // a second open of the same folder (another process – flock is per open file)
    assert_eq!(lock_file(&cfg).0, Lock::Busy);
    // the same folder through a link (like -settingsDir=~/.var/app/…)
    symlink(b.join("config"), b.join("alias")).unwrap();
    assert_eq!(lock_file(&b.join("alias/kladde")).0, Lock::Busy);
    drop(f1);
    // (a test running at the same time may fork: its child holds the file
    // for a moment until it starts its program – the lock is free after that)
    let mut l3 = Lock::Busy;
    let mut _f3 = None;
    for _ in 0..50 {
        let (l, f) = lock_file(&b.join("alias/kladde"));
        l3 = l;
        _f3 = f;
        if l3 == Lock::Taken {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(l3, Lock::Taken, "free again when its holder ends");
    let _ = std::fs::remove_dir_all(&b);
}

/// 8: only Kladde++'s own temporary names of session and settings, only of a process that is gone.
#[test]
fn k8_temp_leftovers() {
    use crate::instance::{clean_temp_leftovers, temp_leftover_pid};
    assert_eq!(temp_leftover_pid(".session.json.kladde-123-0.tmp"), Some(123));
    assert_eq!(temp_leftover_pid(".session.json.1.kladde-123-4.tmp"), Some(123));
    assert_eq!(temp_leftover_pid(".session.json.prev.kladde-77-0.tmp"), Some(77));
    assert_eq!(temp_leftover_pid(".settings.json.kladde-9-1.tmp"), Some(9));
    assert_eq!(temp_leftover_pid(".settings.json.ungespeichert.kladde-9-1.tmp"), Some(9));
    for no in ["session.json.kladde-1-0.tmp", ".notes.txt.kladde-1-0.tmp", ".session.json.kladde-1-0.tmp.x", ".session.json.kladde--0.tmp", ".session.json.kladde-1x-0.tmp", ".session.json.a.b.kladde-1-0.tmp", ".session.jsonx.kladde-1-0.tmp"] {
        assert_eq!(temp_leftover_pid(no), None, "{no}");
    }
    let b = base("tmp");
    // a process that is gone: a child that has ended
    let dead = std::process::Command::new("true").spawn().unwrap();
    let dead_pid = dead.id();
    let mut dead = dead;
    dead.wait().unwrap();
    let live = std::process::id();
    let names = [
        format!(".session.json.kladde-{dead_pid}-0.tmp"),
        format!(".settings.json.kladde-{dead_pid}-2.tmp"),
        format!(".session.json.kladde-{live}-0.tmp"),
        format!(".notes.kladde-{dead_pid}-0.tmp"),
    ];
    for n in &names {
        std::fs::write(b.join(n), "x").unwrap();
    }
    let mut gone = clean_temp_leftovers(&b);
    gone.sort();
    let mut want = vec![names[0].clone(), names[1].clone()];
    want.sort();
    assert_eq!(gone, want);
    assert!(b.join(&names[2]).exists() && b.join(&names[3]).exists());
    let _ = std::fs::remove_dir_all(&b);
}

/// 4: the copy of a big document comes half way between two session writes.
#[test]
fn k4_big_copies_between_session_writes() {
    use crate::rescue::big_copy_allowed;
    use std::time::Duration as D;
    let s = D::from_secs;
    // the session clock wrote at 0 of its cycle and writes again at 30: only 12..18 s into it
    for p in [0, 3, 5, 9, 11, 12, 14, 19, 22, 29] {
        assert!(!big_copy_allowed(Some(s(p)), Some(s(p)), None), "phase {p}");
    }
    for p in [15, 16, 18] {
        assert!(big_copy_allowed(Some(s(p)), Some(s(p)), None), "phase {p}");
    }
    // a session write 3 s after a change (here 3.6 s into the cycle): the
    // middle doesn't fit – at the end of the window (17.5..18 s), 12 s before the clock
    let ms = D::from_millis;
    assert!(!big_copy_allowed(Some(ms(15_700)), Some(ms(12_100)), None));
    assert!(big_copy_allowed(Some(ms(17_600)), Some(ms(14_000)), None));
    assert!(!big_copy_allowed(Some(ms(18_100)), Some(ms(14_500)), None));
    // the clock's last tick had nothing to write: the copy may come early in the cycle
    assert!(big_copy_allowed(Some(s(2)), Some(s(40)), None));
    // a session write (3 s after typing stopped) began 4 s ago: not now
    assert!(!big_copy_allowed(Some(s(14)), Some(s(4)), None));
    // the last copy 10 s ago: not yet; 25 s ago: the next window is taken
    assert!(!big_copy_allowed(Some(s(15)), Some(s(15)), Some(s(10))));
    assert!(big_copy_allowed(Some(s(15)), Some(s(15)), Some(s(25))));
    // a whole hour of typing: the copies are 30 s apart and 12 s or more from every tick
    let (mut last, mut copies) = (None::<u64>, Vec::new());
    for ms in (0..3_600_000u64).step_by(500) {
        let phase = D::from_millis(ms % 30_000);
        let since_session = D::from_millis(ms % 30_000);
        if big_copy_allowed(Some(phase), Some(since_session), last.map(|l| D::from_millis(ms - l))) {
            copies.push(ms);
            last = Some(ms);
        }
    }
    assert!(copies.len() >= 115 && copies.len() <= 121, "{}", copies.len());
    assert!(copies.iter().all(|c| { let p = c % 30_000; (15_000..=15_500).contains(&p) }), "{:?}", &copies[..3]);
}

/// 3: a long line goes into the colour buffer in pieces that never cut a word.
#[test]
fn k3_long_line_pieces() {
    use crate::export::piece_cut;
    assert_eq!(piece_cut("abc", 10), 3);
    assert_eq!(piece_cut("abcdefghij", 10), 10);
    // after the last blank in the second half
    assert_eq!(piece_cut("aaaaaa bbbbbbbbbb", 10), 7);
    // no blank: after another sign
    assert_eq!(piece_cut("aaaaaa.bbbbbbbbbb", 10), 7);
    // one word: cut at the limit
    assert_eq!(piece_cut(&"w".repeat(30), 10), 10);
    // characters, not bytes
    assert_eq!(piece_cut(&"ä".repeat(30), 10), 10);
    let line: String = (0..5000).map(|i| format!("word{i} ")).collect();
    let mut rest = line.as_str();
    let mut pieces = Vec::new();
    while !rest.is_empty() {
        let n = piece_cut(rest, 20_000);
        let cut: usize = rest.char_indices().nth(n).map(|(i, _)| i).unwrap_or(rest.len());
        pieces.push(&rest[..cut]);
        rest = &rest[cut..];
    }
    assert_eq!(pieces.concat(), line);
    assert!(pieces.iter().all(|p| p.chars().count() <= 20_000 && p.ends_with(' ')));
}

/// 6: the safe way of writing, piece by piece: a failure in the middle
/// leaves no target (a new file) or the old one – and no temporary file.
#[test]
fn k6_stream_write_all_or_nothing() {
    use std::io::Write;
    let b = base("stream");
    let target = b.join("neu.html");
    let mut half = |f: &mut std::fs::File| -> std::io::Result<()> {
        f.write_all(&vec![b'x'; 1 << 20])?;
        Err(std::io::Error::other("crash in the middle"))
    };
    for anonymous in [true, false] {
        assert!(crate::textio::atomic_write_stream(&target, &mut half, &|| true, None, anonymous).is_err());
        assert_eq!(std::fs::read_dir(&b).unwrap().count(), 0, "anonymous {anonymous}");
    }
    // an existing file stays as it was; its permissions are kept when replaced
    std::fs::write(&target, "ALT").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o640)).unwrap();
    assert!(crate::textio::atomic_write_stream(&target, &mut half, &|| true, None, true).is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "ALT");
    let mut whole = |f: &mut std::fs::File| -> std::io::Result<()> { f.write_all(b"NEU") };
    assert!(crate::textio::atomic_write_stream(&target, &mut whole, &|| true, None, true).unwrap());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "NEU");
    assert_eq!(std::fs::metadata(&target).unwrap().permissions().mode() & 0o777, 0o640);
    // cancelled at the end (still_wanted false): the old file stays
    let mut other = |f: &mut std::fs::File| -> std::io::Result<()> { f.write_all(b"NEIN") };
    assert!(!crate::textio::atomic_write_stream(&target, &mut other, &|| false, None, true).unwrap());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "NEU");
    assert_eq!(std::fs::read_dir(&b).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(&b);
}
