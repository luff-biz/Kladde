# SPDX-License-Identifier: GPL-3.0-or-later
# Kladde++ – RPM for Fedora 43 and later (issue #41). Builds offline from the
# release tarball and the tarball of vendored crates (COPR builds without
# network); the GNOME libraries come from the system.
#
# Build (see CONTRIBUTING.md): tools/make-release.sh makes both tarballs and
# the SRPM; COPR: .copr/Makefile ("make srpm").

# a newer build of the same version (tests of `dnf upgrade`): --define "kladde_release 2"
%{!?kladde_release: %global kladde_release 1}

# the dnf repository of the COPR project – the RPM brings its update source
%global copr_repo _copr:copr.fedorainfracloud.org:lufi77:kladde.repo

Name:           kladde
Version:        0.4.1
Release:        %{kladde_release}%{?dist}
Summary:        Native GNOME text and code editor inspired by Notepad++

# Kladde++ itself: GPL-3.0-or-later; the crates built into the program (see
# THIRD-PARTY-LICENSES.md, 193 crates):
License:        GPL-3.0-or-later AND (MIT OR Apache-2.0) AND MIT AND (Unlicense OR MIT) AND (Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT) AND Unicode-3.0 AND Zlib AND Apache-2.0 AND BSD-3-Clause AND Apache-2.0 WITH LLVM-exception AND (Zlib OR Apache-2.0 OR MIT)
URL:            https://github.com/luff-biz/Kladde
Source0:        %{url}/releases/download/v%{version}/kladde-%{version}.tar.gz
Source1:        %{url}/releases/download/v%{version}/kladde-%{version}-vendor.tar.xz

# (the architectures of the COPR project)
ExclusiveArch:  x86_64 aarch64

BuildRequires:  cargo-rpm-macros >= 24
BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  gcc
BuildRequires:  pkgconfig(gtk4) >= 4.14
BuildRequires:  pkgconfig(libadwaita-1) >= 1.8
BuildRequires:  pkgconfig(gtksourceview-5) >= 5.12
BuildRequires:  gettext
BuildRequires:  desktop-file-utils
BuildRequires:  appstream

Requires:       libadwaita%{?_isa} >= 1.8
Requires:       gtk4%{?_isa} >= 4.14
Requires:       gtksourceview5%{?_isa} >= 5.12
# spell checking: loaded when the program runs (dlopen)
Requires:       libspelling-1.so.2()(64bit)
Requires:       hicolor-icon-theme

%description
Kladde++ is a native GNOME text and code editor inspired by Notepad++: tabs,
syntax highlighting for more than 150 languages, search and replace (also in
files), line tools, macros, a hex view, a comparison of documents and an MCP
interface for AI assistants that is off by default.

The package brings the update source of the project's Fedora package
repository with it, so a package installed from a download gets later
updates through the system's software updates (GNOME Software too).

%prep
%autosetup -n kladde-%{version} -a 1
# the vendored crates instead of crates.io (the build has no network)
mkdir -p .cargo
cat > .cargo/config.toml << 'EOF'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
EOF

%build
export RUSTFLAGS="%{build_rustflags}"
cargo build --release --locked --offline

%install
sh packaging/install.sh --destdir %{buildroot} --prefix %{_prefix} --bindir target/release --licensedir none
# issue #46: the repository file is NOT a file of the package – a file of the
# same name that `dnf copr enable` wrote before belongs to the person and
# stays when the package goes. The package brings a template; %%posttrans
# copies it only where there is none and notes its checksum, %%preun removes
# only that copy, and only unchanged.
install -Dpm644 packaging/rpm/kladde-copr.repo %{buildroot}%{_datadir}/kladde/kladde-copr.repo
install -dm755 %{buildroot}%{_sharedstatedir}/kladde
touch %{buildroot}%{_sharedstatedir}/kladde/copr-repo.sha256
%find_lang kladde

%check
desktop-file-validate %{buildroot}%{_datadir}/applications/app.kladde.Kladde.desktop
appstreamcli validate --no-net --explain %{buildroot}%{_metainfodir}/app.kladde.Kladde.metainfo.xml
%{buildroot}%{_bindir}/kladde-gtk --version | grep -qx "kladde %{version}"
# the installed program finds its translations next to it
KLADDE_LANG=fr %{buildroot}%{_bindir}/kladde-gtk --paths | grep -q "^translations: %{buildroot}%{_datadir}/locale/fr/LC_MESSAGES/kladde.mo$"

%posttrans
# (after the whole transaction: an update from 0.2.0-1, which still owned the
# file, has removed it by now – or kept a changed one as .rpmsave)
repo='%{_sysconfdir}/yum.repos.d/%{copr_repo}'
note='%{_sharedstatedir}/kladde/copr-repo.sha256'
if [ ! -e "$repo" ] && [ -f "$repo.rpmsave" ]; then
    mv "$repo.rpmsave" "$repo" || :
elif [ ! -e "$repo" ]; then
    cp -p '%{_datadir}/kladde/kladde-copr.repo' "$repo" && sha256sum < "$repo" > "$note" || :
fi

%preun
# removed for good (not an update): the copy of %%posttrans goes when nobody
# changed it; a file of `dnf copr enable` or a changed one stays
repo='%{_sysconfdir}/yum.repos.d/%{copr_repo}'
note='%{_sharedstatedir}/kladde/copr-repo.sha256'
if [ "$1" -eq 0 ] && [ -s "$note" ] && [ -f "$repo" ] && [ "$(sha256sum < "$repo")" = "$(cat "$note")" ]; then
    rm -f "$repo" || :
fi

%files -f kladde.lang
%license LICENSE COPYING THIRD-PARTY.md THIRD-PARTY-LICENSES.md
%license data/npp-themes/SOURCES.md
%doc README.md CHANGELOG.md
%{_bindir}/kladde
%{_bindir}/kladde-gtk
%{_datadir}/applications/app.kladde.Kladde.desktop
%{_metainfodir}/app.kladde.Kladde.metainfo.xml
%{_datadir}/icons/hicolor/scalable/apps/app.kladde.Kladde.svg
%dir %{_datadir}/kladde
%{_datadir}/kladde/kladde-copr.repo
%dir %{_sharedstatedir}/kladde
%ghost %{_sharedstatedir}/kladde/copr-repo.sha256

# (generated from CHANGELOG.md: tools/rpm-changelog.py packaging/rpm/kladde.spec --write)
%changelog
* Sun Dec 13 2026 Steffen Luff <3155294+steffenluff@users.noreply.github.com> - 0.4.1-1
- Release 0.4.1 (see CHANGELOG.md in the documentation)

* Mon Dec 07 2026 Steffen Luff <3155294+steffenluff@users.noreply.github.com> - 0.4.0-1
- Release 0.4.0 (see CHANGELOG.md in the documentation)

* Mon Dec 07 2026 Steffen Luff <3155294+steffenluff@users.noreply.github.com> - 0.3.2-1
- Release 0.3.2 (see CHANGELOG.md in the documentation)

* Mon Dec 07 2026 Steffen Luff <3155294+steffenluff@users.noreply.github.com> - 0.3.1-1
- Release 0.3.1 (see CHANGELOG.md in the documentation)

* Sat Dec 05 2026 Steffen Luff <3155294+steffenluff@users.noreply.github.com> - 0.3.0-1
- Release 0.3.0 (see CHANGELOG.md in the documentation)

* Fri Dec 04 2026 Steffen Luff <3155294+steffenluff@users.noreply.github.com> - 0.2.0-1
- Release 0.2.0 (see CHANGELOG.md in the documentation)

* Fri Dec 04 2026 Steffen Luff <3155294+steffenluff@users.noreply.github.com> - 0.1.0-1
- Release 0.1.0 (see CHANGELOG.md in the documentation)
