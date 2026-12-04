#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Round 21: desktop file and AppStream metainfo are valid; the desktop action
# "New Document" (kladde --new) is known to the program; --help in German and
# English. Runs on the host from app/ (needs appstreamcli, desktop-file-validate).
set -u
ok=0; all=0
t() { all=$((all + 1)); if [ "$2" = yes ]; then ok=$((ok + 1)); echo "  ok   $1"; else echo "  FAIL $1"; fi; }
out=$(appstreamcli validate --strict --no-net data/app.kladde.Kladde.metainfo.xml 2>&1)
t "appstreamcli validate --strict: $(echo "$out" | tail -1)" "$(echo "$out" | grep -q "erfolgreich\|succeeded\|passed" && echo yes || echo no)"
t "desktop-file-validate" "$(desktop-file-validate data/app.kladde.Kladde.desktop > /dev/null 2>&1 && echo yes || echo no)"
t "the screenshots of the metainfo exist" "$([ -s data/screenshots/kladde-light.png ] && [ -s data/screenshots/kladde-dark.png ] && echo yes || echo no)"
t "no placeholder web addresses (Paket I: all on the GitHub project)" "$(! grep -q "example.org" data/app.kladde.Kladde.metainfo.xml && grep -q "<url type=\"homepage\">https://github.com/luff-biz/Kladde</url>" data/app.kladde.Kladde.metainfo.xml && echo yes || echo no)"
t "metainfo and desktop file are generated from tools/gen_appdata.py" "$(python3 tools/gen_appdata.py --check > /dev/null 2>&1 && echo yes || echo no)"
t "the desktop action runs kladde --new" "$(grep -q "^Exec=kladde --new" data/app.kladde.Kladde.desktop && echo yes || echo no)"
de=$(KLADDE_LANG=de target/debug/kladde-gtk --help 2>&1)
en=$(KLADDE_LANG=en target/debug/kladde-gtk --help 2>&1)
t "--help (German) names --new" "$(echo "$de" | grep -q "^  --new  *einen neuen leeren Tab" && echo yes || echo no)"
t "--help (English) names --new" "$(echo "$en" | grep -q "^  --new  *open a new empty tab" && echo yes || echo no)"
echo "check-desktop21: $ok/$all"
[ "$ok" -eq "$all" ]
