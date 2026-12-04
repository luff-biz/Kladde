# Third-party parts and licences

Kladde++ itself is licensed under the **GNU General Public License, version 3 or later**
(GPL-3.0-or-later, see [LICENSE](LICENSE)). This file lists everything in or around
Kladde++ that comes from somebody else, with its licence and its authors.

**Kladde++ is not connected with Notepad++.** The program code was written independently
(clean room with respect to its model NotepadNext: that code was not read); it contains no
Notepad++ program code. The default colours (from PowerEditor/src/stylers.model.xml) and
some colour schemes are converted from Notepad++ and nppThemes – their licences are listed
below.
"Notepad++" is a trademark of its owner and is used here only descriptively.

## 1. Bundled colour themes (`data/npp-themes/`)

85 GtkSourceView style schemes converted by `src/npp_convert.rs` from Notepad++ theme XML
files. Only colours and font styles (bold, italic, underline) are taken; each converted
file keeps the theme's own notes (author, licence; an MIT text whole) in its header. The
exact commits, original file names, authors and licences of every theme are listed in
[`data/npp-themes/SOURCES.md`](data/npp-themes/SOURCES.md).

- 10 themes from <https://github.com/notepad-plus-plus/notepad-plus-plus> (folder
  `PowerEditor/installer/themes`, commit `373b4e9aa038f2167270e5fb3edec0b568f770c9`). The
  repository is licensed under the GNU GPL version 3. Seven of these themes carry an MIT
  licence of their own (Bespin; Black board, Choco, Mono Industrial, Monokai, Plastic Code
  Wrap, Twilight), three name no licence of their own (Hello Kitty, Obsidian, vim Dark Blue)
  and fall under the repository's GPL-3.0.
- 75 themes from <https://github.com/notepad-plus-plus/nppThemes> (folder `themes/`, commit
  `925cdd35712fc1e0083caafcf53f3f85266ddb56`). The collection is licensed under the GNU GPL
  version 3; 70 themes say in their notes that they are MIT-licensed in their source
  repository, the others are GPL-3.0 (stated in the file or through the collection).

Both GPL-3.0 (version 3 only, as the Notepad++ `LICENSE` file says) and MIT are compatible
with distributing Kladde++ as a whole under GPL-3.0: the combined work is distributed under
version 3.

### MIT licence of the MIT-licensed themes

Copyright holders, as named in the themes: © 2008 Fabio Zendhi Nagao
(<http://zend.lojcomm.com.br/>) – Black board, Choco, Mono Industrial, Monokai, Plastic Code
Wrap, Twilight; © 2009 Oren Farhi, Orizen Designs (<https://www.orizens.com>) – Bespin;
Andrzej Piontek – 65 themes of nppThemes; shythulu – 4 themes (Darkberry); CASK
(github.com/caskexe) – 1 theme. The column "author" of `SOURCES.md` names the holder of
every single theme.

```
Permission is hereby granted, free of charge, to any person obtaining a copy of this
software and associated documentation files (the "Software"), to deal in the Software
without restriction, including without limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons
to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED,
INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE
FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

### Themes that are not bundled

Twelve themes of the two sources are **not** shipped, because their licence is not
compatible with GPL-3.0 or cannot be determined (a person may still import them with
"Import Notepad++ Theme…"):

| theme | reason |
|---|---|
| DansLeRuSH-Dark | CC BY-NC-SA 3.0 (non-commercial) besides an MIT text |
| DarkModeDefault | "License: GPL2" without "or later" |
| Zenburn | "License: GPL2" without "or later" |
| Deep Black, Ruby Blue, Vibrant Ink | "GNU Free License" – unclear which; the GFDL is not GPL-compatible |
| HotFudgeSundae, MossyLawn, Navajo, Solarized, Solarized-light, khaki | CC BY 3.0 |

## 2. Kladde++'s own colour schemes (`data/styles/`)

`kladde-classic.xml` and `kladde-classic-dark.xml` were written for Kladde++. The light one
uses the colour values of the default style of Notepad++ (`stylers.model.xml` in the
Notepad++ repository, GNU GPL version 3). The dark one is an own palette of Kladde++
(since Korrekturrunde N): a dark blue-grey background with text colours that reach a
contrast of at least 4.5:1 (WCAG AA). It uses no colour of the Notepad++ dark mode theme
(DarkModeDefault.xml, GPL-2-only, "based on Zenburn"), which earlier versions of this
scheme had taken over; `tools/check-scheme35.py` checks both.

## 3. Rust crates (compiled into the program)

The crates are fetched by cargo from crates.io at the versions in `Cargo.lock` and used
unchanged. All licences below are compatible with GPL-3.0. Generated from `Cargo.lock` and
each crate's `Cargo.toml`.

Linux build: 177 crates (crates only built for other targets – Windows, Redox, wasm – are not part of the program and not listed). The full licence texts are in [THIRD-PARTY-LICENSES.md](THIRD-PARTY-LICENSES.md) (installed with the Flatpak in /app/share/licenses/app.kladde.Kladde/).

<!-- crates:begin -->
| licence | crates | names |
|---|---|---|
| MIT OR Apache-2.0 | 108 | allocator-api2 0.2.22, arc-swap 1.9.5, bitflags 2.13.2, block-buffer 0.10.4, bstr 1.14.0, cfg-expr 0.20.11, cfg-if 1.0.5, cpufeatures 0.2.17, crc32fast 1.5.6, crossbeam-deque 0.8.8, crossbeam-epoch 0.9.21, crossbeam-utils 0.8.23, crypto-common 0.1.7, digest 0.10.7, field-offset 0.3.6, futures-channel 0.3.34, futures-core 0.3.34, futures-executor 0.3.34, futures-io 0.3.34, futures-macro 0.3.34, futures-task 0.3.34, futures-util 0.3.34, getrandom 0.4.3, gix 0.91.0, gix-actor 0.45.0, gix-chunk 0.10.2, gix-command 0.12.2, gix-commitgraph 0.43.0, gix-config 0.63.0, gix-config-value 0.21.2, gix-date 0.19.0, gix-diff 0.71.0, gix-discover 0.58.0, gix-error 0.5.3, gix-fs 1.0.0, gix-glob 0.30.0, gix-hash 0.29.0, gix-hashtable 0.19.0, gix-lock 27.0.0, gix-macros 0.2.2, gix-object 0.67.0, gix-odb 0.88.0, gix-pack 0.78.0, gix-packetline 0.24.2, gix-parallel 0.50.2, gix-path 0.14.2, gix-protocol 0.69.0, gix-quote 0.10.2, gix-ref 0.70.0, gix-refspec 0.48.0, gix-revision 0.53.0, gix-revwalk 0.39.0, gix-sec 0.17.0, gix-shallow 0.16.0, gix-tempfile 27.0.0, gix-trace 0.3.2, gix-transport 0.63.0, gix-traverse 0.65.0, gix-url 0.41.0, gix-utils 0.5.3, gix-validate 0.13.2, gix-zlib 0.4.1, hashbrown 0.16.1, hashbrown 0.17.2, heck 0.5.0, itoa 1.0.19, libc 0.2.191, lock_api 0.4.14, lock_api 0.5.0, log 0.4.35, md-5 0.10.6, memmap2 0.9.12, once_cell 1.21.4, parking_lot 0.12.5, parking_lot 0.13.0, parking_lot_core 0.10.0, parking_lot_core 0.9.12, percent-encoding 2.3.2, pkg-config 0.3.34, proc-macro-crate 3.5.0, proc-macro2 1.0.107, quote 1.0.47, regex 1.13.2, regex-automata 0.4.19, regex-syntax 0.8.12, rustc_version 0.4.1, rustversion 1.0.23, scopeguard 1.2.0, semver 1.0.28, serde 1.0.229, serde_core 1.0.229, serde_derive 1.0.229, serde_json 1.0.154, serde_spanned 1.1.3, sha1 0.10.7, sha1dc 0.1.5, sha2 0.10.9, simdutf8 0.1.5, smallvec 1.16.6, syn 3.0.10, system-deps 7.0.8, system-deps 9.0.1, tempfile 3.27.0, toml 1.2.3+spec-1.1.0, toml_datetime 1.1.3+spec-1.1.0, toml_edit 0.25.21+spec-1.1.0, toml_parser 1.1.7+spec-1.1.0, typenum 1.20.1 |
| MIT | 35 | cairo-rs 0.22.11, cairo-sys-rs 0.22.9, clru 0.6.3, faster-hex 2.1.0, gdk-pixbuf 0.22.11, gdk-pixbuf-sys 0.22.9, gdk4 0.11.5, gdk4-sys 0.11.5, generic-array 0.14.7, gio 0.22.11, gio-sys 0.22.11, glib 0.22.11, glib-macros 0.22.11, glib-sys 0.22.11, gobject-sys 0.22.9, graphene-rs 0.22.8, graphene-sys 0.22.9, gsk4 0.11.5, gsk4-sys 0.11.5, gtk4 0.11.5, gtk4-macros 0.11.5, gtk4-sys 0.11.5, libadwaita 0.9.2, libadwaita-sys 0.9.2, memoffset 0.9.1, nonempty 0.12.0, pango 0.22.9, pango-sys 0.22.11, prodash 31.0.1, slab 0.4.12, sourceview5 0.11.3, sourceview5-sys 0.11.3, version-compare 0.2.1, winnow 1.0.5, zmij 1.0.23 |
| Apache-2.0 OR MIT | 12 | async-channel 2.5.0, autocfg 1.5.1, chardetng 0.1.17, concurrent-queue 2.5.0, equivalent 1.0.3, event-listener 5.4.2, event-listener-strategy 0.5.4, fastrand 2.5.0, indexmap 2.14.2, multiversion_no_op 1.0.0, parking 2.2.1, pin-project-lite 0.2.18 |
| Unlicense OR MIT | 6 | aho-corasick 1.1.5, globset 0.4.22, ignore 0.4.35, jiff 1.1.0, jiff-core 1.1.0, memchr 2.8.3 |
| MIT/Apache-2.0 | 3 | bitflags 1.3.2, core_detect 1.0.0, version_check 0.9.5 |
| (MIT OR Apache-2.0) AND Unicode-3.0 | 2 | unicode-ident 1.0.27, unicode-normalization 0.1.26 |
| Apache-2.0 | 2 | similar 2.7.0, unicode-bom 2.0.3 |
| Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | 2 | linux-raw-sys 0.12.1, rustix 1.1.6 |
| Unlicense/MIT | 2 | same-file 1.0.6, walkdir 2.5.1 |
| Zlib | 2 | foldhash 0.2.0, zlib-rs 0.6.9 |
| (Apache-2.0 OR MIT) AND BSD-3-Clause | 1 | encoding_rs 0.8.44 |
| Apache-2.0 WITH LLVM-exception | 1 | target-lexicon 0.13.5 |
| Zlib OR Apache-2.0 OR MIT | 1 | tinyvec 1.13.3 |
<!-- crates:end -->

## 4. Libraries of the Flatpak

| library | licence | source |
|---|---|---|
| GTK 4 | LGPL-2.1-or-later | GNOME runtime `org.gnome.Platform//50` |
| libadwaita | LGPL-2.1-or-later | GNOME runtime |
| GtkSourceView 5 (including its language definitions) | LGPL-2.1-or-later | GNOME runtime |
| GLib, Pango, Cairo, GdkPixbuf | LGPL-2.1-or-later (Cairo: LGPL-2.1 or MPL-1.1) | GNOME runtime |
| libspelling 0.4.10 | LGPL-2.1-or-later | built by the manifest from <https://download.gnome.org/sources/libspelling/0.4/> (SHA-256 pinned) |
| enchant, hunspell dictionaries | LGPL-2.1-or-later / various | GNOME runtime (dictionaries as installed) |

The libraries are linked dynamically; they are not part of this repository.

## 5. Other files

- `data/app.kladde.Kladde.svg` (icon): made for Kladde++ (a paper sheet with a blue band and
  code lines); GPL-3.0-or-later. It does not use or imitate the Notepad++ logo.
- `data/api/*.xml` (API lists for autocompletion): made for Kladde++ in the format of
  Notepad++ API files; GPL-3.0-or-later.
- `data/testdata/`: test files made for Kladde++.
- `CODE_OF_CONDUCT.md`: the Contributor Covenant 2.0 (CC BY 4.0,
  <https://www.contributor-covenant.org>).
- Translations (`po/`): made for Kladde++ (first by machine); GPL-3.0-or-later.
