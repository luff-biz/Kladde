// SPDX-License-Identifier: GPL-3.0-or-later
//! Macro recording as an explicit state machine, and the versioned macro
//! format (tested without GTK).
//!
//! The recorder is told what happens (a key was pressed, a command starts,
//! text was inserted or deleted, the completion popup opened …) and decides
//! from its state what becomes a step:
//!
//! ```text
//! Idle ──start──▶ Recording(Free) ──stop──▶ Idle
//! Idle ──begin_play──▶ Playing ──end_play──▶ Idle          (nothing is recorded)
//!
//! Recording(Free)  ──key(step)──────────▶ Recording(Key)        step recorded
//! Recording(Key)   ──key_done (idle)────▶ Recording(Free)       deletions in between belong to the key
//! Recording(any)   ──begin_command(step)▶ Recording(Command)    step recorded (outermost only);
//! Recording(Command)──end_command───────▶ previous input         text changes inside are not recorded
//! Recording(Free)  ──completion_shown───▶ Recording(Completion)
//! Recording(Completion) ──deleted(n)────▶ Completion(removed n)  ──inserted(t)──▶ step Complete{n, t}
//! Recording(Completion) ──completion_hidden──▶ Recording(Free)
//! ```
//!
//! Changes that don't come from the person (loading, MCP, session restore;
//! see `Document::edit`) carry an origin and are never recorded.

use serde::{Deserialize, Serialize};

/// Current version of the stored macro format.
pub const VERSION: u32 = 3;

/// Where a step acts. Today always the primary cursor; multiple cursors and
/// rectangular (column) selections will use the other values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    #[default]
    Primary,
    AllCarets,
    Rectangle,
}

impl Scope {
    fn is_primary(&self) -> bool {
        *self == Scope::Primary
    }
}

/// What a step does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    Insert { text: String },
    Key {
        name: String,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        ctrl: bool,
    },
    Action { name: String },
    /// automatic brackets around a selection
    Wrap { open: char, close: char },
    /// an accepted word completion: `remove` characters before the cursor become `text`
    Complete { remove: usize, text: String },
    /// "Ersetzen" / "Alle ersetzen" with the search text and options
    Replace {
        find: String,
        with: String,
        regex: bool,
        case: bool,
        word: bool,
        extended: bool,
        action: String,
        /// regular expressions: "." finds line breaks (newer macros)
        #[serde(default)]
        dotall: bool,
    },
    /// "Weitersuchen" / "Rückwärts suchen" with the search text and options
    Find {
        find: String,
        regex: bool,
        case: bool,
        word: bool,
        extended: bool,
        forward: bool,
        #[serde(default)]
        dotall: bool,
    },
    /// "Suchen → Markieren …": "Alle markieren" with its search text and options
    Mark {
        find: String,
        regex: bool,
        case: bool,
        word: bool,
        extended: bool,
        dotall: bool,
        bookmark: bool,
        purge: bool,
    },
    // ---- version 3: multiple cursors and column selection --------------
    /// typed text at every cursor (ONE step, however many cursors)
    MultiInsert { text: String },
    /// a key at every cursor: backspace, delete, return, tab, left, right,
    /// up, down, home, end (with shift: extend; ctrl: by word / document)
    MultiKey {
        name: String,
        #[serde(default)]
        shift: bool,
        #[serde(default)]
        ctrl: bool,
    },
    /// Alt+Shift+arrow / page: the rectangle grows (`dir`: left, right, up,
    /// down, pageup, pagedown) `count` times
    RectExtend { dir: String, count: u32 },
    /// Ctrl+click: a further cursor at line/char column (1-based)
    AddCaret { line: i32, column: i32 },
    /// Alt+drag: a rectangle from (line, visual column) to (line, visual
    /// column); lines 1-based, columns in cells from 0 (independent of the
    /// font size)
    RectSet { anchor_line: i32, anchor_col: u32, cursor_line: i32, cursor_col: u32 },
    /// Esc: back to one cursor
    ClearCarets,
    /// Bearbeiten → Mehrfachauswahl
    AddNext { case: bool, word: bool },
    SkipNext { case: bool, word: bool },
    SelectAll { case: bool, word: bool },
    /// paste at every cursor or as a block (the text is part of the step)
    MultiPaste { text: String, block: bool },
    /// column editor (Alt+C): `text`, or numbers
    ColumnInsert {
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        start: i64,
        #[serde(default)]
        step: i64,
        #[serde(default)]
        repeat: u32,
        #[serde(default)]
        base: u32,
        #[serde(default)]
        leading: String,
    },
}

/// A macro without undo/redo steps is played as ONE undo step. With
/// undo/redo steps every step is played on its own, so an undo takes back
/// exactly the step before it.
pub fn plays_as_one_undo_step(steps: &[Step]) -> bool {
    !steps.iter().any(|s| matches!(&s.op, Op::Action { name } if name == "undo" || name == "redo"))
}

/// One recorded step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    #[serde(flatten)]
    pub op: Op,
    #[serde(default, skip_serializing_if = "Scope::is_primary")]
    pub scope: Scope,
}

impl Step {
    pub fn new(op: Op) -> Step {
        Step { op, scope: Scope::Primary }
    }
    pub fn insert(text: &str) -> Step {
        Step::new(Op::Insert { text: text.to_string() })
    }
    pub fn key(name: &str, shift: bool, ctrl: bool) -> Step {
        Step::new(Op::Key { name: name.to_string(), shift, ctrl })
    }
    pub fn action(name: &str) -> Step {
        Step::new(Op::Action { name: name.to_string() })
    }
}

/// The stored form: `{"version": 2, "steps": [...]}`.
#[derive(Debug, Serialize, Deserialize)]
pub struct MacroFile {
    pub version: u32,
    pub steps: Vec<Step>,
}

/// Version 1: a plain list of the steps of earlier Kladde++ builds
/// (`[{"Insert":"x"}, {"Key":{"name":"left","shift":false,"ctrl":false}}, …]`).
#[derive(Deserialize)]
enum V1Step {
    Insert(String),
    Key { name: String, shift: bool, ctrl: bool },
    Action(String),
    Wrap(char, char),
    Complete { remove: usize, text: String },
    Replace { find: String, with: String, regex: bool, case: bool, word: bool, extended: bool, action: String },
}

impl From<V1Step> for Step {
    fn from(v: V1Step) -> Step {
        Step::new(match v {
            V1Step::Insert(text) => Op::Insert { text },
            V1Step::Key { name, shift, ctrl } => Op::Key { name, shift, ctrl },
            V1Step::Action(name) => Op::Action { name },
            V1Step::Wrap(open, close) => Op::Wrap { open, close },
            V1Step::Complete { remove, text } => Op::Complete { remove, text },
            V1Step::Replace { find, with, regex, case, word, extended, action } => {
                Op::Replace { find, with, regex, case, word, extended, action, dotall: false }
            }
        })
    }
}

/// Reads a stored macro of any known version.
pub fn load(v: &serde_json::Value) -> Result<Vec<Step>, String> {
    match v {
        serde_json::Value::Array(_) => {
            let old: Vec<V1Step> = serde_json::from_value(v.clone()).map_err(|e| crate::tr!("Makro (Version 1): {e}"))?;
            Ok(old.into_iter().map(Step::from).collect())
        }
        serde_json::Value::Object(o) => {
            let version = o.get("version").and_then(|x| x.as_u64()).unwrap_or(0);
            if version > VERSION as u64 {
                return Err(crate::tr!("Das Makro stammt aus einer neueren Kladde++-Version ({version})."));
            }
            let f: MacroFile = serde_json::from_value(v.clone()).map_err(|e| crate::tr!("Makro: {e}"))?;
            Ok(f.steps)
        }
        _ => Err(crate::i18n::t("Kein Makro").into()),
    }
}

/// The stored form of a macro (always the current version).
pub fn save(steps: &[Step]) -> serde_json::Value {
    serde_json::to_value(MacroFile { version: VERSION, steps: steps.to_vec() }).unwrap_or(serde_json::Value::Null)
}

// ---------------------------------------------------------------------------
// the state machine
// ---------------------------------------------------------------------------

/// What the input currently is while recording.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// typed text and deletions are recorded
    Free,
    /// a recorded key is being handled; its deletions belong to it
    Key,
    /// a command (window action, automatic brackets …) recorded as one step
    Command,
    /// the completion popup is open; `removed` = what it deleted before inserting
    Completion { removed: Option<usize> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Idle,
    Recording(Input),
    Playing,
}

/// Where a text change came from (see `Document::edit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// a command that is recorded as itself (or macro playback)
    Command,
    /// not from the person: loading, MCP, session restore – never recorded
    Program,
}

#[derive(Debug)]
pub struct Recorder {
    mode: Mode,
    /// inputs interrupted by (nested) commands
    stack: Vec<Input>,
    steps: Vec<Step>,
}

impl Default for Recorder {
    fn default() -> Self {
        Recorder { mode: Mode::Idle, stack: Vec::new(), steps: Vec::new() }
    }
}

#[allow(dead_code)] // mode()/is_playing(): status display and tests
impl Recorder {
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn is_recording(&self) -> bool {
        matches!(self.mode, Mode::Recording(_))
    }
    pub fn is_playing(&self) -> bool {
        self.mode == Mode::Playing
    }
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
    /// A macro loaded from the settings.
    pub fn set_steps(&mut self, steps: Vec<Step>) {
        if self.mode == Mode::Idle {
            self.steps = steps;
        }
    }

    /// Starts a new recording (the previous macro is replaced). Not while playing.
    pub fn start(&mut self) -> bool {
        if self.mode != Mode::Idle {
            return false;
        }
        self.steps.clear();
        self.stack.clear();
        self.mode = Mode::Recording(Input::Free);
        true
    }

    /// Ends the recording; returns the number of steps.
    pub fn stop(&mut self) -> usize {
        if self.is_recording() {
            self.mode = Mode::Idle;
            self.stack.clear();
        }
        self.steps.len()
    }

    pub fn begin_play(&mut self) -> bool {
        if self.mode != Mode::Idle {
            return false;
        }
        self.mode = Mode::Playing;
        true
    }

    pub fn end_play(&mut self) {
        if self.mode == Mode::Playing {
            self.mode = Mode::Idle;
        }
    }

    fn input(&self) -> Option<Input> {
        match self.mode {
            Mode::Recording(i) => Some(i),
            _ => None,
        }
    }

    fn set_input(&mut self, i: Input) {
        if self.is_recording() {
            self.mode = Mode::Recording(i);
        }
    }

    /// An explicit step (e.g. what the automatic brackets did).
    pub fn push(&mut self, step: Step) {
        if self.is_recording() {
            self.steps.push(step);
        }
    }

    /// A command starts; `step` is recorded unless it runs inside another command.
    pub fn begin_command(&mut self, step: Option<Step>) {
        let Some(i) = self.input() else { return };
        if i != Input::Command {
            if let Some(s) = step {
                self.steps.push(s);
            }
        }
        self.stack.push(i);
        self.set_input(Input::Command);
    }

    pub fn end_command(&mut self) {
        if !self.is_recording() {
            return;
        }
        let prev = self.stack.pop().unwrap_or(Input::Free);
        self.set_input(prev);
    }

    /// A recorded key (navigation, Backspace, Delete, cut/copy …). Also while
    /// the completion popup is open: then the input becomes a key's.
    pub fn key(&mut self, step: Step) {
        match self.input() {
            Some(Input::Free | Input::Key | Input::Completion { .. }) => {
                self.steps.push(step);
                self.set_input(Input::Key);
            }
            _ => {}
        }
    }

    /// The key's handling is over (called at the start of the next key press).
    pub fn key_done(&mut self) {
        if self.input() == Some(Input::Key) {
            self.set_input(Input::Free);
        }
    }

    pub fn completion_shown(&mut self) {
        if matches!(self.input(), Some(Input::Free | Input::Key)) {
            self.set_input(Input::Completion { removed: None });
        }
    }

    pub fn completion_hidden(&mut self) {
        if matches!(self.input(), Some(Input::Completion { .. })) {
            self.set_input(Input::Free);
        }
    }

    /// Text was inserted into the buffer.
    pub fn inserted(&mut self, text: &str, origin: Option<Origin>) {
        if origin.is_some() {
            return;
        }
        match self.input() {
            Some(Input::Free | Input::Key) => self.steps.push(Step::insert(text)),
            Some(Input::Completion { removed: Some(n) }) => {
                self.steps.push(Step::new(Op::Complete { remove: n, text: text.to_string() }));
                self.set_input(Input::Completion { removed: None });
            }
            Some(Input::Completion { removed: None }) => self.steps.push(Step::insert(text)),
            Some(Input::Command) | None => {}
        }
    }

    /// Overwrite mode: the input method's character replaced the next one
    /// (recorded as "overwrite", so playing it back overwrites too).
    pub fn overwrote(&mut self, origin: Option<Origin>) {
        if origin.is_some() {
            return;
        }
        if let Some(Input::Free) = self.input() {
            self.steps.push(Step::key("overwrite", false, false));
        }
    }

    /// `chars` characters were deleted from the buffer.
    pub fn deleted(&mut self, chars: usize, origin: Option<Origin>) {
        if origin.is_some() {
            return;
        }
        match self.input() {
            // typing or pasting over a selection deletes it first
            Some(Input::Free) => self.steps.push(Step::key("delete-selection", false, false)),
            Some(Input::Completion { .. }) => self.set_input(Input::Completion { removed: Some(chars) }),
            Some(Input::Key | Input::Command) | None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overwrite_is_recorded_as_overwrite() {
        // one cursor in overwrite mode: "xyz" + Q must play back as "Qyz"
        let mut r = Recorder::default();
        assert!(r.start());
        r.overwrote(None);
        r.inserted("Q", None);
        r.overwrote(Some(Origin::Command)); // a command's own change: not recorded
        r.stop();
        let ops: Vec<&Op> = r.steps().iter().map(|s| &s.op).collect();
        assert_eq!(ops, vec![&Op::Key { name: "overwrite".into(), shift: false, ctrl: false }, &Op::Insert { text: "Q".into() }]);
    }

    #[test]
    fn typing_keys_and_commands() {
        let mut r = Recorder::default();
        assert!(r.start());
        r.inserted("ab", None);
        r.key(Step::key("backspace", false, false));
        r.deleted(1, None); // belongs to the key
        r.key_done();
        r.begin_command(Some(Step::action("duplicate-line")));
        r.inserted("ab\n", Some(Origin::Command)); // the command's own change
        r.inserted("x", None); // even without origin: inside a command
        r.begin_command(Some(Step::action("nested")));
        r.end_command();
        r.end_command();
        r.deleted(2, None); // typing over a selection
        r.inserted("c", None);
        assert_eq!(r.stop(), 5);
        let ops: Vec<&Op> = r.steps().iter().map(|s| &s.op).collect();
        assert_eq!(ops[0], &Op::Insert { text: "ab".into() });
        assert_eq!(ops[1], &Op::Key { name: "backspace".into(), shift: false, ctrl: false });
        assert_eq!(ops[2], &Op::Action { name: "duplicate-line".into() });
        assert_eq!(ops[3], &Op::Key { name: "delete-selection".into(), shift: false, ctrl: false });
        assert_eq!(ops[4], &Op::Insert { text: "c".into() });
    }

    #[test]
    fn program_changes_and_playback_are_never_recorded() {
        let mut r = Recorder::default();
        r.start();
        r.inserted("loaded text", Some(Origin::Program));
        r.deleted(4, Some(Origin::Program));
        assert!(r.steps().is_empty());
        r.stop();
        assert!(r.begin_play());
        assert!(!r.start(), "no recording while playing");
        r.inserted("x", None);
        r.end_play();
        assert!(r.steps().is_empty());
        assert_eq!(r.mode(), Mode::Idle);
    }

    #[test]
    fn completion_is_one_step() {
        let mut r = Recorder::default();
        r.start();
        r.inserted("fo", None);
        r.completion_shown();
        r.deleted(2, None);
        r.inserted("foobar", None);
        r.completion_hidden();
        r.inserted(" ", None);
        let ops: Vec<&Op> = r.steps().iter().map(|s| &s.op).collect();
        assert_eq!(ops.len(), 3);
        assert_eq!(ops[1], &Op::Complete { remove: 2, text: "foobar".into() });
        assert_eq!(r.mode(), Mode::Recording(Input::Free));
    }

    #[test]
    fn keys_while_the_completion_is_open() {
        let mut r = Recorder::default();
        r.start();
        r.inserted("fo", None);
        r.completion_shown();
        r.key(Step::key("backspace", false, false));
        r.deleted(1, None); // belongs to the key, not to the completion
        assert_eq!(r.mode(), Mode::Recording(Input::Key));
        r.key_done();
        r.inserted("x", None);
        let ops: Vec<&Op> = r.steps().iter().map(|s| &s.op).collect();
        assert_eq!(ops.len(), 3);
        assert_eq!(ops[1], &Op::Key { name: "backspace".into(), shift: false, ctrl: false });
        assert_eq!(ops[2], &Op::Insert { text: "x".into() });
    }

    #[test]
    fn multi_cursor_edits_are_single_steps() {
        let mut r = Recorder::default();
        r.start();
        r.begin_command(Some(Step::new(Op::SelectAll { case: true, word: false })));
        r.end_command();
        // typing at 10 000 cursors: one step, the inserts themselves carry an origin
        r.begin_command(Some(Step { op: Op::MultiInsert { text: "x".into() }, scope: Scope::AllCarets }));
        for _ in 0..10_000 {
            r.inserted("x", Some(Origin::Command));
        }
        r.end_command();
        r.begin_command(Some(Step { op: Op::MultiKey { name: "backspace".into(), shift: false, ctrl: false }, scope: Scope::AllCarets }));
        r.deleted(1, Some(Origin::Command));
        r.end_command();
        assert_eq!(r.stop(), 3);
        assert_eq!(r.steps()[1].scope, Scope::AllCarets);
        // stored as version 3 and read back
        let v = save(r.steps());
        assert_eq!(v["version"], 3);
        assert_eq!(v["steps"][1]["op"], "multi_insert");
        assert_eq!(load(&v).unwrap(), r.steps().to_vec());
        // version 2 files (no multi steps) still load
        let v2 = serde_json::json!({"version": 2, "steps": [{"op": "insert", "text": "a"}]});
        assert_eq!(load(&v2).unwrap(), vec![Step::insert("a")]);
    }

    #[test]
    fn undo_steps_decide_the_grouping() {
        assert!(plays_as_one_undo_step(&[Step::insert("a"), Step::action("duplicate-line")]));
        assert!(!plays_as_one_undo_step(&[Step::insert("a"), Step::action("undo")]));
        assert!(!plays_as_one_undo_step(&[Step::action("redo")]));
    }

    #[test]
    fn idle_and_playing_ignore_events() {
        let mut r = Recorder::default();
        r.key(Step::key("left", false, false));
        r.begin_command(Some(Step::action("x")));
        r.end_command();
        assert!(r.steps().is_empty());
        assert_eq!(r.mode(), Mode::Idle);
    }

    #[test]
    fn format_roundtrip_and_v1_migration() {
        let steps = vec![
            Step::insert("a"),
            Step::key("left", true, false),
            Step { op: Op::Wrap { open: '(', close: ')' }, scope: Scope::AllCarets },
            Step::new(Op::Find { find: "x".into(), regex: false, case: true, word: false, extended: false, forward: true, dotall: false }),
        ];
        let v = save(&steps);
        assert_eq!(v["version"], 3);
        // the primary scope is the default and not written
        assert!(v["steps"][0].get("scope").is_none());
        assert_eq!(v["steps"][2]["scope"], "all_carets");
        assert_eq!(load(&v).unwrap(), steps);

        // version 1: the plain list of earlier builds
        let v1 = serde_json::json!([
            {"Insert": "hi"},
            {"Key": {"name": "left", "shift": false, "ctrl": true}},
            {"Action": "duplicate-line"},
            {"Wrap": ["[", "]"]},
            {"Complete": {"remove": 2, "text": "word"}},
            {"Replace": {"find": "a", "with": "b", "regex": false, "case": false, "word": false, "extended": true, "action": "replace-all"}}
        ]);
        let m = load(&v1).unwrap();
        assert_eq!(m.len(), 6);
        assert_eq!(m[0], Step::insert("hi"));
        assert_eq!(m[1], Step::key("left", false, true));
        assert_eq!(m[3].op, Op::Wrap { open: '[', close: ']' });
        assert!(m.iter().all(|s| s.scope == Scope::Primary));
        // newer versions are refused, not misread
        assert!(load(&serde_json::json!({"version": 99, "steps": []})).is_err());
    }
}
