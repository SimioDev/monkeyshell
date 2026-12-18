# Third-party components

## Ubuntu Sans

- Files: `assets/fonts/UbuntuSans-Regular.ttf`, `UbuntuSans-Medium.ttf`, `UbuntuSans-SemiBold.ttf`, embedded in the binary by `monkeyshell_ui` and used for the UI text of dialogs and menus.
- Copyright 2011, 2022, 2023 Canonical Ltd.
- Licence: Ubuntu Font Licence 1.0, full text in `assets/fonts/UbuntuFontLicence-1.0.txt`. The licence is also recorded in the name table of each font file.
- Source: https://github.com/canonical/Ubuntu-Sans-fonts (`fonts/ttf/`). The files are the upstream static instances, unmodified (no subsetting or renaming), which is why the font name is kept as published.
- The licence allows embedding and redistribution with the notice and licence text; it does not apply to MonkeyShell's own code, which stays MIT OR Apache-2.0.

## alacritty_terminal

Vendored in `monkeyshell_vt/src/vendored/` under Apache-2.0; see `monkeyshell_vt/vendor/LICENSE` and `NOTICE`.
