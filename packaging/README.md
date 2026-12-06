# Packages besides the Flatpak

All of them build **offline** from the two tarballs of a release – the source
(`kladde-X.Y.Z.tar.gz`) and the vendored crates (`kladde-X.Y.Z-vendor.tar.xz`) – and use
the GNOME libraries of the system (GTK 4, libadwaita ≥ 1.8, GtkSourceView 5, libspelling).
`tools/make-release.sh` makes every artifact of a version in one folder; the release steps
are in [CONTRIBUTING.md](../CONTRIBUTING.md#release-checklist-maintainers).

| Folder | What | Checked by |
|---|---|---|
| `install.sh` | the one list of installed files (binaries, desktop file, metainfo, icon, translations, licences) | all packages; `tools/check-paths41.sh` |
| `rpm/kladde.spec` | RPM for Fedora 43+; brings the COPR repository file (`kladde-copr.repo`, the same file `dnf copr enable lufi77/kladde` writes) as a template – written only where there is none, removed only when unchanged (issue #46) | `tools/check-packages41.sh` (Fedora 43 and 45: rebuilt without network, rpmlint, install, upgrade, removal) |
| `../.copr/Makefile` | COPR "make srpm" from the tagged state (with the vendored crates) | – |
| `aur/PKGBUILD`, `aur/.SRCINFO` | Arch Linux; `make-release.sh` writes the release's checksums | `tools/check-packages41.sh aur` (makepkg in an Arch container) |
| `appimage/build-appimage.sh` | AppImage with linuxdeploy (+ GTK plugin) and appimagetool, update information `gh-releases-zsync\|luff-biz\|Kladde\|latest\|Kladde-*x86_64.AppImage.zsync` | `tools/check-paths41.sh <AppImage>` (Wayland and X11 in the isolated session) |
| `containers/Containerfile.fedora` | the Fedora build environment of the RPM (podman) | – |
| `containers/Containerfile.appimage` | issue #49: the AppImage's build environment – Debian 13 (glibc 2.41) with GTK 4.20, libadwaita 1.8 and wayland 1.24 built from their release tarballs; the AppImage needs glibc 2.39 | `tools/check-appimage46.sh <AppImage> --start debian:trixie --start ubuntu:24.04` |

Measured on 6 December 2026 (version 0.3.0, built on Debian 13): the AppImage is
45 185 528 bytes, its `.zsync` 154 675 bytes. Before, on 5 December 2026 (version
0.2.0, built on Fedora 43): the AppImage was
52 701 688 bytes (50.3 MiB), its `.zsync` 180 365 bytes; the RPM 5.6 MB, the SRPM 14.4 MB;
the source tarball 3.4 MB, the tarball of vendored crates 10.8 MB.

The packages use the program's own folders like any GNOME application: settings and
session in `~/.config/kladde`, data in `~/.local/share/kladde`, the translations next to
the program (`<prefix>/share/locale`). `kladde --paths` shows them.
