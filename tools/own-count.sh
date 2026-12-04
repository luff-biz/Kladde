#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Prints how many editors of THIS isolated run (same KLADDE_ISOLATED) still run –
# not the person's own Kladde, not editors of parallel checks.
n=0
for p in $(pgrep -x kladde-gtk); do
    if tr '\0' '\n' < "/proc/$p/environ" 2>/dev/null | grep -qx "KLADDE_ISOLATED=${KLADDE_ISOLATED:-none}"; then
        n=$((n + 1))
    fi
done
echo "$n"
