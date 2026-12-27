# Port multiplataforma de MonkeyShell (Windows y macOS): auditoría, diseño y plan

Fecha: 2026-12-26. Base: v0.7.2, commit 9916103. Estado: propuesta, nada aplicado (incluida la nueva `AGENTS.md`).

## Resumen (8 líneas)

1. El código es Unix-only de forma estructural, no solo en las orillas: PTY (`forkpty`), bucle de E/S (`poll` sobre fds + `UnixStream::pair`), socket de control, instancia única, `/proc` (agentes, SSH, trabajo en primer plano) y permisos `0o600/0o700` están repartidos en ~25 ficheros.
2. Lo que ya es portable: winit 0.30, wgpu 30, glyphon, egui, `arboard`, `toml/serde`, el wrapper VT y la lógica pura. El renderizado en sí no es el problema.
3. El `alacritty_terminal` vendoreado NO trae capa `tty` (no existe `vendored/tty`; solo `grid`, `term`, `event`, `index`, `selection`, `vi_mode`). No hay ConPTY reutilizable ahí: hay que envolver otro PTY, recomendado `portable-pty` (wezterm).
4. El punto más difícil es el "trabajo en primer plano": en Windows no existe `tcgetpgrp`; se resuelve con el árbol de procesos (`sysinfo`/Toolhelp) bajo el PID del hijo y con OSC 133, no con grupos de procesos.
5. Arquitectura propuesta: un crate `monkeyshell_platform` con funciones/traits por `cfg` (pty, procesos, IPC, instancia única, dirs, notificaciones, abrir URL, shells, fuentes), y `monkeyshell_pty` pasa a ser fachada sobre él. Los módulos de la app dejan de importar `nix`/`std::os::unix`.
6. Orden recomendado: Windows primero (mayor base de usuarios, Pebrel ya es Stable ahí, CI gratis, firma accesible), macOS después como Preview. Esfuerzo total realista: ~45-60 días de agente supervisado hasta Windows Preview+macOS Preview con instaladores.
7. Sin hardware propio la calidad solo es defendible con CI en runners reales, humo automático por SO y beta testers; hasta tenerlos, la plataforma se publica como "experimental", nunca "estable".
8. Hay que decidir/pagar: Apple Developer Program (cuenta de pago; precio no verificado aquí, [NO CONFIRMADO] verificar en developer.apple.com/programs), firma de Windows (SignPath Foundation u Azure Artifact Signing, con restricciones geográficas), y testers.

---

## 1. Auditoría del código (hechos verificados con grep/lectura)

Convención: "Hoy" = qué hace; Win/Mac = equivalente; Solución = recomendación. Ruta relativa a la raíz del repo.

### 1.1 PTY y procesos (`monkeyshell_pty`)

| Elemento | Hoy | Windows | macOS | Solución |
|---|---|---|---|---|
| `forkpty`, `execvpe`, `chdir`, `_exit` | `monkeyshell_pty/src/lib.rs:165-179`; pipe CLOEXEC para propagar el errno del exec (163, 182) | ConPTY (`CreatePseudoConsole`, Win10 1809+) | `forkpty` existe (libutil/libc), `execvpe` NO existe en macOS (no es POSIX/BSD) | `portable-pty` en ambos; sustituye el truco del pipe: el error de spawn lo devuelve `spawn_command` |
| `libc::waitpid` en `Drop` y `try_wait` | lib.rs:32-40, 96-106 | `Child::try_wait`/`kill` de portable-pty | idem | la fachada devuelve `ExitStatus` propio (no `ExitStatusExt::from_raw`) |
| `SIGHUP` al soltar, `SIGWINCH` + `TIOCSWINSZ` | lib.rs:31, 217-228 | `MasterPty::resize` (ConPTY redimensiona sin señal) | `resize` de portable-pty | usar solo `resize()`; borrar el `kill(SIGWINCH)` manual |
| `O_NONBLOCK` en el master y `write` que devuelve `Ok(0)` si `WouldBlock` | lib.rs:189, 215-221 | Handles bloqueantes; no hay no-bloqueo en pipes de ConPTY | fd normal | hilo lector dedicado por PTY + canal; escritura por hilo escritor con cola (contrato `Ok(0)` desaparece en Windows) |
| Bucle de eventos por `poll(2)` sobre los fds + `UnixStream::pair` de despertar | `monkeyshell_pty/src/watch.rs:1-75`, `monkeyshell/src/app.rs:230,2347` (`watched_fds: Vec<RawFd>`, `raw_fd()`) | no hay fds ni `poll` | `poll` funciona (kqueue-backed) pero sin `RawFd` portable de portable-pty | cambiar el modelo: cada PTY tiene un hilo lector que empuja bytes a un canal y llama a `wake()`; `PtyWatch` pasa a ser un coordinador de canales. Esto es el cambio de diseño más grande, y también simplifica Linux |
| `tcgetpgrp` y `has_foreground_job` | lib.rs:227-231 | no existe | `tcgetpgrp(master)` funciona (BSD) | ver 1.2 |
| Entorno hijo: `TERM=xterm-256color`, `COLORTERM`, scrub de `KITTY_*` etc. | lib.rs:285-330 (`build_child_envp`) | idéntico con `CommandBuilder::env_remove`; en Windows las variables son case-insensitive | idéntico | mover a `monkeyshell_platform::env`; usar `OsString` sin `as_bytes()` (lib.rs:115,146,151 usan `OsStrExt`) |
| `find_executable` con `mode & 0o111` y `/` en el nombre | lib.rs:110-125 | PATHEXT (`.exe/.cmd/.bat/.ps1`), separador `\`, sin bit de ejecución | bit `x` | crate `which` |
| `FALLBACK_SHELL = "/bin/sh"`, `$SHELL` | lib.rs:45, 133; `monkeyshell/src/app.rs:256`; `session.rs:328` | `%COMSPEC%`/pwsh/powershell | `/bin/zsh` (default desde Catalina) | ver 3.4; `resolve_shell` recibe candidatos por SO |
| `shell_spec`: login con `argv0 = "-zsh"` | lib.rs:81-94 | no aplica | `-l` o `argv0` con guion; macOS abre login shells por defecto en Terminal.app | en macOS login shell por defecto (PATH de Homebrew sale de `/etc/paths` y `.zprofile`); en Windows no hay login |

Veredicto sobre `alacritty_terminal`: `monkeyshell_vt/src/vendored/` contiene solo `event.rs index.rs selection.rs vi_mode.rs grid/ term/` (comprobado con `ls`). El `tty` upstream (docs.rs lo documenta con targets `x86_64-pc-windows-msvc` y `aarch64-apple-darwin`, consultado 2026-12-26) no está vendoreado. Dos opciones: (a) añadir `alacritty_terminal` 0.25 como dependencia solo para `tty`, pero su `EventedPty` está pensado para su propio `EventLoop` con `polling`, y arrastra un segundo motor VT inutilizado; (b) `portable-pty`. Recomendación: (b). No se toca el vendored.

### 1.2 Trabajo en primer plano, agentes, SSH, hijos

| Elemento | Hoy | Windows | macOS | Solución |
|---|---|---|---|---|
| `foreground_pgid` → `read_foreground(/proc)` | `monkeyshell/src/agent_detect.rs:56-98` (lee `/proc/<pid>/cmdline`, `stat`, recorre `/proc` para `find_group_member`); `session.rs:200` pasa `Path::new("/proc")` | no hay `/proc`; ConPTY no expone el proceso en primer plano | no hay `/proc`; `proc_pidinfo`/`sysctl KERN_PROCARGS2` | trait `ProcessInspector { fn foreground(&self, pty) -> Option<ForegroundProc>; fn parent(pid); fn cwd(pid); fn children(pid) }`. Linux: actual. macOS: `tcgetpgrp` + `sysinfo`. Windows: heurística, ver abajo |
| `has_foreground_job` (confirmar cierre) | `monkeyshell_pty/src/lib.rs:227` | hijo "hoja" del árbol: si el shell tiene descendientes vivos, hay trabajo | `tcgetpgrp != child` | árbol de procesos con `sysinfo` en Windows |
| Padre/cwd de procesos para duplicar sesión SSH | `monkeyshell/src/ssh_launch.rs:133-148` (`/proc`), `ui_panels.rs:259-261` (`/proc/<pgid>/cmdline` y `comm`) | `NtQueryInformationProcess` vía `sysinfo` da cmdline; cwd es difícil | `sysinfo` da cwd y cmdline | funciones del trait; si no se puede, degradar (no ofrecer "duplicar sesión") |
| Hook `monkeyshell-agent-status` usa `/proc` para el PID padre | `monkeyshell/src/agent_status_cmd.rs:154-159`; `tools/monkeyshell-agent-status` | `sysinfo::Process::parent()` | idem | mismo trait |
| `/proc/self/status`, `/proc/self/fd` (métricas) | `monkeyshell/src/ui_control.rs:124,132` | `GetProcessMemoryInfo`/`GetProcessHandleCount` | `task_info` | `sysinfo` para RSS; el recuento de fds se omite fuera de Linux (campo `Option`) |
| `monkeyshell_panel`: `libc::killpg` y `CommandExt` | `monkeyshell_panel/src/lib.rs:515-622`; `/proc/<pid>/stat` en test 1121 | Job Object con `KILL_ON_JOB_CLOSE` | `setpgid`+`killpg` (igual que Linux) | trait `ChildGroup` (spawn en grupo, matar árbol); Windows: `windows-sys`/crate `win32job` |
| Detección de agentes por OSC 133 y señales | ya independiente de `/proc` salvo lo anterior | igual | igual | priorizar la vía por marcas OSC, que es portable |

Cómo conocer el proceso en primer plano de un ConPTY: [NO CONFIRMADO] no hay API pública; las implementaciones serias (WezTerm usa `LocalProcessInfo` con Toolhelp snapshot sobre el PID del hijo; Windows Terminal no lo expone). Hacerlo con el árbol: raíz = PID del hijo del PTY; el "primer plano" es el descendiente más reciente hoja con consola. Es una heurística, no un contrato: documentarlo y probarlo con `ping -t`, `pwsh`, `ssh`.

### 1.3 IPC, instancia única, permisos

| Elemento | Hoy | Windows | macOS | Solución |
|---|---|---|---|---|
| Socket de control UNIX con `SO_PEERCRED` | `monkeyshell/src/control_socket.rs:3,10,75-125` (`getsockopt(PeerCredentials)`, `peer_uid`) | AF_UNIX existe en Win10 17063+ pero sin credenciales de par; named pipes con ACL | `LOCAL_PEERCRED` / `getpeereid`, `nix` solo expone `LocalPeerCred` en BSD/macOS | `interprocess` 2.x (`local_socket`: UDS en Unix, named pipe en Windows; docs consultadas 2026-12-26, trae `PeerCreds`; [NO CONFIRMADO] qué plataformas lo implementan). Autenticación: en Unix par = mismo UID; en Windows pipe con DACL solo del SID del usuario (`PIPE_REJECT_REMOTE_CLIENTS`) + token en ruta de 0600 para defensa en profundidad |
| Instancia única: `flock`, `main.sock`, rename atómico, inodo | `monkeyshell/src/single_instance.rs:3-13,120-165` (`Flock`, `MetadataExt::ino`, modos 0o600/0o700) | mutex con nombre (`CreateMutex`) o `LockFileEx`; pipe con nombre fijo por usuario | `flock` vale | `fs4`/`fd-lock` para el lock + `interprocess` para el canal; la lógica del "inodo" (anti-secuestro) se sustituye por el lock mantenido |
| Rutas `XDG_RUNTIME_DIR`, `~/.local/state`, `/tmp` | `control_socket.rs:96-101`, `clipboard_image.rs:217-219`, `ui_control.rs`, `agent_attention.rs:190`, `agents_panel.rs:51` | `%LOCALAPPDATA%\monkeyshell\run` (no existe un runtime dir por usuario) | `$TMPDIR` (por usuario, `/var/folders/...`) o `~/Library/Caches` | `directories`/`dirs` + `runtime_dir()` en `monkeyshell_platform`; en Windows `%LOCALAPPDATA%\monkeyshell\run` con ACL heredada del perfil |
| Permisos `mode(0o600)`, `0o700`, `O_NOFOLLOW` | `saved_layouts.rs:3,179`, `monkeyshell_config/src/lib.rs:3,957`, `ui_control.rs:183-188`, `clipboard_image.rs:2`, `single_instance.rs:133-139`, `monkeyshell_plugin/src/archive.rs:5,149,187` | los modos son no-ops; la seguridad es el ACL del directorio del perfil | idem Linux | función `write_private(path, bytes)` y `create_private_dir`; en Windows no-op documentado (el perfil ya es por usuario). Aquí hay que ser honestos en `SECURITY.md` |
| `uid` actual y `/dev/urandom` | `clipboard_image.rs:276-281` | no hay uid; usar `getrandom` | `getrandom` | crate `getrandom` |
| `config_reload.rs` usa `MetadataExt` (inodo) | `monkeyshell/src/config_reload.rs:1,20` | `last_write_time`+tamaño | inodo vale | firma de cambio = (mtime, len) o hash; (esta ola ya lo está tocando: ver sección 6) |
| Bit ejecutable de plugins | `monkeyshell_plugin/src/archive.rs:101,149,187`; `monkeyshell/src/plugins.rs:269-312` | extensión (`.exe/.ps1/.cmd`) | bit `x` | manifiesto declara el comando por SO (`command.windows`, `command.macos`) |

### 1.4 Rutas, HOME, config

- `dirs_config_path()` devuelve `$HOME/.config/monkeyshell/monkeyshell.toml` (`monkeyshell/src/main.rs:986-989`). `HOME` no existe en Windows. Se lee `HOME` en `main.rs:987`, `app.rs`, `session.rs:328`, `plugins.rs:269`, `agent_attention.rs:190`, `agents_panel.rs:51`, `lib.rs:113` de pty. Todo debe pasar por `platform::home_dir()`.
- `~` en `expand_working_directory` (pty `lib.rs:96-108`) asume `/`.
- Decisión recomendada (sección 3.6): convenciones nativas por SO con migración; en Linux se mantiene intacto.

### 1.5 Entorno gráfico y utilidades de escritorio

| Elemento | Dónde | Windows | macOS | Solución |
|---|---|---|---|---|
| `WindowAttributesExtWayland::with_name` (rompe la compilación fuera de Linux) | `main.rs:71`, `event_handler.rs:19` | no existe | no existe | `#[cfg(all(unix, not(target_os="macos")))]` solo ahí; en Windows `with_taskbar_icon`/AppUserModelID; en macOS no hay equivalente |
| `notify-send` | `main.rs:344-351` | `notify-rust` (toast WinRT; requiere AUMID, si no lo muestra como "PowerShell" en dev) | `notify-rust` usa `mac-notification-sys`, y desde un binario sin bundle puede fallar [NO CONFIRMADO] | `notify-rust` tras trait `Notifier`; Linux conserva `notify-send` como fallback |
| `xdg-open` | `main.rs:484` | `opener` (`ShellExecuteW`) | `opener` (`open`) | crate `opener` |
| `wl-paste`/`xclip` para imágenes del portapapeles | `monkeyshell/src/clipboard_image.rs:268-290` (ya aislado en `mod linux`; tests 492-551) | `arboard::get_image` (RGBA) → codificar PNG | `arboard::get_image` | `arboard` con `image-data` para Win/Mac, y `mod linux` queda. Ojo: `Cargo.toml` pone `arboard` con `default-features=false` + `wayland-data-control`; en Win/Mac habilitar `image-data` por `[target.'cfg(...)'.dependencies]` |
| `bell.rs`: `canberra-gtk-play`, `paplay`, `/usr/share/sounds/...` | `monkeyshell/src/bell.rs:11,47-63` | `MessageBeep`/`winmm PlaySound` | `NSBeep` o `afplay /System/Library/Sounds/Tink.aiff` | por SO |
| `gsettings` (modo claro/oscuro, install.sh `--set-default`) | `install.sh`; `appearance.rs` no lo usa (comprobado: cero `Command::new`) | `winit::Window::theme()` ya da el tema (winit 0.30 `ThemeChanged`) | idem | usar `Window::theme()` de winit |
| `curl` + tar.gz `x86_64-linux` para `update` | `monkeyshell/src/update_cmd.rs:55-114,201` | `.zip` y `x86_64-windows-msvc` | `aarch64-apple-darwin`; actualizar un `.app` firmado difiere | `update` por SO (sección 4, Fase 3); en Windows reemplazo diferido (no se puede sobrescribir el exe en ejecución: renombrar a `.old`) |
| `exe.starts_with("/usr")` para detectar instalación de sistema | `update_cmd.rs:118` | `%ProgramFiles%` | `/Applications`, Homebrew | `InstallKind` por SO; si lo gestiona un gestor de paquetes (winget/brew), `update` solo avisa |
| `tools/headless.py` y `tools/test-desktop.sh` | `tools/headless.py:1-20` (`gnome-shell --headless`, `weston`, `cage`, `setsid`) | no aplica; alternativa: sesión interactiva del runner de CI (los runners `windows-latest` tienen escritorio) | ídem; los runners macOS tienen sesión gráfica | el arnés `ui_screenshot` por el socket de control sigue valiendo; solo cambia cómo se arranca el display (ver sección 5) |
| `install.sh`, `assets/monkeyshell.desktop`, `packaging/build-deb.sh`, `packaging/aur/` | raíz | instalador | `.app`+`.dmg` | no se tocan; se añaden `packaging/windows/`, `packaging/macos/` |

### 1.6 Fuentes y texto

- Por defecto `"JetBrainsMono Nerd Font Mono"` (`monkeyshell_config/src/lib.rs:270,300,657`) y también literal en `monkeyshell_renderer/src/lib.rs:3187,3311,3409` y tests de `monkeyshell_config/tests/load.rs:30,160,184`.
- `glyphon::FontSystem::new()` (`monkeyshell_renderer/src/lib.rs:435`): cosmic-text carga fuentes del sistema con `fontdb::Database::load_system_fonts()`. `fontdb` tiene rutas de sistema para Linux, Windows (`C:\Windows\Fonts`, `%LOCALAPPDATA%\Microsoft\Windows\Fonts`) y macOS (`/Library/Fonts`, `/System/Library/Fonts`, `~/Library/Fonts`) [NO CONFIRMADO leyendo el código de fontdb en esta sesión; verificar con un test de humo en CI que `FontSystem::new()` encuentra "Consolas"/"Menlo"]. No hay dependencia de `fc-list` en el código (sí en notas de `AGENTS.md`).
- Riesgo real: nadie en Windows/macOS tiene JetBrainsMono Nerd Font. Solución: embebido en el binario `JetBrainsMono Nerd Font Mono` (licencia OFL; ~2 MB regular+bold) con `font_system.db_mut().load_font_data(...)`, y cadena de fallback por SO: Windows `Cascadia Mono`, `Consolas`; macOS `Menlo`, `SF Mono`; Linux la actual. El fallback de símbolos (Nerd Font) y emoji: `Segoe UI Emoji` / `Apple Color Emoji`; swash/cosmic-text renderiza color solo si el atlas lo soporta [NO CONFIRMADO]; probar.
- `monkeyshell_ui/src/fonts.rs` ya embebe Ubuntu Sans para egui: portable.

### 1.7 winit / wgpu / entrada

- `wgpu::Instance::new(InstanceDescriptor::new_without_display_handle())` (`monkeyshell_renderer/src/lib.rs:383`): backends por defecto (Vulkan/DX12/Metal), sin forzar Vulkan. `pick_surface_format` (`pipeline.rs:6-11`) prefiere sRGB y cae a no-sRGB: lógico en todos. `reconfigure_alpha_mode` (`pipeline.rs:75-82`): `PreMultiplied` no existe en DX12 salvo vía DirectComposition; en Windows lo habitual es `Opaque`/`PostMultiplied` [NO CONFIRMADO]; la transparencia de fondo (`with_transparent(true)`, `event_handler.rs:18`) es el feature más probable que falle en Windows y macOS. Plan: probar, y si no, degradar `background_opacity` a 1.0 con aviso.
- Atajos: `key_input.rs:120-127` ya acepta `super`; `ModifiersState::SUPER` es Cmd en macOS y la tecla Windows en Windows. Hoy los atajos por defecto usan Ctrl+Shift+X (convención Linux). En macOS Cmd+C/V/T/W/N deben ser los atajos; Ctrl+C debe seguir siendo SIGINT. En Windows Ctrl+C copia solo con selección (Windows Terminal), si no interrumpe; Ctrl+V pega.
- macOS: `Option` como Alt: winit 0.30 expone `WindowExtMacOS::set_option_as_alt(OptionAsAlt)` (docs consultadas 2026-12-26); la preferencia debe ser configurable (`left`/`right`/`both`/`none`), porque sin ella no hay Alt+. ni acentos a la vez. Barra de menú: winit no la crea; para un mínimo (Cmd+Q, Cmd+H, Cmd+, ) hace falta `muda` (crate de menús de tauri) [NO CONFIRMADO su integración con winit 0.30].
- Windows `AltGr` se reporta como Ctrl+Alt; el parser que convierte teclas a bytes (`key_input.rs:137-181`, regla `control_key() && !alt_key()`) debe tratar Ctrl+Alt con texto no vacío como AltGr, o los teclados ES/DE/FR no podrán escribir `@`, `\`, `{`. Este es un bug seguro si no se atiende.
- IME: `ime.rs` usa `winit::event::Ime`, portable; en Windows y macOS la posición de la ventana de candidatos se fija con `set_ime_cursor_area` (verificar que ya se llama).

### 1.8 Tests que asumen Linux

~60 ocurrencias de `#!/bin/sh`, `PermissionsExt::from_mode`, `symlink`, `/bin/sh`, `/bin/bash`, `sleep`, `/proc`, `/tmp` en: `session.rs:451-667,790-800`, `agent_detect.rs:569,597`, `agent_status_cmd.rs:169`, `bell.rs:156`, `plugins.rs:287-311,591,714`, `plugin_cmd.rs:213-399`, `palette.rs:331-362`, `ssh_launch.rs:368-370`, `git_changes.rs:1021,1306`, `completion/sources/git.rs:173`, `completion/sources/paths.rs:195,220`, `drop_paste.rs:99-170`, `monkeyshell_panel/src/lib.rs:332-1156`, `monkeyshell_plugin/src/archive.rs:299-337`, `monkeyshell_pty/tests/*` (`spawn_echo`, `foreground_job`, `reap_on_drop`, `common/mod.rs:51`), `monkeyshell/tests/e2e_shell_session.rs`, `test_support.rs:143`. Estrategia: `#[cfg(unix)]` en esos tests/módulos de test (Fase 0) y un duplicado `#[cfg(windows)]` mínimo con `cmd /c` o `pwsh -c` solo para el humo. Los tests de lógica pura (parsing, layout, render CPU) deben correr en los tres SO sin cambios.

### 1.9 Empaquetado y CI actuales

`ci.yml`: solo `ubuntu-24.04`, instala `libwayland-dev` etc.; `release.yml`: solo `ubuntu-24.04` (tag `v*` en main), tarball `x86_64-linux`; `.deb` por `packaging/build-deb.sh`; AUR en `packaging/aur/`. Todo conservado.

---

## 2. Investigación externa (fechas de consulta: 2026-12-26)

| Tema | Hallazgo | Fuente | Estado |
|---|---|---|---|
| Pebrel (referencia) | Windows 10 1809+/11 x64 y ARM64: instalador `-setup.exe` + zip portable, **Stable**. macOS 14+ arm64/x64 `.dmg`, **Preview**, firmado ad-hoc ("Open Anyway"). Linux `.AppImage/.deb/.tar.gz`, Android `.apk`: Preview. Ninguna "experimental" | github.com/Kuddev/pebrel (README) | verificado |
| `alacritty_terminal::tty` | Existe en 0.25.1 con targets Windows MSVC y Apple; módulos `Options/Pty/Shell`, traits `EventedPty`; el vendoreado no lo incluye | docs.rs/alacritty_terminal/0.25.1 + `ls` local | verificado |
| `portable-pty` | `native_pty_system()`; en Windows usa ConPTY (`win::conpty`); `process_group_leader` solo `#[cfg(unix)]` | docs.rs/portable-pty (0.9.0) | verificado en fuente; el README oficial dio 404 |
| ConPTY, trampas | ConPTY no reenvía todas las secuencias, las puede reordenar y cachea el grid (Warp acabó bifurcando ConPTY y vacía los OSC propios inmediatamente); WezTerm: ConPTY elimina el subrayado ondulado; WezTerm y Windows Terminal usan "Win32 input mode" (`allow_win32_input_mode`, por defecto activo) | warp.dev/blog/building-warp-on-windows, wezterm.org/faq, wezterm.org/config/lua/config/allow_win32_input_mode | verificado en resultados de búsqueda (no leí los textos completos); implicación: OSC 133 propio puede perderse u ordenarse mal en Windows |
| IPC | `interprocess` 2.4.11: `local_socket` = UDS en Unix, named pipes en Windows, nombres con espacio de nombres (`GenericNamespaced`) o ruta; expone `PeerCreds` | docs.rs/interprocess | verificado; qué SO rellenan `PeerCreds` [NO CONFIRMADO] |
| Instancia única | `fd-lock`/`fs4`: no abrí sus docs [NO CONFIRMADO]; ambos usan `flock`/`LockFileEx` | memoria | [NO CONFIRMADO] |
| winit macOS | `set_option_as_alt`/`option_as_alt` existen en `WindowExtMacOS` 0.30.13 | docs.rs/winit/0.30.13 | verificado; variantes de `OptionAsAlt` no consultadas |
| Runners | Repos públicos: runners estándar gratis y sin consumir cuota. Tarifas de referencia (privados): Linux 0,006 $/min, Windows 0,010, macOS 0,062 | docs.github.com billing | verificado. `macos-13` (Intel) retirado el 2025-12-04; `macos-15-intel` es el sustituto, citado como último x86_64 hasta agosto 2027 por terceros | verificado en parte (blog de GitHub); `macos-latest` = arm64 [NO CONFIRMADO en 2026] |
| Firma Windows | Artifact Signing (antes Trusted Signing) GA en enero 2026; certificados públicos: organizaciones en EE. UU., Canadá, UE y Reino Unido; individuos solo EE. UU. y Canadá (respuesta de Microsoft Q&A de junio 2026) | techcommunity.microsoft.com (anuncio GA), learn.microsoft.com/answers | verificado en resultados; **un individuo en Colombia o fuera de esa lista no puede** |
| Firma Windows, alternativas | SignPath Foundation (OSS gratis), certificados OV/EV de pago, firmado ad-hoc | no consultado | [NO CONFIRMADO] |
| Homebrew | Homebrew 5.0.0 (nov-2025) anunció deshabilitar en septiembre 2026 los casks de `homebrew-cask` que fallen Gatekeeper; 6.0.0 (jun-2026) lo mantiene; sin confirmación oficial del resultado | brew.sh/2025/11/12/homebrew-5.0.0, brew.sh/2026/06/11/homebrew-6.0.0 | implicación: un cask oficial exige firma y notarización; un tap propio no |
| Apple Developer Program | precio y cobertura no aparecieron en la página de comparación | developer.apple.com/support/compare-memberships | [NO CONFIRMADO]: verificar precio anual y que Developer ID + notarización van incluidos |

Aprendizajes de otros ports (lo que documentan WezTerm/Warp/Alacritty), a tener en cuenta sin repetir la investigación: (1) ConPTY es una capa que reinterpreta las secuencias, no una tubería transparente; (2) el modo de entrada Win32 necesita decidir si se activa; (3) Warp documenta la necesidad de vaciar OSC propios; (4) ver sección 4.4 para rutas largas, finales de línea y codificación.

---

## 3. Diseño

### 3.1 Crate `monkeyshell_platform`

Un crate nuevo que NO depende de winit ni de wgpu. Módulos (cada uno con `#[cfg]` interno y un `unsupported.rs` que devuelve `PlatformError::Unsupported("<qué>")` para poder compilar cualquier combinación):

```
monkeyshell_platform/src/
  lib.rs          pub use; PlatformError; Os::current()
  pty.rs          trait PtyBackend + PtySession (portable-pty), spawn/resize/read/write/kill/try_wait/pid
  process.rs      trait ProcessInspector: foreground, parent, cwd, cmdline, children, memory
  ipc.rs          LocalListener/LocalStream + PeerAuth (UID / DACL)
  instance.rs     InstanceLock (flock / LockFileEx) + rendezvous
  dirs.rs         config_dir, data_dir, state_dir, runtime_dir, cache_dir, home_dir
  fs_private.rs   write_private, create_private_dir, is_executable
  notify.rs       Notifier
  open.rs         open_url, reveal_in_file_manager
  clipboard.rs    imagen del portapapeles (arboard en Win/Mac; wl-paste/xclip en Linux)
  shell.rs        detect_shells(), default_shell(), shell_args(login, command)
  integration.rs  inyección de integración de shell (OSC 133)
  fonts.rs        default_font_stack(), fallback de símbolos/emoji
  bell.rs         play_bell()
  keys.rs         platform_shortcut_defaults()
```

Reglas: la fachada es una trait más un tipo `Native`. Los módulos de `monkeyshell` y `monkeyshell_pty` pierden `use nix::*` y `std::os::unix::*`; solo `monkeyshell_platform` los usa. `monkeyshell_pty` conserva su API pública (`Pty`, `SpawnSpec`, `resolve_shell`, `shell_spec`, `PtyWatch`) para no romper a las olas actuales, con implementación delegada.

### 3.2 PTY y eventos (decisión central)

Nuevo contrato (todas las plataformas): cada `Pty` crea un hilo lector que bloquea en `read` y envía `Vec<u8>` por un `mpsc` acotado al `Pane`, y llama a `wake::wake()` (el `EventLoopProxy` ya existe, `monkeyshell/src/wake.rs:10-20`). `Pty::read(buf)` (API actual) pasa a consumir del canal sin bloquear; así `app.rs` apenas cambia. `PtyWatch` se reduce a conservar el estado `pending`/`drained` (debounce de 25 ms actual) sobre el canal. Tener el `watched_fds: Vec<RawFd>` (`app.rs:230`) desaparece. Riesgo: latencia. Hay un bench (`monkeyshell/benches/pty_vt_latency.rs`) y `tools/latency.py`: el criterio es no empeorar más de 1 ms p50 en Linux.

Escritura: cola + hilo escritor, y `write()` devuelve siempre `Ok(len)` tras encolar, con tope de memoria (p. ej. 8 MB, más allá se descarta con aviso, igual que hoy el pegado enorme).

### 3.3 Proceso en primer plano

Trait `ProcessInspector::foreground(&self, pty_pid) -> Option<ForegroundProc{pid, comm, argv}>`: Linux (actual con `/proc`), macOS (`tcgetpgrp(master)` + `sysinfo`), Windows (árbol con `sysinfo`: descendiente hoja más reciente). `monkeyshell/src/agent_detect.rs` pasa a recibir un `&dyn ProcessInspector` en vez de `proc_root: &Path`, lo que además mantiene los tests con árbol falso. Agentes: la clave se complementa con OSC 133 y con lo que declare `monkeyshell-agent-status` (socket, no `/proc`).

### 3.4 Shells por SO e integración OSC 133

- Windows: orden de detección: `pwsh.exe` (PowerShell 7, PATH o `%ProgramFiles%\PowerShell\7`), `powershell.exe` (5.1, siempre presente), `cmd.exe` (`%COMSPEC%`), perfiles de WSL (`wsl.exe -d <distro>` detectados con `wsl -l -q`, salida UTF-16LE: hay que decodificarla), Git Bash (`%ProgramFiles%\Git\bin\bash.exe`). Defecto: `pwsh` si existe, si no `powershell`.
- macOS: `$SHELL` o `/bin/zsh`; login shell por defecto; `PATH` heredado: una app lanzada desde Finder no hereda el PATH del usuario, por eso el login shell.
- Linux: igual que hoy.
- Integración OSC 133: hoy solo hay `shell-integration/zsh-integration.zsh` (carga manual). Se añaden `bash` (`PROMPT_COMMAND` + `PS0`), `fish` (`fish_prompt` / `fish_preexec`), `pwsh` (envolver `prompt` y usar `PSReadLine`) y el mecanismo de inyección automática: zsh con `ZDOTDIR` temporal que hace `source` del original y luego el nuestro; bash con `--rcfile` + `source ~/.bashrc`; fish con `XDG_DATA_DIRS` o `--init-command`; pwsh con `-NoExit -Command ". '<ruta>'"`. Es opt-out (`shell_integration = true`). `cmd.exe` no tiene hooks: sin OSC 133 (la detección es por heurística).
- ConPTY puede reordenar o perder OSC 133 (ver sección 2): la lógica que consume las marcas debe tolerar secuencias ausentes y duplicadas.

### 3.5 Atajos por SO

`platform_shortcut_defaults()` define la tabla base: Linux = actual (Ctrl+Shift+C/V…), Windows = Ctrl+Shift+C/V y Ctrl+V/Ctrl+C con selección, macOS = Cmd+C/V/T/W/N/Q/,/+/-/0. La config de usuario con claves explícitas se respeta tal cual; solo cambian los valores por defecto. Es una tabla, no una ramificación en el código del manejador.

### 3.6 Rutas de configuración: decisión

Propuesta: convenciones del SO, con compatibilidad:

| SO | Config | Datos/estado | Runtime |
|---|---|---|---|
| Linux | `~/.config/monkeyshell` (sin cambio, respeta `XDG_CONFIG_HOME`) | `~/.local/share`, `~/.local/state` | `XDG_RUNTIME_DIR` |
| Windows | `%APPDATA%\monkeyshell\monkeyshell.toml` | `%LOCALAPPDATA%\monkeyshell` | `%LOCALAPPDATA%\monkeyshell\run` |
| macOS | `~/.config/monkeyshell` (decisión: es lo que esperan los usuarios de terminales; Alacritty/WezTerm/Ghostty hacen lo mismo) | `~/Library/Application Support/monkeyshell` | `$TMPDIR/monkeyshell` |

Regla de compatibilidad: si existe `~/.config/monkeyshell/monkeyshell.toml` en cualquier SO, se usa (permite dotfiles compartidos entre máquinas); si no, la ruta nativa. Variable `MONKEYSHELL_CONFIG_DIR` lo sobreescribe todo. La config existente (TOML) no cambia de formato; las rutas absolutas guardadas dentro (perfiles, capas) se resuelven en tiempo de carga. Campos específicos de un SO (`font_family`, `shell`) aceptan un bloque `[platform.windows]`/`[platform.macos]`.

### 3.7 Estado por plataforma (al estilo Pebrel)

| Estado | Significado | Qué se publica |
|---|---|---|
| Stable | CI verde en runner real + humo por SO + ≥3 testers del SO en la última versión + sin bloqueantes abiertos | instalador firmado |
| Preview | CI verde y humo, con testers parciales; fallos conocidos listados | instalador, firma ad-hoc o la disponible |
| Experimental | compila y pasa humo, sin testers | solo artefactos de CI/zip, marcado así en README y en el instalador |

Linux = Stable. Windows y macOS empiezan Experimental; se promueve cuando se cumpla la columna.

### 3.8 Reglas nuevas propuestas para `AGENTS.md` (NO aplicadas)

Sustituir la primera línea ("único target soportado — nada de código condicional para Windows/macOS") por:

> Terminal emulator en Rust. Linux/GNOME/Wayland es el target principal (Stable); Windows y macOS son plataformas soportadas con el estado que indique el README. Lo específico de SO vive solo en `monkeyshell_platform`.

Y añadir a las reglas duras:
- Fuera de `monkeyshell_platform` está prohibido `nix`, `libc`, `std::os::unix`, `std::os::windows`, `/proc`, `/bin/...`, `HOME`, `XDG_*`, `notify-send`, `xdg-open`, rutas con `/` fijas. Un `grep` en CI lo comprueba.
- Todo `#[cfg(target_os = ...)]` se justifica en el mensaje de commit, y cada rama de `cfg` tiene stub que devuelve `PlatformError::Unsupported`, nunca `unimplemented!()`/panic.
- Un cambio de comportamiento observable debe pasar CI en los tres SO antes de integrarse (matriz obligatoria).
- Los tests que lanzan procesos externos usan helpers de `test_support` (comando "eco"/"dormir" portable) o `#[cfg(unix)]` explícito.
- No se promete una plataforma que no tenga estado en el README.
- `tools/` en Python/bash solo puede ser de Linux si lo declara su primera línea; el arnés de humo multi-SO se escribe en Rust (`xtask`) o Python estándar.
- Se mantienen: vendored intocable, cero comentarios, sin atribución de IA, clippy y tests limpios (ahora en los tres SO).

---

## 4. Plan por fases

Esfuerzo en días de trabajo de un agente supervisado: S ≤1, M 2-3, L 4-6, XL 7-12.

### Fase 0 — "Compila en CI" (L, 5 días)

Tareas:
1. Crear `monkeyshell_platform` con `unsupported.rs` y mover ahí, sin cambios de comportamiento, lo de Linux (ficheros de 1.1 a 1.5). Solo mover y envolver.
2. `cfg` en los puntos que no compilan: `main.rs:71`/`event_handler.rs:19` (Wayland), `control_socket.rs`, `single_instance.rs`, `clipboard_image.rs`, `bell.rs`, `update_cmd.rs`, `config_reload.rs`, `saved_layouts.rs`, `monkeyshell_config/src/lib.rs:3`, `monkeyshell_plugin/src/archive.rs`, `monkeyshell_panel/src/lib.rs`. `[target.'cfg(unix)'.dependencies]` para `nix`/`libc`; `arboard` con features por SO.
3. Tests Unix-only bajo `#[cfg(unix)]` (sección 1.8).
4. `ci.yml` con matriz `ubuntu-24.04`, `windows-latest`, `macos-latest` (arm64) y `macos-15-intel` (solo `cargo check`): `cargo check --workspace --all-targets` + `cargo test --workspace --exclude monkeyshell_renderer`. Clippy solo en Linux al principio, luego en los tres.
5. Regla `grep` en CI contra `nix::`, `std::os::unix`, `/proc` fuera de `monkeyshell_platform`.

Salida medible: los tres jobs verdes; `cargo build --workspace` produce `monkeyshell.exe`/binario macOS que, al ejecutarse, imprime `platform not supported yet: pty` con código 2 (error claro, no panic). Conteo de `std::os::unix` fuera de `monkeyshell_platform` y de `#[cfg(unix)]` = 0.
Riesgo: wgpu/winit/egui con features por defecto en runners nuevos; el crate renderer se excluye de tests (ya lo hace `ci.yml`).

### Fase 1 — "Arranca" (XL, 10 días)

Tareas:
1. `portable-pty` tras `PtyBackend`; hilos lector/escritor; `PtyWatch` sobre canales (sección 3.2); `resize`; `try_wait`.
2. `shell.rs`: detección de shells, defecto por SO (`pwsh`/`powershell`; `zsh`).
3. Fuentes: JetBrainsMono Nerd Font Mono embebida + cadena por SO (`fonts.rs`); prueba de que `FontSystem` resuelve "Consolas"/"Menlo".
4. Superficie wgpu: forzar `Backends::DX12|VULKAN` en Windows y `METAL` en macOS (o dejar por defecto), `alpha_mode` con degradación a `Opaque`.
5. Teclado: AltGr, Cmd, `set_option_as_alt`; atajos por SO (3.5).
6. `home_dir`/`config_dir` mínimos para leer la config.
7. `ExitStatus` propio.

Tests: `monkeyshell_pty/tests/spawn_echo.rs` portado con comando portable; `e2e_shell_session.rs` (shell real); prueba de resize; prueba de salida UTF-8 con emoji y `ñ`; bench `pty_vt_latency` en los tres SO (solo informativo en Win/Mac).
Salida medible: en `windows-latest` y `macos-latest`, el binario arranca con ventana (sesión gráfica del runner), ejecuta `echo hola` y el grid contiene `hola` verificado por el socket de control (`ui_screenshot`/dump del grid), código de salida 0; latencia p50 de eco en Linux sin degradar >1 ms.
Riesgo: alto, aquí vive el rediseño de E/S. Entrada del teclado en ConPTY: probar `Ctrl+C`, flechas, `Alt+b`, el modo Win32 input (decidir: desactivarlo con `\e[?9001l` si se detecta, dado que nuestro parser de teclas no lo entiende; [NO CONFIRMADO] qué versión de ConPTY lo emite sin pedirlo).

### Fase 2 — "Usable a diario" (XL, 12 días)

Tareas: portapapeles de texto e imagen (`arboard`), notificaciones (`notify-rust`), abrir URL (`opener`), instancia única + socket de control (`interprocess`, `fd-lock`, auth por SO), rutas (3.6) con migración y `MONKEYSHELL_CONFIG_DIR`, `ProcessInspector` Windows/macOS (agentes, confirmación de cierre, duplicar SSH degradable), IME (`set_ime_cursor_area`), atajos del SO (Cmd/menú mínimo en macOS), bell, tema claro/oscuro por `Window::theme()`, plugins (manifiesto con comando por SO), integración de shell OSC 133 para pwsh/bash/fish/zsh con inyección automática, rutas largas (`\\?\` y manifiesto `longPathAware`), `monkeyshell_panel` con Job Objects.
Tests: contratos por trait con los tres backends (misma suite), `single_instance` con dos procesos, auth de IPC (un proceso de otro usuario/ACL no conecta: en CI solo se puede probar el rechazo con un segundo usuario en Linux/macOS; Windows con pruebas de DACL unitarias).
Salida medible: checklist de la sección 5.3 ejecutada por un tester en cada SO sin bloqueantes; 0 `[NO CONFIRMADO]` abiertos de la sección 2 que afecten a funciones prometidas.

### Fase 3 — "Distribución" (L, 6 días, más esperas externas)

Windows: instalador NSIS o Inno Setup (más simple que WiX/MSI; MSI solo si hay demanda de empresas), zip portable, `winget` (manifiesto en `microsoft/winget-pkgs`), scoop bucket propio; firma según lo que se decida (sección 6). macOS: `.app` (Info.plist, icono `.icns`, `LSUIElement` no), `.dmg` con `create-dmg`, firma Developer ID + `notarytool` + `stapler`, cask en tap propio (`homebrew-monkeyshell`); el cask oficial exige firma/notarización (sección 2). `release.yml` con matriz: `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` (cross-compile con `windows-11-arm` si el runner está disponible [NO CONFIRMADO] o `--target` desde x64), `aarch64-apple-darwin`, `x86_64-apple-darwin`, más el Linux actual; checksums `.sha256` (ya existen para Linux); `monkeyshell update` por SO (`update_cmd.rs:105,201`): nombres de activo con target, descarga con `reqwest`/`ureq` en vez de `curl` (Windows 10 trae `curl.exe`, pero no es contrato), reemplazo diferido en Windows, y no actualizar si lo gestiona winget/brew.
Salida medible: un tag de prueba `v0.8.0-rc1` publica los 5 artefactos de forma reproducible desde CI; instalador instalado y desinstalado limpio en una VM de tester; `monkeyshell --version` correcto; SHA-256 verificados por `update`.
Nota de tiempos: el perfil `release` tarda ~10 min en Linux (LTO fat, `codegen-units=1`, `AGENTS.md`); en macOS/Windows será similar o peor. Con 2 targets macOS y 2 Windows, estimar ~1 h de runner por release: dentro de lo gratis en repo público.

### Fase 4 — Pulido por SO (XL, continuo, ~10 días iniciales)

Windows: ClearType/DPI por monitor, `AUMID` y jump list, "Abrir MonkeyShell aquí" en el menú contextual del Explorador (registro por instalador), WSL (`wsl.exe`, rutas `\\wsl$`), color emoji, rutas UNC, `.lnk`. macOS: menú de la app (`muda`), Servicios, `Cmd+,` preferencias, pantalla completa nativa, Touch Bar no, drag-drop de carpeta sobre el Dock, `open -a`, acentos con IME y `Option`. Ambos: rendimiento (blit presente, `PresentMode`), accesibilidad básica, localización.

### Esfuerzo total

| Fase | Esfuerzo | Días |
|---|---|---|
| 0 | L | 5 |
| 1 | XL | 10 |
| 2 | XL | 12 |
| 3 | L | 6 |
| 4 | XL | 10 |
| Total | | ~43 de agente, ~55-60 con revisión humana y esperas (cuentas, firma, testers). Windows y macOS comparten Fases 0-1-2 casi enteras; macOS añade ~8 días propios (menú, Option, firma/notarización) y Windows ~10 (ConPTY, shells, instalador). |

---

## 5. Cómo se prueba sin hardware

### 5.1 CI en runners reales
`windows-latest`, `macos-latest` (arm64) y `macos-15-intel` (Intel, para `cargo check` y humo); gratis en repo público sin consumir cuota (docs.github.com, consultado 2026-12-26). Sesión gráfica: los runners de Windows y macOS tienen escritorio, pero la disponibilidad de GPU/superficie wgpu es [NO CONFIRMADO]: wgpu cae a WARP (DX12 software) en Windows y a Metal software en macOS; el humo debe aceptar el adaptador software.

### 5.2 Humo automático por SO (job `smoke`)
1. Arrancar `monkeyshell` con `--shell-command "<cmd eco>"` y socket de control en ruta de `RUNNER_TEMP`.
2. Esperar la instancia (timeout 30 s), pedir `ui_screenshot` y el volcado del grid; afirmar la presencia de la marca.
3. Mandar texto con UTF-8 (`ñ`, emoji), `resize`, y `Ctrl+C` a `ping -t`/`sleep`.
4. Cerrar y verificar código de salida y que no quedan procesos hijo (`sysinfo`).
5. Subir captura como artefacto del job (revisión visual por el dueño en cada PR).
El arnés es el mismo que hoy usa `tools/msui.py`/`ui_control.rs` por el socket, pero lanzado con la sesión del runner en lugar de `tools/headless.py` (que solo existe para Linux con `gnome-shell --headless`; no se porta, se deja para Linux local).

### 5.3 Checklist para beta testers (Windows 10 1809+/11 x64 y ARM64; macOS 14+ arm64 e Intel)
1. Instala, arranca, aparece icono en barra/dock. Desinstala y confirma que no quedan procesos ni ficheros.
2. Abre `pwsh`/`powershell`/`cmd` (Windows) o `zsh` (macOS); `echo ñ ü 日本 😀` se ve bien.
3. `Ctrl+C` interrumpe `ping`/`sleep`; flechas, `Tab`, `Home/End`, `Alt+b/f` funcionan en el shell.
4. Teclado no inglés: escribe `@ \ { } [ ] ~ |` (AltGr en Windows; Option en macOS).
5. Copiar/pegar texto y una imagen; pegado de 1 MB no congela.
6. IME (japonés/chino/emoji picker): el candidato aparece junto al cursor.
7. Abre `vim`/`nano`/`htop` o equivalente (Windows: `nvim`, `less`) y sal; colores 24 bits (`curl` a un script de prueba de truecolor).
8. Dos monitores con DPI distinto: la ventana mantiene el tamaño de celda.
9. Segunda invocación `monkeyshell` abre pestaña/ventana en la instancia existente.
10. Notificación de agente terminado y enlace clicable abre el navegador.
11. Config: crear el fichero en la ruta indicada, recarga en caliente, valor inválido no rompe.
12. Rendimiento: `cat` de un fichero de 100 MB termina sin congelar; reportar tiempo.
13. Cerrar con trabajo en primer plano pide confirmación.
14. Windows: `wsl` abre una distro, rutas `\\wsl$`; macOS: sin Gatekeeper rojo (versión notarizada).
Los testers reportan SO/versión, GPU, CPU y el log (`monkeyshell --diagnostics` [no existe aún: crearlo en Fase 2]).

### 5.4 Qué NO se puede probar
Nunca se verá sin hardware real: DPI mixto, IME real, teclados no ES/EN, SmartScreen/Gatekeeper reales, rendimiento en GPU integradas, WSL. Por eso Experimental hasta tener testers.

---

## 6. Costes, decisiones y riesgos

| Decisión/pago | Opciones | Recomendación |
|---|---|---|
| Apple Developer Program (cuenta anual de pago; precio [NO CONFIRMADO]: confirmar en developer.apple.com/programs) | pagarla, o macOS sin firma (ad-hoc, "Open Anyway", como Pebrel) | publicar macOS Experimental ad-hoc primero; pagar solo si hay tracción y testers (sin Developer ID no hay cask oficial ni Gatekeeper limpio) |
| Firma de Windows | Artifact Signing (restringido por país: individuos solo EE. UU./Canadá; organizaciones EE. UU./Canadá/UE/UK), SignPath Foundation [NO CONFIRMADO], certificado OV/EV de pago, sin firma | verificar elegibilidad del país del dueño antes de comprometer fechas; sin firma SmartScreen avisa y la reputación se acumula lentamente; Stable en Windows exige resolverlo |
| Máquinas | VM Windows local en Linux (licencia de evaluación, sin GPU), Mac en la nube de alquiler, o solo CI + testers | CI + 3-4 testers; una VM Windows sirve para ConPTY y teclado, no para GPU/IME |
| Testers | comunidad, amigos, discord | mínimo 2 por SO antes de Preview |
| Tiempo de mantenimiento | cada release ×3 SO | bloquear regresiones con CI obligatorio en los tres |

Riesgo de calidad: prometer una plataforma que no se puede probar produce el peor resultado posible (usuarios que no pueden escribir `@`, cierres con trabajo vivo, notificaciones que no salen). Mitigación: estados Experimental/Preview/Stable explícitos en README, instalador e `monkeyshell --version`; ningún "soporta Windows/macOS" sin estado. Segundo riesgo: ConPTY altera el flujo de secuencias, afectando OSC 133, agentes, imágenes y kitty keyboard (ver sección 2); el soporte de Windows heredará limitaciones que no se pueden arreglar en el cliente.

### Orden recomendado: Windows antes que macOS
1. Pebrel marca Windows como único Stable: el mercado ya ve ahí la expectativa.
2. Tiene la base de usuarios de escritorio más grande y la fricción más baja: los runners son gratis, el instalador no exige cuenta de pago (la firma sí es el cuello de botella).
3. Las dos fases difíciles (rediseño de E/S y `ProcessInspector`) obligan a resolver el caso peor (sin PTY POSIX); lo que sobrevive a Windows también sirve en macOS, que es POSIX y casi gratis tras Fase 1 (`portable-pty` y `tcgetpgrp`).
Contraargumento honesto: macOS es mucho más barato de compilar y portar que Windows (POSIX), y la audiencia de desarrolladores/terminal es fuerte. Solución: Fases 0-1 se hacen para los dos a la vez (la matriz de CI cubre ambos); la distribución de macOS (Fase 3) espera a decidir la cuenta Apple; la de Windows a decidir firma.

### Qué del trabajo de las olas actuales hay que rehacer
Verificado en `git status` (hay ficheros modificados ahora mismo: `agent_detect.rs`, `agents.rs`, `agents_panel.rs`, `app.rs`, `cli.rs`, `context_menu.rs`, `event_handler.rs`, `labels.rs`, `main.rs`, `README.md`, …) y en los últimos commits (config diagnostics, SSH hosts, OSC 133):
- Config en caliente: `config_reload.rs:1,20` usa `MetadataExt` (inodo). Hacerlo con (mtime, len)/hash desde el principio, y observar la ruta con `notify` (portable) en vez de comparar inodos; usar `dirs_config_path()` pero a través de `platform::config_dir()`.
- SSH: `ssh_launch.rs:133-148` (`/proc`), `ssh_hosts.rs` (lee `~/.ssh/config`, HOME; en Windows `%USERPROFILE%\.ssh`; OpenSSH viene en Windows 10 1809+). Rehacer la detección de "sesión SSH del panel" sobre `ProcessInspector`, y el lanzamiento con `ssh` por PATH (`which`), no `/usr/bin/ssh`.
- Autocompletado: `completion/proc.rs`, `sources/git.rs`, `sources/paths.rs:195-220`, `sources/cargo.rs`, `sources/kube.rs`: separadores `/`, `$HOME`, `~`, tests con `#!/bin/sh` y `symlink`. Hacer las rutas con `Path`/`OsStr` y el `HOME` por `platform::home_dir()`; en Windows el comando de la fuente (`git`, `kubectl`) se resuelve con `which`; escape de rutas (`completion/escape.rs`) depende del shell (PowerShell escapa con `` ` ``/comillas simples, no con `\`).
- Todo test nuevo de esas olas con `#!/bin/sh`/`PermissionsExt` debería entrar con `#[cfg(unix)]` desde ya.
Se recomienda pedir a esas olas el contrato: nada nuevo de `nix`/`libc`/`/proc` fuera de los módulos que ya los tienen; lo que añadan se reubica a `monkeyshell_platform` en la Fase 0.

---

## Checklist final

- [ ] Decidir y registrar el orden (Windows primero) y el estado inicial (Experimental) en el README.
- [ ] Verificar el país del dueño para Artifact Signing/SignPath; decidir firma de Windows.
- [ ] Decidir si se paga Apple Developer Program (precio a confirmar en Apple) y cuándo.
- [ ] Conseguir ≥2 testers de Windows (x64, y ARM64 si es posible) y ≥2 de macOS (arm64 e Intel).
- [ ] Aprobar y aplicar las reglas nuevas de `AGENTS.md` (sección 3.8) al terminar las olas actuales.
- [ ] Pedir a las olas actuales el contrato de portabilidad (sección 6, "qué rehacer").
- [ ] Fase 0: crate `monkeyshell_platform`, `cfg`, tests Unix marcados, matriz de CI en verde.
- [ ] Fase 1: `portable-pty`, hilos lector/escritor, shells por SO, fuentes embebidas, teclado AltGr/Cmd/Option, humo en los 3 SO.
- [ ] Fase 2: portapapeles, notificaciones, URL, instancia única, IPC con auth por SO, rutas, procesos, IME, integración de shell.
- [ ] Fase 3: instaladores, firma, winget/scoop/tap Homebrew, `release.yml` con matriz, `update` por SO.
- [ ] Fase 4: pulido por SO.
- [ ] Verificar los [NO CONFIRMADO]: `fontdb` en Win/Mac, `PeerCreds` por SO, `fd-lock`/`fs4`, `muda`, alpha mode DX12/Metal, GPU en runners, precio Apple, SignPath.
- [ ] Publicar la política de estado por plataforma (3.7) y no subir de estado sin cumplir su columna.

## Decisión del dueño (2026-12-26): coste cero

El dueño no quiere gastar dinero en este proyecto por ahora: sin cuenta de Apple Developer, sin certificado de firma de Windows, sin máquinas ni servicios de pago. Consecuencias que sustituyen a lo que el resto del documento supone en la Fase 3:

- **Sin firma ni notarización.** Todos los binarios de Windows y macOS salen sin firmar y se rotulan Experimental hasta que haya probadores. macOS en Apple Silicon exige al menos una firma ad hoc, que es gratuita (`codesign --sign -`); el enlazador de Rust ya la aplica a los binarios arm64.
- **Windows gratis:** `.zip` portátil en la release, bucket de Scoop propio (`SimioDev/scoop-monkeyshell`) y manifiesto de `winget` por PR a `microsoft/winget-pkgs` (gratuito, sin firma obligatoria). SmartScreen puede avisar al descargar el `.zip` desde el navegador; con Scoop y `winget` el aviso suele no aparecer. SignPath Foundation concede firma gratis a proyectos de código abierto, pero exige reputación del proyecto: se solicitará cuando haya estrellas y usuarios, no antes.
- **macOS gratis:** `.tar.gz` y `.dmg` sin notarizar (`.dmg` con `hdiutil`, sin `create-dmg` de pago) y un tap de Homebrew propio (`SimioDev/homebrew-monkeyshell`) con un cask o una fórmula; lo que se instala con `brew` o `curl` no recibe la marca de cuarentena del navegador, así que Gatekeeper no bloquea. Quien descargue el `.dmg` desde el navegador tendrá que usar clic derecho, Abrir (o `xattr -d com.apple.quarantine`); queda documentado. El cask oficial de Homebrew (exige firma y notarización) queda descartado.
- **CI gratis:** los runners `windows-latest` y `macos-latest` de GitHub Actions son gratuitos para repositorios públicos; se vigila el consumo de minutos y se evitan matrices innecesarias (las pruebas pesadas de GPU solo en Linux).
- **Probadores:** voluntarios sin coste (Discord o issues de GitHub), con la lista de comprobación del documento.
- **Ningún servicio de pago** (nube, relay, firma, dominio): la web sigue en GitHub Pages.
