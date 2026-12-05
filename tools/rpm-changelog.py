#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Issue #46: the %changelog of packaging/rpm/kladde.spec, generated from
CHANGELOG.md – one entry per released version ("## X.Y.Z – YYYY-MM-DD"),
newest first; a version that is not released yet (a test build) gets an entry
of its own on top, and so does a release number other than 1 – rpmlint's
incoherent-version-in-changelog never comes up.

    tools/rpm-changelog.py SPEC [--version V] [--release R] [--epoch SECONDS]
                                [--write | --check]

Prints the spec with the new %changelog (--write: writes it back; --check: exit
code 1 when SPEC's %changelog differs). V defaults to the spec's Version, R to 1,
the date of an unreleased entry to --epoch (default: SOURCE_DATE_EPOCH or now)."""
import datetime, os, re, sys

PACKAGER = "Steffen Luff <3155294+steffenluff@users.noreply.github.com>"


def day(d):
    # (rpm wants the English names, whatever the locale is)
    names = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]
    months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
    return f"{names[d.weekday()]} {months[d.month - 1]} {d.day:02d} {d.year}"


def releases(changelog):
    out = []
    for m in re.finditer(r"^## (\d+\.\d+\.\d+) – (\d{4})-(\d{2})-(\d{2})", changelog, re.M):
        out.append((m.group(1), datetime.date(int(m.group(2)), int(m.group(3)), int(m.group(4)))))
    return out


def vkey(v):
    return tuple(int(x) for x in v.split("."))


def entries(changelog, version, release, epoch):
    rel = releases(changelog)
    lines = []
    known = {v for v, _ in rel}
    when = datetime.datetime.fromtimestamp(epoch, datetime.timezone.utc).date()
    if release != "1":
        d = dict(rel).get(version, when)
        lines += [f"* {day(max(d, when))} {PACKAGER} - {version}-{release}", f"- Rebuild of {version}", ""]
    if version not in known:
        lines += [f"* {day(when)} {PACKAGER} - {version}-1", f"- Build of {version} before its release (CHANGELOG.md, \"Unreleased\")", ""]
    for v, d in sorted(rel, key=lambda x: vkey(x[0]), reverse=True):
        if vkey(v) > vkey(version):
            continue
        lines += [f"* {day(d)} {PACKAGER} - {v}-1", f"- Release {v} (see CHANGELOG.md in the documentation)", ""]
    return "\n".join(lines).rstrip("\n") + "\n"


def main():
    a = sys.argv[1:]
    if not a or a[0].startswith("-"):
        print(__doc__, file=sys.stderr)
        return 2
    spec_path = a.pop(0)
    opts = {"--version": None, "--release": "1", "--epoch": None}
    mode = None
    while a:
        k = a.pop(0)
        if k in ("--write", "--check"):
            mode = k
        elif k in opts and a:
            opts[k] = a.pop(0)
        else:
            print(f"rpm-changelog: unknown option {k}", file=sys.stderr)
            return 2
    spec = open(spec_path, encoding="utf-8").read()
    version = opts["--version"] or re.search(r"^Version:\s*(\S+)", spec, re.M).group(1)
    epoch = int(opts["--epoch"] or os.environ.get("SOURCE_DATE_EPOCH") or datetime.datetime.now().timestamp())
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    changelog = open(os.path.join(root, "CHANGELOG.md"), encoding="utf-8").read()
    i = spec.index("\n%changelog\n") + len("\n%changelog\n")
    new = spec[:i] + entries(changelog, version, opts["--release"], epoch)
    if mode == "--check":
        if new != spec:
            print(f"rpm-changelog: the %changelog of {spec_path} is not the one of CHANGELOG.md (run tools/rpm-changelog.py {spec_path} --write)")
            return 1
        print(f"rpm-changelog: {spec_path} matches CHANGELOG.md")
        return 0
    if mode == "--write":
        open(spec_path, "w", encoding="utf-8").write(new)
        return 0
    sys.stdout.write(new)
    return 0


if __name__ == "__main__":
    sys.exit(main())
