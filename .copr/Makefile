# SPDX-License-Identifier: GPL-3.0-or-later
# COPR (lufi77/kladde, issue #41): "make srpm" – COPR runs
#   make -f .copr/Makefile srpm outdir=<dir> spec=<spec>
# in the checked-out (tagged) state. The SRPM carries the release tarball AND the
# tarball of vendored crates: the RPM build in COPR has no network.
outdir ?= $(CURDIR)

srpm:
	dnf -y install git cargo rpm-build tar xz gzip findutils sed python3
	git config --global --add safe.directory "$(CURDIR)"
	sh tools/make-release.sh --ref HEAD --only srpm --out "$(outdir)"
