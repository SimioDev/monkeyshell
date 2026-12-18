# UI redesign proposal: everything that is not the terminal grid

Date: 2026-12-18. Scope: tab bar, pane title bars, context menus, rename, search, command palette, close confirmation, Ask Claude, Changes, Agents, Preferences (10 pages), Plugins, notices. Phase 1 of the redesign (audit and proposal). No Rust or site code was changed. Everything in `docs/design/` is new.

## Summary

1. The UI is drawn by two unrelated systems. The tab bar, pane titles and context menu are quads plus glyphon text in the terminal's monospace cell grid (`draw_tab_bar.rs`, `draw_pane_titles.rs`, `draw_context_menu.rs`). Every dialog is egui with its bundled Ubuntu-Light and `Visuals::dark()` greys. Different fonts, different color math (`shade_rgb` vs `shade_color`), different spacing and radii: that mismatch, not any single widget, is why it reads as unfinished.
2. Hierarchy is missing: `override_text_color = Some(fg)` paints every label pure white, so titles, descriptions and hints are the same, and neutral widget fills are untinted greys (checkbox edge 1.27:1, input fill 1.19:1, menu vs terminal 1.16:1).
3. Overlays ignore the chrome: Search, Ask Claude and Rename sit 16 px from the top and cover the 29 px tab bar; Preferences has no anchor, moves between pages, grows wider per page and is cut off at 800x600 with no reachable Close.
4. Proposal: one token set derived from the active terminal theme (surfaces, three text levels, accent, status colors from the ANSI palette, AA enforced by a derivation algorithm), a 4 px grid, one UI font (Ubuntu Sans, three static weights), one 16 px stroke icon set drawn with painter paths, and fixed anchoring rules per overlay type.
5. Surfaces are redesigned with fixed measures: spotlight palette, inline tab rename, pane-anchored search pill, 400 px confirm dialog with a danger button, right-anchored Ask Claude panel with markdown rendering, grouped Preferences with settings search, workspace modals for Changes and Agents, in-app toasts.
6. Plan: 9 steps. Steps 0 to 6 are pure egui work and ship independently; step 7 (moving the chrome to the same renderer) is the one big risk and needs your decision. Mockups: `docs/design/mockups/*.png` (default, light and your black/red theme); current state: `docs/design/before/*.png`.

## 1. Method and evidence

- Captures taken with the UI harness (`docs/ui-testing.md`) against `target/release/monkeyshell` 0.5.1 (the About page prints 0.4.0, a stale string), headless GNOME session of 1600x1000 so the window really is 1280x800 (an earlier run with a 1280x800 monitor produced 1280x733 frames; recaptured). Sizes 1280x800 and 800x600. Ask Claude driven by a fake `claude` through `MONKEYSHELL_CLAUDE_BIN`, no tokens used. Files in `docs/design/before/` (44 PNG, palette-quantized, 1.2 MB total).
- Contrast numbers are WCAG ratios computed from sampled pixels or from token values. Pixel and size numbers come from the control-socket state (`tab_bar_height` 29.25, `pane_title_height` 22) and from the code.
- Could not capture: in-app toasts (they do not exist; notifications go through `notify-send` in `long_command.rs` and `main.rs`), the Preferences config-problem notice (only shown with a broken config, read from code), the Ask Claude panel at 800x600 with the long answer scrolled, plugin output panel (no plugin produces a panel in the sandbox; the plugin list and review state were captured), and anything under real compositor input (drag and drop of `.mcplugin`).
- Quirk found while capturing: Preferences opens at x=17 in one run and x=240 in another at 800x600 (position is not anchored), and the first click on a nav item without a prior mouse move closes it (click goes through; harness workaround is a `move` first).

## 2. Audit by surface

Reference screenshots are in `docs/design/before/`, named `<n>-<surface>-<size>.png`.

### 2.1 Tab bar and pane titles (`00-base-tabs-splits`, `02-context-menu-tab-800x600`)

- Tab bar is 29.25 px (1.8 cell heights) and scales with the terminal font size, so zooming the terminal resizes the chrome. Tab title is centered in monospace 13 px with no ellipsis: at 800 px three tabs overlap each other and the close buttons disappear (`02-...-800x600.png`). Close glyph is a 7 px "x" with a ~16 px hit area.
- The "+" new-tab button is a 16 px wide target glued to the left window edge.
- Active versus inactive tab differ only by fill (blue-grey vs near-black); there is no shape, no top or bottom marker, no hover state.
- Pane title bar is 22 px; focused uses a 35% accent blend as fill (a loud blue bar) plus a 2 px accent frame around the whole pane. Branch shows as a text glyph that renders as a hollow box in the Agents list (missing glyph in egui fonts). Inactive title text is 5.2:1, fine, but title and tab carry the same long `user@host:/path` string repeated three times.
- No grouping between "tab chrome" and "window actions"; the keyboard-only features (Agents Ctrl+Shift+D, Changes Ctrl+Shift+J, Ask Ctrl+Shift+Y, Preferences) have no visible entry point other than the context menu.

### 2.2 Context menus (`01`, `03`, `03b`, `02-context-menu-tab`)

- Drawn with quads: 0 px radius, no shadow, 1 px border darker than the fill (menu `#32363e` vs terminal `#282c34` = 1.16:1, border vs fill 1.3:1). On a terminal the menu has almost no edge.
- Rows are 26 px (`MENU_ITEM_HEIGHT_SCALE` 1.6 x 16.25), text starts at 0.75 cell = 5.85 px, but the widest label ("Toggle Broadcast Group Membership") ends 2 px from the right edge: unequal padding, no right padding rule.
- No icons, no visible shortcuts for the frequent items (the plugin docs say shortcuts show in the menu; the core actions do not show theirs), 2 px separators that look like a double line.
- Tab menu opens at y=17, drawn over the tab bar and over the tab it belongs to (`02-context-menu-tab-1280x800.png`: "Rename Tab" overlaps the bar). Edge flipping was not exercised in the captures (menus were opened away from the edges).
- Danger action ("Close Pane", "Close Other Tabs") styled like any row.

### 2.3 Rename tab and pane (`04-rename-tab`, `04b-rename-pane`)

- Egui `Window` anchored CENTER_TOP with a 16 px offset: it floats over the tab bar and pane title, 336 px wide, label "Rename pane (empty = automatic):" at body size left of a 227 px field. The pane variant shows the long `gopenux@gx-lt-pc2k42ft:/tmp/…` title cut at 90 px inside the field with no select-all affordance. No buttons, no hint of Enter/Esc, no relationship to the tab being renamed (it is not near it).
- Fix direction: edit in place for tabs (the rename happens where the name is), popover under the pane title for panes.

### 2.4 Search (`07-search`)

- Egui window anchored RIGHT_TOP (-16, 16): covers the right 20 px of the tab bar and the top-right pane's title, regardless of which pane is searched. "Find:" label and "No matches"/"n/m" status are the same grey; no prev/next/close controls (keys only), no active state.
- Search always acts on the focused pane but sits at the window's corner.

### 2.5 Command palette (`05`, `06`)

- 520 px wide fixed, anchored CENTER_TOP y=48 (so it overlaps the first pane title and not the tab bar, fine) but the query field is a borderless dark slab (input `#1a1e26` on window `#282c34`: 1.19:1), results are one flat list with no icons, no groups, no match highlight and shortcuts rendered as plain text.
- The selected row is `#466ba3` with white label 5.4:1, but its shortcut text is 3.06:1: below AA 4.5:1.
- Row height is `Body + 8` (about 26 px), tight for a primary entry point; no "no results" state captured, no footer hints.

### 2.6 Close confirmation (`15-close-confirm`)

- 300 x 138 centered window, message wraps as "Close it / anyway?", checkbox box edge `#3c3c3c` on `#282c34` (1.27:1, boundary invisible), two identical grey buttons "Close" and "Cancel" (destructive action first and not distinguished), no default focus, no scrim, so the terminal behind stays fully lit.

### 2.7 Ask Claude (`10`, `11`, `12`, `12b`, `13`, `16`)

- 460 px wide egui window (`fixed_size` 460 x 360 in code, the visible height follows content: about 190 px compose, 265 px answer) anchored RIGHT_TOP (-16,16): covers the tab bar's right end and the first pane title.
- Compose: heading 18 px "Ask Claude", description sentence, borderless input (1.19:1), checkbox with a 1.27:1 box, a collapsing header for the preview whose triangle is a 6 px glyph, text buttons "Send (Enter)" and "Cancel (Esc)" with the shortcut inside the label. The hint string for why Send is disabled appears inline next to the buttons.
- Waiting (`12-claude-waiting`): header "Claude  thinking... 1.4s" with 100 px of empty space and buttons Copy/Close while nothing exists to copy.
- Answer (`13`): the reply is shown as raw text. Markdown fences print literally (` ```bash `), inline code shows backticks. Header line "done · claude-sonnet-5-5 · 4.2s · 1.8k in / 240 out · $0.02 · 1% ctx" is a single 12 px run next to the title, all the same weight and color.
- Error (`16-claude-binary-missing`): message in `#e66e5a` on the window (4.49:1, just under AA) followed by a dead gap of about 40 px above the buttons.
- No relation to the command being explained: it is not shown what the context is except in the collapsed preview.

### 2.8 Changes (`08-changes`) and Agents (`09`, `09b`)

- Both are 1230 x ~700 modal windows, almost full-window, with a 440 px empty-feeling list column (Changes) and a full-width table (Agents).
- Changes: selected file is a blue pill hugging the name only, not the row; status letters are colored text without a container; diff has no line numbers, no gutter, add/remove lines are colored text only (`-# demo` red) with no row tint; header says "Changes main 3 files" in three styles with no counts of added/removed lines; buttons "Refresh (R)" and "Close" are generic.
- Agents: columns are not aligned (pane title column truncated at about 130 px, then repeated title, then path), the branch glyph is a missing-glyph box, the "Idle" label is `#808080` on `#282c34` (3.54:1), the footer hint is a sentence ("Up/Down select, Enter or click to jump, Esc to close") at 12 px, and about 450 px below four rows is empty. A detected agent shows `Blocked: needs you` in amber and the agent name in red/salmon, two colors competing in one row (`09b`).

### 2.9 Preferences (`19` to `29`)

- Egui window with `default_size [560, 420]`, no anchor: it opens at the top-left (x=17, y=17), grows to 630 px (Terminal), 650 px (Keybindings), 667 px (Plugins) as content demands, moves to y=0 on tall pages, and at 800x600 the Terminal page is cut off mid-section with the page's own Close button below the fold (`22-prefs-terminal-800x600.png`). Window height exceeds the monitor on four pages at 800x600.
- Title "Preferences" is a centered system-style bar (a leftover of the egui title bar) that the other dialogs do not have. A left nav of 10 text items at 37 px pitch with no icons, a full-width blue pill for the selected one, no search.
- Each page repeats a "Close" button at a different y. Section headings ("Font", "Colors", "Cursor") are 13 px, the same weight and color as the controls under them. Descriptions and helper text are the same white as labels.
- Controls: checkboxes 14 px with 1.27:1 edges, sliders with no filled track and a separate numeric box, swatches rendered as wide rounded pills, color rows as "Foreground [white pill]" with no hex, Keybindings is a zebra table whose shortcut cell is 144 px inside a 480 px row (empty right half), Plugins cards have different right edges (621 vs 635 px) and the Import row overflows the divider (`28-prefs-plugins-1280x800.png`), About page is a short paragraph with "Repository: local project, not published yet" and the stale version.
- The config-problem notice is orange (`#e6a03c`, 6.3:1) inside the Global page only, so a broken config is invisible unless the user opens Preferences.

### 2.10 Notices

There is no in-app notification layer. Claude errors live in the Ask panel, config problems in Preferences > Global, long-command and agent events use `notify-send`, bell uses a flash. Nothing confirms "copied".

### 2.11 What the numbers say

| Metric | Today | Target |
|---|---|---|
| Tab bar / pane title height | 29.25 / 22 px (scale with terminal font) | 36 / 24 px, fixed |
| Menu row height | 26 px | 28 px |
| Smallest hit target (tab close) | ~16 px | 20 px visible, 24 px hit |
| Control boundary contrast (checkbox, input) | 1.27:1 / 1.19:1 | 3:1 (edge) plus filled field |
| Popup vs terminal separation | 1.16:1 | 1.5:1 fill + 1.5:1 outline + shadow |
| Secondary text on selected row | 3.06:1 | 4.5:1 |
| Text levels | 1 (all `fg`) | 3, each >= 4.5:1 |
| Shadow/radius systems | 3 (none, 8, 10) | 1 |
| Spacing values in use | 4, 6, 8, 10, 14, 16, 18 | 4-pt grid |

## 3. What egui allows (and what it does not)

Verified in the code (`monkeyshell_renderer/src/lib.rs:348 build_egui_style`, `app.rs` windows) and from egui 0.37 behavior. Items marked "verify" must be checked at implementation time.

- Global theming is possible and cheap: `Visuals`, `Spacing`, `TextStyle`s and `FontDefinitions` are set once through `egui_ctx.set_style_of(...)`. Today `build_egui_style` sets 7 values and takes the rest from `Visuals::dark()` (hence the grey widgets). One shared theme can fix color, radius, spacing, fills, hover/active strokes, selection and text color for all 8 egui windows. That covers about 60% of the problem.
- What a shared theme cannot fix: structure (header, sticky footer, grouped rows, nav with icons), anchoring, sizing, the scroll behavior, markdown, icons, toasts. Those are per-panel rewrites.
- Fonts: egui loads TTF/OTF bytes into `FontDefinitions`. No variable-axis support (weights must be static instances: one file per weight), no automatic fallback to system fonts (only families you list), and the default set (Ubuntu-Light, Hack, NotoEmoji, emoji icon font) lacks `U+E0A0` (branch) and the status glyphs: those render as boxes today. Shaping is basic; no ligatures. Terminal text keeps using glyphon, so no change there.
- Icons: no SVG without `egui_extras` + `resvg` (a heavy dependency). Options with no new dependency: (a) polylines through `Painter` (about 35 icons at 16 px, about 15 lines each; round caps/joins depend on the 0.37 stroke API: verify, otherwise square caps at 1.5 px are visually acceptable), (b) a subsetted icon font loaded in `FontDefinitions`. Recommendation: (a), data-driven (see section 5.5).
- Motion: `Context::animate_bool_with_time_and_easing` and `animate_value_with_time` exist with `emath::easing` curves. No springs, no layout transitions, no keyframes. Every animated frame needs a repaint; the app is driven by `*_dirty` flags and `request_redraw` (67 `dirty = true` sites in `app.rs`), so animations must call `ctx.request_repaint_after` and the event loop must honor the repaint delay returned in `FullOutput` (risk R3).
- Blur and translucency: no backdrop blur. Overlays must be opaque (also required for contrast at `background_opacity` 0.87, which is the owner's setting). Depth comes from fill step, 1 px outline and one shadow.
- Shadows: `epaint::Shadow` is one layer (offset, blur, spread, color). The mockups use 2 to 3 stacked CSS shadows; implementation uses one (`0 8 24` for popovers, `0 12 32` for dialogs) plus a 1 px outline, which looks slightly harder than the mockup.
- Radius: `CornerRadius` is integer pixels (u8) per corner. All proposed radii are integers.
- Letter spacing and tabular figures: not available. Uppercase section labels are drawn at 11.5 px SemiBold without tracking; numbers that must align (counts, durations) use the monospace family.
- Gradients: only through custom `Mesh`. Not used.
- Focus ring: draw as a 2 px stroke around the widget rect expanded by 1 px (`Stroke`, `StrokeKind::Outside`; verify the variant name in 0.37). Egui's default focus is a thin stroke; the theme must override `widgets.*.expansion` and `selection.stroke`.
- Dashed borders: `Shape::dashed_line` works for the drop zone.
- Multiline Windows/Areas: `egui::Window` cannot be `constrain_to` a sub-rect cleanly while also being anchored; use `egui::Area` + `Frame` + `fixed_pos` computed by one placement helper (section 5.6).
- Text edit: `TextEdit` is fine for single-line; the Ask input needs multiline with Enter to send and Shift+Enter for a new line (handle key events before the widget).
- Markdown: no renderer in egui. A subset (paragraphs, bold, inline code, fenced code, bullet lists) is about 150 lines; `egui_commonmark` would add a dependency tree, not recommended.

## 4. Design system

### 4.1 Principles

1. **The terminal is the content.** Chrome is flat, low contrast and small; overlays are tools that appear fast and leave without a trace. No cards inside cards, no colored headers.
2. **One system, derived from the theme.** Every neutral is a mix of the terminal background and foreground, so any theme looks native. One accent. Status colors come from the theme's own ANSI palette.
3. **Hierarchy by value and weight, not by boxes.** Three text levels, two weights above regular, hairlines instead of frames. A group gets one container, rows get hairlines.
4. **Every overlay has one home.** Anchoring is a function of the overlay type (section 4.8), never of ad hoc offsets.
5. **Keyboard first, visible keys.** Every action that has a shortcut shows it as keycaps; every overlay shows its Enter/Esc contract in its footer.

### 4.2 Palette derivation (any theme)

Inputs: terminal `bg` B, `fg` F, `focus_border_color` A0, ANSI red/green/yellow/blue/purple/cyan. Output tokens below. Implementation is a pure function `UiTokens::derive(&Config) -> UiTokens` with tests (section 7, step 0). The reference implementation used for the mockups is `docs/design/mockups/src/tokens.py`.

Definitions: `mix(a, b, t)` linear sRGB interpolation, `cr(a, b)` WCAG contrast ratio, `ensure(c, against, min, toward)` moves `c` toward `toward` in 2% steps until `cr(c, against) >= min`. `dark` is true when the relative luminance of B is below 0.35.

| Token | Dark | Light |
|---|---|---|
| `bg` | B | B |
| `s1` bars, sidebars | mix(B,F,.035) | mix(B,F,.04) |
| `s2` floating | mix(B,F,.065) | mix(B,white,.70) |
| `s3` hover | mix(B,F,.10) | mix(B,F,.07) |
| `s4` pressed | mix(B,F,.15) | mix(B,F,.11) |
| `line` | mix(B,F,.10) | mix(B,F,.13) |
| `line2` | mix(B,F,.19) | mix(B,F,.26) |
| `line3` control edge | ensure(line2, s2, 3.0, F) | same |
| `text1` | F | F |
| `text2` | ensure(mix(F,B,.30), s2, 7.0, F) | same |
| `text3` | ensure(mix(F,B,.50), s2, 4.5, F) | same |
| `accent` | ensure(A, s2, 3.0, white) | ensure(A, s2, 3.0, black) |
| `accent_text` | ensure(A, s2, 4.5, toward) | same |
| `accent_soft` | mix(s2, A, .18) | mix(s2, A, .12) |
| `on_accent` | black or white, whichever has the higher ratio on `accent` | same |
| `danger`, `success`, `warning`, `info` | ensure(ANSI red/green/yellow/blue, s2, 4.5, toward) | same |
| `danger_fill` | ANSI red darkened until white text >= 4.5 | same |

Rules:
- Overlays (`s2`) are always opaque, even at `background_opacity < 1`.
- Accent collision: if the hue distance between A0 and ANSI red is under 30 degrees and A0 is saturated (S > 0.3), the UI accent falls back to ANSI blue. The pane focus border keeps `focus_border_color` as the user chose it. The owner's theme (`#cc0000`) triggers this rule; with it, accent is `#81a2be` (7.1:1 on s2).
- Text 3 is the lowest text level and is never below 4.5:1 on `s2`; on hover surfaces (`s3`) it measures 4.1 to 4.4, so hover rows promote text 3 to text 2.
- Disabled is not a color: 45% opacity of the enabled style (exempt from contrast by WCAG, readable because it keeps the shape).
- Control edges (`line3`) are the only 3:1 non-text boundary. Inputs rely on a filled background plus `line2` for the resting border and the 2 px accent ring for focus, which is the AA-conformant indicator.

Computed values for the three reference themes:

| Token | Default `#282c34` | Light `#fafafa` | Owner `#000000` |
|---|---|---|---|
| Background (terminal bg) (`bg`) | `#282c34` | `#fafafa` | `#000000` |
| Surface 1 (bars, sidebars, inputs inside popups) (`s1`) | `#30333b` | `#f1f1f2` | `#090909` |
| Surface 2 (floating surfaces) (`s2`) | `#363a41` | `#fefefe` | `#111111` |
| Surface 3 (hover) (`s3`) | `#3e4148` | `#ebebeb` | `#1a1a1a` |
| Surface 4 (pressed, off-switch track) (`s4`) | `#484c52` | `#e2e2e3` | `#262626` |
| Hairline (`line`) | `#3e4148` | `#dededf` | `#1a1a1a` |
| Strong line (input border, popup outline) (`line2`) | `#51545b` | `#c1c2c3` | `#303030` |
| Control edge (checkbox, switch) (`line3`) | `#828489` | `#909295` | `#626262` |
| Text 1 (`text1`) | `#ffffff` | `#1f2328` | `#ffffff` |
| Text 2 (`text2`) | `#cacbcd` | `#55585c` | `#b2b2b2` |
| Text 3 (`text3`) | `#a3a4a8` | `#727578` | `#808080` |
| Accent (fills, focus ring) (`accent`) | `#5e9eff` | `#0969da` | `#81a2be` |
| Accent text (`accent_text`) | `#68a4ff` | `#0969da` | `#81a2be` |
| Accent soft (selected row) (`accent_soft`) | `#3d4c63` | `#e0ecf9` | `#252b30` |
| Text on accent (`on_accent`) | `#000000` | `#ffffff` | `#000000` |
| Danger text/icon (`danger`) | `#da9191` | `#cf222e` | `#cc6666` |
| Danger fill (`danger_fill`) | `#b45a5a` | `#cf222e` | `#b45a5a` |
| Success (`success`) | `#b5bd68` | `#1a7f37` | `#b5bd68` |
| Warning (`warning`) | `#f0c674` | `#9a6700` | `#f0c674` |

Measured ratios against surface 2:

| Pair | Default | Light | Owner |
|---|---|---|---|
| text 1 | 11.5 | 15.6 | 18.9 |
| text 2 | 7.1 | 7.1 | 9.0 |
| text 3 | 4.6 | 4.6 | 4.8 |
| accent (UI, needs 3:1) | 4.3 | 5.1 | 7.1 |
| accent text (needs 4.5:1) | 4.5 | 5.1 | 7.1 |
| text on accent fill | 7.8 | 5.2 | 7.8 |
| danger text | 4.6 | 5.3 | 5.1 |
| white on danger fill | 4.6 | 5.4 | 4.6 |
| control edge (needs 3:1) | 3.1 | 3.1 | 3.1 |


### 4.3 Typography

UI font: **Ubuntu Sans** (OFL, installed with GNOME's Ubuntu, matches the only supported target). Static instances Regular 400, Medium 500, SemiBold 600 embedded with `include_bytes!` (Latin subset, about 90 KB each). Monospace in panels: the terminal font family from config (taken from the glyphon font database at start; fallback Hack).

| Style | Size / line | Weight | Use |
|---|---|---|---|
| Display | 20 / 26 | 600 | Preferences page title |
| Title | 15 / 20 | 600 | dialog and modal titles |
| Heading | 13.5 / 20 | 500 | row labels, group heads |
| Body | 13 / 18 | 400 | default |
| Small | 12.5 / 17 | 400 | descriptions (text 2) |
| Caption | 12 / 16 | 400 | footers, hints, usage (text 3) |
| Micro | 11 / 14 | 500 | keycaps, section labels (11.5 caps) |
| Mono | 12 to 13 / 16.25 to 19 | 400 | code, paths, diff |

Chrome text (tabs, pane titles) is 13 and 12 px in the UI font, independent of the terminal font size.

### 4.4 Spacing, radius, elevation, sizes

- Grid 4 px: `s1 4, s2 8, s3 12, s4 16, s5 24, s6 32`. Overlay padding 12 (popovers), 16 to 20 (dialogs), 28 to 32 (Preferences content).
- Radius: chip and keycap 4, control (button, input, row) 6, popover and menu 10, panel 12, dialog and modal 14. Tabs 8 on top corners.
- Elevation: e0 chrome (no shadow, hairline); e1 popover = `s2` + 1 px `line2` + shadow `0 8 24` at 34% (dark) or 14% (light); e2 dialog = e1 with `0 12 32` + scrim 46% (dark) or 30% (light). Palette uses a 55% dimmed scrim at half strength so the terminal stays readable.
- Sizes: tab bar 36, tab 30 (active 32), pane title 24, icon button 28, button 28 (32 in dialogs), input 32 (30 in nav search, 52 in the palette), menu row 28, list row 36 (44 to 52 for two-line), switch 30 x 18, checkbox 16, keycap 20 high, chip 18 high, icon 16 (14 inside compact buttons, 18 in the palette input).

### 4.5 Iconography

35 icons, 16 px grid, 1.5 px stroke, round caps and joins, `currentColor`. Names: plus, x, chev-r/u/d, search, split-v, split-h, copy, paste, select, trash, branch, sparkle, sliders, terminal, check, file, pulse, warn, layout, plug, kbd, info, drop, user, refresh, arrow-up/down, return, zoom, broadcast, rename, folder, worktree, upload, bell. Source paths are in `docs/design/mockups/src/lib.py` (`ICONS`) and rendered on `16-components.png`. Implementation: each icon is a `&[Shape2D]` of polylines/arcs flattened to points at build time and painted with `Painter::line`/`add(PathShape)`; one function `icon(ui, Icon, size, color)`. No emoji, no glyph-font icons.

### 4.6 States

| State | Rule |
|---|---|
| Hover | fill `s3` (rows, buttons, tabs), text promoted one level, 90 ms ease-out |
| Pressed | fill `s4`, no movement |
| Selected row | fill `accent_soft`, text 1, icon `accent_text`; never a saturated block |
| Keyboard focus | 2 px `accent` ring offset 1 px on controls; the selected row in lists is the focus |
| Focus within overlay | the first interactive element; Esc always closes or cancels |
| Disabled | 45% opacity, no hover, `not-allowed` semantics (no tooltip required) |
| Danger | text and icon `danger` only on hover for menu rows; `danger_fill` solid for the confirming button |
| Error input | 1 px `danger` border and a Caption line under it |
| Active tab | fill `bg`, text 1 Medium, 1 px `line` outline, merges with the pane below |

### 4.7 Motion

All durations are cut to 0 when `ui.reduce_motion` is set or GNOME `enable-animations` is false (read once with `gsettings`, cached).

| Motion | Duration | Curve |
|---|---|---|
| Hover/press fill | 90 ms | ease-out (quad) |
| Popover and menu enter | 120 ms: opacity 0 to 1, translate Y -4 to 0 | cubic-out |
| Popover exit | 80 ms opacity | quad-in |
| Dialog enter | 160 ms: opacity, scale .98 to 1 | cubic-out |
| Scrim | 160 ms opacity | linear |
| Ask panel enter | 180 ms translate X 12 to 0 + opacity | cubic-out |
| Toast enter/exit | 160 / 120 ms translate Y 8 + opacity | cubic-out / quad-in |
| Working dot | 1.2 s opacity pulse 100% to 55% | sine, only while visible |

Nothing animates on typing, scrolling or terminal output.

### 4.8 Position and size rules

| Overlay | Anchor | Size | Small windows (<= 800 px wide or <= 600 px high) |
|---|---|---|---|
| Context menu | at the pointer, flips left/up when it would end within 8 px of an edge; a tab menu opens below the bar (y = 36 + 4) aligned to the tab's left edge, never over the bar | width 232 to 272, rows 28 | max height = window - 16, then scrolls |
| Command palette | top center, y = 14% of window height clamped to [52, 120], below the tab bar | width min(600, W - 32), max 8 rows (36 px) before scrolling | width W - 24, y = 44 |
| Search | top-right inside the **focused pane's** content rect, 8 px inset, below its title | 380 x 40 | width min(380, pane - 16) |
| Rename tab | inline in the tab, plus a 1-line hint popover below the bar | tab width, min 160 | same |
| Rename pane | popover under the pane title, left-aligned to it | 340 | width pane - 16 |
| Confirmation | center, with scrim | 400, height by content | width W - 32 |
| Ask Claude | right edge, 8 px from the right and bottom, top at 44; overlay (does not resize panes) | 408 wide, height by content up to window - 52 | at <= 720 px it becomes a bottom sheet, full width minus 16, max 60% height |
| Changes, Agents | center modal with scrim | Changes 1040 x 680, Agents 880 x 560, both clamped to window - 48 | full window minus 12 |
| Preferences | center modal with scrim | 840 x 620, min 640 x 480 | window minus 24, nav collapses to icons (56 px) below 720 px wide |
| Toasts | bottom-right, 12 px from edges, stack upward with 8 px gap, newest at the bottom | 340, max 3 visible | width W - 24 |

Placement is one helper `place(ctx, Anchor, size) -> Pos2` with unit tests for edge flipping; windows never size themselves from content width on a page change (Preferences is fixed 840).

## 5. Surface designs

Mockups render the proposal over a realistic terminal (default theme #282c34, a light variant and the owner's black theme). Files in `docs/design/mockups/`: PNG for viewing, HTML for exact CSS values.

### 5.1 Chrome: tab bar, pane titles, context menu (`01-chrome-and-context-menu.png`, `-light`, `-owner`)

- Tab bar 36 px on `s1`, bottom hairline. Tabs are 30 px, min 120 and max 220 wide, label left-aligned with ellipsis, status dot on the left only when an agent state exists, close button visible on hover and on the active tab. Active tab is 32 px, fills with `bg` and merges with the pane below. "+" is a 28 px ghost icon button right after the last tab. When tabs reach min width the bar scrolls and shows chevrons.
- Right cluster (optional, decision D5): Agents (badge counts "needs you"), Changes, Ask Claude, Preferences as 28 px ghost icon buttons with tooltips showing their shortcuts.
- Pane title 24 px on `bg`, text 3, bottom hairline; the focused pane's title is text 1 with a 2 px `accent` underline. No filled blue bar and no frame around the pane. Branch is a chip (icon + name + dirty count). Close "x" appears on hover. Unfocused dimming stays under Preferences > Appearance (suggest default 0.12 while keeping 0 available).
- Context menu 272 wide, padding 4, radius 10, rows 28 with a 16 px icon, label, and right-aligned shortcut in text 3. Groups: clipboard; layout; Claude and agents; housekeeping; Close pane last, danger on hover. Disabled "Copy" when nothing is selected stays visible (greyed) so the menu does not change shape. Copy text changes: "Toggle Broadcast Group Membership" becomes "Add to broadcast group", "Split Horizontal/Vertical" become "Split down/right" (the direction the new pane appears, which is what users want to read).
- Tab menu (`02-tab-menu.png`): Rename tab, Duplicate, Move left/right, Close tab, Close other tabs (danger).

### 5.2 Rename (`03-rename.png`)

- Tab: the label becomes an input in place (22 px high, accent ring, all text selected). A 28 px hint popover under the bar says "Rename tab, Enter save, Esc cancel".
- Pane: 340 px popover under the pane title: title "Rename pane", input with all text selected, helper "Leave empty to follow the running command.", buttons Cancel (ghost) and Rename (primary). Esc cancels, Enter saves.

### 5.3 Command palette (`04-command-palette.png`)

Spotlight position and size from section 4.8. Header row 52 px: search icon 18, query 15 px, Esc keycap. Results grouped under 11.5 px caps labels (Panes, Tabs, Layouts, Claude, Plugins); each row 36 px: 16 px icon, label with the matched characters in `accent_text` SemiBold, shortcut keycaps right-aligned. Selected row `accent_soft`. Footer 34 px on `s1`: `Up Down navigate`, `Enter run`, result count. Empty query shows recent commands first. Empty result: "No commands match “xyz”" centered in text 2 with a hint to Esc.

### 5.4 Search (`05-search.png`)

380 x 40 pill (radius 10) in the focused pane's top-right: icon, query, "2 of 3", previous and next icon buttons, close. Enter and Shift+Enter keep working. Matches get an accent tint; the active match is solid accent with `on_accent` text. No match shows the count in `danger` and the input ring in `danger`.

### 5.5 Confirmation and toasts (`06-confirm-close.png`, `07-toasts.png`)

- Confirmation 400 px with scrim: Title 15 "Close this pane?", body names what will stop (`sleep 300` in an inline code chip, process name from the foreground job), checkbox "Don't ask again", buttons right-aligned: Cancel (default focus, shows Esc) and the danger button "Close pane" (named after the action, not "OK"). Close tab, other tabs and quit use their own verbs.
- Toasts 340 px, radius 10, bottom-right: icon (status color), Medium title, Small body, optional text action (accent text) and dismiss. Examples: "Copied 3 lines" (1.8 s), "cargo build finished, exit 0, 2 min 14 s" with "Jump to pane" (6 s, only when the window is focused; unfocused keeps `notify-send`), "Config problem" (sticky until dismissed) with "Reveal file". Maximum 3, hover pauses the timer.

### 5.6 Ask Claude (`10-ask-claude-compose.png`, `11-ask-claude-answer.png`, `-light`, `-owner`)

- Right-anchored overlay panel 408 px wide (radius 12), header 44 px: sparkle icon in accent, title, status chip (Thinking with the pulsing dot, Done, Failed), model name in caption, close.
- Compose: context row showing the actual command (`cargo build --release`), an exit-code chip (danger for non-zero), an include switch, a "Preview what will be sent" row with the character count; multiline input 92 px with the accent ring, inline hint `Enter send, Shift+Enter new line`, a circular-corner send button inside the input (primary, 28 px, disabled until allowed); suggestion chips ("Explain the error", "Suggest the next command", "Summarize") that fill the question; footer "Sent through your local claude CLI. No tools, no file access."
- Answer: a muted line with the command and question, markdown rendered (paragraphs 13.5/21, inline code chips, fenced code blocks with language label and Copy / Insert buttons, bullets), then a footer row: `4.2 s · $0.021 · 1% ctx` in caption (token counts in a tooltip), `Copy answer` and `Ask again`. "Insert" types the code into the terminal without pressing Enter (decision D6).
- Waiting: header chip "Thinking 2.1 s" and a 3-line skeleton; Cancel replaces Copy. Failed: danger icon, message in text 1 (not red body text), actions "Retry" and "Open Features settings" for a missing CLI.
- Copy: "Claude CLI not found. Install Claude Code, or turn off Ask Claude in Preferences." becomes "Claude CLI not found" with a body "Install Claude Code, or turn off Ask Claude in Preferences > Features."

### 5.7 Changes (`08-changes.png`) and Agents (`09-agents.png`)

- Changes: 1040 x 680 modal. Header: icon, "Changes", branch chip, `4 files · +16 −8`, Refresh (R) and close. Left list 300 px on `s1`: 36 px rows with a status chip (M amber, D danger, A success, ? text 3), file name Medium plus directory in caption, `+12 −3` counts; selected row is the whole row in `accent_soft`. Right: path and counts header, unified diff with two line-number gutters (44 px each), row tints for additions and deletions at 13% of success/danger, hunk header rows on `s1`. Footer with `Up Down files`, `Tab switch pane`, `Esc close`. Empty state: "Working tree clean" with the branch.
- Agents: 880 x 560 modal. Header chips: `1 needs you` (warning), `2 working` (info), `3 idle`. Rows grouped by urgency ("Needs you", "Working", "Idle"), 52 px: status dot, pane title Medium with the agent name as a chip, working directory in mono caption, branch chip, status chip with a fixed width, Enter keycap on the selected row. Footer `Up Down select, Enter jump to pane, Esc close`. Empty state: "No agents detected. Start `claude` or another supported agent in a pane." Fix: the pane title column shows the pane's custom or automatic title, not `user@host:/path` three times.

### 5.8 Preferences (`12-prefs-appearance.png`, `13-prefs-keybindings.png`, `14-prefs-plugins.png`)

- Centered modal 840 x 620 with scrim, no title bar. Left nav 208 px on `s1`: settings search on top, 10 items with a 16 px icon each, 32 px rows, selected row `accent_soft`, version number at the bottom. Right: 48 px strip with the close button; content scrolls under a fixed page header (Display 20 plus a Small description).
- Pattern: section label (11.5 caps text 3) then one container (radius 10, hairline outline, fill `s1`) of rows separated by hairlines. A row is 44 px (56 with a description): label 13.5 text 1, description 12.5 text 2, control right-aligned (switch, select 28 px, stepper, swatch, text field). Sliders get a filled track, a value field and the unit.
- No "Close" buttons on pages: Esc and the corner button close. "Changes apply instantly" is stated once in the description of pages that autosave.
- Appearance: palette preset select and two swatch rows of 24 px circles with hex tooltips; Text, Cursor groups as in the mockup.
- Keybindings: filter field, rows with action name and keycaps; click turns the row into a "Press a shortcut…" field with the accent ring, Esc cancels; conflicts are named inline ("Used by New tab").
- Plugins: dashed drop zone "Drop a .mcplugin file or a plugin folder here" with Import…, then plugin rows: name, version, status chip (Needs review, Enabled), declared permissions as outline chips, primary "Review and enable" or ghost Export and Remove. Shortcut conflicts show as a caption line under the row.
- Other pages follow the same grammar: Global (font size stepper, opacity slider, color swatches with hex), Terminal (shell, login shell, command, folder, scrollback, exit, bell), Features (switches with descriptions, Ask Claude group), Profiles (list with Apply and Delete, "Save current setup as…" field), Layouts, Agents (worktree form), About (logo, version from `CARGO_PKG_VERSION`, repository link, licence).

## 6. Mapping to code

| Concern | Today | Change |
|---|---|---|
| egui style | `monkeyshell_renderer/src/lib.rs` `build_egui_style` (7 values) | replace by `theme::apply(ctx, &UiTokens)`; reapply when the config theme changes (already called at lib.rs:514) |
| Windows | `egui::Window` in `app.rs` (Preferences 1019, rename 816, search 1748, palette 2536, Ask 2829, confirm 3002), `changes_panel.rs:105`, `agents_panel.rs:142` | `Area` + `Frame` through `overlay::show(ctx, Anchor, size, |ui|)` |
| Chrome | quads in `draw_tab_bar.rs`, `draw_pane_titles.rs`, `draw_context_menu.rs`; geometry in `tab_bar.rs`, `context_menu.rs`, `layout_sync.rs` | step 7 |
| Prefs pages | `app.rs` (Global, Features, Profiles, Layouts, Agents, Keybindings, Plugins, About), `appearance_prefs.rs`, `terminal_prefs.rs` | `prefs::page` helpers: `group`, `row`, `switch_row`, `select_row`, `slider_row` |
| Claude panel | `app.rs` 2826-2990, `monkeyshell_panel` events | new `claude_panel.rs` + `markdown.rs` |
| Config | `monkeyshell_config` | optional `[ui]` table: `accent`, `reduce_motion`, `chrome_font_size` (all default off) |

New code lives in a new crate `monkeyshell_ui` (depends on `egui`, `monkeyshell_config`): `tokens.rs` (pure, unit-tested), `theme.rs`, `icons.rs`, `widgets.rs`, `overlay.rs`, `markdown.rs`. Pure logic is tested without a GPU, which keeps `cargo test -p monkeyshell_renderer` (8 minutes) out of the loop.

## 7. Implementation plan

Order is chosen so every step ships on its own and each makes the app visibly better.

0. **Tokens, no visual change.** `monkeyshell_ui::tokens` with `derive`, tests: for 25 sample themes (the 3 above, 8 popular dark, 8 popular light, 4 high-contrast and 2 degenerate: bg == fg, pure grey) assert the ratios in section 4.2 hold, collision rule, no panics on any input (AGENTS hard rule). Done when `cargo test -p monkeyshell_ui` and clippy are clean.
1. **Shared egui theme and fonts.** `theme::apply`: Visuals (fills from tokens, widget states, selection, stroke widths, radii 6/10/14, shadows), Spacing (4-pt grid, button padding 12 x 6, item spacing 8), TextStyles (section 4.3), embedded Ubuntu Sans, mono from the terminal family. Remove `override_text_color`. Immediate result on all 8 windows. Touches `monkeyshell_renderer/src/lib.rs`, `Cargo.toml` (new crate), `assets/fonts/`.
2. **Components.** `icons.rs`, `widgets.rs`: `button(kind)`, `icon_button`, `keycaps`, `chip`, `switch`, `checkbox`, `text_input` with focus ring, `section`, `row`, `kbd_hint_footer`. Unit-test layout helpers; visual test through the harness.
3. **Overlay shell.** `overlay::show` (Area, Frame, scrim, Esc, anchoring, edge flip, small-window rules, enter/exit animation, repaint scheduling) and `place()` with tests for the 800x600 and 1280x800 cases.
4. **Small overlays:** confirmation, rename (inline tab input needs the tab rect from `tab_bar.rs`), search (needs the focused pane rect), palette (grouping and match highlight in `palette.rs`; add `group` and `icon` to palette entries).
5. **Ask Claude panel and toasts.** `markdown.rs` (subset, tests with the fixtures from `monkeyshell_panel` tests), compose/answer/failed states, toast queue in `App` with `notify-send` still used when unfocused.
6. **Changes, Agents, Preferences.** Changes and Agents on the new shell (diff gutters and tints need parsed hunks: `git_changes.rs` already parses; expose line numbers). Preferences: shell with nav and search first, then pages one per commit in this order: Appearance, Keybindings, Plugins, Features, Terminal, Global, Profiles, Layouts, Agents, About. Fixed 840 x 620, kill all page Close buttons.
7. **Chrome.** Re-paint tab bar, pane titles and context menu with the egui painter and the same tokens and font, keeping `tab_bar.rs`, `context_menu.rs` hit-testing and `layout_sync.rs` geometry untouched (only sizes change: 36 / 24 / 28). Run egui each frame the chrome is dirty and render it after the terminal quads. Remove the quad code in `draw_tab_bar.rs`, `draw_pane_titles.rs`, `draw_context_menu.rs` only once parity is shown by the harness (tab drag, middle click, pane title drag, close buttons, status dots).
8. **Polish.** Motion and reduce-motion, light-theme QA, scale factors 1.0, 1.25, 1.5, 2.0, the toolbar cluster if approved, tooltips with shortcuts, tab overflow scroll.

### Files to touch

`Cargo.toml` (workspace), new `monkeyshell_ui/`, `monkeyshell_renderer/src/lib.rs` (style, render order for the chrome in step 7), `draw_tab_bar.rs`, `draw_pane_titles.rs`, `draw_context_menu.rs`, `monkeyshell/src/app.rs` (all panels), `agents_panel.rs`, `changes_panel.rs`, `palette.rs`, `context_menu.rs`, `tab_bar.rs`, `layout_sync.rs`, `appearance_prefs.rs`, `terminal_prefs.rs`, `plugins.rs` (status text), `monkeyshell_config/src/lib.rs` (optional `[ui]`), `assets/fonts/`, `docs/ui-testing.md` (capture recipe), `CHANGELOG.md`.

### Risks

- R1 Chrome port (step 7): hit-testing and drag logic depend on quad geometry; mitigate by keeping geometry code as is and diffing screenshots. Largest risk, isolated at the end.
- R2 Fonts: weights must be static instances (generate once with fontTools' instancer; ship the three TTFs); egui has no system fallback, so CJK in tab titles needs a fallback font entry (Noto Sans CJK from fontdb when present). Binary grows by about 0.3 to 0.6 MB.
- R3 Animation needs repaint scheduling through the existing dirty/`request_redraw` model; without it animations stall until the next input. Gate with `reduce_motion` and budget: no continuous repaint when nothing animates.
- R4 Single-layer shadows and no tracking make the result slightly different from the mockups.
- R5 Transparency: with `background_opacity < 1` overlays must stay opaque; the quad pipeline and egui must blend consistently (premultiplied alpha path in `Renderer::new`).
- R6 egui API names at 0.37 (`StrokeKind`, easing helpers, stroke caps) need verification before step 2.
- R7 Settings search requires labels as data, not just closures; pages are migrated to a row descriptor list, which is also what makes tests possible.
- R8 `cargo test -p monkeyshell_renderer` runs 8 minutes; new UI logic is kept in `monkeyshell_ui` so the cycle stays fast. Release build is about 10 minutes.

### Verification with the harness

1. Add a committed capture recipe `docs/design/capture/capture.py` (the script used for `before/`) with a list of states and both sizes; output to a temp dir.
2. After each step run it and compare to `docs/design/after/<step>/` (create at step 1); side-by-side with `before/`.
3. Assertions through `ui_state`: no overlay rect intersects the tab bar except menus and palette by design; overlay rects fully inside the window at 800x600; Preferences width constant across pages.
4. `tools/soak.py` for 5 seeds x 300 steps per step (it already exercises palette, search, preferences, changes, agents, rename, context menu) to catch focus and modal regressions.
5. Contrast gate in `monkeyshell_ui` tests so a future theme tweak cannot reintroduce the 3.06:1 case.
6. `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` per AGENTS.md; no new code comments.

## 8. Decisions for the owner

| # | Decision | Recommendation |
|---|---|---|
| D1 | Move the tab bar, pane titles and context menu to the same egui renderer as the dialogs (step 7), or keep the quad renderer and only share tokens | Port, but last. Steps 0 to 6 stand alone; if step 7 proves risky the quad code can keep the new tokens and a 13 px mono label |
| D2 | UI font: Ubuntu Sans embedded (3 static weights, +0.3 to 0.6 MB), egui's default Ubuntu-Light, or the terminal font | Ubuntu Sans. It matches GNOME and fixes the thin Light weight on dark |
| D3 | Ask Claude as an overlay (panes keep their size) or a docked side panel that resizes the terminal | Overlay now; a pin button for docking later. Docking resizes PTYs and re-wraps output |
| D4 | UI accent separate from `focus_border_color` when they collide with the danger hue (your red) | Yes: automatic fallback to ANSI blue, plus an optional `[ui] accent` key. Your red keeps drawing the pane focus |
| D5 | Icon cluster at the right of the tab bar (Agents with badge, Changes, Ask Claude, Preferences) | Yes, on by default with a Features switch to hide it. It makes keyboard-only features discoverable |
| D6 | "Insert" button on Claude code blocks (types into the pane without Enter) | Yes. It never runs anything; it removes copy and paste |
| D7 | In-app toasts when the window is focused, desktop notifications only when it is not | Yes |
| D8 | Chrome density: tab bar 36 and pane title 24 (today 29 and 22) | Yes, 36/24. If it feels tall, 32/22 keeps the proportions |

## 9. Checklist

- [x] Inventory and current screenshots, both sizes (`docs/design/before/`)
- [x] Per-surface audit with measurements
- [x] egui limits listed
- [x] Principles, derived palette algorithm with AA rules, type, spacing, radius, elevation, sizes, icons, states, motion, positioning
- [x] Mockups for every surface in default, light and owner themes (`docs/design/mockups/`)
- [x] Implementation plan, files, risks, verification
- [x] Owner decisions with recommendations
- [ ] Owner review of D1 to D8
- [ ] Step 0: tokens crate and tests
- [ ] Step 1: shared theme, fonts
- [ ] Step 2: icons and widgets
- [ ] Step 3: overlay shell and placement tests
- [ ] Step 4: confirmation, rename, search, palette
- [ ] Step 5: Ask Claude panel, markdown, toasts
- [ ] Step 6: Changes, Agents, Preferences (10 pages)
- [ ] Step 7: chrome on the shared renderer
- [ ] Step 8: motion, light theme QA, scale factors, 800x600 pass, before/after captures
