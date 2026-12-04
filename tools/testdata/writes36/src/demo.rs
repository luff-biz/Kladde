// Test fixture of tools/check-writes33.py (Korrekturrunde O, issue #10): every
// function below writes without the central check and must be found.

fn opens_for_writing(p: &std::path::Path) {
    let _ = std::fs::OpenOptions::new().write(true).create(true).open(p);
}

fn moves(a: &std::path::Path, b: &std::path::Path) {
    let _ = std::fs::rename(a, b);
}

fn deletes(p: &std::path::Path) {
    let _ = std::fs::remove_file(p);
}

fn only_a_comment(p: &std::path::Path) {
    // fs_writes_blocked() is asked elsewhere – a comment is no check
    let _ = std::fs::write(p, b"x");
}

fn free_text(p: &std::path::Path) {
    // write-check: trust me
    let _ = std::fs::write(p, b"x");
}
