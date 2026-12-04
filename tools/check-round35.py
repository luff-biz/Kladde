#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Korrekturrunde N (audit of Paket I): the corrected facts and texts stay correct.
Run from app/.

  1  the READMEs say what the other Linux editors' release pages show (with the date),
     nothing about them being "asleep"
  2  no blanket "no Notepad++ code / clean room" sentence in the documents or in any
     catalogue; the exact provenance (NotepadNext clean room, stylers.model.xml) in the
     READMEs, THIRD-PARTY.md, CONTRIBUTING.md and the About dialog of every language
  4  the colour scheme section of the About dialog is GPL-3.0-only
  6  only existing ways to report (GitHub private reporting, issues); the release
     checklist reminds to switch private reporting on
  8  Russian: the missing tabs "отсутствуют"; the fold fields are start/end, no commands
  9  counting texts use ngettext (crate::trn!); no "1 words" style text in English"""
import glob
import re
import sys

problems = []


def need(ok, what):
    print(("  ok   " if ok else "  FAIL ") + what)
    if not ok:
        problems.append(what)


def read(p):
    return open(p, encoding="utf-8").read()


def flat(t):
    return " ".join(t.split())


readme, readme_de = flat(read("README.md")), flat(read("README.de.md"))
need(not re.search(r"slowed down or stopped|asleep|dormant", readme) and not re.search(r"eingeschlafen", readme_de), "1: no 'asleep/dormant' claim")
need("As of 4 December 2026" in readme and "Stand: 4. Dezember 2026" in readme_de and "2.1.0" in readme and "0.15" in readme and "2.1.0" in readme_de, "1: the facts with their date (Notepadqq 2.1.0, NotepadNext 0.15)")

OLD = [r"clean-room implementation", r"contains no Notepad\+\+ code", r"no Notepad\+\+ source code", r"Clean-Room-Umsetzung", r"enthält keinen Code von Notepad\+\+", r"No Notepad\+\+ source code was read"]
docs = {p: flat(read(p)) for p in ["README.md", "README.de.md", "THIRD-PARTY.md", "CONTRIBUTING.md"]}
bad = [f"{p}: {o}" for p, t in docs.items() for o in OLD if re.search(o, t)]
need(not bad, f"2: no blanket provenance sentence in the documents {bad}")
need(all("NotepadNext" in t and "stylers.model.xml" in t for t in docs.values()), "2: the exact provenance in README, README.de, THIRD-PARTY, CONTRIBUTING")
about_id = re.search(r'"(Kladde\+\+ ist ein unabhängiger Nachbau[^"]*)"', read("src/dialogs.rs"))
need(about_id is not None and "NotepadNext" in about_id.group(1) and "stylers.model.xml" in about_id.group(1), "2: the About dialog names the exact provenance")
langs = [l.strip() for l in open("po/LINGUAS", encoding="utf-8") if l.strip() and not l.startswith("#")]
badpo = []
for l in langs:
    po = read(f"po/{l}.po")
    if "enthält keinen Code von Notepad++" in po:
        badpo.append(f"{l}: old msgid")
    if about_id:
        m = re.search(r'\nmsgid "' + re.escape(about_id.group(1)) + r'"\nmsgstr "([^\n]*)"', po)
        if not m or "NotepadNext" not in m.group(1) or "stylers.model.xml" not in m.group(1):
            badpo.append(f"{l}: About text")
need(not badpo, f"2: every catalogue has the exact About text {badpo}")
d = read("src/dialogs.rs")
sec = d[d.find('crate::i18n::t("Farbschemata")'):][:300]
need("gtk::License::Gpl30Only" in sec, "4: the colour scheme section is GPL-3.0-only")
coc, sec_md, contrib = flat(read("CODE_OF_CONDUCT.md")), flat(read("SECURITY.md")), flat(read("CONTRIBUTING.md"))
need("contact options of https://github.com/luff-biz" not in coc and "security/advisories/new" in coc and "/issues" in coc, "6: Code of Conduct: GitHub private reporting or issues")
need("only ways to reach the maintainers" in sec_md and "Private vulnerability reporting" in sec_md, "6: SECURITY.md names no other contact and the switch")
need("Private vulnerability reporting" in contrib and "Release checklist" in contrib, "6: the release checklist")
ru = read("po/ru.po")
m = re.search(r'msgid " \(\{untitled\} Tab ohne Datei fehlt\)"\nmsgid_plural [^\n]*\n((?:msgstr\[\d\] [^\n]*\n?)+)', ru)
need(m is not None and "отсутству" in m.group(1) and "нет вкладок" not in m.group(1), "8: Russian 'missing tabs' says 'отсутствуют'")
imper = re.compile(r"открыть|закрыть|ouvrir|fermer|abrir|cerrar|apri\b|chiudi|fechar|openen|sluiten")
badfold = []
for l in ["ru", "fr", "es", "it", "pt", "pt_BR", "nl"]:
    po = read(f"po/{l}.po")
    for mid in ["Code 1 – öffnen", "Code 1 – schließen", "Code 2 – öffnen", "Code 2 – schließen"]:
        mm = re.search(r'\nmsgid "' + re.escape(mid) + r'"\nmsgstr "([^"]*)"', po)
        if not mm or imper.search(mm.group(1)):
            badfold.append(f"{l}: {mm.group(1) if mm else '?'}")
need(not badfold, f"8: fold fields as start/end {badfold}")
n_trn = sum(len(re.findall(r"crate::trn!\(", read(p))) for p in glob.glob("src/*.rs"))
need(n_trn >= 40, f"9: counting texts use crate::trn! ({n_trn} places)")
en = read("po/en.po")
ones = re.findall(r'msgstr(?:\[0\])? "[^"\n]*\b1 (?:words|files|matches|lines|entries|tabs|bytes|characters)\b', en)
need(not ones, f"9: no '1 words' style text in English {ones[:3]}")
print(f"check-round35: {len(problems)} problems")
sys.exit(1 if problems else 0)
