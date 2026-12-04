// SPDX-License-Identifier: GPL-3.0-or-later
//! Who has which key – the one place that knows: the chosen profile
//! (Notepad++ or GNOME), the person's own layer on top of it (Preferences →
//! Tastenkürzel), the keys of saved "Ausführen" commands and of saved macros,
//! and the keys nobody may take (GTK, the tab bar, Ctrl+Q, F10 …).
//! No window code: used by the key mapper, the macro dialog, "Ausführen" and
//! the tests.

use std::collections::BTreeMap;

use gtk::glib::translate::IntoGlib;

use crate::settings::Settings;
use crate::shortcuts::{profile, ACTIONS};

/// Keys GTK, the tab bar or the editor itself use (never assignable).
pub const RESERVED_KEYS: &[&str] = &[
    "<Ctrl>Page_Up", "<Ctrl>Page_Down", "<Ctrl><Shift>Page_Up", "<Ctrl><Shift>Page_Down", "<Ctrl>Tab", "<Ctrl><Shift>Tab", "<Ctrl>c",
    "<Ctrl>x", "<Ctrl>v", "<Ctrl>z", "<Ctrl><Shift>z", "<Ctrl>a", "<Ctrl><Shift>a", "<Ctrl>Insert", "<Shift>Insert", "<Shift>Delete",
    "Insert", "<Ctrl>Home", "<Ctrl>End", "<Ctrl><Shift>Home", "<Ctrl><Shift>End", "<Ctrl>BackSpace", "<Ctrl>Delete", "<Ctrl>period",
    "<Ctrl>semicolon", "<Ctrl><Shift>u", "F7", "F10", "<Shift>F10", "Menu", "Escape", "<Ctrl>space", "<Alt><Shift>Left", "<Alt><Shift>Right",
    "<Alt><Shift>Up", "<Alt><Shift>Down", "<Alt><Shift>Page_Up", "<Alt><Shift>Page_Down", "<Ctrl>Left", "<Ctrl>Right", "<Ctrl>Up", "<Ctrl>Down",
    "<Ctrl><Shift>Left", "<Ctrl><Shift>Right",
];

/// A key in one spelling ("<Control>U" = "<Ctrl>u").
pub fn canon(k: &str) -> Option<String> {
    gtk::accelerator_parse(k.trim()).map(|(key, m)| gtk::accelerator_name(key.to_lower(), m).to_string())
}

/// A key as the person reads it ("Strg+Alt+J").
pub fn label(k: &str) -> String {
    gtk::accelerator_parse(k).map(|(key, m)| gtk::accelerator_get_label(key, m).to_string()).unwrap_or_else(|| k.to_string())
}

/// Who owns a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Owner {
    /// a command of the ACTIONS table / the profile (window action name)
    Action(String),
    /// a saved "Ausführen" command (index)
    Run(usize),
    /// a saved macro (index)
    Macro(usize),
}

impl Owner {
    pub fn describe(&self, s: &Settings) -> String {
        match self {
            Owner::Action(a) => crate::tr!("„{}“", ACTIONS.iter().find(|(x, _, _)| x == a).map(|(_, l, _)| crate::i18n::t(l)).unwrap_or(a.as_str())),
            Owner::Run(i) => crate::tr!("den Befehl „{}“", s.run_commands.get(*i).map(|c| c.name.as_str()).unwrap_or("?")),
            Owner::Macro(i) => crate::tr!("das Makro „{}“", s.saved_macros.get(*i).map(|c| c.name.as_str()).unwrap_or("?")),
        }
    }
}

/// The keys of a command: the person's own (when set) or the profile's.
pub fn keys_of(s: &Settings, action: &str) -> Vec<String> {
    match s.custom_keys.get(action) {
        Some(k) => k.clone(),
        None => crate::shortcuts::accels_for(s.shortcut_profile, action).iter().map(|k| k.to_string()).collect(),
    }
}

/// Every command with its keys now (profile with the own layer on top).
pub fn effective(s: &Settings) -> Vec<(String, Vec<String>)> {
    let mut names: Vec<&str> = profile(s.shortcut_profile).iter().map(|(a, _)| *a).collect();
    for (a, _, _) in ACTIONS {
        if !names.contains(a) {
            names.push(a);
        }
    }
    let mut out: Vec<(String, Vec<String>)> = names.into_iter().map(|a| (a.to_string(), keys_of(s, a))).collect();
    // own keys of commands the profile doesn't list
    for (a, k) in &s.custom_keys {
        if !out.iter().any(|(x, _)| x == a) {
            out.push((a.clone(), k.clone()));
        }
    }
    out
}

/// Why nobody may take `accel` (None: it may be assigned).
pub fn reserved_why(s: &Settings, accel: &str) -> Option<String> {
    let want = canon(accel)?;
    if RESERVED_KEYS.iter().any(|k| canon(k).as_deref() == Some(want.as_str())) {
        return Some(crate::i18n::t("eine feste Taste von GTK oder des Editors").into());
    }
    if (0..=9).any(|i| canon(&format!("<Alt>{i}")).as_deref() == Some(want.as_str())) {
        return Some(crate::i18n::t("Alt+Ziffer (Tab-Umschaltung bzw. Falten)").into());
    }
    // round 23: Alt+letter of a menu of the classic menu bar (in the language in use)
    if let Some(c) = crate::menubar::mnemonic_letters().into_iter().find(|c| canon(&crate::menubar::mnemonic_accel(*c)).as_deref() == Some(want.as_str())) {
        return Some(crate::tr!("Alt+{} öffnet ein Menü der Menüleiste", c.to_uppercase()));
    }
    if canon("<Ctrl>q").as_deref() == Some(want.as_str()) {
        return Some(if s.shortcut_profile == 1 { crate::i18n::t("„Beenden“").into() } else { crate::i18n::t("Strg+Q (Kommentar im Notepad++-Profil, Beenden im GNOME-Profil)").into() });
    }
    None
}

/// Who has `accel` now (besides `except`).
pub fn holder(s: &Settings, accel: &str, except: Option<&Owner>) -> Option<Owner> {
    let want = canon(accel)?;
    let same = |k: &str| canon(k).as_deref() == Some(want.as_str());
    for (a, keys) in effective(s) {
        let o = Owner::Action(a);
        if Some(&o) != except && keys.iter().any(|k| same(k)) {
            return Some(o);
        }
    }
    for (i, c) in s.run_commands.iter().enumerate() {
        let o = Owner::Run(i);
        if Some(&o) != except && !c.accel.is_empty() && same(&c.accel) {
            return Some(o);
        }
    }
    for (i, m) in s.saved_macros.iter().enumerate() {
        let o = Owner::Macro(i);
        if Some(&o) != except && !m.accel.is_empty() && same(&m.accel) {
            return Some(o);
        }
    }
    None
}

/// A key the person typed for `who`: Ok(canonical key) or Err(why not).
/// Built-in commands of the profile never lose their key this way (the key
/// mapper offers "Dem anderen Befehl wegnehmen" for that).
pub fn check(s: &Settings, accel: &str, who: &Owner) -> Result<String, String> {
    let a = accel.trim();
    let Some((key, mods)) = gtk::accelerator_parse(a) else {
        return Err(crate::tr!("„{a}“ ist kein Tastenkürzel (Beispiel: <Ctrl><Alt>1)"));
    };
    if key == gtk::gdk::Key::VoidSymbol || key.into_glib() == 0 {
        return Err(crate::tr!("„{a}“ ist kein Tastenkürzel"));
    }
    if mods.is_empty() && !key.name().is_some_and(|n| n.len() <= 3 && n.starts_with('F') && n[1..].parse::<u8>().is_ok()) {
        return Err(crate::i18n::t("Ohne Strg/Alt/Super nur Funktionstasten (F1–F12)").into());
    }
    if let Some(why) = reserved_why(s, a) {
        return Err(crate::tr!("{} ist reserviert: {why}", label(a)));
    }
    if let Some(o) = holder(s, a, Some(who)) {
        return Err(crate::tr!("{} ist schon vergeben für {}", label(a), o.describe(s)));
    }
    Ok(gtk::accelerator_name(key.to_lower(), mods).to_string())
}

/// Takes `accel` away from `owner` (own layer / the command's or macro's key).
pub fn take_away(s: &mut Settings, owner: &Owner, accel: &str) {
    let want = canon(accel);
    match owner {
        Owner::Action(a) => {
            let left: Vec<String> = keys_of(s, a).into_iter().filter(|k| canon(k) != want).collect();
            s.custom_keys.insert(a.clone(), left);
        }
        Owner::Run(i) => {
            if let Some(c) = s.run_commands.get_mut(*i) {
                c.accel.clear();
            }
        }
        Owner::Macro(i) => {
            if let Some(m) = s.saved_macros.get_mut(*i) {
                m.accel.clear();
            }
        }
    }
}

/// Gives `owner` the key (`replace`: instead of its keys; else in addition).
pub fn assign(s: &mut Settings, owner: &Owner, accel: &str, replace: bool) {
    let c = canon(accel).unwrap_or_else(|| accel.to_string());
    let accel = c.as_str();
    match owner {
        Owner::Action(a) => {
            let mut keys = if replace { Vec::new() } else { keys_of(s, a) };
            if !keys.iter().any(|k| canon(k) == canon(accel)) {
                keys.push(accel.to_string());
            }
            s.custom_keys.insert(a.clone(), keys);
        }
        Owner::Run(i) => {
            if let Some(c) = s.run_commands.get_mut(*i) {
                c.accel = accel.to_string();
            }
        }
        Owner::Macro(i) => {
            if let Some(m) = s.saved_macros.get_mut(*i) {
                m.accel = accel.to_string();
            }
        }
    }
}

/// "Zurücksetzen": the profile's keys again (none for commands and macros).
pub fn reset(s: &mut Settings, owner: &Owner) {
    match owner {
        Owner::Action(a) => {
            s.custom_keys.remove(a);
        }
        Owner::Run(i) => {
            if let Some(c) = s.run_commands.get_mut(*i) {
                c.accel.clear();
            }
        }
        Owner::Macro(i) => {
            if let Some(m) = s.saved_macros.get_mut(*i) {
                m.accel.clear();
            }
        }
    }
}

/// Every key used twice (also through the own layer, commands, macros) and
/// every reserved key a command got from the own layer: "key: a, b".
pub fn duplicates(s: &Settings) -> Vec<String> {
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::new();
    let mut add = |k: &str, who: String, own: bool| {
        let Some(c) = canon(k) else {
            out.push(crate::tr!("{k}: kein Tastenkürzel ({who})"));
            return;
        };
        if own {
            if let Some(why) = reserved_why(s, k) {
                out.push(crate::tr!("{k}: reserviert ({why}) – {who}"));
            }
        }
        if let Some(other) = seen.insert(c, who.clone()) {
            out.push(format!("{k}: {other}, {who}"));
        }
    };
    for (a, keys) in effective(s) {
        let own = s.custom_keys.contains_key(&a);
        for k in keys {
            add(&k, a.clone(), own);
        }
    }
    for c in &s.run_commands {
        if !c.accel.is_empty() {
            add(&c.accel, crate::tr!("Befehl {}", c.name), true);
        }
    }
    for m in &s.saved_macros {
        if !m.accel.is_empty() {
            add(&m.accel, crate::tr!("Makro {}", m.name), true);
        }
    }
    out
}

/// Own keys that are reserved or doubled (a settings.json edited by hand)
/// are dropped – the profile's keys win; returns what was dropped.
pub fn repair(s: &mut Settings) -> Vec<String> {
    if duplicates(s).is_empty() {
        return Vec::new();
    }
    let own = std::mem::take(&mut s.custom_keys);
    let mut dropped = Vec::new();
    // first every command without own keys (the profile), then the own ones one by one
    for a in own.keys() {
        s.custom_keys.insert(a.clone(), Vec::new());
    }
    for (a, keys) in own {
        let mut kept = Vec::new();
        for k in keys {
            match check(s, &k, &Owner::Action(a.clone())) {
                Ok(c) => {
                    kept.push(c);
                    s.custom_keys.insert(a.clone(), kept.clone());
                }
                Err(e) => dropped.push(crate::tr!("„{a}“: {e}")),
            }
        }
    }
    // round 23: reserved keys of saved commands and macros (e.g. an Alt+letter
    // of the menu bar) go too
    let reserved: Vec<(bool, usize, String)> = s
        .run_commands
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.accel.is_empty())
        .filter_map(|(i, c)| reserved_why(s, &c.accel).map(|w| (true, i, crate::tr!("Befehl „{}“: {} ist reserviert: {w}", c.name, label(&c.accel)))))
        .chain(s.saved_macros.iter().enumerate().filter(|(_, m)| !m.accel.is_empty()).filter_map(|(i, m)| reserved_why(s, &m.accel).map(|w| (false, i, crate::tr!("Makro „{}“: {} ist reserviert: {w}", m.name, label(&m.accel))))))
        .collect();
    for (run, i, why) in reserved {
        if run {
            s.run_commands[i].accel.clear();
        } else {
            s.saved_macros[i].accel.clear();
        }
        dropped.push(why);
    }
    dropped
}

/// The own layer as a file (export).
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct KeysFile {
    pub kladde_keys: u32,
    /// the profile the layer was made for (0 Notepad++, 1 GNOME)
    pub profile: u32,
    pub keys: BTreeMap<String, Vec<String>>,
}

pub fn export(s: &Settings) -> String {
    serde_json::to_string_pretty(&KeysFile { kladde_keys: 1, profile: s.shortcut_profile, keys: s.custom_keys.clone() }).unwrap_or_default()
}

/// Reads an exported layer: unknown commands, invalid, reserved and doubled
/// keys are left out (reported). Replaces the current layer.
pub fn import(s: &mut Settings, json: &str) -> Result<Vec<String>, String> {
    let f: KeysFile = serde_json::from_str(json).map_err(|e| crate::tr!("Keine Kürzel-Datei von Kladde++: {e}"))?;
    if f.kladde_keys == 0 {
        return Err(crate::i18n::t("Keine Kürzel-Datei von Kladde++ (es fehlt „kladde_keys“).").into());
    }
    if f.kladde_keys > 1 {
        return Err(crate::tr!("Die Datei stammt aus einer neueren Kladde++-Version ({}).", f.kladde_keys));
    }
    let mut problems = Vec::new();
    let known: Vec<&str> = ACTIONS.iter().map(|(a, _, _)| *a).collect();
    s.custom_keys.clear();
    let entries: Vec<(String, Vec<String>)> = f
        .keys
        .into_iter()
        .filter(|(action, _)| {
            let ok = known.contains(&action.as_str());
            if !ok {
                problems.push(crate::tr!("„{action}“: unbekannter Befehl – übergangen"));
            }
            ok
        })
        .collect();
    // first every listed command loses its profile keys (a key taken away from
    // one command in the file is free for another one listed before it)
    for (action, _) in &entries {
        s.custom_keys.insert(action.clone(), Vec::new());
    }
    for (action, keys) in entries {
        let mut kept = Vec::new();
        for k in keys {
            match check(s, &k, &Owner::Action(action.clone())) {
                Ok(c) => {
                    kept.push(c);
                    s.custom_keys.insert(action.clone(), kept.clone());
                }
                Err(e) => problems.push(crate::tr!("„{action}“: {e} – übergangen")),
            }
        }
    }
    Ok(problems)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{SavedCommand, SavedMacro};

    /// GTK's key parser needs GTK: all key tests in one test on one thread
    /// (like `no_shortcut_twice`; run with `cargo test -- --ignored` inside
    /// tools/isolated.sh).
    #[test]
    #[ignore = "needs a display (GTK); run with --ignored"]
    fn keymap_with_gtk() {
        gtk::init().expect("a display for GTK");
        own_layer_over_profile_and_conflicts();
        reserved_keys_are_never_assignable();
        duplicates_include_the_own_layer_commands_and_macros();
        export_import_roundtrip();
    }

    fn own_layer_over_profile_and_conflicts() {
        let mut s = Settings::default();
        s.shortcut_profile = 0;
        assert_eq!(keys_of(&s, "save"), vec!["<Ctrl>s"]);
        // a free key for "goto-line"
        assert!(check(&s, "<Ctrl><Alt>j", &Owner::Action("goto-line".into())).is_ok());
        assign(&mut s, &Owner::Action("goto-line".into()), "<Ctrl><Alt>j", false);
        assert!(keys_of(&s, "goto-line").iter().any(|k| canon(k) == canon("<Ctrl><Alt>j")));
        // a taken key: who has it
        let e = check(&s, "<Ctrl>s", &Owner::Action("goto-line".into())).unwrap_err();
        assert!(e.contains(crate::i18n::t("Speichern")), "{e}");
        assert_eq!(holder(&s, "<Control>S", None), Some(Owner::Action("save".into())));
        // "Dem anderen Befehl wegnehmen"
        take_away(&mut s, &Owner::Action("save".into()), "<Ctrl>s");
        assign(&mut s, &Owner::Action("goto-line".into()), "<Ctrl>s", false);
        assert!(keys_of(&s, "save").is_empty());
        assert_eq!(holder(&s, "<Ctrl>s", None), Some(Owner::Action("goto-line".into())));
        assert!(duplicates(&s).is_empty(), "{:?}", duplicates(&s));
        // reset: the profile's key again (and the mapper's key goes with goto-line's reset)
        reset(&mut s, &Owner::Action("goto-line".into()));
        reset(&mut s, &Owner::Action("save".into()));
        assert_eq!(keys_of(&s, "save"), vec!["<Ctrl>s"]);
        assert!(duplicates(&s).is_empty());
    }

    /// Paket I: the fixed words of the messages in the language of the run
    /// (the key tests run in German, French, Russian and Japanese)
    fn between(full: &str) -> String {
        let a = full.find('\u{1}').map(|i| i + 1).unwrap_or(0);
        let b = full.find('\u{2}').unwrap_or(full.len());
        full[a..b].trim().to_string()
    }

    fn reserved_in_check() -> String {
        let why = "\u{2}";
        between(&crate::tr!("{} ist reserviert: {why}", "\u{1}"))
    }

    fn reserved_in_list() -> String {
        let (k, why, who) = ("\u{1}", "\u{2}", "\u{3}");
        between(&crate::tr!("{k}: reserviert ({why}) – {who}"))
    }

    fn reserved_keys_are_never_assignable() {
        let s = Settings::default();
        for k in ["<Ctrl>c", "<Alt>3", "<Ctrl>q", "F10", "<Ctrl>Tab"] {
            let e = check(&s, k, &Owner::Action("goto-line".into())).unwrap_err();
            assert!(e.contains(&reserved_in_check()), "{k}: {e}");
        }
        assert!(check(&s, "j", &Owner::Action("goto-line".into())).is_err(), "a plain letter");
    }

    fn duplicates_include_the_own_layer_commands_and_macros() {
        let mut s = Settings::default();
        assert!(duplicates(&s).is_empty(), "{:?}", duplicates(&s));
        // a layer written by hand (settings.json) with a doubled key
        s.custom_keys.insert("goto-line".into(), vec!["<Ctrl>s".into()]);
        assert!(duplicates(&s).iter().any(|d| d.contains("goto-line")), "{:?}", duplicates(&s));
        s.custom_keys.clear();
        s.run_commands.push(SavedCommand { name: "A".into(), command: "true".into(), accel: "<Ctrl><Alt>7".into() });
        s.saved_macros.push(SavedMacro { name: "M".into(), accel: "<Ctrl><Alt>7".into(), steps: serde_json::Value::Null });
        assert!(duplicates(&s).iter().any(|d| d.contains(&crate::tr!("Makro {}", "M"))), "{:?}", duplicates(&s));
        // a reserved key in the own layer
        s.saved_macros.clear();
        s.custom_keys.insert("goto-line".into(), vec!["<Ctrl>c".into()]);
        assert!(duplicates(&s).iter().any(|d| d.contains(&reserved_in_list())), "{:?}", duplicates(&s));
    }

    fn export_import_roundtrip() {
        let mut s = Settings::default();
        assign(&mut s, &Owner::Action("goto-line".into()), "<Ctrl><Alt>j", true);
        take_away(&mut s, &Owner::Action("save".into()), "<Ctrl>s");
        let file = export(&s);
        let mut t = Settings::default();
        let problems = import(&mut t, &file).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(t.custom_keys, s.custom_keys);
        // bad entries are left out with a reason
        let bad = r#"{"kladde_keys":1,"profile":0,"keys":{"gibt-es-nicht":["<Ctrl><Alt>k"],"goto-line":["<Ctrl>c","<Ctrl><Alt>j"],"find":["<Ctrl><Alt>j"]}}"#;
        let mut u = Settings::default();
        let problems = import(&mut u, bad).unwrap();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(duplicates(&u).is_empty(), "{:?}", duplicates(&u));
        assert!(import(&mut u, r#"{"kladde_keys":7}"#).is_err());
        assert!(import(&mut u, "nicht json").is_err());
    }
}
