#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Collects the translatable texts of Kladde++ (round 21) into po/kladde.pot and
po/POTFILES and merges them into po/en.po and po/de.po (new entries empty in
en.po, msgstr = msgid in de.po; entries no longer in the source are dropped).

Translatable: crate::i18n::t("…"), crate::tr!("…", …), crate::trn!(n, "…", "…", …)
(Korrekturrunde N: a text with a count – msgid, msgid_plural, msgstr[0..n] by the
plural rule of the language) (also with the template
on the next line), menu entries ("Label", "win.…"), the rows of the action
table ACTIONS, and the German texts of the tables listed in TABLES (their
labels are translated where they are shown). Run from app/: tools/i18n_extract.py"""
import os, re, sys, collections

STR = r'"((?:[^"\\]|\\.)*)"'
SKIP = re.compile(r"^(checks\d.*|audit\d.*|i18n|launcher|mcp_bridge|runner)\.rs$")
# (file, start regex, which strings) – tables whose texts are shown through t()
TABLES = [
    ("shortcuts.rs", r"^pub const ACTIONS", "actions"),
    ("help.rs", r"^pub const TOPICS", "all"),
    ("menubar.rs", r"^pub const TOP", "first"),
    ("tabmenu.rs", r"^pub const COLOURS", "first"),
    ("dialogs.rs", r"^const MODE_LABELS", "all"),
    ("dialogs.rs", r"^const MODE_HINTS", "all"),
    ("loglimit.rs", r"^pub const ALARM", "all"),
    ("runner.rs", r"^pub const PERMISSION_WHY", "all"),
    ("runner.rs", r"^pub const PERMISSION_RESTART", "all"),
    ("stylecfg.rs", r"^pub const GLOBAL", "second"),
    ("printing.rs", r"^pub const VARIABLES", "second"),
    ("udl.rs", r"^pub const STYLES", "fourth"),
    ("cmdline.rs", r"^pub const HELP", "all"),
]

def unescape(s):
    out, i = [], 0
    while i < len(s):
        c = s[i]
        if c == "\\" and i + 1 < len(s):
            n = s[i + 1]
            if n == "n": out.append("\n"); i += 2; continue
            if n == "t": out.append("\t"); i += 2; continue
            if n == "r": out.append("\r"); i += 2; continue
            if n == '"': out.append('"'); i += 2; continue
            if n == "\\": out.append("\\"); i += 2; continue
            if n == "0": out.append("\0"); i += 2; continue
            if n == "u":
                m = re.match(r"\\u\{([0-9a-fA-F]+)\}", s[i:])
                if m: out.append(chr(int(m.group(1), 16))); i += len(m.group(0)); continue
            if n == "\n":
                i += 2
                while i < len(s) and s[i] in " \t\n": i += 1
                continue
        out.append(c); i += 1
    return "".join(out)

def po_escape(s):
    return s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\t", "\\t").replace("\r", "\\r")

def code_lines(path):
    """The lines before a #[cfg(test)] module."""
    lines = open(path, encoding="utf-8").read().split("\n")
    out = []
    for i, l in enumerate(lines):
        # round 23: only a test MODULE ends the code (a single #[cfg(test)] item does not)
        if l.strip().startswith("#[cfg(test)]"):
            nxt = next((x.strip() for x in lines[i + 1:] if x.strip()), "")
            if re.match(r"(pub(\(crate\))? )?mod ", nxt):
                break
        out.append(l)
    return out

# singular msgid → plural msgid (the texts of crate::trn!)
PLURALS = {}


def collect():
    found = collections.OrderedDict()  # msgid -> [refs]
    def add(msg, ref):
        if msg and not msg.isspace():
            found.setdefault(msg, []).append(ref)
    files = sorted(f for f in os.listdir("src") if f.endswith(".rs"))
    used = []
    for f in files:
        path = "src/" + f
        lines = code_lines(path)
        text = "\n".join(lines)
        n0 = len(found)
        if not SKIP.match(f):
            for m in re.finditer(r"i18n::t\(\s*" + STR, text):
                add(unescape(m.group(1)), f"{path}:{text[:m.start()].count(chr(10)) + 1}")
            for m in re.finditer(r"crate::tr!\(\s*" + STR, text):
                add(unescape(m.group(1)), f"{path}:{text[:m.start()].count(chr(10)) + 1}")
            for m in re.finditer(r"crate::trn!\(\s*[^\"]*?,\s*" + STR + r"\s*,\s*" + STR, text):
                one, many = unescape(m.group(1)), unescape(m.group(2))
                add(one, f"{path}:{text[:m.start()].count(chr(10)) + 1}")
                PLURALS[one] = many
            # submenu titles of the menus (sub("…", …), sub_of("…", …) – translated where they are shown)
            for m in re.finditer(r"\bsub(?:_of)?\(\s*" + STR, text):
                add(unescape(m.group(1)), f"{path}:{text[:m.start()].count(chr(10)) + 1}")
            for m in re.finditer(r"\(\s*" + STR + r"\s*,\s*\"(?:win|app)\.", text):
                add(unescape(m.group(1)), f"{path}:{text[:m.start()].count(chr(10)) + 1}")
        for tf, start, how in TABLES:
            if tf != f:
                continue
            i = next((k for k, l in enumerate(lines) if re.match(start, l.strip())), None)
            if i is None:
                print("table not found:", tf, start, file=sys.stderr)
                continue
            block = []
            for l in lines[i:]:
                block.append(l)
                if l.rstrip().endswith("];") or l.rstrip().endswith('";'):
                    break
            body = "\n".join(block)
            if how == "actions":
                for m in re.finditer(r'\(\s*"[a-z0-9-]+"\s*,\s*' + STR + r'\s*,\s*' + STR + r'\s*\)', body):
                    add(unescape(m.group(1)), f"{path}:{i+1}"); add(unescape(m.group(2)), f"{path}:{i+1}")
            elif how == "first":
                for m in re.finditer(r'\(\s*' + STR, body):
                    add(unescape(m.group(1)), f"{path}:{i+1}")
            elif how == "fourth":
                for m in re.finditer(r'\(\s*"[^"]*"\s*,\s*"[^"]*"\s*,\s*"[^"]*"\s*,\s*' + STR, body):
                    add(unescape(m.group(1)), f"{path}:{i+1}")
            elif how == "second":
                for m in re.finditer(r'\(\s*"[^"]*"\s*,\s*' + STR, body):
                    add(unescape(m.group(1)), f"{path}:{i+1}")
            else:
                for m in re.finditer(STR, body):
                    s = unescape(m.group(1))
                    if re.search(r"[A-Za-zÄÖÜäöü]{3}", s) and not re.match(r"^[a-z0-9-]+$", s):
                        add(s, f"{path}:{i+1}")
        if len(found) > n0:
            used.append(path)
    return found, used

# Paket I: the languages (po/LINGUAS) and their plural rules (like the GNOME teams)
def langs():
    return [l.strip() for l in open("po/LINGUAS", encoding="utf-8") if l.strip() and not l.startswith("#")]

PLURAL = {
    "fr": "nplurals=2; plural=(n > 1);",
    "pt_BR": "nplurals=2; plural=(n > 1);",
    "pl": "nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);",
    "cs": "nplurals=3; plural=(n==1) ? 0 : (n>=2 && n<=4) ? 1 : 2;",
    "ru": "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);",
    "uk": "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);",
    "ja": "nplurals=1; plural=0;",
    "zh_CN": "nplurals=1; plural=0;",
    "zh_TW": "nplurals=1; plural=0;",
    "ar": "nplurals=6; plural=(n==0 ? 0 : n==1 ? 1 : n==2 ? 2 : n%100>=3 && n%100<=10 ? 3 : n%100>=11 ? 4 : 5);",
    "ko": "nplurals=1; plural=0;",
    "tr": "nplurals=1; plural=0;",
}

# the first translation was made by machine (de: the source itself, en: by hand with the source)
MACHINE = lambda lang: lang not in ("", "de", "en")

def header(lang):
    plural = PLURAL.get(lang, "nplurals=2; plural=(n != 1);")
    translator = "Machine translation (Kladde++ contributors), corrections welcome" if MACHINE(lang) else "Kladde++"
    note = ""
    if lang == "tlh":
        note = "# Klingon (tlhIngan Hol, Latin transcription): a non-canonical fan translation for fun.\n"
    elif MACHINE(lang):
        note = "# Machine translation, not yet reviewed by native speakers – corrections welcome (TRANSLATING.md).\n"
    return (note + 'msgid ""\nmsgstr ""\n"Project-Id-Version: kladde\\n"\n"PO-Revision-Date: 2026-12-03 12:00+0100\\n"\n"Last-Translator: %s\\n"\n"Language-Team: Kladde++\\n"\n"Language: %s\\n"\n"MIME-Version: 1.0\\n"\n"Content-Type: text/plain; charset=UTF-8\\n"\n"Content-Transfer-Encoding: 8bit\\n"\n' % (translator, lang)) + ('"Plural-Forms: %s\\n"\n' % plural if lang else "")

def nplurals(lang):
    return int(re.search(r"nplurals=(\d+)", PLURAL.get(lang, "nplurals=2;")).group(1))


def read_po(path, forms=False):
    """msgid → (msgstr, fuzzy); of a plural entry the first form – with forms=True
    msgid → (list of the forms, fuzzy) for the plural entries."""
    m = {}
    if not os.path.exists(path):
        return m
    text = open(path, encoding="utf-8").read()
    for block in text.split("\n\n"):
        cur, idp, stp, fuzzy, plural = None, [], [], False, {}
        for l in block.split("\n"):
            s = l.strip()
            if s.startswith("#,") and "fuzzy" in s: fuzzy = True
            elif s.startswith("msgid_plural "): cur = []
            elif s.startswith("msgid "): cur = idp; idp.append(s[6:])
            elif s.startswith("msgstr["):
                k = int(s[7:s.index("]")])
                plural[k] = [s[s.index("]") + 2:]]
                cur = plural[k]
            elif s.startswith("msgstr "): cur = stp; stp.append(s[7:])
            elif s.startswith('"') and cur is not None: cur.append(s)
        if idp:
            q = lambda parts: unescape("".join(p[1:-1] for p in parts))
            mid = q(idp)
            if not mid:
                continue
            if plural:
                fl = [q(plural[k]) for k in sorted(plural)]
                m[mid] = (fl if forms else fl[0], fuzzy)
            elif not forms:
                m[mid] = (q(stp), fuzzy)
    return m

def read_po_ids(path):
    ids = []
    for block in open(path, encoding="utf-8").read().split("\n\n"):
        parts, cur = [], False
        for l in block.split("\n"):
            s = l.strip()
            if s.startswith("msgid "): parts = [s[6:]]; cur = True
            elif s.startswith("msgstr"): cur = False
            elif s.startswith('"') and cur: parts.append(s)
        if parts:
            k = unescape("".join(p[1:-1] for p in parts))
            if k: ids.append(k)
    return ids

def entry(msgid, msgstr, refs, fuzzy=False, lang=""):
    out = []
    for r in sorted(set(refs))[:4]:
        out.append("#: " + r.replace(" ", "_"))
    if re.search(r"\{[^{}]*\}", msgid.replace("{{", "").replace("}}", "")):
        out.append("#, rust-format" + (", fuzzy" if fuzzy else ""))
    elif fuzzy:
        out.append("#, fuzzy")
    out.append('msgid "%s"' % po_escape(msgid))
    if msgid in PLURALS:
        out.append('msgid_plural "%s"' % po_escape(PLURALS[msgid]))
        forms = msgstr if isinstance(msgstr, list) else []
        n = nplurals(lang) if lang else 2
        for k in range(n):
            out.append('msgstr[%d] "%s"' % (k, po_escape(forms[k] if k < len(forms) else "")))
        return "\n".join(out)
    out.append('msgstr "%s"' % po_escape(msgstr))
    return "\n".join(out)

def has_mnemonic(s):
    # (a letter of any script before and after the underscore: "É_craser", "Файл_ы")
    return bool(re.search(r"(?:^|[\s(])_[^\s_]|[^\W\d_]_[^\W\d_]", s))

def check(found):
    """Problems of the catalogs (the test of round 21)."""
    probs = []
    cats = [(l, read_po(f"po/{l}.po")) for l in langs()]
    en = dict(cats)["en"]
    ph = lambda s: sorted(re.findall(r"\{[^{}]*\}", s.replace("{{", "").replace("}}", "")))
    pcats = {l: read_po(f"po/{l}.po", forms=True) for l in langs()}
    for k in PLURALS:
        for lang in langs():
            fl, fz = pcats[lang].get(k, ([], False))
            want = [PLURALS[k]] if False else None
            if len(fl) != nplurals(lang) or not all(fl):
                probs.append(f"{lang}: plural forms missing ({len([f for f in fl if f])} of {nplurals(lang)}): {k[:60]!r}")
            elif fz:
                probs.append(f"{lang}: fuzzy: {k[:60]!r}")
            elif any(ph(f) != ph(k) for f in fl) or ph(PLURALS[k]) != ph(k):
                probs.append(f"{lang}: placeholders differ in a plural form: {k[:60]!r} → {fl}")
    for k in found:
        if k in PLURALS:
            continue
        for lang, cat in cats:
            st, fz = cat.get(k, ("", False))
            if not st:
                probs.append(f"{lang}: missing: {k[:80]!r}")
            elif fz:
                probs.append(f"{lang}: fuzzy: {k[:80]!r}")
            elif ph(st) != ph(k):
                probs.append(f"{lang}: placeholders differ: {k[:60]!r} → {st[:60]!r}")
            elif lang != "de" and has_mnemonic(k) != has_mnemonic(st):
                probs.append(f"{lang}: mnemonic underscore differs: {k!r} → {st!r}")
    for lang, cat in cats:
        for k in list(cat):
            if k not in found:
                probs.append(f"{lang}: obsolete entry: {k[:80]!r}")
        # the check for binary files looks for this word in the message
        bw = cat.get("Binärdatei", ("", False))[0]
        for k in found:
            if "(Binärdatei)" in k and bw and bw not in cat.get(k, ("", False))[0]:
                probs.append(f"{lang}: {k[:40]!r} must contain {bw!r}")
    return probs

if __name__ == "__main__":
    found, used = collect()
    if "--check" in sys.argv:
        probs = check(found)
        pot_ok = os.path.exists("po/kladde.pot") and set(read_po_ids("po/kladde.pot")) == set(found)
        if not pot_ok:
            probs.append("po/kladde.pot is not up to date (run tools/i18n_extract.py)")
        for p in probs:
            print("  " + p)
        print(f"check-po: {len(found)} texts, {len(probs)} problems")
        sys.exit(1 if probs else 0)
    with open("po/POTFILES", "w") as f:
        f.write("\n".join(used) + "\n")
    with open("po/kladde.pot", "w", encoding="utf-8") as f:
        f.write(header("") + "\n" + "\n\n".join(entry(k, "", v) for k, v in found.items()) + "\n")
    for lang in langs():
        old = read_po(f"po/{lang}.po")
        oldp = read_po(f"po/{lang}.po", forms=True)
        with open(f"po/{lang}.po", "w", encoding="utf-8") as f:
            parts = []
            for k, refs in found.items():
                if k in PLURALS:
                    fl, fz = oldp.get(k, ([], False))
                    if lang == "de":
                        fl, fz = [k, PLURALS[k]], False
                    parts.append(entry(k, fl, refs, fz, lang))
                    continue
                st, fz = old.get(k, ("", False))
                if lang == "de":
                    st, fz = k, False
                parts.append(entry(k, st, refs, fz, lang))
            f.write(header(lang) + "\n" + "\n\n".join(parts) + "\n")
    en = read_po("po/en.po")
    missing = [k for k in found if not en.get(k, ("", False))[0]]
    print(f"{len(found)} texts in {len(used)} files; en.po: {len(found) - len(missing)} translated, {len(missing)} missing")
