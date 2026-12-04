// SPDX-License-Identifier: GPL-3.0-or-later
//! Paket H (like Notepad++'s „? → Debug-Info“): the versions and the setup
//! of this Kladde++ for a bug report – Kladde++, GTK, libadwaita, GtkSourceView,
//! libspelling, the Flatpak runtime, the sandbox's permissions (and whether
//! „Ausführen“ may start programs), Kladde++'s folders and the options in use.
//! With a „Kopieren“ button. Nothing personal: no file names or paths except
//! Kladde++'s own folders (with the home folder written as „~“), nothing of the
//! session or of documents (only how many tabs are open).

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::editor::Editor;

/// `p` with the home folder as "~" (the user's name is personal).
pub fn tilde(p: &std::path::Path) -> String {
    let home = glib::home_dir();
    // (the home folder may be reached through a link, /home → /var/home)
    let real_home = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
    let shown = match p.strip_prefix(&home).or_else(|_| p.strip_prefix(&real_home)) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Ok(rest) => format!("~/{}", rest.display()),
        // Korrekturrunde M (N8): a folder outside the home folder only as its kind –
        // its names may say whose it is (/srv/Kunde-Mueller/…)
        Err(_) => outside_home(p),
    };
    anonymous(&shown)
}

/// (N8) A path outside the home folder: the program's own places as they are
/// (they say nothing about the person), everything else as a placeholder.
fn outside_home(p: &std::path::Path) -> String {
    const OWN: &[&str] = &["/app", "/usr", "/etc", "/opt", "/var/lib/flatpak"];
    if OWN.iter().any(|o| p == std::path::Path::new(o) || p.starts_with(format!("{o}/"))) {
        return p.display().to_string();
    }
    crate::i18n::t("<Ordner außerhalb von ~>").to_string()
}

/// Round 31 (Korrekturrunde L, 4): the user name and the computer name never
/// appear in the debug info (also in paths outside the home folder).
pub fn anonymous(s: &str) -> String {
    let user = glib::user_name().to_string_lossy().to_string();
    let host = glib::host_name().to_string();
    let real_home = glib::home_dir().file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    anonymous_with(s, &[(user, "<Benutzer>"), (real_home, "<Benutzer>"), (host, "<Rechner>")])
}

/// (N8) Replaces the names – only as whole words or path parts (a user "max"
/// leaves "maximal" and "GTK_MAX" alone).
pub fn anonymous_with(s: &str, names: &[(String, &str)]) -> String {
    let mut out = s.to_string();
    for (name, place) in names {
        if name.chars().count() < 2 || name == "root" {
            continue;
        }
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        let mut res = String::with_capacity(out.len());
        let mut rest = out.as_str();
        let mut before: Option<char> = None;
        while let Some(i) = rest.find(name.as_str()) {
            let prev = rest[..i].chars().next_back().or(before);
            let next = rest[i + name.len()..].chars().next();
            res.push_str(&rest[..i]);
            if word(prev) || word(next) {
                res.push_str(name);
            } else {
                res.push_str(place);
            }
            before = name.chars().next_back();
            rest = &rest[i + name.len()..];
        }
        res.push_str(rest);
        out = res;
    }
    out
}

/// (N8) Bus names of public services (desktop, accessibility, settings) are
/// shown; any other name only as its kind – it may name a program or a person.
fn bus_name(k: &str) -> String {
    const PUBLIC: &[&str] = &["org.freedesktop.", "org.gtk.", "org.gnome.", "org.a11y.", "ca.desrt.dconf", "org.kde.StatusNotifierWatcher", "com.canonical.AppMenu.Registrar"];
    let base = k.trim_end_matches(".*");
    if PUBLIC.iter().any(|p| base.starts_with(p) || base == p.trim_end_matches('.')) && !base.contains(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '_')) {
        k.to_string()
    } else {
        "<Name>".to_string()
    }
}

/// The tokens of Flatpak permissions that name no folder of the person.
const FIXED: &[&str] = &[
    "host", "host-os", "host-etc", "home", "xdg-desktop", "xdg-documents", "xdg-download", "xdg-music", "xdg-pictures", "xdg-public-share", "xdg-templates", "xdg-videos",
    "xdg-run", "xdg-config", "xdg-cache", "xdg-data", "network", "ipc", "x11", "wayland", "fallback-x11", "pulseaudio", "system-bus", "session-bus", "ssh-auth", "pcsc", "cups",
    "gpg-agent", "inherit-wayland-socket", "dri", "input", "usb", "kvm", "shm", "all", "devel", "multiarch", "bluetooth", "canbus", "per-app-dev-shm",
];

/// One permission value: a fixed token as it is (with "!" and ":ro"/":rw"/":create"),
/// anything that names a folder as "<Ordner>" (a fixed folder token keeps its name).
fn permission(v: &str) -> String {
    let (neg, rest) = match v.strip_prefix('!') {
        Some(r) => ("!", r),
        None => ("", v),
    };
    let (body, mode) = match rest.rsplit_once(':') {
        Some((b, m)) if matches!(m, "ro" | "rw" | "create") => (b, format!(":{m}")),
        _ => (rest, String::new()),
    };
    if FIXED.contains(&body) {
        return format!("{neg}{body}{mode}");
    }
    match body.split_once('/') {
        Some((head, _)) if FIXED.contains(&head) => format!("{neg}{head}/<Ordner>{mode}"),
        _ => format!("{neg}<Ordner>{mode}"),
    }
}

/// The values of one `[section]` of a key file such as /.flatpak-info.
fn keyfile_section<'a>(text: &'a str, section: &str) -> Vec<(&'a str, &'a str)> {
    let mut on = false;
    let mut out = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('[') {
            on = l == format!("[{section}]");
            continue;
        }
        if on {
            if let Some((k, v)) = l.split_once('=') {
                out.push((k.trim(), v.trim()));
            }
        }
    }
    out
}

/// The sandbox lines from a /.flatpak-info text (runtime and permissions).
pub fn sandbox_lines(info: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (k, v) in keyfile_section(info, "Application") {
        if matches!(k, "runtime" | "name") {
            out.push(format!("  {k}: {v}"));
        }
    }
    for (k, v) in keyfile_section(info, "Instance") {
        if matches!(k, "flatpak-version" | "runtime-commit" | "arch") {
            out.push(format!("  {k}: {v}"));
        }
    }
    for (k, v) in keyfile_section(info, "Context") {
        // round 31: every value that is no fixed token (a folder, a file, a name) only as its kind
        let vals: Vec<String> = v.split(';').filter(|x| !x.is_empty()).map(permission).collect();
        out.push(format!("  {k}: {}", vals.join(";")));
    }
    for (k, v) in keyfile_section(info, "Session Bus Policy") {
        // (N8) only the names of public services; others as their kind
        out.push(anonymous(&format!("  session-bus {}: {v}", bus_name(k))));
    }
    out
}

/// Where the library is (dlopen'ed already – the file behind the name).
fn library_file(name: &str) -> Option<String> {
    let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
    let line = maps.lines().find(|l| l.contains(name))?;
    let path = line.split_whitespace().last()?;
    let real = std::fs::canonicalize(path).ok()?;
    real.file_name().map(|n| n.to_string_lossy().to_string())
}

/// The whole text.
pub fn text(ed: &Editor) -> String {
    let s = ed.settings.borrow();
    let mut v: Vec<String> = Vec::new();
    v.push(format!("Kladde++ {}", env!("CARGO_PKG_VERSION")));
    v.push(format!("Build: {}", if cfg!(debug_assertions) { "debug" } else { "release" }));
    v.push(format!("GTK {}.{}.{}", gtk::major_version(), gtk::minor_version(), gtk::micro_version()));
    v.push(format!("libadwaita {}.{}.{}", adw::major_version(), adw::minor_version(), adw::micro_version()));
    v.push(format!("GtkSourceView {}.{}.{}", sourceview5::major_version(), sourceview5::minor_version(), sourceview5::micro_version()));
    v.push(match (crate::spelling::available(), library_file("libspelling")) {
        (true, Some(f)) => crate::trn!(crate::spelling::languages().len(), "libspelling: geladen ({f}), {} Wörterbuch", "libspelling: geladen ({f}), {} Wörterbücher", crate::spelling::languages().len()),
        (true, None) => crate::trn!(crate::spelling::languages().len(), "libspelling: geladen, {} Wörterbuch", "libspelling: geladen, {} Wörterbücher", crate::spelling::languages().len()),
        (false, _) => crate::i18n::t("libspelling: nicht gefunden").into(),
    });
    v.push(crate::tr!("Sprache der Oberfläche: {}", glib::language_names().first().map(|s| s.to_string()).unwrap_or_default()));
    v.push(crate::tr!("Erscheinungsbild: {}", if adw::StyleManager::default().is_dark() { crate::i18n::t("dunkel") } else { crate::i18n::t("hell") }));
    v.push(String::new());
    let flatpak = crate::runner::in_flatpak();
    v.push(crate::tr!("Flatpak: {}", if flatpak { crate::i18n::t("ja") } else { crate::i18n::t("nein") }));
    if flatpak {
        v.extend(sandbox_lines(&std::fs::read_to_string("/.flatpak-info").unwrap_or_default()));
    }
    v.push(crate::tr!(
        "Ausführen: {} – {}",
        if s.run_enabled { crate::i18n::t("eingeschaltet") } else { crate::i18n::t("aus") },
        match crate::runner::where_to_run() {
            Ok(crate::runner::Where::Direct) => crate::i18n::t("Programme starten direkt (ohne Sandbox)"),
            Ok(crate::runner::Where::Host) => crate::i18n::t("Recht für Programme außerhalb der Sandbox freigegeben"),
            Err(_) => crate::i18n::t("Recht für Programme außerhalb der Sandbox NICHT freigegeben"),
        }
    ));
    v.push(String::new());
    v.push(crate::tr!("Einstellungsordner: {}", tilde(&crate::settings::config_dir())));
    v.push(crate::tr!("Datenordner: {}", tilde(&glib::user_data_dir().join("kladde"))));
    v.push(crate::tr!("Instanz: {}", if crate::instance::is_further() { crate::i18n::t("weiteres Fenster (schreibt nichts des Hauptfensters)") } else { crate::i18n::t("Hauptfenster") }));
    v.push(String::new());
    v.push(crate::i18n::t("Optionen:").into());
    let on = |b: bool| if b { crate::i18n::t("an") } else { crate::i18n::t("aus") };
    v.push(crate::tr!("  Sitzung wiederherstellen: {}", on(s.restore_session)));
    v.push(crate::tr!("  MCP: {} (Modus {})", on(s.mcp_enabled), s.mcp_mode));
    v.push(crate::tr!("  Sicherung beim Speichern: {}", [crate::i18n::t("aus"), crate::i18n::t("einfach"), crate::i18n::t("ausführlich")].get(s.backup_mode as usize).copied().unwrap_or("?")));
    v.push(crate::tr!("  Rechtschreibprüfung: {}", on(s.spell_check)));
    v.push(crate::tr!("  Tags automatisch schließen: {}", on(s.auto_close_tags)));
    v.push(crate::tr!("  Zwischenablage anderer Programme: {}", on(s.clip_foreign)));
    v.push(crate::tr!("  Klassische Menüleiste: {}", on(s.classic_menubar)));
    v.push(crate::tr!("  Tastenkürzel-Profil: {}", s.shortcut_profile));
    v.push(crate::tr!("  Eigenes Kontextmenü: {}", on(s.context_menu.is_some())));
    v.push(crate::tr!("  Offene Tabs: {}", ed.docs.borrow().len()));
    // round 31: no user or computer name anywhere (paths outside the home folder too)
    anonymous(&v.join("\n"))
}

/// ? → Debug-Info.
pub fn dialog(ed: &Rc<Editor>) {
    let t = text(ed);
    let view = gtk::TextView::builder().editable(false).monospace(true).wrap_mode(gtk::WrapMode::WordChar).top_margin(12).bottom_margin(12).left_margin(12).right_margin(12).build();
    view.buffer().set_text(&t);
    view.update_property(&[gtk::accessible::Property::Label(crate::i18n::t("Debug-Info"))]);
    let scroll = gtk::ScrolledWindow::builder().child(&view).vexpand(true).build();
    let copy = gtk::Button::builder().label(crate::i18n::t("Kopieren")).css_classes(["suggested-action"]).build();
    let header = adw::HeaderBar::new();
    header.pack_start(&copy);
    let tv = adw::ToolbarView::new();
    tv.add_top_bar(&header);
    tv.set_content(Some(&scroll));
    let d = adw::Dialog::builder().title(crate::i18n::t("Debug-Info")).content_width(620).content_height(560).child(&tv).build();
    let w = Rc::downgrade(ed);
    copy.connect_clicked(move |_| {
        if let Some(ed) = w.upgrade() {
            crate::cliphist::copy_text(&ed.window, &t);
            ed.toast(crate::i18n::t("Debug-Info kopiert"));
        }
    });
    d.present(Some(&ed.window));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Korrekturrunde M (N8)
    #[test]
    fn n8_outside_home_bus_names_word_borders() {
        // a folder outside the home folder: nothing of its names
        for p in ["/srv/Kunde-Mueller/config", "/media/stick/Geheim", "/mnt/nas/Projekt X/kladde"] {
            let t = tilde(std::path::Path::new(p));
            assert!(!t.contains("Kunde") && !t.contains("Geheim") && !t.contains("Projekt") && !t.contains("srv") && !t.contains("nas"), "{p} → {t}");
        }
        assert_eq!(tilde(&glib::home_dir().join(".config/kladde")), "~/.config/kladde");
        assert_eq!(tilde(std::path::Path::new("/app/share/kladde")), "/app/share/kladde");
        // the sandbox: no folder, no private bus name, no environment
        let info = "[Context]\nfilesystems=xdg-documents/Kunde-Mueller:ro;home/Projekte/Geheim;!~/Privat;/srv/Kunde-Mueller/daten:create;xdg-config/kladde;~;\npersistent=.geheim-ordner;Kunde-Mueller\nunset-environment=GEHEIM_TOKEN\n[Session Bus Policy]\norg.freedesktop.Flatpak=talk\norg.mpris.MediaPlayer2.Kunde-Mueller=own\norg.freedesktop.portal.*=talk\n[Environment]\nSECRET=abc\n";
        let l = sandbox_lines(info).join("\n");
        for secret in ["Kunde", "Mueller", "Geheim", "geheim", "Privat", "GEHEIM_TOKEN", "SECRET", "abc", "mpris"] {
            assert!(!l.contains(secret), "{secret} in:\n{l}");
        }
        assert!(l.contains("org.freedesktop.Flatpak: talk") && l.contains("org.freedesktop.portal.*: talk") && l.contains("<Name>: own"), "{l}");
        // only whole words / path parts
        let names = [("max".to_string(), "<Benutzer>"), ("pc1".to_string(), "<Rechner>")];
        assert_eq!(anonymous_with("/home/max/x maximal GTK_MAX max-1 (max) pc1.local xpc1", &names), "/home/<Benutzer>/x maximal GTK_MAX <Benutzer>-1 (<Benutzer>) <Rechner>.local xpc1");
    }

    #[test]
    fn sandbox_lines_hide_folders() {
        let info = "[Application]\nname=app.kladde.Kladde\nruntime=runtime/org.gnome.Platform/x86_64/50\n\n[Context]\nshared=network;ipc;\nfilesystems=home;/media/geheim;~/Projekte;\n\n[Session Bus Policy]\norg.freedesktop.Flatpak=talk\n";
        let l = super::sandbox_lines(info).join("\n");
        assert!(l.contains("org.gnome.Platform/x86_64/50") && l.contains("org.freedesktop.Flatpak: talk"));
        assert!(!l.contains("geheim") && !l.contains("Projekte") && l.contains("home;<Ordner>;<Ordner>"), "{l}");
    }
}
