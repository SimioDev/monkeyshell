# Packaging

Two packages are derived from the release tarball or binary that `.github/workflows/release.yml` publishes: a `.deb` and an AUR binary package. Neither compiles anything.

## .deb

```sh
tools/build-deb.sh [BINARY] [OUTDIR]
```

Defaults: `target/release/monkeyshell` and the current directory. It needs `dpkg-deb`, `gzip`, `objdump` and coreutils, and writes `monkeyshell_<version>_amd64.deb` plus `.sha256`. The version comes from `monkeyshell/Cargo.toml` (override with `VERSION=v0.7.0`; `-rc1` becomes `~rc1`), the maintainer from `git log -1`, the dates from the last commit (`SOURCE_DATE_EPOCH` overrides).

Contents: `/usr/bin/monkeyshell`, the desktop entry (`assets/monkeyshell.desktop` verbatim, its `Exec=monkeyshell` resolves through `PATH`), icons under `/usr/share/icons/hicolor/<size>/apps/`, and `/usr/share/doc/monkeyshell/` with a DEP-5 `copyright`, `changelog.Debian.gz`, the Ubuntu Font Licence text, `THIRD_PARTY.md` and the alacritty_terminal notice. Ownership is root:root, modes 0755/0644.

Dependencies:

- `Depends: libc6 (>= X)` where X is the highest `GLIBC_*` symbol the binary uses (read with `objdump -T`, so it follows the build machine: a binary built on Ubuntu 24.04 gives 2.39, one built on a newer distribution gives more), `libgcc-s1` (from `ldd`), and `libwayland-client0`, `libxkbcommon0`, `libvulkan1`. The last three are not in `ldd`: winit and wgpu load them with `dlopen`, found with `strings` on the binary.
- `Recommends`: `mesa-vulkan-drivers`, `libegl1`, `libwayland-egl1`, `libxkbcommon-x11-0`, `libx11-6`, `libxcursor1`, `libxi6` (X11 fallback and the EGL renderer, also `dlopen`) and `fonts-jetbrains-mono | fonts-firacode`. The default font is a Nerd Font, which Debian does not package, so these only provide a fallback.

`postinst` runs `update-alternatives --install /usr/bin/x-terminal-emulator x-terminal-emulator /usr/bin/monkeyshell 15` and `prerm` removes it. 15 is below xterm (20) and gnome-terminal (40), so in automatic mode it only wins when nothing else is installed; it never changes a choice the user made.

CI: the `deb` job in `release.yml` runs after the `release` job, downloads the tarball the release just published, checks its `.sha256`, builds the `.deb` from the binary inside it and attaches `.deb` and `.sha256` to the same release. It is `continue-on-error: true`, so a failure there leaves the tarball release untouched; the `.deb` can then be built locally from the tarball and uploaded with `gh release upload`.

Before publishing a new package version:

1. `dpkg-deb --info` and `--contents` on the result; extract with `dpkg-deb -x` into a temporary directory and check paths and modes.
2. Run `lintian` if available (`apt install lintian`). Expected warnings: no man page, and the embedded licence of Rust crates.
3. Compare the `Depends` with `ldd` and with `strings -a monkeyshell | grep -E '^lib.*\.so'` after any dependency bump of winit, wgpu or xkbcommon.
4. Install in a VM or container (`apt install ./monkeyshell_*.deb`), start it and run `sudo apt remove monkeyshell`; check `update-alternatives --display x-terminal-emulator` before and after.

## AUR (`monkeyshell-bin`)

Files in `packaging/aur/`: `PKGBUILD`, `.SRCINFO` and `update.sh`. The PKGBUILD downloads the release tarball and installs the binary, desktop entry, icons and licences; it does not build. `provides` and `conflicts` are `monkeyshell`, so a future source package can replace it.

Status: ready, not published. Publishing needs an AUR account with an SSH key.

First publication:

```sh
git clone ssh://aur@aur.archlinux.org/monkeyshell-bin.git
cp packaging/aur/PKGBUILD packaging/aur/.SRCINFO monkeyshell-bin/
cd monkeyshell-bin && git add PKGBUILD .SRCINFO && git commit -m "Initial import" && git push
```

For each release:

```sh
packaging/aur/update.sh v0.7.0
git diff packaging/aur
```

`update.sh` downloads the published `.sha256`, checks that it names the expected tarball and rewrites `pkgver`, `pkgrel` and `sha256sums` in both files. Then copy them into the AUR checkout and push.

Before the first push, on an Arch machine: `makepkg --printsrcinfo | diff - .SRCINFO`, `makepkg -f`, `namcap PKGBUILD` and `namcap *.pkg.tar.zst`. None of this was run when the package was written (no Arch tooling on the development machine); the `.SRCINFO` was written by hand and the tarball layout was checked against the published v0.6.0 archive.
