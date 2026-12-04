#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 21: the translations are complete. Runs from app/ (host or sandbox):
#  * every translatable text of the source is in po/kladde.pot, po/en.po and po/de.po,
#    translated, not fuzzy, with the same placeholders and mnemonics;
#  * msgfmt accepts both catalogs and finds nothing untranslated or fuzzy.
set -u
ok=0
python3 tools/i18n_extract.py --check || ok=1
for l in en de; do
    out=$(msgfmt --check --statistics -o /dev/null "po/$l.po" 2>&1)
    if [ $? -ne 0 ]; then
        echo "  FAIL msgfmt po/$l.po"
        echo "$out"
        ok=1
    elif echo "$out" | grep -q "unübersetzt\|untranslated\|ungenau\|fuzzy"; then
        echo "  FAIL po/$l.po has untranslated or fuzzy entries: $out"
        ok=1
    else
        echo "  ok   msgfmt po/$l.po: $(echo "$out" | tail -1)"
    fi
done
[ $ok -eq 0 ] && echo "check-po: PASS" || echo "check-po: FAIL"
exit $ok
