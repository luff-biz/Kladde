#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Korrekturrunde N (11): choosing the language in the preferences works – a run
# chooses French in the preferences dialog (ROUND35 langpref), the next start of
# Kladde++ (same settings folder) speaks French (its --help). Run INSIDE
# tools/isolated.sh from app/ (the settings folder is the run's own).
GUI=target/debug/kladde-gtk
unset KLADDE_LANG LANGUAGE
export LANG=de_DE.UTF-8
before=$($GUI --help 2>&1 | head -3)
KLADDE_SCREENSHOT_ROUND35=langpref KLADDE_SCREENSHOT_FRAMES=200 timeout --foreground -k5 120 $GUI --screenshot "$TMPDIR/lang35.png" 2>&1 | grep -a "kladde-r35"
after=$($GUI --help 2>&1 | head -3)
echo "before: $(echo "$before" | head -1)"
echo "after:  $(echo "$after" | head -1)"
if [ "$before" != "$after" ] && echo "$after" | grep -qi "utilisation\|usage :\|fichier"; then
    echo "kladde-r35: 11-next-start-speaks-the-chosen-language PASS"
else
    echo "kladde-r35: 11-next-start-speaks-the-chosen-language FAIL"
fi
