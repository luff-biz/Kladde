// SPDX-License-Identifier: GPL-3.0-or-later
//! Kladde++ – a modern GNOME text editor (GTK4, libadwaita, GtkSourceView 5) with an MCP interface.

mod actions;
mod agents;
mod agentui;
mod safeopen;
mod keymap;
mod editorconfig;
mod editorconfig_ui;
mod langsettings;
mod viewdraw;
mod workspace;
mod tabmenu;
mod docpanel;
mod stylecfg;
mod macros;
mod keymapui;
mod namedsession;
mod replacefiles;
mod replaceui;
mod actions_extra;
mod audit14;
mod audit15;
mod audit16;
mod audit17;
mod audit18;
mod audit19;
mod audit20;
mod audit21;
mod audit22;
mod audit23;
mod audit24;
mod audit26;
mod audit27;
mod audit28;
mod actions24;
mod actions25;
mod spelling;
mod cliphist;
mod export;
mod tags;
mod backup;
mod links;
mod prefs24;
mod wordchars;
mod docreplace;
mod acui;
mod changehist;
mod distraction;
mod hidelines;
mod autocomplete;
mod udl;
mod udlui;
mod xmlmini;
mod blockops;
mod checks12;
mod checks13;
mod checks14;
mod checks15;
mod checks16;
mod checks16a;
mod checks17;
mod checks18;
mod checks18b;
mod checks19;
mod checks19c;
mod checks20;
mod checks21;
mod checks21e;
mod checks22;
mod checks23;
mod checks24;
mod checks25;
mod checks26;
mod checks27;
mod checks28;
mod rescue;
mod instance;
mod actions29;
mod ctxmenu;
mod debuginfo;
mod hexview;
mod jsontree;
mod projects;
mod udleditor;
mod audit29;
mod checks29;
mod audit30;
mod checks30;
mod audit31;
mod audit33;
mod audit36;
mod audit37;
mod audit38;
mod audit39;
mod audit40;
mod checks31;
mod checks32;
mod checks33;
mod checks35;
mod checks36;
mod checks37;
mod checks38;
mod checks39;
mod checks40;
mod checks41;
mod checks42;
mod checks43;
mod checks44;
mod checks45;
mod checks46;
mod checks47;
mod checks48;
mod checks49;
mod checks50;
mod primary;
mod updates;
mod rawbytes;
mod testdir;
mod a11y;
mod help;
#[macro_use]
mod i18n;
mod menubar;
mod cmdline;
mod columns;
mod dialogs;
mod document;
mod editor;
mod fileio;
mod findui;
mod folding;
mod funclist;
mod kview;
mod lineops;
mod loglimit;
mod macro_rec;
mod marks;
mod mcp;
mod mcp_bridge;
mod mcp_tools;
mod menus;
mod multicursor;
mod npp_themes;
// (also used by "Notepad++-Theme importieren" since round 19)
#[allow(dead_code)]
mod npp_convert;
mod path_policy;
mod printing;
mod panels;
mod runner;
mod runui;
mod searchcore;
mod selection;
mod savepoint;
mod settings;
mod shortcuts;
mod splitview;
mod compare;
mod compareui;
mod tabs;
mod textio;
mod textops;
mod tools;
mod tools_ui;
mod markui;
mod monitor;
mod theme_ui;
mod views;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use editor::Editor;
use checks12::round12_checks;

pub const APP_ID: &str = "app.kladde.Kladde";

const CSS: &str = r#"
.kladde-status { padding: 0 6px 0 12px; min-height: 30px; font-size: 0.92em; }
.kladde-status button { min-height: 24px; padding: 0 8px; margin: 2px 0; font-weight: normal; }
.kladde-search { padding: 6px 8px; border-bottom: 1px solid alpha(currentColor, 0.12); background: var(--view-bg-color, @view_bg_color); }
"#;

const SAMPLE_CODE: &str = r#"// Kladde++ – Beispiel
use std::collections::HashMap;

/// Zählt, wie oft jedes Wort vorkommt.
fn word_count(text: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        if !word.is_empty() {
            *counts.entry(word).or_insert(0) += 1;
        }
    }
    counts
}

fn main() {
    let text = "Der Ball rollt, der Hund rennt, der Ball fliegt.";
    let mut words: Vec<_> = word_count(text).into_iter().collect();
    words.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    for (word, n) in words.iter().take(5) {
        println!("{word:>8}: {n}");
    }
}
"#;

const SAMPLE_NOTES: &str = "Einkaufsliste\n- Brot\n- Käse\n- Äpfel\n";

/// Issue #41: `kladde --paths` – the folders of this installation (Flatpak,
/// /usr, AppImage, -settingsDir), one "key: value" per line.
fn print_paths() {
    let c = i18n::catalog();
    let source = match (&c.source, c.lang.as_str()) {
        (_, "de") => "built-in (source language)".to_string(),
        (Some(p), _) => p.display().to_string(),
        (None, _) => "built-in".to_string(),
    };
    let (cmd, args) = mcp::mcp_command();
    println!("version: {}", env!("CARGO_PKG_VERSION"));
    println!("program: {}", std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default());
    println!("flatpak: {}", if runner::in_flatpak() { "yes" } else { "no" });
    println!("appimage: {}", std::env::var("APPIMAGE").unwrap_or_else(|_| "-".into()));
    println!("settings: {}", settings::config_dir().join("settings.json").display());
    println!("session: {}", settings::config_dir().join(settings::SESSION).display());
    println!("data: {}", glib::user_data_dir().join("kladde").display());
    println!("cache: {}", glib::user_cache_dir().join("kladde").display());
    println!("language: {}", c.lang);
    println!("translations: {source}");
    println!("translation-folders: {}", i18n::locale_dirs().iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(":"));
    println!("mcp-command: {} {}", cmd, args.join(" "));
}

fn print_help() {
    // issue #41: the line of --paths after the one of --version (the help text
    // itself stays one translated text)
    let help = crate::i18n::t(cmdline::HELP);
    let paths = crate::i18n::t("  --paths               zeigen, wo Einstellungen, Sitzung, Daten und Übersetzungen liegen");
    let help = match help.find("\n  --version") {
        Some(i) => {
            let end = help[i + 1..].find('\n').map(|j| i + 1 + j).unwrap_or(help.len());
            format!("{}\n{paths}{}", &help[..end], &help[end..])
        }
        None => format!("{help}\n{paths}"),
    };
    println!("Kladde++ {}\n\n{}", env!("CARGO_PKG_VERSION"), help);
}

/// Paket I: "ui_language" of settings.json – of -settingsDir when given –
/// before the catalog is loaded (the language can't change while running).
fn early_ui_language() -> Option<String> {
    let dir = std::env::args().skip(1).find_map(|a| a.strip_prefix("-settingsDir=").map(String::from)).filter(|d| !d.is_empty());
    let config = match dir {
        Some(d) => {
            let d = match d.strip_prefix('~') {
                Some(rest) => format!("{}{rest}", glib::home_dir().display()),
                None => d,
            };
            let p = std::path::PathBuf::from(d);
            let p = if p.is_absolute() { p } else { std::env::current_dir().ok()?.join(p) };
            p.join("config")
        }
        None => glib::user_config_dir(),
    };
    let text = std::fs::read_to_string(config.join("kladde").join("settings.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("ui_language")?.as_str().map(String::from).filter(|s| !s.is_empty())
}

/// Paket I: the project's address – the one place is Cargo.toml ("repository").
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

fn main() -> glib::ExitCode {
    // issue #38: HOME, XDG_*_HOME and TMPDIR without "." and ".."
    textio::normalize_base_env();
    // (debug builds, issue #24) the save of tools/check-owner38.sh
    checks38::cli_hook();
    // (debug builds, issue #32) the writes of tools/check-owner39.sh
    checks39::cli_hook();
    // write-check(cli): the folder given with -settingsDir on the command line
    // a library looping on a warning must not fill the disk with log output
    loglimit::install();
    // round 21: the language of the texts (German or English)
    let _ = START.set(std::time::Instant::now());
    // Paket I: the language chosen in the preferences (read before the first text)
    if let Some(l) = early_ui_language() {
        i18n::set_preferred(&l);
    }
    i18n::init();
    let mut args = std::env::args();
    let argv0 = args.next().unwrap_or_else(|| "kladde".into());
    let rest: Vec<String> = args.collect();
    let cmd = cmdline::parse(&rest, |p| std::path::Path::new(p).exists());
    if cmd.mcp {
        std::process::exit(mcp_bridge::run_bridge());
    }
    if cmd.help {
        print_help();
        return glib::ExitCode::SUCCESS;
    }
    if cmd.version {
        println!("kladde {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    for e in &cmd.errors {
        eprintln!("kladde: {e}");
    }
    if rest.iter().any(|a| a == "--screenshot") && cmd.screenshot.is_none() {
        return glib::ExitCode::FAILURE;
    }
    let opts_screenshot = cmd.screenshot.as_ref().map(PathBuf::from);
    // Paket F: -settingsDir – the whole configuration (settings, session, data,
    // cache) below this folder; an own instance (NON_UNIQUE below) that never
    // touches the session of a running Kladde++
    if let Some(dir) = cmd.settings_dir.as_deref() {
        let base = std::path::Path::new(dir);
        let base = if base.is_absolute() { base.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(base) };
        for (var, sub) in [("XDG_CONFIG_HOME", "config"), ("XDG_DATA_HOME", "data"), ("XDG_STATE_HOME", "state"), ("XDG_CACHE_HOME", "cache")] {
            let p = base.join(sub);
            if let Err(e) = std::fs::create_dir_all(&p) {
                eprintln!("kladde: -settingsDir: {}: {e}", p.display());
                return glib::ExitCode::FAILURE;
            }
            std::env::set_var(var, &p);
        }
    }

    // issue #41: where this installation keeps and finds its files (after
    // -settingsDir, which moves them; GTK does not start)
    if cmd.paths {
        print_paths();
        return glib::ExitCode::SUCCESS;
    }
    // issue #40: the restart after an update – the old Kladde++ is still ending
    if cmd.after_update {
        updates::wait_for_the_old_one(&settings::config_dir());
    }

    if opts_screenshot.is_some() {
        // never steal focus from the person: drop activation tokens
        std::env::remove_var("XDG_ACTIVATION_TOKEN");
        std::env::remove_var("DESKTOP_STARTUP_ID");
    }

    // the command line goes to the running Kladde++ (files, -n, -c, -l, -ro);
    // -multiInst and the picture mode start a Kladde++ of their own
    let mut flags = gio::ApplicationFlags::HANDLES_OPEN | gio::ApplicationFlags::HANDLES_COMMAND_LINE;
    // -nosession / -multiInst: an editor of its own that takes NO later starts
    // (they belong to a normal Kladde++ with session and emergency save)
    // round 26: also every option that changes the whole run (read-only, no saving,
    // no tab bar, a title) – a running main Kladde++ is never switched over
    // round 28: ONE decision for the whole run (instance.rs): a further Kladde++
    // never reads or writes the main Kladde++'s session, copies, recent list or settings
    instance::set_further(instance::further_by_options(&cmd));
    if opts_screenshot.is_some() || instance::is_further() || cmd.settings_dir.is_some() {
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    let app = adw::Application::builder().application_id(APP_ID).flags(flags).build();

    let state: Rc<RefCell<Option<Rc<Editor>>>> = Rc::new(RefCell::new(None));
    let screenshot = opts_screenshot.clone();

    app.connect_startup(|_| {
        sourceview5::init();
        panels::install_style_schemes();
        let provider = gtk::CssProvider::new();
        provider.load_from_string(CSS);
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
            // when run from the source folder (not installed), find the app icon there
            let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data");
            if data.is_dir() {
                gtk::IconTheme::for_display(&display).add_search_path(data);
            }
        }
    });

    let st = state.clone();
    let shot = screenshot.clone();
    app.connect_activate(move |app| {
        let ed = get_or_create(app, &st, shot.clone(), false);
        if ed.total_pages() == 0 {
            ed.new_document();
        }
        show(&ed);
    });

    let st = state.clone();
    let shot = screenshot.clone();
    app.connect_open(move |app, files, _| {
        let ed = get_or_create(app, &st, shot.clone(), false);
        ed.open_given(files.to_vec(), false);
        if ed.total_pages() == 0 {
            ed.new_document();
        }
        show(&ed);
    });

    // the command line of this start – or of a later one, handed over by GApplication
    let st = state.clone();
    let shot = screenshot.clone();
    app.connect_command_line(move |app, cl| {
        let mut args: Vec<String> = cl.arguments().iter().skip(1).map(|a| a.to_string_lossy().to_string()).collect();
        // the "--" main() puts in front for GApplication
        if args.first().is_some_and(|a| a == "--") {
            args.remove(0);
        }
        let cwd = cl.cwd();
        let c = cmdline::parse(&args, |p| {
            let p = std::path::Path::new(p);
            match (&cwd, p.is_absolute()) {
                (Some(dir), false) => dir.join(p).exists(),
                _ => p.exists(),
            }
        });
        if dev_env("KLADDE_DEBUG_CMDLINE").is_ok() {
            eprintln!("kladde-cmdline: args={args:?} files={:?} line={:?} col={:?} lang={:?} ro={}", c.files, c.line, c.column, c.lang, c.readonly);
        }
        // -multiInst: a further Kladde++ without a session (like Notepad++)
        // (the profile of THIS process – a later start handed over here is never a further one)
        let ed = get_or_create(app, &st, shot.clone(), instance::is_further());
        // Paket F: run-wide options
        if c.full_readonly {
            document::set_full_readonly();
            for d in ed.docs_in_tab_order() {
                d.sync_editable();
            }
        }
        if c.saving_forbidden {
            fileio::forbid_saving();
        }
        if let Some(t) = &c.title_add {
            tabs::set_title_add(t);
            ed.update_title();
        }
        if c.notabbar {
            let mut bars = Vec::new();
            distraction::tab_bars(ed.window.upcast_ref(), &mut bars);
            for b in bars {
                b.set_visible(false);
            }
        }
        let started = std::time::Instant::now();
        // -udl=<name>: the id of the imported language with that name
        let udl_lang = c.udl.as_ref().and_then(|n| {
            let id = udl::stored().iter().find(|s| s.name.eq_ignore_ascii_case(n)).map(|s| s.id.clone());
            if id.is_none() {
                ed.toast(&crate::tr!("Benutzerdefinierte Sprache „{n}“ ist nicht importiert"));
            }
            id
        });
        let opts_for = |f: &cmdline::FileArg| fileio::OpenOpts {
            position: c.position(f),
            lang: udl_lang.clone().or_else(|| c.lang.clone()),
            readonly: c.readonly || c.full_readonly,
            byte_pos: c.byte_pos,
            monitor: c.monitor,
            quick_print: c.quick_print,
            loading_since: c.loading_time.then_some(started),
        };
        // -r: patterns are searched in subfolders too (asked first above RECURSIVE_ASK)
        // -r: the patterns (searched in a worker thread below)
        let patterns: Vec<(String, fileio::OpenOpts)> = if c.recursive { c.files.iter().filter(|f| cmdline::is_pattern(&f.path)).map(|f| (f.path.clone(), opts_for(f))).collect() } else { Vec::new() };
        if dev_env("KLADDE_DEBUG_CMDLINE").is_ok() {
            let mut bars = Vec::new();
            distraction::tab_bars(ed.window.upcast_ref(), &mut bars);
            eprintln!(
                "kladde-cmdline: config={} full_readonly={} saving_forbidden={} title_add={:?} tabbars_visible={} recursive_patterns={}",
                settings::config_dir().display(),
                document::full_readonly(),
                fileio::saving_forbidden(),
                c.title_add,
                bars.iter().any(|b| b.is_visible()),
                patterns.len()
            );
        }
        let files: Vec<(gio::File, fileio::OpenOpts)> = c
            .files
            .iter()
            .filter(|f| !(c.recursive && cmdline::is_pattern(&f.path)))
            .map(|f| {
                // a path is a path ("a:12", "log:2024.txt" are no URIs); only "scheme://…" is a URI
                let file = if f.path.contains("://") {
                    cl.create_file_for_arg(&f.path)
                } else {
                    let p = std::path::Path::new(&f.path);
                    match (cl.cwd(), p.is_absolute()) {
                        (Some(dir), false) => gio::File::for_path(dir.join(p)),
                        _ => gio::File::for_path(p),
                    }
                };
                (file, opts_for(f))
            })
            .collect();
        // round 26: -r runs in a worker thread (limits for folders and time, no
        // links to folders, no other file systems); many files: asked first
        if !patterns.is_empty() {
            let cwd = cl.cwd().unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
            let ed2 = ed.clone();
            glib::spawn_future_local(async move {
                let pats: Vec<String> = patterns.iter().map(|p| p.0.clone()).collect();
                let found = gio::spawn_blocking(move || pats.iter().map(|p| cmdline::expand_recursive_with(p, &cwd, cmdline::RECURSIVE_DIRS, cmdline::RECURSIVE_TIME)).collect::<Vec<_>>()).await.unwrap_or_default();
                let mut expanded: Vec<(gio::File, fileio::OpenOpts)> = Vec::new();
                let mut reasons: Vec<String> = Vec::new();
                for (r, (_, o)) in found.into_iter().zip(patterns.iter()) {
                    if let Some(why) = r.reason {
                        reasons.push(why);
                    }
                    expanded.extend(r.files.into_iter().map(|p| (gio::File::for_path(p), o.clone())));
                }
                if dev_env("KLADDE_DEBUG_CMDLINE").is_ok() {
                    eprintln!("kladde-cmdline: recursive_files={} stopped={reasons:?}", expanded.len());
                }
                let note = if reasons.is_empty() { String::new() } else { format!(" ({})", reasons.join(", ")) };
                if expanded.len() > cmdline::RECURSIVE_ASK {
                    let n = expanded.len();
                    let ed3 = ed2.clone();
                    ed2.choose(
                        &crate::tr!("{n} Dateien öffnen?"),
                        &crate::tr!("„-r“ hat {n} passende Dateien gefunden{note}."),
                        &[("cancel", crate::i18n::t("_Abbrechen"), None), ("open", crate::i18n::t("_Öffnen"), Some(adw::ResponseAppearance::Suggested))],
                        move |r| {
                            if r == "open" {
                                ed3.open_given_opts(expanded, false);
                            }
                        },
                    );
                } else if !expanded.is_empty() {
                    if !note.is_empty() {
                        ed2.toast(&crate::tr!("„-r“: Suche gekürzt{note}"));
                    }
                    ed2.open_given_opts(expanded, false);
                } else {
                    ed2.toast(&crate::tr!("„-r“: keine passenden Dateien{note}"));
                }
            });
        }
        if files.is_empty() {
            if ed.total_pages() == 0 || c.new_tab {
                ed.new_document();
            }
        } else {
            ed.open_given_opts(files, false);
        }
        show(&ed);
        // -openSession: the named session (after the window is there)
        if let Some(sess) = c.open_session.clone() {
            let (ed2, cwd2) = (ed.clone(), cl.cwd());
            glib::idle_add_local_once(move || namedsession::open_from_command_line(&ed2, &sess, cwd2));
        }
        glib::ExitCode::SUCCESS
    });

    let quit = gio::SimpleAction::new("quit", None);
    let st = state.clone();
    quit.connect_activate(move |_, _| {
        if let Some(ed) = st.borrow().as_ref() {
            ed.window.close();
        }
    });
    app.add_action(&quit);
    app.set_accels_for_action("app.quit", &["<Ctrl>q"]);

    let st = state.clone();
    app.connect_shutdown(move |_| {
        if let Some(ed) = st.borrow().as_ref() {
            // "Ausführen": no command outlives Kladde++
            ed.run.stop_blocking(std::time::Duration::from_secs(2));
            ed.stop_mcp();
            match ed.save_session_now() {
                // round 27: the session holds everything – the emergency copies go
                Ok(()) => rescue::finish(),
                Err(e) => eprintln!("kladde: session not saved at shutdown: {e}"),
            }
        }
    });

    // termination requests (logout, Ctrl+C in a terminal): save the session first
    for sig in [libc::SIGTERM, libc::SIGINT] {
        let (st, app2) = (state.clone(), app.clone());
        fileio::on_unix_signal(sig, move || {
            if let Some(ed) = st.borrow().as_ref() {
                ed.run.stop_blocking(std::time::Duration::from_secs(1));
                match ed.emergency_save() {
                    Ok(()) => rescue::finish(),
                    Err(e) => eprintln!("kladde: session not saved: {e}"),
                }
                ed.closing.set(true);
            }
            app2.quit();
        });
    }

    // "--" first: GApplication's own option parser must not take -n12 & co.
    let mut run_args = vec![argv0, "--".to_string()];
    run_args.extend(rest);
    app.run_with_args(&run_args)
}

/// Test switches are read only in debug builds; release builds ignore them.
fn dev_env(name: &str) -> Result<String, std::env::VarError> {
    // (issue #61: also in the release build of the profile "releasechk" with the
    // feature "release-checks" – never in a normal release build)
    if cfg!(debug_assertions) || cfg!(feature = "release-checks") {
        std::env::var(name)
    } else {
        Err(std::env::VarError::NotPresent)
    }
}

/// When main() began (round 21: start time, KLADDE_DEBUG_STARTUP).
static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn show(ed: &Rc<Editor>) {
    // round 21: the time to the first drawn frame (debug builds, for measuring)
    if std::env::var_os("KLADDE_DEBUG_STARTUP").is_some() && !ed.window.is_visible() {
        let done = std::cell::Cell::new(false);
        ed.window.add_tick_callback(move |_, _| {
            if !done.replace(true) {
                if let Some(t) = START.get() {
                    eprintln!("kladde-startup: {} ms to the first frame", t.elapsed().as_millis());
                }
            }
            glib::ControlFlow::Break
        });
    }
    if ed.screenshot_mode {
        // the picture window ignores keyboard and mouse: should the desktop give it
        // the focus anyway, typing meant for another program changes nothing here
        // (round 38: KLADDE_CHECK_KEYS – checks with real keys through mutter's
        // RemoteDesktop API on the isolated bus, debug builds only)
        if !ed.window.is_visible() && dev_env("KLADDE_CHECK_KEYS").is_err() {
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            keys.connect_key_pressed(|_, _, _, _| glib::Propagation::Stop);
            ed.window.add_controller(keys);
            if let Some(content) = ed.window.content() {
                content.set_can_target(false);
            }
        }
        ed.window.set_visible(true);
    } else if dev_env("KLADDE_DEBUG_NO_WINDOW").is_err() {
        ed.window.present();
    }
    ed.update_title();
    ed.update_status();
    ed.sync_doc_action_states();
    // issue #40: updates through the Flatpak portal (silent outside the Flatpak)
    if !ed.screenshot_mode || dev_env("KLADDE_TEST_UPDATE_PORTAL").is_ok() {
        updates::start(ed);
    }
    // round 21: icon buttons get their tooltip as accessible name
    crate::a11y::name_icon_buttons(ed.window.upcast_ref());
    // round 20: a damaged settings.json – the person decides whether it may be overwritten
    let warning = settings::take_settings_warning();
    if let Some(w) = warning.clone().filter(|_| !settings::settings_writes_blocked()) {
        // round 21: single invalid values were set to their default – a note is enough
        ed.show_error(crate::i18n::t("Einstellungen teilweise ungültig"), &w);
    } else if let Some(w) = warning {
        ed.choose(
            crate::i18n::t("Einstellungen beschädigt"),
            &format!("{w}\n\n{}", crate::i18n::t("„Nicht überschreiben“: die Änderungen dieser Sitzung kommen in eine eigene Datei (settings.json.ungespeichert) und gehen nicht verloren.")),
            &[("keep", crate::i18n::t("_Nicht überschreiben"), None), ("allow", crate::i18n::t("Einstellungen neu _speichern"), Some(adw::ResponseAppearance::Destructive))],
            {
                let w = Rc::downgrade(ed);
                move |r| {
                    if r == "allow" {
                        settings::allow_settings_writes();
                        if let Some(ed) = w.upgrade() {
                            ed.settings.borrow().save();
                        }
                    } else if let Some(ed) = w.upgrade() {
                        // round 22: say where the changes of this session go
                        let p = settings::config_dir().join(settings::SESSION_COPY);
                        ed.settings.borrow().save();
                        let t = adw::Toast::new(&crate::tr!("Änderungen dieser Sitzung werden in „{}“ gesichert – settings.json bleibt unberührt.", p.display()));
                        t.set_timeout(0);
                        ed.toasts.add_toast(t);
                    }
                }
            },
        );
    }
}

fn get_or_create(app: &adw::Application, state: &Rc<RefCell<Option<Rc<Editor>>>>, screenshot: Option<PathBuf>, nosession: bool) -> Rc<Editor> {

    // write-path(own): demo files of the picture mode in the isolated check folder (debug builds)
    // write-check(debug): demo files of the picture mode in the isolated check folder
    if let Some(ed) = state.borrow().as_ref() {
        return ed.clone();
    }
    // round 30 (Korrekturrunde K, 1): one primary Kladde++ per configuration
    // folder – also without a session bus and with -settingsDir; the lock is
    // taken before anything of the folder is read
    let mut nosession = nosession;
    let mut lock_busy = false;
    if screenshot.is_none() && !nosession {
        let dir = settings::config_dir();
        if instance::take_primary_lock(&dir) {
            // round 30 (8): temporary files of a crashed Kladde++
            for n in instance::clean_temp_leftovers(&dir) {
                eprintln!("kladde: left over from a crash, removed: {n}");
            }
        } else {
            instance::set_further(true);
            nosession = true;
            lock_busy = true;
            eprintln!("kladde: another Kladde++ uses {} – this one is a further instance (it writes nothing there)", dir.display());
        }
    }
    let ed = Editor::new(app, screenshot.is_some());
    *state.borrow_mut() = Some(ed.clone());
    fileio::remember_editor(&ed);
    // a message storm: say it in the window too (stays until clicked away)
    let weak = Rc::downgrade(&ed);
    loglimit::on_alarm(move || {
        if let Some(ed) = weak.upgrade() {
            let t = adw::Toast::new(crate::i18n::t(loglimit::ALARM));
            t.set_timeout(0);
            ed.toasts.add_toast(t);
        }
    });
    multicursor::install_commit_hook();
    match screenshot {
        Some(path) => {
            ed.window.set_default_size(1100, 720);
            // debug: a narrow window (tests the AdwBreakpoint)
            if let Ok(w) = dev_env("KLADDE_SCREENSHOT_WIDTH") {
                if let Ok(w) = w.parse::<i32>() {
                    ed.window.set_default_size(w.max(360), 720);
                }
            }
            // developer check (debug builds): show a restored session instead of the sample
            if dev_env("KLADDE_SCREENSHOT_SESSION").is_ok() {
                ed.restore_session();
                schedule_screenshot(&ed, path);
                return ed;
            }
            // issue #85 (debug builds): the picture of the hand-over to an agent
            if dev_env("KLADDE_SCREENSHOT_AGENTS").is_ok() {
                agents_picture_scene(&ed);
                schedule_screenshot(&ed, path);
                return ed;
            }
            let code = ed.new_document();
            code.set_initial_text(SAMPLE_CODE);
            ed.set_language(Some(&code), "rust");
            let notes = ed.new_document();
            notes.set_initial_text(SAMPLE_NOTES);
            notes.buffer.set_modified(true);
            ed.select_doc(&code);
            let it = code.iter_at(5, 4);
            code.buffer.place_cursor(&it);
            code.toggle_bookmark(16);
            if let Ok(scheme) = dev_env("KLADDE_SCREENSHOT_SCHEME") {
                ed.settings.borrow_mut().scheme = scheme;
                ed.apply_scheme();
            }
            // developer check (debug builds): show the newer features in the picture
            if dev_env("KLADDE_SCREENSHOT_DEMO").is_ok() {
                ed.settings.borrow_mut().show_map = true;
                ed.apply_settings_to_all();
                ed.split.set_show_sidebar(true);
                ed.side_stack.set_visible_child_name("functions");
                let (ed2, code2) = (ed.clone(), code.clone());
                glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                    // mark "word" (style 1), smart-highlight "counts", fold main(), find all "text"
                    let it = code2.iter_at(8, 17);
                    code2.buffer.place_cursor(&it);
                    code2.mark_all(1);
                    code2.recompute_regions();
                    code2.fold_at(15);
                    ed2.search_entry.set_text("text");
                    ed2.find_all(true);
                    ed2.refresh_function_list();
                    let code3 = code2.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_millis(700), move || {
                        // like a double click on "counts": smart highlighting
                        let s = code3.iter_at(13, 5);
                        let mut e = s;
                        e.forward_chars(6);
                        code3.buffer.select_range(&s, &e);
                        code3.smart_highlight();
                    });
                });
            }
            // developer check (debug builds): record a macro with undo and a
            // program edit in between, play it in a new tab, print the result
            if dev_env("KLADDE_SCREENSHOT_MACRO").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
                    let w = ed2.window.clone();
                    let d = ed2.new_document();
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.macro-record", None);
                    d.buffer.insert_at_cursor("ab"); // typed
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.duplicate-line", None);
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.undo", None);
                    // a change by the program (like MCP or a finished load): never recorded
                    let _ = d.edit(macro_rec::Origin::Program, |b| b.insert(&mut b.end_iter(), "X"));
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.macro-record", None);
                    let n = ed2.recorder.borrow().steps().len();
                    let target = ed2.new_document();
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.macro-play", None);
                    eprintln!("kladde-macro-check: steps={n} recorded_doc={:?} played_doc={:?}", d.text(), target.text());
                    // a macro without undo: played as ONE undo step
                    let d2 = ed2.new_document();
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.macro-record", None);
                    d2.buffer.insert_at_cursor("ab");
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.duplicate-line", None);
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.macro-record", None);
                    let t2 = ed2.new_document();
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.macro-play", None);
                    let played = t2.text();
                    let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.undo", None);
                    eprintln!("kladde-macro-check: no-undo macro played={played:?} after_one_undo={:?}", t2.text());
                });
            }
            // developer check (debug builds): several cursors, rectangle, block
            // paste, column editor, and 10 000 cursors in a big document
            if dev_env("KLADDE_SCREENSHOT_MULTI").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    use crate::blockops::MultiOp;
                    use crate::multicursor as mc;
                    use crate::selection::Range;
                    let w = ed2.window.clone();
                    let d = ed2.new_document();
                    let v = d.view.clone();
                    v.grab_focus();
                    let check = |name: &str, ok: bool, detail: String| {
                        eprintln!("kladde-multi-check: {name} {} {detail}", if ok { "PASS" } else { "FAIL" });
                    };
                    let undo = || {
                        let _ = gtk::prelude::WidgetExt::activate_action(&w, "win.undo", None);
                    };
                    // T1: an empty rectangle (its row deleted elsewhere) – no crash, one cursor
                    d.set_initial_text("abc\ndef");
                    d.buffer.place_cursor(&d.buffer.iter_at_offset(5));
                    mc::rect_extend(&v, &d, "right", 1);
                    let _ = d.edit(macro_rec::Origin::Program, |b| {
                        let (mut s, mut e) = (b.iter_at_offset(3), b.end_iter());
                        b.delete(&mut s, &mut e);
                    });
                    let (list, p) = mc::ranges(&v, &d);
                    mc::move_all(&v, &d, "left", false, false);
                    check("empty-rectangle", list.len() == 1 && p == 0 && !mc::has_rect(&v), format!("{list:?}"));
                    // T2: forward rectangle over a short line pads to the LEFT edge
                    d.set_initial_text("abcdef\nab\nabcdef");
                    d.buffer.place_cursor(&d.buffer.iter_at_offset(3));
                    mc::rect_extend(&v, &d, "down", 2);
                    mc::rect_extend(&v, &d, "right", 2);
                    mc::type_char(&ed2, &v, &d, '#');
                    check("rect-pads-left", d.text() == "abc#f\nab #\nabc#f", format!("{:?}", d.text()));
                    mc::clear(&v);
                    // T3: the main cursor keeps its virtual space; Backspace there deletes nothing
                    d.set_initial_text("ab\nabcdef");
                    mc::set_ranges(&v, &d, vec![Range { anchor: 2, cursor: 2, vanchor: 3, vcursor: 3 }, Range::caret(6)], 0);
                    mc::edit_all(&v, &d, &MultiOp::Backspace);
                    let t3a = d.text();
                    mc::type_char(&ed2, &v, &d, 'x');
                    check("primary-virtual", t3a == "ab\nabdef" && d.text() == "ab  x\nabxdef", format!("{t3a:?} then {:?}", d.text()));
                    // T4: GTK moving the cursor itself (Ctrl+A) ends the further cursors;
                    // a duplicate cursor types once
                    mc::set_ranges(&v, &d, vec![Range::caret(1), Range::caret(4)], 0);
                    d.buffer.select_range(&d.buffer.start_iter(), &d.buffer.end_iter());
                    let after_select_all = mc::ranges(&v, &d).0.len();
                    d.set_initial_text("ABCDEFGH");
                    mc::set_ranges(&v, &d, vec![Range::caret(1), Range::caret(1)], 0);
                    mc::type_char(&ed2, &v, &d, 'x');
                    check("gtk-move-and-duplicates", after_select_all == 1 && d.text() == "AxBCDEFGH", format!("{after_select_all} {:?}", d.text()));
                    // T5: CRLF text at several cursors
                    d.set_initial_text("a\nb\nc");
                    mc::set_ranges(&v, &d, vec![Range::caret(1), Range::caret(3), Range::caret(5)], 0);
                    mc::paste_text(&v, &d, "1\r\n2\r\n3", false);
                    let one_each = d.text();
                    mc::paste_text(&v, &d, "x\r\ny", false);
                    let cursors: Vec<i32> = mc::ranges(&v, &d).0.iter().map(|r| r.cursor).collect();
                    check(
                        "crlf",
                        one_each == "a1\nb2\nc3" && d.text() == "a1x\ny\nb2x\ny\nc3x\ny" && cursors == vec![5, 11, 17],
                        format!("{one_each:?} {:?} {cursors:?}", d.text()),
                    );
                    mc::clear(&v);
                    // T6: a block pasted into a rectangle replaces its content
                    d.set_initial_text("abcdef\nabcdef");
                    d.buffer.place_cursor(&d.buffer.iter_at_offset(1));
                    mc::rect_extend(&v, &d, "down", 1);
                    mc::rect_extend(&v, &d, "right", 2);
                    mc::paste_text(&v, &d, "XY\nZW\n", true);
                    check("block-into-rect", d.text() == "aXYdef\naZWdef", format!("{:?}", d.text()));
                    mc::clear(&v);
                    // T7: an opening bracket wraps every selection
                    d.set_initial_text("foo bar foo");
                    d.buffer.select_range(&d.buffer.iter_at_offset(0), &d.buffer.iter_at_offset(3));
                    mc::select_all(&v, &d, true, true);
                    mc::type_char(&ed2, &v, &d, '(');
                    check("wrap-selections", d.text() == "(foo) bar (foo)", format!("{:?}", d.text()));
                    // T8: Ctrl+Backspace word-wise, Return keeps indentation
                    d.set_initial_text("  one two\n  three four");
                    mc::set_ranges(&v, &d, vec![Range::caret(9), Range::caret(22)], 0);
                    mc::edit_all(&v, &d, &MultiOp::BackspaceWord);
                    let words = d.text();
                    mc::play(&ed2, &d, &v, &macro_rec::Op::MultiKey { name: "return".into(), shift: false, ctrl: false });
                    check("word-and-return", words == "  one \n  three " && d.text() == "  one \n  \n  three \n  ", format!("{words:?} {:?}", d.text()));
                    mc::clear(&v);
                    // T9: input method / dead key text at the main cursor reaches every cursor
                    d.set_initial_text("a\nb");
                    mc::set_ranges(&v, &d, vec![Range::caret(1), Range::caret(3)], 0);
                    // the view's input method commits (as it does after "´ + e")
                    mc::emit_commit(&v, "é");
                    let (d9, v9, w9) = (d.clone(), v.clone(), w.clone());
                    glib::timeout_add_local_once(std::time::Duration::from_millis(100), move || {
                        let t = d9.text();
                        eprintln!("kladde-multi-check: ime {} {t:?}", if t == "aé\nbé" { "PASS" } else { "FAIL" });
                        mc::clear(&v9);
                        // T10: more than 200 cursors with a bookmark: bookmark kept after undo
                        let big: String = (0..300).map(|i| format!("w{i} foo\n")).collect();
                        d9.set_initial_text(&big);
                        d9.toggle_bookmark(150);
                        d9.buffer.place_cursor(&d9.buffer.iter_at_offset(d9.text().find("foo").unwrap() as i32));
                        let n = mc::select_all(&v9, &d9, true, true);
                        mc::type_char(&ed2, &v9, &d9, 'Z');
                        let _ = gtk::prelude::WidgetExt::activate_action(&w9, "win.undo", None);
                        let marks = d9.bookmark_lines();
                        eprintln!(
                            "kladde-multi-check: span-keeps-bookmark {} cursors={n} bookmarks={marks:?} carets_after_undo={}",
                            if marks == vec![150] && d9.text() == big { "PASS" } else { "FAIL" },
                            mc::ranges(&v9, &d9).0.len()
                        );
                        // T11: 10 000 cursors without marks: fast path
                        mc::clear(&v9);
                        d9.clear_bookmarks();
                        let big: String = (0..10_000).map(|i| format!("line {i} foo bar\n")).collect();
                        d9.set_initial_text(&big);
                        d9.buffer.place_cursor(&d9.buffer.iter_at_offset(7));
                        let t = std::time::Instant::now();
                        let n = mc::select_all(&v9, &d9, true, true);
                        let t_select = t.elapsed();
                        let t = std::time::Instant::now();
                        mc::type_char(&ed2, &v9, &d9, 'Z');
                        let t_type = t.elapsed();
                        let t = std::time::Instant::now();
                        let _ = gtk::prelude::WidgetExt::activate_action(&w9, "win.undo", None);
                        let t_undo = t.elapsed();
                        eprintln!(
                            "kladde-multi-check: perf {} cursors={n} select={t_select:?} type={t_type:?} undo={t_undo:?}",
                            if d9.text() == big { "PASS" } else { "FAIL" }
                        );
                        mc::clear(&v9);
                        d9.set_initial_text("let alpha = 1;\nlet b = 2;\nlet gamma = 3;\nlet d = 4;\nlet epsilon = 5;\n");
                        d9.buffer.place_cursor(&d9.buffer.iter_at_offset(4));
                        let (d3, v3) = (d9.clone(), v9.clone());
                        glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                            mc::rect_extend(&v3, &d3, "down", 4);
                            mc::rect_extend(&v3, &d3, "right", 7);
                        });
                    });
                    let _ = undo;
                });
            }
            // developer check (debug builds): the fine points of several cursors
            if dev_env("KLADDE_SCREENSHOT_MULTI2").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    use crate::blockops::MultiOp;
                    use crate::multicursor as mc;
                    use crate::selection::Range;
                    let w = ed2.window.clone();
                    let d = ed2.new_document();
                    let v = d.view.clone();
                    v.grab_focus();
                    let check = |name: &str, ok: bool, detail: String| {
                        eprintln!("kladde-multi2: {name} {} {detail}", if ok { "PASS" } else { "FAIL" });
                    };
                    let buf: gtk::TextBuffer = d.buffer.clone().upcast();
                    // B: touching selections wrapped
                    d.set_initial_text("abab");
                    d.buffer.select_range(&d.buffer.iter_at_offset(0), &d.buffer.iter_at_offset(2));
                    mc::select_all(&v, &d, true, false);
                    mc::type_char(&ed2, &v, &d, '(');
                    check("B-touching-wrap", d.text() == "(ab)(ab)", format!("{:?}", d.text()));
                    mc::clear(&v);
                    // D: pairs removed with Backspace; no pair after a letter (it's)
                    d.set_initial_text("a()b\nc()d");
                    mc::set_ranges(&v, &d, vec![Range::caret(2), Range::caret(7)], 0);
                    mc::play(&ed2, &d, &v, &macro_rec::Op::MultiKey { name: "backspace".into(), shift: false, ctrl: false });
                    let pairs = d.text();
                    d.set_initial_text("it\ndo");
                    mc::set_ranges(&v, &d, vec![Range::caret(2), Range::caret(5)], 0);
                    mc::type_char(&ed2, &v, &d, '\'');
                    let quotes = d.text();
                    d.set_initial_text("x \ny ");
                    mc::set_ranges(&v, &d, vec![Range::caret(2), Range::caret(5)], 0);
                    mc::type_char(&ed2, &v, &d, '(');
                    check("D-auto-pairs", pairs == "ab\ncd" && quotes == "it'\ndo'" && d.text() == "x ()\ny ()", format!("{pairs:?} {quotes:?} {:?}", d.text()));
                    mc::clear(&v);
                    // G: the main cursor's virtual space ends when GTK moves the cursor
                    d.set_initial_text("ab\nabcdef");
                    mc::set_ranges(&v, &d, vec![Range { anchor: 2, cursor: 2, vanchor: 3, vcursor: 3 }], 0);
                    let before = mc::ranges(&v, &d).0[0].vcursor;
                    d.buffer.place_cursor(&d.buffer.start_iter());
                    let after = mc::ranges(&v, &d).0[0].vcursor;
                    check("G-virtual-reset", before == 3 && after == 0, format!("{before} -> {after}"));
                    // J: Ctrl+Backspace at overlapping cursors
                    d.set_initial_text("abc");
                    mc::set_ranges(&v, &d, vec![Range::caret(2), Range::caret(3)], 0);
                    mc::edit_all(&v, &d, &MultiOp::BackspaceWord);
                    check("J-word-union", d.text().is_empty(), format!("{:?}", d.text()));
                    // M: Return in virtual space: no trailing blanks; indentation only with auto-indent
                    d.set_initial_text("  ab\n  cd");
                    mc::set_ranges(&v, &d, vec![Range { anchor: 4, cursor: 4, vanchor: 3, vcursor: 3 }, Range::caret(9)], 0);
                    sourceview5::prelude::ViewExt::set_auto_indent(&v, true);
                    mc::play(&ed2, &d, &v, &macro_rec::Op::MultiKey { name: "return".into(), shift: false, ctrl: false });
                    let with = d.text();
                    d.set_initial_text("  ab\n  cd");
                    mc::set_ranges(&v, &d, vec![Range::caret(4), Range::caret(9)], 0);
                    sourceview5::prelude::ViewExt::set_auto_indent(&v, false);
                    mc::play(&ed2, &d, &v, &macro_rec::Op::MultiKey { name: "return".into(), shift: false, ctrl: false });
                    sourceview5::prelude::ViewExt::set_auto_indent(&v, true);
                    check("M-return", with == "  ab\n  \n  cd\n  " && d.text() == "  ab\n\n  cd\n", format!("{with:?} {:?}", d.text()));
                    mc::clear(&v);
                    // macro columns: column <-> x both ways (in the text and in virtual space)
                    d.set_initial_text("let alpha = 1;\nab");
                    let x7 = mc::x_at_col(&v, &buf, 0, 7);
                    let x20 = mc::x_at_col(&v, &buf, 1, 20);
                    let back = (mc::col_at_x(&v, &buf, 0, x7), mc::col_at_x(&v, &buf, 1, x20));
                    check("macro-columns", back == (7, 20), format!("{back:?}"));
                    // H: a rectangle without width copies whole lines
                    d.set_initial_text("line0\nline1\nline2");
                    d.buffer.place_cursor(&d.buffer.iter_at_offset(2));
                    mc::rect_extend(&v, &d, "down", 1);
                    mc::copy(&v, &d, false);
                    v.clipboard().read_text_async(None::<&gtk::gio::Cancellable>, |r| {
                        let t = r.ok().flatten().map(|s| s.to_string()).unwrap_or_default();
                        eprintln!("kladde-multi2: H-zero-width-copy {} {t:?}", if t == "line0\nline1\n" { "PASS" } else { "FAIL" });
                    });
                    mc::clear(&v);
                    // I: an input method replacing the main selection: one step at every selection
                    d.set_initial_text("foo bar foo");
                    d.buffer.select_range(&d.buffer.iter_at_offset(0), &d.buffer.iter_at_offset(3));
                    mc::select_all(&v, &d, true, true);
                    // GTK deletes the main selection and inserts the commit
                    mc::emit_commit(&v, "é");
                    let (d9, v9, w9, ed9) = (d.clone(), v.clone(), w.clone(), ed2.clone());
                    glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                        let typed = d9.text();
                        let _ = gtk::prelude::WidgetExt::activate_action(&w9, "win.undo", None);
                        eprintln!(
                            "kladde-multi2: I-ime-replaces-selections {} {typed:?} after_one_undo={:?}",
                            if typed == "é bar é" && d9.text() == "foo bar foo" { "PASS" } else { "FAIL" },
                            d9.text()
                        );
                        mc::clear(&v9);
                        // F, K, L: the second view
                        let big: String = (0..300).map(|i| format!("w{i} foo\n")).collect();
                        d9.set_initial_text(&big);
                        ed9.toggle_clone_view(&d9);
                        let second = d9.clone_view.borrow().as_ref().map(|(_, s)| s.clone());
                        let Some(second) = second else {
                            eprintln!("kladde-multi2: F8 FAIL no second view");
                            return;
                        };
                        let w150 = big.find("w150").unwrap() as i32;
                        mc::set_ranges(&second, &d9, vec![Range::caret(10), Range::caret(w150)], 0);
                        *d9.active_view.borrow_mut() = v9.downgrade();
                        d9.buffer.place_cursor(&d9.buffer.iter_at_offset(big.find("foo").unwrap() as i32));
                        let n = mc::select_all(&v9, &d9, true, true);
                        mc::type_char(&ed9, &v9, &d9, 'Z');
                        let (sr, _) = mc::ranges(&second, &d9);
                        let at = sr.iter().map(|r| r.cursor).max().unwrap_or(0);
                        let word: String = d9.text().chars().skip(at as usize).take(4).collect();
                        eprintln!("kladde-multi2: F-other-view-cursor {} cursors={n} word_at_second_cursor={word:?}", if word == "w150" { "PASS" } else { "FAIL" });
                        // L: a rectangle in the other (inactive) view keeps its row
                        mc::clear(&second);
                        mc::clear(&v9);
                        d9.set_initial_text("a\nb\nc\nd");
                        mc::set_ranges(&second, &d9, vec![Range::caret(4)], 0);
                        mc::rect_extend(&second, &d9, "down", 1);
                        *d9.active_view.borrow_mut() = v9.downgrade();
                        let _ = d9.edit(macro_rec::Origin::Command, |b| {
                            b.delete(&mut b.iter_at_offset(3), &mut b.iter_at_offset(5));
                        });
                        let (rows, _) = mc::ranges(&second, &d9);
                        let first_line = rows.first().map(|r| d9.buffer.iter_at_offset(r.start()).line()).unwrap_or(-1);
                        eprintln!(
                            "kladde-multi2: L-other-rect-row {} text={:?} rows={} first_line={first_line}",
                            if first_line == 2 && mc::has_rect(&second) { "PASS" } else { "FAIL" },
                            d9.text(),
                            rows.len()
                        );
                        // K: closing F8 disconnects that view's buffer handlers
                        let had = d9.clone_handlers.borrow().len();
                        ed9.toggle_clone_view(&d9);
                        d9.set_initial_text("still fine");
                        eprintln!(
                            "kladde-multi2: K-f8-handlers {} before_close={had} after_close={}",
                            if had >= 3 && d9.clone_handlers.borrow().is_empty() { "PASS" } else { "FAIL" },
                            d9.clone_handlers.borrow().len()
                        );
                        // A and E need the layout of their text: checked a moment later
                        let d = ed9.new_document();
                        let v = d.view.clone();
                        let big: String = (0..300).map(|i| format!("line {i}\n")).collect();
                        d.set_initial_text(&big);
                        let long = "word ".repeat(80);
                        glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                            let check = |name: &str, ok: bool, detail: String| {
                                eprintln!("kladde-multi2: {name} {} {detail}", if ok { "PASS" } else { "FAIL" });
                            };
                            mc::begin_rect_at(&v, &d, 120.0, 40.0);
                            if let Some(adj) = v.vadjustment() {
                                adj.set_value(adj.value() + 400.0);
                            }
                            mc::drag_to(&v, &d, 120.0, 40.0);
                            let rows = mc::ranges(&v, &d).0.len();
                            check("A-drag-after-scroll", rows > 10, format!("rows={rows}"));
                            mc::clear(&v);
                            if let Some(adj) = v.vadjustment() {
                                adj.set_value(0.0);
                            }
                            d.set_initial_text(&long);
                            v.set_wrap_mode(gtk::WrapMode::WordChar);
                            let (d, v) = (d.clone(), v.clone());
                            glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                                let target = d.buffer.iter_at_offset(203);
                                let loc = v.iter_location(&target);
                                let (wx, wy) = v.buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x() + 1, loc.y() + loc.height() / 2);
                                let hit = mc::click_offset(&v, wx as f64, wy as f64);
                                let wrapped = loc.y() > v.iter_location(&d.buffer.start_iter()).y();
                                // without an allocation (no frames from the compositor in this
                                // run) GTK can't wrap: then only the unwrapped click is checked
                                let verdict = if v.width() == 0 {
                                    "SKIP".to_string()
                                } else if wrapped && (hit - 203).abs() <= 1 {
                                    "PASS".to_string()
                                } else {
                                    "FAIL".to_string()
                                };
                                eprintln!("kladde-multi2: E-click-in-wrapped-row {verdict} width={} wrapped={wrapped} hit={hit}", v.width());
                                v.set_wrap_mode(gtk::WrapMode::None);
                                d.set_initial_text("alpha beta\ngamma");
                                let t = d.buffer.iter_at_offset(8);
                                let l = v.iter_location(&t);
                                let (wx, wy) = v.buffer_to_window_coords(gtk::TextWindowType::Widget, l.x() + 1, l.y() + l.height() / 2);
                                let on_text = mc::click_offset(&v, wx as f64, wy as f64);
                                let e = d.buffer.iter_at_offset(16);
                                let le = v.iter_location(&e);
                                let (ex, ey) = v.buffer_to_window_coords(gtk::TextWindowType::Widget, le.x() + 200, le.y() + le.height() / 2);
                                let beyond = mc::click_offset(&v, ex as f64, ey as f64);
                                eprintln!(
                                    "kladde-multi2: E-click-on-text-and-beyond-end {} on_text={on_text} beyond={beyond}",
                                    if (on_text - 8).abs() <= 1 && beyond == 16 { "PASS" } else { "FAIL" }
                                );

                            });
                        });
                    });
                });
            }
            // developer check (debug builds): open and close the second view
            // round 16: a comparison left open for the picture
            if dev_env("KLADDE_SCREENSHOT_COMPARE").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                    let a = ed2.new_document();
                    a.set_initial_text("fn main() {\n    let name = \"Welt\";\n    println!(\"Hallo {name}\");\n    // alt\n    gruss();\n}\n\nfn gruss() {\n    println!(\"Tschüss\");\n}\n");
                    let b = ed2.new_document();
                    b.set_initial_text("fn main() {\n    let name = \"Kladde++\";\n    println!(\"Hallo {name}\");\n    gruss();\n    ende();\n    ende();\n}\n\nfn gruss() {\n    println!(\"Tschüss\");\n}\n");
                    for d in [&a, &b] {
                        if let Some(l) = crate::udl::manager().language("rust") {
                            sourceview5::prelude::BufferExt::set_language(&d.buffer, Some(&l));
                        }
                    }
                    crate::compareui::start(&ed2, &a, &b, false);
                    ed2.select_doc(&a);
                    a.buffer.place_cursor(&a.buffer.start_iter());
                    let _ = gtk::prelude::WidgetExt::activate_action(&ed2.window, "win.compare-next", None);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_F8").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                    let d = ed2.new_document();
                    d.set_initial_text("a\nb\nc");
                    ed2.toggle_clone_view(&d);
                    eprintln!("kladde-f8: opened");
                    let (e3, d3) = (ed2.clone(), d.clone());
                    glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                        e3.toggle_clone_view(&d3);
                        eprintln!("kladde-f8: closed views={}", d3.views().len());
                        e3.toggle_clone_view(&d3);
                        eprintln!("kladde-f8: reopened views={}", d3.views().len());
                        e3.toggle_clone_view(&d3);
                        d3.set_initial_text("after close");
                        eprintln!("kladde-f8: closed again views={} handlers={}", d3.views().len(), d3.clone_handlers.borrow().len());
                        let v3 = d3.view.clone();
                        glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                            let sc = v3.parent();
                            eprintln!(
                                "kladde-f8: main view width after close = {} mapped={} scroller_width={}",
                                v3.width(),
                                v3.is_mapped(),
                                sc.map(|w| w.width()).unwrap_or(-1)
                            );
                        });
                    });
                });
            }
            // developer check (debug builds): F8 open/close, then close the tab and quit
            if dev_env("KLADDE_SCREENSHOT_F8CLOSE").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                    let d = ed2.new_document();
                    d.set_initial_text("a\nb\nc");
                    ed2.toggle_clone_view(&d);
                    ed2.toggle_clone_view(&d);
                    eprintln!("kladde-f8close: F8 opened and closed");
                    let plain = ed2.new_document();
                    plain.set_initial_text("x");
                    let (e3, d3) = (ed2.clone(), d.clone());
                    glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                        e3.close_doc(&plain);
                        eprintln!("kladde-f8close: plain tab closed, strong refs = {}", std::rc::Rc::strong_count(&plain));
                        if dev_env("KLADDE_F8_EXPERIMENT").is_ok() {
                            use glib::translate::ToGlibPtr;
                            let fm: *mut sourceview5::ffi::GtkSourceGutterRendererPixbuf = plain.fold_margin.to_glib_none().0;
                            let ln = plain.line_numbers.borrow().as_ref().map(|n| {
                                let p: *mut sourceview5::ffi::GtkSourceGutterRendererText = n.to_glib_none().0;
                                p as usize
                            });
                            eprintln!("kladde-f8close: fold_margin={:p} line_numbers={:x?}", fm, ln);
                            drop(plain);
                            eprintln!("kladde-f8close: plain document dropped");
                            return;
                        }
                        if dev_env("KLADDE_F8_EXPERIMENT").is_ok() {
                            // experiment: drop Kladde++'s own references to the second view's renderers now
                            d3.fold.margins.borrow_mut().clear();
                            d3.clone_numbers.borrow_mut().take();
                            eprintln!("kladde-f8close: renderer references dropped, view still alive");
                        }
                        e3.close_doc(&d3);
                        eprintln!("kladde-f8close: strong refs to the document = {}", std::rc::Rc::strong_count(&d3));
                        drop(d3);
                        eprintln!("kladde-f8close: F8 tab closed");
                        let e4 = e3.clone();
                        glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                            eprintln!("kladde-f8close: quitting");
                            e4.closing.set(true);
                            e4.app.quit();
                        });
                    });
                });
            }
            // developer check (debug builds): foreign changes, input method order, F8, drag, log limit
            if dev_env("KLADDE_SCREENSHOT_MULTI3").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    use crate::multicursor as mc;
                    use crate::selection::Range;
                    let d = ed2.new_document();
                    let v = d.view.clone();
                    v.grab_focus();
                    let check = |name: &str, ok: bool, detail: String| {
                        eprintln!("kladde-multi3: {name} {} {detail}", if ok { "PASS" } else { "FAIL" });
                    };
                    // 1a: a foreign insertion ends the extra cursors and goes in once
                    d.set_initial_text("ab\nab");
                    mc::set_ranges(&v, &d, vec![Range::caret(1), Range::caret(4)], 0);
                    d.buffer.insert(&mut d.buffer.iter_at_offset(0), "Z");
                    check("1a-foreign-insert", d.text() == "Zab\nab" && !mc::is_multi(&v), format!("{:?} multi={}", d.text(), mc::is_multi(&v)));
                    // 1b: GtkSourceView's move-lines goes through Kladde++'s command (no doubling)
                    d.set_initial_text("a\nb\nc");
                    mc::set_ranges(&v, &d, vec![Range::caret(0), Range::caret(4)], 0);
                    sourceview5::prelude::ViewExt::emit_move_lines(&v, true);
                    check("1b-move-lines", d.text() == "b\na\nc" && !mc::is_multi(&v), format!("{:?}", d.text()));
                    // 4: F8 – the hidden view lets go of the buffer; the main view gets its cursor back
                    d.set_initial_text("line one\nline two");
                    d.buffer.place_cursor(&d.buffer.iter_at_offset(6));
                    ed2.toggle_clone_view(&d);
                    let second = d.clone_view.borrow().as_ref().map(|(_, s)| s.clone());
                    if let Some(second) = second {
                        d.buffer.place_cursor(&d.buffer.iter_at_offset(12));
                        mc::save_primary(&second);
                        ed2.toggle_clone_view(&d);
                        let cursor = d.cursor_iter().offset();
                        let detached = second.buffer() != *d.buffer.upcast_ref::<gtk::TextBuffer>();
                        ed2.toggle_clone_view(&d);
                        let attached = second.buffer() == *d.buffer.upcast_ref::<gtk::TextBuffer>();
                        let handlers = d.clone_handlers.borrow().len();
                        ed2.toggle_clone_view(&d);
                        check(
                            "4-f8-detach",
                            detached && attached && handlers >= 4 && d.clone_handlers.borrow().is_empty() && cursor == 6,
                            format!("detached={detached} attached={attached} handlers_open={handlers} main_cursor={cursor}"),
                        );
                    } else {
                        check("4-f8-detach", false, "no second view".into());
                    }
                    // 5: removing a timer that already ended doesn't panic
                    let id = glib::timeout_add_local_once(std::time::Duration::from_millis(1), || {});
                    // 3: Return while the input method's commit is still due waits for it
                    d.set_initial_text("ab\nab");
                    mc::set_ranges(&v, &d, vec![Range::caret(2), Range::caret(5)], 0);
                    mc::ime_key_taken(false);
                    let (e3, d3, v3) = (ed2.clone(), d.clone(), v.clone());
                    mc::run_after_commit(move || {
                        mc::play(&e3, &d3, &v3, &macro_rec::Op::MultiKey { name: "return".into(), shift: false, ctrl: false });
                    });
                    let before_commit = d.text();
                    mc::emit_commit(&v, "c"); // the commit (as the input method delivers it later)
                    let (d4, v4, ed4) = (d.clone(), v.clone(), ed2.clone());
                    glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || {
                        let check = |name: &str, ok: bool, detail: String| {
                            eprintln!("kladde-multi3: {name} {} {detail}", if ok { "PASS" } else { "FAIL" });
                        };
                        check("3-return-after-commit", before_commit == "ab\nab" && d4.text() == "abc\n\nabc\n", format!("{before_commit:?} -> {:?}", d4.text()));
                        mc::remove_source(id);
                        check("5-remove-ended-timer", true, "no panic".into());
                        // 1c: the input method replacing the main selection: one step everywhere
                        d4.set_initial_text("foo bar foo");
                        d4.buffer.select_range(&d4.buffer.iter_at_offset(0), &d4.buffer.iter_at_offset(3));
                        mc::select_all(&v4, &d4, true, true);
                        mc::emit_commit(&v4, "é");
                        let (d5, v5, w5) = (d4.clone(), v4.clone(), ed4.window.clone());
                        glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                            let typed = d5.text();
                            let _ = gtk::prelude::WidgetExt::activate_action(&w5, "win.undo", None);
                            eprintln!(
                                "kladde-multi3: 1c-ime-commit {} {typed:?} after_one_undo={:?}",
                                if typed == "é bar é" && d5.text() == "foo bar foo" { "PASS" } else { "FAIL" },
                                d5.text()
                            );
                            // 2 and 5: need an allocated window (wrapping, scrolling)
                            mc::clear(&v5);
                            if v5.width() == 0 {
                                eprintln!("kladde-multi3: 2-click-right-of-wrapped-row SKIP no allocation in this run");
                                eprintln!("kladde-multi3: 5-edge-scroll-stops SKIP no allocation in this run");
                            } else {
                                let top = mc::edge_scroll(&v5, 100.0, 0.0);
                                eprintln!("kladde-multi3: 5-edge-scroll-stops {} at_top_moved={top}", if !top { "PASS" } else { "FAIL" });
                                // 2: Ctrl+click right of the end of the SECOND display row of a wrapped line
                                d5.set_initial_text(&"abcdefghijklmnop ".repeat(60));
                                v5.set_wrap_mode(gtk::WrapMode::Word);
                                let (d6, v6) = (d5.clone(), v5.clone());
                                glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
                                    let first_row_y = v6.iter_location(&d6.buffer.start_iter()).y();
                                    let mut row2 = d6.buffer.start_iter();
                                    v6.forward_display_line(&mut row2);
                                    let y2 = v6.iter_location(&row2).y();
                                    let mut row2_end = row2;
                                    v6.forward_display_line_end(&mut row2_end);
                                    let (wx, wy) = v6.buffer_to_window_coords(gtk::TextWindowType::Widget, v6.width() - 4, y2 + 4);
                                    let hit = mc::click_offset(&v6, wx as f64, wy as f64);
                                    let on_row2 = v6.iter_location(&d6.buffer.iter_at_offset(hit)).y() == y2;
                                    eprintln!(
                                        "kladde-multi3: 2-click-right-of-wrapped-row {} wrapped={} hit={hit} row2_end={} on_row2={on_row2}",
                                        if y2 > first_row_y && on_row2 && (hit - row2_end.offset()).abs() <= 1 { "PASS" } else { "FAIL" },
                                        y2 > first_row_y,
                                        row2_end.offset()
                                    );
                                    v6.set_wrap_mode(gtk::WrapMode::None);
                                });
                            }
                            // 6: a message storm is limited
                            for i in 0..200 {
                                glib::g_warning!("kladde-test", "storm 0x{:x}", 0x5000 + i);
                            }
                            eprintln!("kladde-multi3: 6-log-storm sent 200");
                        });
                    });
                });
            }
            // debug: round-11 checks (input-method commit flag, overwrite mode,
            // waiting keys, log limit)
            if dev_env("KLADDE_SCREENSHOT_MULTI4").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    use crate::multicursor as mc;
                    use crate::selection::Range;
                    let check = |name: &str, ok: bool, detail: String| {
                        eprintln!("kladde-multi4: {name} {} {detail}", if ok { "PASS" } else { "FAIL" });
                    };
                    let d = ed2.new_document();
                    let v = d.view.clone();
                    v.grab_focus();
                    check(crate::i18n::t("0-im-context-found"), mc::view_im_context(&v).is_some(), String::new());
                    // 1a: dead key open (commit still due), then a foreign insertion
                    // (word completion by mouse): goes in once, extra cursors end
                    d.set_initial_text("fo\nfo");
                    mc::set_ranges(&v, &d, vec![Range::caret(2), Range::caret(5)], 0);
                    mc::ime_key_taken(true);
                    d.buffer.insert_at_cursor("o");
                    check("1a-pending-dead-key-foreign-insert", d.text() == "foo\nfo" && !mc::is_multi(&v), format!("{:?} multi={}", d.text(), mc::is_multi(&v)));
                    mc::ime_done();
                    // 1b: a foreign deletion while a commit is due is NOT swallowed
                    d.set_initial_text("fo\nfo");
                    mc::set_ranges(&v, &d, vec![Range::caret(2), Range::caret(5)], 0);
                    mc::ime_key_taken(true);
                    d.buffer.delete(&mut d.buffer.iter_at_offset(0), &mut d.buffer.iter_at_offset(1));
                    check("1b-pending-dead-key-foreign-delete", d.text() == "o\nfo" && !mc::is_multi(&v), format!("{:?} multi={}", d.text(), mc::is_multi(&v)));
                    mc::ime_done();
                    // 1c: a commit with ONE cursor also ends the waiting (any path)
                    d.set_initial_text("ab");
                    d.buffer.place_cursor(&d.buffer.end_iter());
                    mc::ime_key_taken(true);
                    mc::emit_commit(&v, "c");
                    check("1c-commit-single-cursor-resets", d.text() == "abc" && !mc::ime_key_pending(), format!("{:?} pending={}", d.text(), mc::ime_key_pending()));
                    // 1d: a commit while Kladde++ changes the text itself (edit origin set) resets too
                    mc::ime_key_taken(true);
                    let _ = d.edit_in(&v, &crate::selection::Ranges::new(vec![Range::caret(3)], 0), crate::macro_rec::Origin::Command, |_| {
                        mc::emit_commit(&v, "");
                    });
                    check("1d-commit-with-origin-resets", !mc::ime_key_pending(), String::new());
                    // 3: Wayland text input – a commit without any key press reaches every cursor
                    d.set_initial_text("a\nb");
                    mc::set_ranges(&v, &d, vec![Range::caret(1), Range::caret(3)], 0);
                    mc::emit_commit(&v, "é");
                    // 2: overwrite mode at every cursor (typed key path)
                    let d2 = ed2.new_document();
                    let v2 = d2.view.clone();
                    d2.set_initial_text("abc\nabc");
                    v2.set_overwrite(true);
                    mc::set_ranges(&v2, &d2, vec![Range::caret(0), Range::caret(4)], 0);
                    mc::type_char(&ed2, &v2, &d2, 'Y');
                    check("2a-overwrite-typed", d2.text() == "Ybc\nYbc" && mc::is_multi(&v2), format!("{:?}", d2.text()));
                    let (d3, v3, ed3, dd, vv) = (d.clone(), v.clone(), ed2.clone(), d2.clone(), v2.clone());
                    glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                        let check = |name: &str, ok: bool, detail: String| {
                            eprintln!("kladde-multi4: {name} {} {detail}", if ok { "PASS" } else { "FAIL" });
                        };
                        check("3-commit-without-key", d3.text() == "aé\nbé" && mc::is_multi(&v3), format!("{:?} multi={}", d3.text(), mc::is_multi(&v3)));
                        // 2b: overwrite mode, the input method's commit (GTK deletes the
                        // next character first – that deletion belongs to the commit)
                        dd.set_initial_text("abc\nabc");
                        mc::set_ranges(&vv, &dd, vec![Range::caret(0), Range::caret(4)], 0);
                        vv.grab_focus();
                        mc::emit_commit(&vv, "X");
                        let (dd2, vv2, d4, v4, ed4) = (dd.clone(), vv.clone(), d3.clone(), v3.clone(), ed3.clone());
                        glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                            let check = |name: &str, ok: bool, detail: String| {
                                eprintln!("kladde-multi4: {name} {} {detail}", if ok { "PASS" } else { "FAIL" });
                            };
                            check("2b-overwrite-commit", dd2.text() == "Xbc\nXbc", format!("{:?}", dd2.text()));
                            // 2c: at a line end overwrite appends
                            dd2.set_initial_text("ab\nab");
                            mc::set_ranges(&vv2, &dd2, vec![Range::caret(2), Range::caret(5)], 0);
                            mc::type_char(&ed4, &vv2, &dd2, 'Z');
                            check("2c-overwrite-line-end", dd2.text() == "abZ\nabZ", format!("{:?}", dd2.text()));
                            vv2.set_overwrite(false);
                            // 4c: an arrow after a dead key ends the compose sequence (no waiting)
                            v4.grab_focus();
                            d4.set_initial_text("ab\nab");
                            mc::set_ranges(&v4, &d4, vec![Range::caret(0), Range::caret(3)], 0);
                            mc::ime_key_taken(true);
                            mc::stage(&ed4, &d4, &v4, gdk::Key::Right, gdk::ModifierType::empty(), None);
                            let (l, _) = mc::ranges(&v4, &d4);
                            let at: Vec<i32> = l.iter().map(|r| r.cursor).collect();
                            check("4c-arrow-ends-compose", at == vec![1, 4] && !mc::ime_key_pending(), format!("{at:?} pending={}", mc::ime_key_pending()));
                            // 4c': after a NORMAL key whose commit is on its way the arrow waits
                            mc::ime_key_taken(false);
                            mc::stage(&ed4, &d4, &v4, gdk::Key::Right, gdk::ModifierType::empty(), None);
                            let waited: Vec<i32> = mc::ranges(&v4, &d4).0.iter().map(|r| r.cursor).collect();
                            mc::ime_done();
                            let moved: Vec<i32> = mc::ranges(&v4, &d4).0.iter().map(|r| r.cursor).collect();
                            check("4c2-arrow-waits-for-commit", waited == vec![1, 4] && moved == vec![2, 5], format!("{waited:?} -> {moved:?}"));
                            // 4a: a new waiting key replaces the 300-ms timer (not stacked)
                            let ran = Rc::new(std::cell::Cell::new(0));
                            mc::ime_key_taken(false);
                            let r1 = ran.clone();
                            mc::run_after_commit(move || r1.set(r1.get() + 1));
                            let t1 = mc::wait_timer_raw();
                            let ran2 = ran.clone();
                            glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || {
                                let r2 = ran2.clone();
                                mc::run_after_commit(move || r2.set(r2.get() + 1));
                                let t2 = mc::wait_timer_raw();
                                let ran3 = ran2.clone();
                                glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || {
                                    // 400 ms after the first key: the first timer would have fired by now
                                    let early = ran3.get();
                                    let ran4 = ran3.clone();
                                    glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                                        eprintln!(
                                            "kladde-multi4: 4a-one-timer {} timers={t1:?}->{t2:?} ran_at_400ms={early} ran_at_650ms={} timer_left={:?}",
                                            if t1.is_some() && t2.is_some() && t1 != t2 && early == 0 && ran4.get() == 2 && mc::wait_timer_raw().is_none() { "PASS" } else { "FAIL" },
                                            ran4.get(),
                                            mc::wait_timer_raw()
                                        );
                                        // 4b: a waiting key of a closed tab is dropped
                                        let d5 = ed4.new_document();
                                        let v5 = d5.view.clone();
                                        d5.set_initial_text("ab\nab");
                                        mc::set_ranges(&v5, &d5, vec![Range::caret(0), Range::caret(3)], 0);
                                        mc::ime_key_taken(false);
                                        let hit = Rc::new(std::cell::Cell::new(false));
                                        let h = hit.clone();
                                        mc::later(&ed4, &d5, &v5, move |_, _, _| h.set(true));
                                        ed4.close_doc(&d5);
                                        let weak = Rc::downgrade(&d5);
                                        drop(d5);
                                        drop(v5);
                                        let ed5 = ed4.clone();
                                        glib::timeout_add_local_once(std::time::Duration::from_millis(100), move || {
                                            mc::ime_done();
                                            let open = weak.upgrade().is_some_and(|d| ed5.doc_by_id(d.id).is_some());
                                            eprintln!("kladde-multi4: 4b-closed-tab-key-dropped {} ran={} tab_open={open}", if !hit.get() && !open { "PASS" } else { "FAIL" }, hit.get());
                                            // 5: a message storm: limited, and the restart notice comes once
                                            for i in 0..40 {
                                                glib::g_warning!("kladde-check", "same warning number {}", i);
                                            }
                                            eprintln!("kladde-multi4: 5-log-alarm {} alarmed={}", if crate::loglimit::alarmed() { "PASS" } else { "FAIL" }, crate::loglimit::alarmed());
                                            eprintln!("kladde-multi4: done");
                                        });
                                    });
                                });
                            });
                        });
                    });
                });
            }
            // debug: round-12 checks (tools, marks, bookmarks, encodings, monitoring …)
            if dev_env("KLADDE_SCREENSHOT_ROUND12").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    round12_checks(&ed2);
                });
            }
            // debug: round-13 checks ("Ausführen")
            if dev_env("KLADDE_SCREENSHOT_RUN13").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks13::round13_checks(&ed2);
                });
            }
            // debug: round-14 checks (data-safety audit)
            if dev_env("KLADDE_SCREENSHOT_ROUND14").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks14::round14_checks(&ed2);
                });
            }
            // debug: round-15 checks ("Ausführen" security audit)
            if dev_env("KLADDE_SCREENSHOT_PAKETC").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                    let base = std::env::var("KLADDE_ISOLATED").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("pc");
                    let _ = std::fs::create_dir_all(base.join("projekt/src"));
                    let _ = std::fs::write(base.join("projekt/src/main.rs"), "fn main() {\r\n    let x = 1;\r\n    if x > 0 {\r\n        println!(\"positiv\");\r\n\r\n        for i in 0..3 {\r\n            println!(\"{i} – eine ziemlich lange Zeile, die umbricht, damit das Umbruchsymbol zu sehen ist\");\r\n        }\r\n    }\r\n}\r\n");
                    let _ = std::fs::write(base.join("projekt/README.md"), "# Projekt\n");
                    let _ = std::fs::create_dir_all(base.join("notizen"));
                    let _ = std::fs::write(base.join("notizen/ideen.txt"), "Ideen\n");
                    {
                        let mut s = ed2.settings.borrow_mut();
                        s.show_eol = true;
                        s.show_wrap_symbol = true;
                        s.wrap = true;
                    }
                    crate::workspace::add_root(&ed2, &base.join("projekt"));
                    crate::workspace::add_root(&ed2, &base.join("notizen"));
                    ed2.split.set_show_sidebar(true);
                    let e3 = ed2.clone();
                    ed2.open_file(gtk::gio::File::for_path(base.join("projekt/src/main.rs")), move |r| {
                        if let Ok(d) = r {
                            crate::tabmenu::set_colour(&e3, &d, 2);
                            e3.apply_settings_to_all();
                        }
                    });
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND50").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks50::round50_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND49").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks49::round49_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND48").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks48::round48_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND47").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks47::round47_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND46").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks46::round46_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND45").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks45::round45_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND44").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks44::round44_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND43").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks43::round43_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND42").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks42::round42_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND41").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks41::round41_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND40").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks40::round40_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND39").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks39::round39_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND38").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks38::round38_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND37").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks37::round37_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND36").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks36::round36_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND35").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks35::round35_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND33").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks33::round33_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND32").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks32::round32_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND31").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks31::round31_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND30").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks30::round30_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND29").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks29::round29_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND28").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks28::round28_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND27").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks27::round27_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND26").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks26::round26_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND25").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks25::round25_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND24").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks24::round24_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND23").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks23::round23_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND22").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks22::round22_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_HIDPI").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks21e::hidpi_check(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND21").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks21::round21_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND20").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks20::round20_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND19").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks19::round19_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND18").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks18::round18_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND17").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks17::round17_checks(&ed2);
                });
            }
            if dev_env("KLADDE_SCREENSHOT_ROUND15").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks15::round15_checks(&ed2);
                });
            }
            // debug: round-16 checks (line endings, monitoring, two views, compare)
            if dev_env("KLADDE_SCREENSHOT_ROUND16").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    checks16::round16_checks(&ed2);
                });
            }
            // developer self-test (debug builds only): serve MCP while the window is open
            if dev_env("KLADDE_MCP_SELFTEST").is_ok() {
                {
                    let mut s = ed.settings.borrow_mut();
                    s.mcp_enabled = true;
                    s.mcp_mode = dev_env("KLADDE_MCP_MODE").ok().and_then(|m| m.parse().ok()).unwrap_or(0);
                    if let Ok(f) = dev_env("KLADDE_MCP_FOLDERS") {
                        s.mcp_folders = f.split(':').filter(|x| !x.is_empty()).map(String::from).collect();
                    }
                }
                ed.start_mcp();
            }
            schedule_screenshot(&ed, path);
        }
        None => {
            // -nosession / -multiInst: the last session is neither restored nor
            // overwritten (set BEFORE the panic hook and the signal handlers can save)
            ed.nosession.set(nosession);
            fileio::install_panic_hook(&ed);
            if !nosession {
                ed.restore_session();
                // round 27: copies of unsaved documents every few seconds
                rescue::start(&ed);
            } else {
                // round 28: a further Kladde++ (instance.rs) – not even the recent
                // list of the main one; it says so once
                ed.settings.borrow_mut().recent.clear();
                ed.update_recent_menu();
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
                    let text = if lock_busy {
                        crate::i18n::t("Kladde++ läuft schon mit diesem Einstellungsordner: dies ist ein weiteres Fenster – Sitzung, Zuletzt-Liste und Einstellungen bleiben unverändert")
                    } else {
                        crate::i18n::t("Weiteres Kladde++-Fenster: Sitzung, Zuletzt-Liste und Einstellungen des Hauptfensters bleiben unverändert")
                    };
                    crate::fileio::log_dialog("toast", text);
                    let t = adw::Toast::new(text);
                    t.set_timeout(if lock_busy { 0 } else { 6 });
                    ed2.toasts.add_toast(t);
                });
            }
            ed.start_session_clock();
            if ed.settings.borrow().mcp_enabled {
                ed.start_mcp();
            }
            // developer checks of the session (debug builds, tools/check-session.sh)
            if let Ok(text) = dev_env("KLADDE_DEBUG_SEED_SESSION") {
                let d = ed.new_document();
                d.buffer.set_text(&text);
                d.buffer.set_modified(true);
                if dev_env("KLADDE_DEBUG_SEED_READONLY").is_ok() {
                    d.user_readonly.set(true);
                }
                // round 16: two views – this tab in the other view, a cloned tab, the divider
                if dev_env("KLADDE_DEBUG_SEED_SPLIT").is_ok() {
                    ed.select_doc(&d);
                    ed.move_to_other_view();
                    ed.set_active_pane(0);
                    let c = ed.new_document();
                    c.buffer.set_text("geklont");
                    c.buffer.set_modified(true);
                    ed.toggle_clone_view(&c);
                    ed.set_split_vertical(true);
                    ed.views_paned.set_position(333);
                    ed.settings.borrow_mut().split_position = 333;
                    ed.select_doc(&d);
                }
                eprintln!("kladde-debug: seed session {:?}", ed.save_session_now());
                let app = ed.app.clone();
                glib::idle_add_local_once(move || app.quit());
            }
            if dev_env("KLADDE_DEBUG_PRINT_TABS").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || {
                    for d in ed2.docs_in_tab_order() {
                        let view = ed2.page_for(&d).and_then(|p| ed2.view_of_page(&p)).unwrap_or(9);
                        eprintln!("kladde-debug: tab {:?} readonly={} editable={} view={view} clone={}", d.text(), d.user_readonly.get(), d.can_edit(), d.clone_attached());
                    }
                    eprintln!(
                        "kladde-debug: views second={} vertical={} position={} active_pane={}",
                        ed2.pane_boxes[1].get_visible(),
                        ed2.views_paned.orientation() == gtk::Orientation::Vertical,
                        ed2.settings.borrow().split_position,
                        ed2.active_pane.get()
                    );
                    ed2.closing.set(true);
                    ed2.app.quit();
                });
            }
            // round 15: start a command right away / print the keys of saved commands
            if let Ok(cmd) = dev_env("KLADDE_DEBUG_RUN") {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || runui::run(&ed2, &cmd, "debug"));
            }
            if dev_env("KLADDE_DEBUG_PRINT_ACCELS").is_ok() {
                let ed2 = ed.clone();
                glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
                    for i in 0..3 {
                        eprintln!("kladde-debug: accel run-saved({i})={:?}", ed2.app.accels_for_action(&format!("win.run-saved({i})")));
                    }
                    eprintln!("kladde-debug: accel app.quit={:?}", ed2.app.accels_for_action("app.quit"));
                    ed2.closing.set(true);
                    ed2.app.quit();
                });
            }
            // round 27 (tools/check-rescue27.sh): typing without a pause into an
            // unsaved tab – one character every 250 ms – until the process is killed
            // round 28 (tools/check-rescue28.sh): an unsaved document of <MB> MB,
            // typed into for 30 s (one character every 200 ms); then the bytes the
            // process wrote in that time are printed and Kladde++ ends
            if let Ok(mb) = dev_env("KLADDE_DEBUG_BIG_MB") {
                let mb: usize = mb.parse().unwrap_or(50);
                // (round 30: how long it types – the timing of copies and session needs two cycles)
                let secs: u32 = dev_env("KLADDE_DEBUG_BIG_SECS").ok().and_then(|x| x.parse().ok()).unwrap_or(30);
                let line = "Kladde++ rescue test line with some text in it, \"quoted\", ä\n";
                let d = ed.new_document();
                d.buffer.set_text(&line.repeat(mb * 1_000_000 / line.len()));
                d.buffer.set_modified(true);
                let wchar = || std::fs::read_to_string("/proc/self/io").ok().and_then(|s| s.lines().find(|l| l.starts_with("wchar")).and_then(|l| l.split_whitespace().nth(1)).and_then(|k| k.parse::<u64>().ok())).unwrap_or(0);
                let (wd, ed2) = (Rc::downgrade(&d), ed.clone());
                glib::timeout_add_local_once(std::time::Duration::from_secs(4), move || {
                    let w0 = wchar();
                    let r0 = rescue::written_bytes();
                    let n = std::rc::Rc::new(std::cell::Cell::new(0u32));
                    let n2 = n.clone();
                    glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
                        let Some(d) = wd.upgrade() else { return glib::ControlFlow::Break };
                        n2.set(n2.get() + 1);
                        d.buffer.begin_user_action();
                        d.buffer.insert(&mut d.buffer.end_iter(), "y");
                        d.buffer.end_user_action();
                        if n2.get() >= secs * 5 { glib::ControlFlow::Break } else { glib::ControlFlow::Continue }
                    });
                    glib::timeout_add_local_once(std::time::Duration::from_secs(secs as u64 + 1), move || {
                        eprintln!("kladde-debug: big {mb} MB typed {} written {} MB, emergency copies {} MB", n.get(), (wchar() - w0) / 1_000_000, (rescue::written_bytes() - r0) / 1_000_000);
                        ed2.closing.set(true);
                        ed2.app.quit();
                    });
                });
            }
            if let Ok(prefix) = dev_env("KLADDE_DEBUG_TYPE_LOOP") {
                let d = ed.new_document();
                d.buffer.set_text(&prefix);
                d.buffer.set_modified(true);
                let wd = Rc::downgrade(&d);
                let n = std::cell::Cell::new(0u32);
                glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
                    let Some(d) = wd.upgrade() else { return glib::ControlFlow::Break };
                    n.set(n.get() + 1);
                    d.buffer.begin_user_action();
                    d.buffer.insert(&mut d.buffer.end_iter(), "x");
                    d.buffer.end_user_action();
                    eprintln!("kladde-debug: typed {}", n.get());
                    glib::ControlFlow::Continue
                });
            }
            // round 27: a hard crash after 8 s, as inside a C library
            if let Ok(how) = dev_env("KLADDE_DEBUG_CRASH") {
                glib::timeout_add_local_once(std::time::Duration::from_secs(8), move || {
                    eprintln!("kladde-debug: crash {how}");
                    // SAFETY: deliberately not – a developer check of the emergency backup
                    unsafe {
                        match how.as_str() {
                            "abort" => libc::abort(),
                            "bus" => {
                                // (Rust's own handler lets the first one through)
                                libc::raise(libc::SIGBUS);
                                libc::raise(libc::SIGBUS);
                            }
                            _ => std::ptr::write_volatile(std::ptr::null_mut::<u8>(), 1),
                        }
                    }
                });
            }
            if dev_env("KLADDE_DEBUG_PANIC").is_ok() {
                glib::timeout_add_local_once(std::time::Duration::from_millis(1500), || panic!("kladde-debug: test panic"));
            }
        }
    }
    ed
}

thread_local! {
    /// checks still running: the picture (and the end of the picture mode) waits
    static SHOT_HOLD: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// Checks (picture mode): hold the picture until they are done (at most 140 s),
/// so a slow run is never cut off by the frame count (round 18, 0k).
pub fn hold_screenshot(on: bool) {
    SHOT_HOLD.with(|h| h.set(on.then(std::time::Instant::now)));
}

fn shot_held() -> bool {
    SHOT_HOLD.with(|h| h.get().is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(140)))
}

/// Draws ~120 frames, then saves the window as PNG and quits.
fn schedule_screenshot(ed: &Rc<Editor>, path: PathBuf) {
    let target_frames: u32 = dev_env("KLADDE_SCREENSHOT_FRAMES")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(120);
    // when the compositor sends no frames (hidden or locked screen): try after
    // about 5 s, and take the picture anyway on the second try
    let fallback_secs: u64 = 5;
    let frames = Rc::new(std::cell::Cell::new(0u32));
    let done = Rc::new(std::cell::Cell::new(false));
    let ed2 = ed.clone();
    let p2 = path.clone();
    let d2 = done.clone();
    let frames_seen = frames.clone();
    ed.window.add_tick_callback(move |_, _| {
        if capture_target(&ed2.window).is_none() {
            ed2.window.queue_draw();
            return glib::ControlFlow::Continue;
        }
        frames.set(frames.get() + 1);
        ed2.window.queue_draw();
        // developer check of the preferences: open them, then pop up the colour scheme list
        if dev_env("KLADDE_SCREENSHOT_PREFS").is_ok() {
            if frames.get() == 10 {
                let _ = gtk::prelude::WidgetExt::activate_action(&ed2.window, "win.preferences", None);
            }
            if frames.get() == 50 {
                // print the dropdown's sections (what the section headers are built from)
                if let Some(model) = find_scheme_row(&ed2.window).and_then(|r| r.model()) {
                    let n = model.n_items();
                    let mut pos = 0;
                    while pos < n {
                        let (start, end) = gtk::prelude::SectionModelExt::section(
                            model.dynamic_cast_ref::<gtk::SectionModel>().expect("section model"),
                            pos,
                        );
                        let name = |i: u32| {
                            model.item(i).and_downcast::<gtk::StringObject>().map(|s| s.string().to_string()).unwrap_or_default()
                        };
                        eprintln!("kladde: section {start}..{end}: {} entries, first \"{}\", last \"{}\"", end - start, name(start), name(end - 1));
                        pos = end;
                    }
                }
            }
            if frames.get() == 60 {
                match find_scheme_row(&ed2.window) {
                    Some(row) => adw::prelude::ActionRowExt::activate(&row),
                    None => eprintln!("kladde: scheme row not found"),
                }
            }
            if frames.get() == 70 && open_popover(&ed2.window).is_none() {
                eprintln!("kladde: scheme list did not open, trying again");
                if let Some(row) = find_scheme_row(&ed2.window) {
                    row.grab_focus();
                    adw::prelude::ActionRowExt::activate(&row);
                }
            }
            if frames.get() == 64 {
                scroll_popover(&ed2.window, false);
            }
            if frames.get() == 66 {
                capture_popover(&ed2.window, &p2, "popup-top");
            }
            if frames.get() == 68 {
                scroll_popover(&ed2.window, true);
            }
            if frames.get() == 74 {
                capture_popover(&ed2.window, &p2, "popup-end");
            }
        }
        // the picture is taken only from a window that is really shown and drawn;
        // a one-colour (blank) picture is thrown away and tried again a few frames later
        if shot_held() {
            // the checks are not done: the frame count starts again afterwards
            frames.set(frames.get().min(target_frames.saturating_sub(5)));
        }
        if frames.get() >= target_frames && !d2.get() && (frames.get() - target_frames) % 5 == 0 {
            let last_try = frames.get() >= target_frames + 300;
            if capture(&ed2, &p2, last_try) {
                d2.set(true);
                return glib::ControlFlow::Break;
            }
        }
        glib::ControlFlow::Continue
    });
    // fallback when the compositor stops sending frames to a hidden window:
    // keep trying for a while, then save whatever there is
    let ed3 = ed.clone();
    let tries = Rc::new(std::cell::Cell::new(0u32));
    let last_frames = std::cell::Cell::new(0u32);
    glib::timeout_add_local(std::time::Duration::from_secs(fallback_secs), move || {
        if done.get() {
            return glib::ControlFlow::Break;
        }
        // checks still running: no picture yet (the frame count is held then)
        if shot_held() {
            tries.set(0);
            return glib::ControlFlow::Continue;
        }
        // frames still arrive: the normal path takes the picture
        if frames_seen.get() != last_frames.replace(frames_seen.get()) {
            tries.set(0);
            return glib::ControlFlow::Continue;
        }
        tries.set(tries.get() + 1);
        if capture(&ed3, &path, tries.get() >= 2) {
            done.set(true);
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

fn capture_target(win: &adw::ApplicationWindow) -> Option<gtk::Widget> {
    // the window's child includes dialogs shown inside the window; fall back to the content
    [win.first_child(), win.content()]
        .into_iter()
        .flatten()
        .find(|w| w.is_mapped() && w.width() > 0 && w.height() > 0)
}

/// Renders the window content; `None` while nothing has been drawn yet.
fn render_window(win: &adw::ApplicationWindow) -> Option<gdk::Texture> {
    let target = capture_target(win)?;
    let (w, h) = (target.width(), target.height());
    // round 21: on a HiDPI screen the picture has the screen's pixels (scale 2: twice as big)
    let sf = win.scale_factor().max(1) as f32;
    let snapshot = gtk::Snapshot::new();
    snapshot.scale(sf, sf);
    let dark = adw::StyleManager::default().is_dark();
    let bg = if dark { gdk::RGBA::new(0.14, 0.14, 0.14, 1.0) } else { gdk::RGBA::new(0.98, 0.98, 0.98, 1.0) };
    snapshot.append_color(&bg, &gtk::graphene::Rect::new(0.0, 0.0, w as f32, h as f32));
    gtk::WidgetPaintable::new(Some(&target)).snapshot(&snapshot, w as f64, h as f64);
    // issue #85: the open agent menu (its own surface) at its place in the window
    if dev_env("KLADDE_SCREENSHOT_AGENTS").is_ok() {
        if let Some(pop) = crate::agentui::screenshot_popover() {
            match popover_offset(win, &target, &pop) {
                Some((x, y)) => {
                    snapshot.save();
                    snapshot.translate(&gtk::graphene::Point::new(x as f32, y as f32));
                    gtk::WidgetPaintable::new(Some(&pop)).snapshot(&snapshot, pop.width() as f64, pop.height() as f64);
                    snapshot.restore();
                    eprintln!("kladde: agent menu drawn at {x:.0},{y:.0} ({}x{})", pop.width(), pop.height());
                }
                None => eprintln!("kladde: agent menu position unknown"),
            }
        } else {
            eprintln!("kladde: agent menu not open");
        }
    }
    let node = snapshot.to_node()?;
    let renderer = win.renderer()?;
    Some(renderer.render_texture(&node, Some(&gtk::graphene::Rect::new(0.0, 0.0, w as f32 * sf, h as f32 * sf))))
}

/// The project file of the picture (issue #85): a small command line tool.
const AGENTS_DEMO_MAIN: &str = r#"//! weather-cli – today's forecast for a city, from a local cache or the network.

use std::collections::HashMap;
use std::time::Duration;

mod cache;
mod forecast;

use forecast::{Forecast, Units};

/// How long a cached forecast stays valid.
const MAX_AGE: Duration = Duration::from_secs(30 * 60);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let city = args.first().map(String::as_str).unwrap_or("Berlin");
    let units = if args.iter().any(|a| a == "--imperial") { Units::Imperial } else { Units::Metric };

    let mut cache = cache::open().unwrap_or_default();
    let forecast = match cache.get(city, MAX_AGE) {
        Some(f) => f,
        None => {
            let f = forecast::fetch(city, units).expect("no forecast");
            cache.put(city, &f);
            f
        }
    };
    print_table(city, &forecast);
}

fn print_table(city: &str, f: &Forecast) {
    let mut by_hour: HashMap<u8, f32> = HashMap::new();
    for (hour, temp) in &f.hours {
        by_hour.insert(*hour, *temp);
    }
    println!("{city}: {} – {:.0}°", f.summary, f.now);
    for hour in (6..=22).step_by(4) {
        if let Some(t) = by_hour.get(&hour) {
            println!("  {hour:>2}:00  {t:>5.1}°");
        }
    }
}
"#;

/// Issue #85 (debug builds, `KLADDE_SCREENSHOT_AGENTS`, only inside
/// tools/isolated.sh): the scene of the picture – the classic menu bar (this run
/// only: settings are never saved in the picture mode), a project with a Git
/// folder in the run's own home (the title shows "~/Projects/…"), agents as small
/// scripts in the run's folder that do nothing (they are never started), the own
/// command, and the agent menu opened once the file is shown.
fn agents_picture_scene(ed: &Rc<Editor>) {
    // write-path(own): demo files of the picture mode in the isolated check folder (debug builds)
    // write-check(debug): demo files of the picture mode in the isolated check folder (KLADDE_ISOLATED)
    let Some(base) = std::env::var_os("KLADDE_ISOLATED").map(PathBuf::from) else {
        eprintln!("kladde: the agent picture is made only inside tools/isolated.sh");
        return;
    };
    let agents = base.join("agents");
    let _ = std::fs::create_dir_all(&agents);
    for name in ["claude", "codex", "opencode", "qwen", "codewhale"] {
        let p = agents.join(name);
        let _ = std::fs::write(&p, "#!/bin/sh\nexit 0\n");
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755));
    }
    std::env::set_var("KLADDE_TEST_AGENT_DIRS", &agents);
    let project = glib::home_dir().join("Projects").join("weather-cli");
    let _ = std::fs::create_dir_all(project.join(".git"));
    let _ = std::fs::create_dir_all(project.join("src"));
    let _ = std::fs::write(project.join("Cargo.toml"), "[package]\nname = \"weather-cli\"\nversion = \"0.2.0\"\nedition = \"2021\"\n");
    let main_rs = project.join("src").join("main.rs");
    let _ = std::fs::write(&main_rs, AGENTS_DEMO_MAIN);
    {
        let mut s = ed.settings.borrow_mut();
        s.classic_menubar = true;
        s.agent_command = "aider --file $(FULL_CURRENT_PATH)".into();
        s.agent_command_name = String::new();
    }
    crate::menubar::refresh(ed);
    hold_screenshot(true);
    let w = Rc::downgrade(ed);
    ed.open_file(gio::File::for_path(&main_rs), move |r| {
        let (Some(ed), Ok(d)) = (w.upgrade(), r) else { return };
        ed.select_doc(&d);
        let it = d.iter_at(21, 9);
        d.buffer.place_cursor(&it);
        crate::agentui::refresh(&ed);
        let w2 = Rc::downgrade(&ed);
        glib::timeout_add_local_once(std::time::Duration::from_millis(600), move || {
            let Some(_ed) = w2.upgrade() else { return };
            crate::agentui::popup_menu_for_picture();
            glib::timeout_add_local_once(std::time::Duration::from_millis(800), || hold_screenshot(false));
        });
    });
}


/// Where a popover's widget is inside `target` (window coordinates): its popup
/// surface's place in the window surface, plus where the widget sits in its
/// surface, minus where the window's content sits in the window surface.
fn popover_offset(win: &adw::ApplicationWindow, target: &gtk::Widget, pop: &gtk::Popover) -> Option<(f64, f64)> {
    let popup = pop.surface()?.downcast::<gdk::Popup>().ok()?;
    let (sx, sy) = (popup.position_x() as f64, popup.position_y() as f64);
    let (px, py) = pop.surface_transform();
    let (wx, wy) = win.surface_transform();
    let t = target.compute_point(win, &gtk::graphene::Point::new(0.0, 0.0))?;
    Some((sx + px - wx - t.x() as f64, sy + py - wy - t.y() as f64))
}

/// True when (almost) every pixel has the same colour.
fn is_blank(texture: &gdk::Texture) -> bool {
    let (w, h) = (texture.width() as usize, texture.height() as usize);
    if w == 0 || h == 0 {
        return true;
    }
    let stride = w * 4;
    let mut data = vec![0u8; stride * h];
    texture.download(&mut data, stride);
    let first = &data[0..4];
    let mut different = 0usize;
    for y in (0..h).step_by(4) {
        for x in (0..w).step_by(4) {
            let i = y * stride + x * 4;
            if &data[i..i + 4] != first {
                different += 1;
                if different > 50 {
                    return false;
                }
            }
        }
    }
    true
}

/// Saves the window picture and quits. Returns false (and keeps running) when
/// nothing was drawn yet, unless `force` is set.
fn capture(ed: &Rc<Editor>, path: &std::path::Path, force: bool) -> bool {
    // write-check(cli): the picture asked for with --screenshot
    let texture = render_window(&ed.window);
    let usable = texture.as_ref().is_some_and(|t| !is_blank(t));
    if !usable && !force {
        return false;
    }
    match texture {
        Some(texture) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            match texture.save_to_png(path) {
                Ok(()) => println!("Screenshot gespeichert: {}", path.display()),
                Err(e) => eprintln!("kladde: could not save screenshot: {e}"),
            }
            if !usable {
                eprintln!("kladde: warning – the window was still blank");
            }
        }
        None => eprintln!("kladde: nothing to capture"),
    }
    ed.closing.set(true);
    ed.app.quit();
    true
}

fn find_widget(root: &gtk::Widget, pred: &dyn Fn(&gtk::Widget) -> bool) -> Option<gtk::Widget> {
    if pred(root) {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(c) = child {
        if let Some(found) = find_widget(&c, pred) {
            return Some(found);
        }
        child = c.next_sibling();
    }
    None
}

fn find_scheme_row(win: &adw::ApplicationWindow) -> Option<adw::ComboRow> {
    find_widget(win.upcast_ref(), &|w| {
        w.downcast_ref::<adw::ComboRow>().map(|r| r.title().starts_with("Farbschema")).unwrap_or(false)
    })
    .and_downcast::<adw::ComboRow>()
}

/// Saves the open colour scheme list (a popover) next to the screenshot as `*-popup.png`.
fn open_popover(win: &adw::ApplicationWindow) -> Option<gtk::Popover> {
    let row = find_scheme_row(win)?;
    find_widget(row.upcast_ref(), &|w| w.is::<gtk::Popover>() && w.is_visible()).and_downcast::<gtk::Popover>()
}

fn scroll_popover(win: &adw::ApplicationWindow, to_end: bool) {
    let Some(pop) = open_popover(win) else { return };
    if to_end {
        if let Some(lv) = find_widget(pop.upcast_ref(), &|w| w.is::<gtk::ListView>()).and_downcast::<gtk::ListView>() {
            let n = lv.model().map(|m| m.n_items()).unwrap_or(0);
            if n > 0 {
                lv.scroll_to(n - 1, gtk::ListScrollFlags::NONE, None);
                return;
            }
        }
    }
    if let Some(sw) = find_widget(pop.upcast_ref(), &|w| w.is::<gtk::ScrolledWindow>()).and_downcast::<gtk::ScrolledWindow>() {
        let adj = sw.vadjustment();
        adj.set_value(if to_end { adj.upper() } else { adj.lower() });
    }
}

fn capture_popover(win: &adw::ApplicationWindow, path: &std::path::Path, suffix: &str) {
    let Some(row) = find_scheme_row(win) else { return };
    let Some(pop) = find_widget(row.upcast_ref(), &|w| w.is::<gtk::Popover>() && w.is_visible())
        .and_downcast::<gtk::Popover>()
    else {
        eprintln!("kladde: scheme list is not open");
        return;
    };
    // list the section headers that are currently shown
    let mut heads = Vec::new();
    collect_labels(pop.upcast_ref(), &mut heads);
    eprintln!("kladde: {suffix}: {}", heads.join(" | "));
    let (w, h) = (pop.width().max(1), pop.height().max(1));
    let snapshot = gtk::Snapshot::new();
    gtk::WidgetPaintable::new(Some(&pop)).snapshot(&snapshot, w as f64, h as f64);
    if let (Some(node), Some(renderer)) = (snapshot.to_node(), pop.renderer()) {
        let tex = renderer.render_texture(&node, Some(&gtk::graphene::Rect::new(0.0, 0.0, w as f32, h as f32)));
        let out = path.with_file_name(format!(
            "{}-{suffix}.png",
            path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
        ));
        let _ = tex.save_to_png(&out);
    }
}

fn collect_labels(w: &gtk::Widget, out: &mut Vec<String>) {
    if let Some(l) = w.downcast_ref::<gtk::Label>() {
        if l.has_css_class("heading") && l.is_visible() && l.is_mapped() {
            out.push(l.label().to_string());
        }
    }
    let mut c = w.first_child();
    while let Some(ch) = c {
        collect_labels(&ch, out);
        c = ch.next_sibling();
    }
}
