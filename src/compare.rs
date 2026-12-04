// SPDX-License-Identifier: GPL-3.0-or-later
//! Compare without GTK: the line diff of two texts (similar, Patience), the
//! changed words inside changed lines, the unified diff for MCP, and the
//! last committed version of a file in a git repository (gix – the files are
//! read directly, no git program is started).

use std::ops::Range;
use std::time::Instant;

use similar::{Algorithm, DiffOp};

/// What is ignored when comparing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub ignore_space: bool,
    pub ignore_case: bool,
    pub ignore_eol: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// only in B (right)
    Added,
    /// only in A (left)
    Removed,
    /// in both, different
    Changed,
}

/// A difference: lines `a` of the left text against lines `b` of the right one
/// (an empty range: the place where the other side's lines are missing).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: Kind,
    pub a: Range<usize>,
    pub b: Range<usize>,
}

/// Changed characters (char ranges inside the line) of a changed line pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub line_a: usize,
    pub line_b: usize,
    pub a: Vec<Range<usize>>,
    pub b: Vec<Range<usize>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff {
    pub blocks: Vec<Block>,
    pub words: Vec<Words>,
    pub lines_a: usize,
    pub lines_b: usize,
}

impl Diff {
    /// (added, removed, changed) lines – the summary.
    pub fn counts(&self) -> (usize, usize, usize) {
        let mut c = (0, 0, 0);
        for b in &self.blocks {
            match b.kind {
                Kind::Added => c.0 += b.b.len(),
                Kind::Removed => c.1 += b.a.len(),
                // paired lines are changed, the rest of the longer side added/removed
                Kind::Changed => {
                    let paired = b.a.len().min(b.b.len());
                    c.2 += paired;
                    c.0 += b.b.len() - paired;
                    c.1 += b.a.len() - paired;
                }
            }
        }
        c
    }
}

/// How long the window's comparison may take before a simpler result is shown.
pub const GUI_DEADLINE: std::time::Duration = std::time::Duration::from_secs(4);

/// Bigger texts are refused (with a message).
pub const MAX_LINES: usize = 2_000_000;
pub const MAX_BYTES: usize = 100 * 1024 * 1024;

/// The lines of a text as GTK counts them ("\r\n", "\r", "\n", U+2029 end a
/// line): (content, line break).
pub fn lines(text: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let (mut start, mut i) = (0usize, 0usize);
    while i < b.len() {
        let term = match b[i] {
            b'\r' if b.get(i + 1) == Some(&b'\n') => 2,
            b'\r' | b'\n' => 1,
            0xE2 if b.get(i + 1) == Some(&0x80) && b.get(i + 2) == Some(&0xA9) => 3,
            _ => 0,
        };
        if term > 0 {
            out.push((&text[start..i], &text[i..i + term]));
            i += term;
            start = i;
        } else {
            i += 1;
        }
    }
    out.push((&text[start..], ""));
    out
}

/// Thrown (without the panic hook: `resume_unwind`) out of a running diff.
pub struct Cancelled;

/// A line's comparison key; every comparison looks at the cancel flag.
struct Key<'a> {
    h: u64,
    s: String,
    stop: &'a dyn Fn() -> bool,
}

impl PartialEq for Key<'_> {
    fn eq(&self, other: &Self) -> bool {
        if (self.stop)() {
            std::panic::resume_unwind(Box::new(Cancelled));
        }
        self.h == other.h && self.s == other.s
    }
}
impl Eq for Key<'_> {}
impl PartialOrd for Key<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Key<'_> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        if (self.stop)() {
            std::panic::resume_unwind(Box::new(Cancelled));
        }
        (self.h, &self.s).cmp(&(other.h, &other.s))
    }
}
impl std::hash::Hash for Key<'_> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u64(self.h);
    }
}

fn key(line: (&str, &str), o: Options) -> String {
    let mut s = if o.ignore_space { line.0.split_whitespace().collect::<Vec<_>>().join(" ") } else { line.0.to_string() };
    if o.ignore_case {
        s = s.to_lowercase();
    }
    if !o.ignore_eol {
        s.push_str(line.1);
    }
    s
}

/// Words, spaces and single other characters (for the changed parts of a line).
fn tokens(s: &str) -> Vec<(usize, usize, String)> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        if chars[i].is_alphanumeric() || chars[i] == '_' {
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
        } else if chars[i].is_whitespace() {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
        } else {
            i += 1;
        }
        out.push((start, i, chars[start..i].iter().collect()));
    }
    out
}

/// The changed parts of two lines (char ranges on each side).
pub fn word_diff(a: &str, b: &str, o: Options) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let ta = tokens(a);
    let tb = tokens(b);
    let norm = |t: &String| if o.ignore_case { t.to_lowercase() } else { t.clone() };
    let ka: Vec<String> = ta.iter().map(|t| norm(&t.2)).collect();
    let kb: Vec<String> = tb.iter().map(|t| norm(&t.2)).collect();
    let mut ra = Vec::new();
    let mut rb = Vec::new();
    for op in similar::capture_diff_slices(Algorithm::Myers, &ka, &kb) {
        let (_, oa, ob) = op.as_tag_tuple();
        let space = |r: &Range<usize>, t: &[(usize, usize, String)]| o.ignore_space && t[r.clone()].iter().all(|x| x.2.trim().is_empty());
        if matches!(op, DiffOp::Equal { .. }) {
            continue;
        }
        if !oa.is_empty() && !space(&oa, &ta) {
            ra.push(ta[oa.start].0..ta[oa.end - 1].1);
        }
        if !ob.is_empty() && !space(&ob, &tb) {
            rb.push(tb[ob.start].0..tb[ob.end - 1].1);
        }
    }
    (ra, rb)
}

/// The diff of two texts; None when `cancelled()` became true or the
/// deadline passed; Err for texts that are too big.
pub fn diff(a: &str, b: &str, o: Options, cancelled: &dyn Fn() -> bool, deadline: Option<Instant>) -> Result<Option<Diff>, String> {
    if a.len() > MAX_BYTES || b.len() > MAX_BYTES {
        return Err(crate::tr!("Zu groß zum Vergleichen (über {} MB)", MAX_BYTES / 1024 / 1024));
    }
    let la = lines(a);
    let lb = lines(b);
    if la.len() > MAX_LINES || lb.len() > MAX_LINES {
        return Err(crate::tr!("Zu viele Zeilen zum Vergleichen (über {MAX_LINES})"));
    }
    let mk = |l: &(&str, &str)| {
        let s = key(*l, o);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(&s, &mut h);
        Key { h: std::hash::Hasher::finish(&h), s, stop: cancelled }
    };
    let ka: Vec<Key> = la.iter().map(mk).collect();
    if cancelled() {
        return Ok(None);
    }
    let kb: Vec<Key> = lb.iter().map(mk).collect();
    if cancelled() {
        return Ok(None);
    }
    // a cancel ends the computation at its next line comparison (round 18:
    // before, a cancelled diff ran on until it was done)
    let run = std::panic::AssertUnwindSafe(|| similar::capture_diff_slices_deadline(Algorithm::Patience, &ka, &kb, deadline));
    let ops = match std::panic::catch_unwind(run) {
        Ok(ops) => ops,
        Err(p) if p.is::<Cancelled>() => return Ok(None),
        Err(p) => std::panic::resume_unwind(p),
    };
    if cancelled() {
        return Ok(None);
    }
    let mut d = Diff { lines_a: la.len(), lines_b: lb.len(), ..Default::default() };
    for op in ops {
        let (_, ra, rb) = op.as_tag_tuple();
        let block = match op {
            DiffOp::Equal { .. } => continue,
            DiffOp::Delete { .. } => Block { kind: Kind::Removed, a: ra, b: rb.start..rb.start },
            DiffOp::Insert { .. } => Block { kind: Kind::Added, a: ra.start..ra.start, b: rb },
            DiffOp::Replace { .. } => Block { kind: Kind::Changed, a: ra, b: rb },
        };
        // a deletion right before an insertion is one changed block
        if let Some(last) = d.blocks.last_mut() {
            if last.kind == Kind::Removed && block.kind == Kind::Added && last.a.end == block.a.start {
                last.kind = Kind::Changed;
                last.b = block.b;
                continue;
            }
        }
        d.blocks.push(block);
    }
    for (n, blk) in d.blocks.iter().enumerate() {
        if blk.kind != Kind::Changed {
            continue;
        }
        if n % 64 == 0 && cancelled() {
            return Ok(None);
        }
        for k in 0..blk.a.len().min(blk.b.len()) {
            let (i, j) = (blk.a.start + k, blk.b.start + k);
            let (wa, wb) = word_diff(la[i].0, lb[j].0, o);
            d.words.push(Words { line_a: i, line_b: j, a: wa, b: wb });
        }
    }
    Ok(Some(d))
}

/// "Übernehmen" as text: the target after its lines `tr` were replaced by the
/// source's lines `sr` (GTK lines). `nl`: the line break the taken lines get
/// (None: the source's own line breaks stay). The line list is rebuilt, then
/// the line breaks are put right: every line but the last ends with a break
/// (a line that had none gets `nl`), the last line has none – so taking at the
/// end of a file without a final line break never glues lines together, and
/// removing the last line adds no line break.
pub fn take_block(target: &str, source: &str, tr: Range<usize>, sr: Range<usize>, nl: Option<&str>) -> String {
    let tl = lines(target);
    let sl = lines(source);
    let tr = tr.start.min(tl.len())..tr.end.min(tl.len());
    let sr = sr.start.min(sl.len())..sr.end.min(sl.len());
    let default_nl: &str = nl.unwrap_or_else(|| tl.iter().map(|l| l.1).find(|t| !t.is_empty()).unwrap_or("\n"));
    let mut out: Vec<(&str, &str)> = Vec::with_capacity(tl.len() + sr.len());
    out.extend_from_slice(&tl[..tr.start]);
    for (c, t) in &sl[sr.clone()] {
        out.push((c, if t.is_empty() { "" } else { nl.unwrap_or(t) }));
    }
    out.extend_from_slice(&tl[tr.end..]);
    // GTK's line model: the text after the last break is one more (maybe empty) line
    let n = out.len();
    let mut text = String::with_capacity(target.len() + source.len());
    for (i, (c, t)) in out.iter().enumerate() {
        text.push_str(c);
        if i + 1 < n {
            text.push_str(if t.is_empty() { default_nl } else { t });
        }
    }
    // the last line kept its break only if an (empty) line follows it – it's the
    // last now: without a break (an empty last line means "ends with a break")
    text
}

/// A unified diff of `d` (made from `a` and `b` with any options) showing the
/// original lines (for MCP's compare_documents).
pub fn unified(a: &str, b: &str, d: &Diff, name_a: &str, name_b: &str, context: usize) -> String {
    let la = lines(a);
    let lb = lines(b);
    let mut out = format!("--- {name_a}\n+++ {name_b}\n");
    let mut i = 0;
    while i < d.blocks.len() {
        // blocks closer than 2 x context lines form one hunk
        let mut j = i;
        while j + 1 < d.blocks.len() && d.blocks[j + 1].a.start.saturating_sub(d.blocks[j].a.end) <= 2 * context {
            j += 1;
        }
        let first = &d.blocks[i];
        let last = &d.blocks[j];
        let sa = first.a.start.saturating_sub(context);
        let sb = first.b.start - (first.a.start - sa).min(first.b.start);
        let ea = (last.a.end + context).min(la.len());
        let eb = (last.b.end + (ea - last.a.end)).min(lb.len());
        let count = |s: usize, e: usize| if e > s { format!("{},{}", s + 1, e - s) } else { format!("{s},0") };
        out.push_str(&format!("@@ -{} +{} @@\n", count(sa, ea), count(sb, eb)));
        let mut pa = sa;
        for blk in &d.blocks[i..=j] {
            while pa < blk.a.start {
                out.push_str(&format!(" {}\n", la[pa].0));
                pa += 1;
            }
            for k in blk.a.clone() {
                out.push_str(&format!("-{}\n", la[k].0));
            }
            for k in blk.b.clone() {
                out.push_str(&format!("+{}\n", lb[k].0));
            }
            pa = blk.a.end;
        }
        while pa < ea {
            out.push_str(&format!(" {}\n", la[pa].0));
            pa += 1;
        }
        i = j + 1;
    }
    out
}

/// The last committed version (HEAD) of `path` in its git repository – read
/// from the repository's files with gix (no git program). Err: why not.
pub fn git_head_version(path: &std::path::Path) -> Result<Vec<u8>, String> {
    git_head_version_max(path, crate::safeopen::MAX_BYTES)
}

/// `git_head_version` with a size limit: the blob's size is read from its
/// header BEFORE it is unpacked (a huge blob is never inflated); the data is
/// taken over, not copied. A symbolic link in the commit is refused by name.
pub fn git_head_version_max(path: &std::path::Path, max: u64) -> Result<Vec<u8>, String> {
    let dir = path.parent().ok_or(crate::i18n::t("Kein Ordner"))?;
    let name = path.file_name().ok_or(crate::i18n::t("Kein Dateiname"))?;
    let repo = gix::discover(dir).map_err(|_| crate::i18n::t("Die Datei liegt in keinem git-Repository").to_string())?;
    let work = repo.workdir().ok_or(crate::i18n::t("Das git-Repository hat keinen Arbeitsordner"))?;
    // the folder is resolved, the file itself not: a link stays the link
    let full = std::fs::canonicalize(dir).map_err(|e| e.to_string())?.join(name);
    let work = std::fs::canonicalize(work).map_err(|e| e.to_string())?;
    let rel = full.strip_prefix(&work).map_err(|_| crate::i18n::t("Die Datei liegt nicht im Arbeitsordner des Repositorys").to_string())?;
    let commit = repo.head_commit().map_err(|e| crate::tr!("Kein Commit (HEAD): {e}"))?;
    let tree = commit.tree().map_err(|e| e.to_string())?;
    let entry = tree
        .lookup_entry_by_path(rel)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| crate::tr!("„{}“ ist im letzten Commit nicht enthalten", rel.display()))?;
    let mode = entry.mode();
    if mode.is_link() {
        return Err(crate::tr!("„{}“ ist im letzten Commit ein symbolischer Link, keine Datei – es gibt keinen Inhalt zum Vergleichen.", rel.display()));
    }
    if !mode.is_blob() {
        return Err(crate::tr!("„{}“ ist im letzten Commit keine Datei (Ordner oder Submodul).", rel.display()));
    }
    let id = entry.oid().to_owned();
    let size = repo.find_header(id).map_err(|e| e.to_string())?.size();
    if size > max {
        return Err(crate::tr!("Die Fassung im letzten Commit ist zu groß zum Vergleichen ({} MB, höchstens {} MB).", size / 1024 / 1024, max / 1024 / 1024));
    }
    let object = repo.find_object(id).map_err(|e| e.to_string())?;
    Ok(object.detach().data)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: &str, b: &str, o: Options) -> Diff {
        diff(a, b, o, &|| false, None).unwrap().unwrap()
    }

    #[test]
    fn blocks_and_counts() {
        let x = d("a\nb\nc\nd\n", "a\nB\nc\nd\ne\n", Options::default());
        assert_eq!(
            x.blocks,
            vec![Block { kind: Kind::Changed, a: 1..2, b: 1..2 }, Block { kind: Kind::Added, a: 4..4, b: 4..5 }]
        );
        assert_eq!(x.counts(), (1, 0, 1));
        let x = d("a\nb\nc", "a\nc", Options::default());
        assert_eq!(x.blocks, vec![Block { kind: Kind::Removed, a: 1..2, b: 1..1 }]);
        assert_eq!(x.counts(), (0, 1, 0));
        // one line changed and one more added in the same place: 1 changed, 1 added
        let x = d("x\nold\ny\n", "x\nnew\nmore\ny\n", Options::default());
        assert_eq!(x.blocks, vec![Block { kind: Kind::Changed, a: 1..2, b: 1..3 }]);
        assert_eq!(x.counts(), (1, 0, 1));
        assert!(d("same\n", "same\n", Options::default()).blocks.is_empty());
    }

    #[test]
    fn options() {
        let o = Options { ignore_space: true, ..Default::default() };
        assert!(d("a  b\n", "a b \n", o).blocks.is_empty());
        let o = Options { ignore_case: true, ..Default::default() };
        assert!(d("Hallo\n", "hallo\n", o).blocks.is_empty());
        // line endings: different without the option, equal with it
        assert_eq!(d("a\r\nb", "a\nb", Options::default()).blocks.len(), 1);
        assert!(d("a\r\nb", "a\nb", Options { ignore_eol: true, ..Default::default() }).blocks.is_empty());
    }

    #[test]
    fn words_inside_changed_lines() {
        let (a, b) = word_diff("let x = 10;", "let y = 10;", Options::default());
        assert_eq!((a, b), (vec![4..5], vec![4..5]));
        let x = d("fn main() {}\n", "fn mein() {}\n", Options::default());
        assert_eq!(x.words, vec![Words { line_a: 0, line_b: 0, a: vec![3..7], b: vec![3..7] }]);
    }

    #[test]
    fn lines_like_gtk() {
        assert_eq!(lines("a\r\nb\rc\nd\u{2029}e"), vec![("a", "\r\n"), ("b", "\r"), ("c", "\n"), ("d", "\u{2029}"), ("e", "")]);
    }

    #[test]
    fn big_texts_are_fast_and_huge_ones_refused() {
        let a: String = (0..100_000).map(|i| format!("Zeile {i} mit etwas Text\n")).collect();
        let b: String = (0..100_000).map(|i| if i % 100 == 0 { format!("Zeile {i} geändert\n") } else { format!("Zeile {i} mit etwas Text\n") }).collect();
        let t = Instant::now();
        let x = d(&a, &b, Options::default());
        assert_eq!(x.counts().2, 1000);
        assert!(t.elapsed().as_secs_f64() < 1.5, "{:?}", t.elapsed());
        let huge = "x\n".repeat(MAX_LINES + 1);
        assert!(diff(&huge, "x", Options::default(), &|| false, None).is_err());
        // cancelled
        assert_eq!(diff(&a, &b, Options::default(), &|| true, None).unwrap(), None);
    }

    #[test]
    fn unified_diff() {
        let (a, b) = ("a\nb\nc\nd\ne\nf\ng\n", "a\nB\nc\nd\ne\nf\nG\nh\n");
        let d = diff(a, b, Options::default(), &|| false, None).unwrap().unwrap();
        let u = unified(a, b, &d, "links", "rechts", 1);
        assert_eq!(u, "--- links\n+++ rechts\n@@ -1,3 +1,3 @@\n a\n-b\n+B\n c\n@@ -6,3 +6,4 @@\n f\n-g\n+G\n+h\n \n", "{u}");
        // with options: equal lines are not listed as changes, the original text is shown
        let o = Options { ignore_case: true, ..Default::default() };
        let d = diff("A\nb\n", "a\nc\n", o, &|| false, None).unwrap().unwrap();
        let u = unified("A\nb\n", "a\nc\n", &d, "x", "y", 3);
        assert!(u.contains(" A\n-b\n+c\n"), "{u}");
    }

    #[test]
    fn git_head_version_reads_the_repository() {
        let dir = crate::testdir::root().join(format!("kladde-git-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let git = |args: &[&str]| std::process::Command::new("git").args(args).current_dir(&dir).output().map(|o| o.status.success()).unwrap_or(false);
        if !git(&["init", "-q"]) {
            eprintln!("git not available: test skipped");
            return;
        }
        std::fs::write(dir.join("datei.txt"), "eins\nzwei\n").unwrap();
        assert!(git(&["add", "datei.txt"]));
        assert!(git(&["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "x"]));
        std::fs::write(dir.join("datei.txt"), "eins\nZWEI\n").unwrap();
        assert_eq!(git_head_version(&dir.join("datei.txt")).unwrap(), b"eins\nzwei\n");
        // packed objects too
        assert!(git(&["gc", "-q"]));
        assert_eq!(git_head_version(&dir.join("datei.txt")).unwrap(), b"eins\nzwei\n");
        assert!(git_head_version(&crate::testdir::root().join("nirgends.txt")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
