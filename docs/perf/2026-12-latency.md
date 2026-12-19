# Input latency, throughput and idle CPU, 2026-12-19

Tool: `tools/latency.py` (private headless instance, `--new-instance`, private `XDG_RUNTIME_DIR`; the owner's running instance is never touched). Probe: the `ui_frame_stats` operation of the control socket, enabled only with `MONKEYSHELL_UI_CONTROL=1` (see `docs/2026-11-22-monkeyshell-control-socket-protocol.md`).

## Method

- Latency, per key, on the application's own monotonic clock: `key` is when the input reached the app (`ui_key`, or the `send_input` write with `--inject pty`), `echo` is when the first pty output after it was fed to the terminal grid, `present` is when the next frame finished `queue.present`. The tables give `echo - key` and `present - key`. 300 keys per run, random letters, a random 20-60 ms pause between keys, an Enter every 40 keys. `--mode cat` echoes through the tty line discipline of `cat > /dev/null` (no program in the loop); `--mode shell` echoes through the user's zsh with starship (real zle round trip).
- `--inject key` goes through `ui_key`, which asks for a redraw right after the key, and the redraw pumps the pty about 1 ms later. That flatters the old loop. `--inject pty` writes to the pty without a redraw and is the case of output that nobody asked a redraw for (a program printing, an agent working, and also the echo of a real key, because the real key handler does not wait for the shell either). The honest "before" for typing is therefore the `shell / pty` row.
- Throughput: the time from typing `cat FILE; echo MK$((20+2))` until the marker is on the screen, with a generated 50 MiB file of random 79-column lines (`--payload text`) or of operator-dense code lines (`--payload code`), and `yes | head -n 5000000` (10 MB of 2-byte lines). It includes parsing, grid updates and the frames drawn meanwhile.
- Idle CPU: utime + stime of the process over 20 s with a quiet shell prompt, from `/proc/PID/stat`, plus context switches from `/proc/PID/task/*/status`.
- Binary: `cargo build --release` with `CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 STRIP=false` (the shipped profile has LTO and takes about ten minutes; this one builds in minutes). The unoptimized `target/debug` binary was not used for the numbers: the application crates are opt-level 0 there and its throughput was about 3 times lower.

## Hardware and conditions

- 11th Gen Intel Core i7-1185G7 (4 cores, 8 threads), Intel Iris Xe (TigerLake-LP GT2), 31 GiB, Linux 7.0.0-48, CPU governor `powersave`.
- Compositor: `gnome-shell --headless --virtual-monitor 1280x800` (GNOME Shell 50.1), started by `tools/headless.py`; window 1000x700.
- The machine was loaded by processes that are not part of the test (other builds and agent sessions): load average 25 to 38 on 8 threads during all runs. Absolute numbers are therefore pessimistic and noisy; the comparisons below were interleaved (before, after, before, after) so both sides saw the same load.

## Validity warnings

- A headless compositor has no real vblank, no scanout and no display: `present` is when MonkeyShell handed the frame to the compositor, not when photons changed. The tool does not measure the real keyboard path (compositor, libinput, key repeat), the display pipeline or a high refresh monitor. It does not replace a photodiode or high-speed camera measurement.
- `echo` for `cat` mode is almost zero by construction: the tty line discipline answers inside the `write` call.
- Percentiles over 300 samples: p99 is the 3rd worst sample, so treat it as a rough figure. Throughput is one run per cell (two for the interleaved table); run-to-run variation under this load was about 10 percent.

## Baseline, before any change (release build, ligature code compiled in but off)

Shell mode (zsh + starship), 300 keys, `--inject pty`, two interleaved runs, load 26 to 27:

| | echo median | echo p95 | echo p99 | present median | present p95 | present p99 |
|---|---|---|---|---|---|---|
| before, run 1 | 10.41 ms | 10.88 | 11.36 | 12.36 | 13.93 | 15.41 |
| before, run 2 | 10.40 ms | 10.99 | 11.34 | 12.30 | 13.96 | 14.59 |

The echo arrives just after the 10 ms poll of the event loop (`WAIT_MS`, event handler): the pty was only read on the tick, so every output waited for the next one.

Idle: 0.6 percent of one core, 99 wake-ups per second (the 10 ms poll). Throughput (50 MiB `cat`): 8.9 and 10.4 MB/s; `yes | head`: 3.6 and 3.8 MB/s.

Earlier, non-interleaved baselines of the same code (other `--mode` and `--inject` combinations) are in the table at the end.

## Change 1: wake the loop from the pty, relax the idle poll

`monkeyshell_pty::PtyWatch` is a thread that `poll(2)`s the master fds of all panes and an interrupt socket; when a pane has data it calls `wake::wake()`, which sends a user event through an `EventLoopProxy` (an `EventLoop<AppEvent>`), so `about_to_wait` runs and reads the pty at once. The thread fires once and then waits (at most 25 ms) for `about_to_wait` to report it has drained, so a pty that cannot be read fast enough does not make it spin. The control socket and the single-instance socket also call `wake()` after queuing a request, so an idle loop answers them at once.

With the watcher in place the fallback poll is 40 ms instead of 10 ms when all of these are true: nothing changed for 300 ms, no overlay or modal, no context menu, drag, pressed pointer or touch, no Claude run, no toast, no branch lookup in flight and no pending `ui_sync`/screenshot (`App::relaxed_wait_allowed`). A cursor blink still sets its own earlier wake. Without the watcher (thread could not start) the loop keeps the 10 ms poll. Tests: `monkeyshell_pty/src/watch.rs`, `monkeyshell_pty/tests/watch_pty.rs`, `monkeyshell/src/wake.rs`, `monkeyshell/src/latency_probe.rs`; the soak tester (3 seeds, 150 steps) passes.

After, same interleaved runs (release build of the commit `Prefer an 8-bit ... surface format`, so it includes change 2):

| | echo median | echo p95 | echo p99 | present median | present p95 | present p99 |
|---|---|---|---|---|---|---|
| after, run 1 | 1.34 ms | 2.02 | 2.75 | 3.52 | 5.20 | 5.85 |
| after, run 2 | 1.05 ms | 1.87 | 2.50 | 2.72 | 5.38 | 7.23 |

Echo latency dropped from about 10.4 ms to about 1.2 ms (the shell's own echo time) while the gap between the echo and the presented frame stayed at about 2 ms (the redraw event, a render of about 0.5 ms and the compositor frame callback; not changed).

| | before | after |
|---|---|---|
| idle CPU (one core) | 0.60 % (both runs) | 0.15 % and 0.20 % |
| wake-ups per second at idle | 99.3 | 24.9 |
| `cat` 50 MiB | 8.9, 10.4 MB/s | 9.3, 10.9 MB/s |
| `yes \| head` | 3.6, 3.8 MB/s | 3.6, 4.2 MB/s |

Throughput did not change (the reader still takes at most 64 reads of 4 KiB per tick; the wake only makes the ticks come sooner). The limit is the single thread doing parse, grid update and draw; the earlier unoptimized debug binary gave 5 MB/s. Possible next step: a bigger read per tick or a reader thread, not done because it changes the ordering of output against input and the damage accounting.

## Change 2: surface format

On this machine (Iris Xe, Mesa Vulkan, headless GNOME Shell) the old rule "first non-sRGB format in the list" selected `Rgba16Float`: 8 bytes per pixel, four times the bandwidth of an 8-bit format for each frame and for each screenshot readback. `pipeline::pick_surface_format` now prefers `Bgra8Unorm`, then `Rgba8Unorm`, and keeps the old rule when neither exists. The renderer writes sRGB-encoded values to a non-sRGB format, so the choice does not change gamma.

Color check: the same page (a 32-step truecolor gradient, the 216-color cube, red, green, bold blue, inverse and truecolor text) captured with the old binary (`Rgba16Float`) and the new one (`Bgra8Unorm`), opaque and with `background_opacity = 0.8`: the largest difference in the color region was 1/255 per channel (opaque) and 2/255 (with transparency), which is the rounding of the half floats. Frame cost: `render` (the whole `Renderer::render` call, including `queue.present`) had a median of 0.39 to 0.58 ms in the later runs against 0.42 to 0.80 ms before, inside the noise of this setup. The change is kept because it is free and removes work; it is not claimed as a measured speed-up. `ui_frame_stats` reports `surface_format`.

## Ligatures cost

Microbenchmark (`cargo bench -p monkeyshell_renderer --bench render -- ligature_rows`, one 80-column row of operator-dense code, `Renderer::build_row_styled`, load about 28):

| | off | on |
|---|---|---|
| warm caches (the usual case, a row that is redrawn) | 9.9 us | 14.9 us |
| cold caches (every run shaped for the first time) | 1.5 ms | 2.1 ms |

So with ligatures on, an operator-dense row costs about 5 us more to build when its runs are already cached and about 0.6 ms more the first time a run is seen (two shapings per distinct run, then cached, 4096 runs). Rows without two adjacent symbols or `www` skip shaping and only pay a window scan. Row building is a small part of a frame (`render` median 0.4 to 0.6 ms for the whole window, of which a typed key redraws one row), so the end-to-end change is below the noise: shell mode with ligatures on against off, 300 keys, `--inject key`: echo median 1.91 vs 1.87 ms, p95 3.64 vs 3.71 ms, present median 3.63 vs 3.59 ms; throughput of a 50 MiB file of operator-dense lines: 11.5 vs 10.8 MB/s (on vs off, noise). The 15 percent budget holds end to end; the row-building step alone is above it only on rows made of operators.

The default font, `JetBrainsMono Nerd Font Mono`, has the `calt` feature (checked by the test `the_default_font_declares_the_calt_feature`); `-> => != == >= <= === !== ::` and `//` all substitute glyphs on the grid (`arrows_and_comparisons_ligate_on_the_grid_with_the_default_font`). `www` is not changed by this font. Captures: `docs/design/after-ligatures/`.

## Bottlenecks looked at

- Fixed 10 ms poll of the pty: fixed (change 1). It was the whole of the typing latency of shell echo.
- Idle wake-ups: reduced 4x (change 1). Remaining: the 40 ms fallback poll exists because several producers (git threads, branch lookups, Claude runs, agent detection) are still read by polling; giving each of them a `wake()` would allow a pure `ControlFlow::Wait`. Not done: it touches every producer, and the gain would be from 0.15 percent of a core to near zero.
- `Damage::Full` on selection and `Rgba16Float`: the second fixed (change 2); the first is the known accepted debt in `AGENTS.md` and was not measured separately.
- Frame pacing: `present` is 1.5 to 2 ms after the echo in `--inject pty` mode. It is the redraw event plus `Fifo` presentation; changing the present mode (for example `Mailbox`) was not tried, because it changes tearing and power behavior on the real desktop and cannot be judged in a headless compositor.
- Throughput of large outputs: the 4 KiB x 64 reads per tick bound, see above. Not changed.

## Other baselines (same code before the change, one run each, load 29 to 40)

| mode | inject | echo median / p95 / p99 | present median / p95 / p99 |
|---|---|---|---|
| cat | key | 0.04 / 2.27 / 3.47 | 1.74 / 4.13 / 6.62 |
| cat | pty | 0.07 / 1.85 / 10.15 | 2.19 / 5.87 / 12.48 |
| shell | key | 3.63 / 19.48 / 35.93 | 7.06 / 27.18 / 48.27 |
| shell | pty | 10.93 / 16.77 / 26.16 | 14.18 / 25.21 / 39.70 |

The same combinations after (one run each, load 25): cat/key 0.04 / 3.02 / 5.96 and 2.14 / 8.96 / 17.77; cat/pty 0.03 / 0.37 / 2.23 and 1.93 / 5.28 / 13.94; shell/key 1.87 / 3.71 / 7.67 and 3.59 / 6.80 / 12.82; shell/pty 1.22 / 2.29 / 7.12 and 3.41 / 5.54 / 12.00. In `cat` mode the echo is already instant, so only noise remains.

## Not verified

- Real keyboard to real screen latency on the owner's desktop, with the compositor of the session, vblank and the display.
- Behavior of the 40 ms idle poll with a real touch screen, an input method engine and a plugin that opens overlays; the soak tester exercises overlays, drags, resizes and pastes and passed, but not those.
- The shipped profile (LTO) was not rebuilt for these numbers.
