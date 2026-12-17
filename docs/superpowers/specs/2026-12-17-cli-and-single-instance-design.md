# Lote T2: línea de comandos, instancia única y terminal predeterminado

Fecha: 2026-12-17. Estado: diseño listo para implementar. Sin código tocado.

## Resumen

1. `main()` pasa de ignorar argumentos a un cliente CLI con `clap` (derive) compatible con Terminator: `-e/-x`, `--working-directory`, `-l`, `-p`, `-T`, `-m`, `-f`, `-b`, `--geometry`, `--new-tab`, `--list-*`.
2. Instancia única por socket Unix de rendezvous `$XDG_RUNTIME_DIR/monkeyshell/main.sock` más un `flock` en `main.lock` que decide quién es la primaria y descarta sockets huérfanos sin heurísticas.
3. El cliente reenvía `open` (tab, pane o ventana nueva) con cwd, comando, layout, título y recibe ack JSON; `--wait` devuelve el código de salida del hijo.
4. Integración de escritorio: `.desktop` con acciones, `xdg-terminal-exec`, gsettings y `x-terminal-emulator` (este último exige sudo); foco de la ventana existente en GNOME/Wayland tiene límites reales (ver riesgos).
5. Opciones de ventana (maximizar, pantalla completa con F11, sin bordes, geometría), foco con ratón, soltar archivos con escape seguro de shell e IME/teclas muertas; 14 tareas TDD en orden.

## 0. Hallazgos del código que condicionan el diseño

- `monkeyshell/src/main.rs::main()` (línea ~720): lee `MONKEYSHELL_CONFIG`, carga config, crea `EventLoop`, `App::new(config, path)` y `run_app`. Cero argumentos.
- Una `App` = una ventana (`event_handler.rs::resumed` crea una sola ventana, `Box::leak`). No existe "nueva ventana" dentro de un proceso. Decisión: "nueva ventana" = nuevo proceso (`--new-instance`). No se reescribe `App` a multi-ventana en este lote.
- `App::new` (app.rs:224) crea siempre el pane inicial con `Pane::spawn` (usa `[terminal]`), y lo llaman unos 160 tests. No se cambia su firma: se añade `App::with_launch`.
- `App::new_tab()` (app.rs:2869) y `split_focused()` (app.rs:2268) no aceptan cwd/comando. Hay que parametrizarlos.
- `session.rs`: `launch_spec(&TerminalSettings, env_shell, cwd) -> SpawnSpec` y `spawn_pty` ya existen; `monkeyshell_pty::SpawnSpec::new(program, argv).with_cwd()` permite ejecutar un comando sin shell. Pero `Pane::handle_exit` y el reinicio (`ExitDecision::Restart`) re-lanzan siempre desde `config.terminal`: un pane de `-e` necesita guardar su propio `SpawnSpec` y `exit_action` propio.
- `control_socket.rs`: socket por proceso `control-<pid>.sock`, 0600 dentro de dir 0700, `SO_PEERCRED` contra el uid propio (`peer_is_same_user`, privado hoy). Operaciones `ui_*` opt-in vía `MONKEYSHELL_UI_CONTROL` (commit 17dfc28). Existe `send_input` a cualquier pane: el socket de control ya es "mismo usuario = confianza total", así que un `open` con `argv` no abre una clase nueva de privilegio, pero sí hay que mantener el mismo control de par.
- `winit 0.30.13`. `with_name("monkeyshell","monkeyshell")` ya fija el app_id Wayland (coincide con `StartupWMClass`).
- `clap` ya está en `Cargo.lock` (4.6.9, `clap_builder` 4.6.7, `clap_lex` 1.1.2) pero solo como dependencia de `criterion` (dev, sin `derive`). No hay `clap_derive` en el lock.
- `paste_payload` (main.rs:406) no filtra `ESC[201~` dentro del texto pegado: un texto con ese terminador cierra el bracketed paste antes de tiempo. Aplica al pegado actual y al que se añada en la sección (e). Hallazgo de seguridad separado, ver tarea 13.
- `edition = "2024"`: `std::env::set_var` es `unsafe`. Los tests nuevos reciben directorios por parámetro, nunca mutan el entorno.

## (a) CLI

### Dependencia

`monkeyshell/Cargo.toml`:

```
clap = { version = "4.6", default-features = false, features = ["std", "derive", "help", "usage", "error-context", "suggestions"] }
```

Justificación: ya resuelve a 4.6.9 en el lock; solo añade `clap_derive` y `heck` (`proc-macro2`, `quote`, `syn` ya están por `serde_derive`). Sin `color`, `env` ni `wrap_help` para no sumar `anstream`/`terminal_size`. Condición de aceptación: `cargo audit` limpio con la lista de ignorados actual (`.cargo/audit.toml`, ver SECURITY.md) y `cargo tree -d` sin duplicar `clap`. Si `cargo audit` fallara, plan B: parser manual (~150 líneas, misma tabla de tests de abajo), sin dependencia.

### Sintaxis

```
monkeyshell [OPCIONES] [-e|-x|--execute COMANDO [ARGS...]]
monkeyshell [OPCIONES] -- COMANDO [ARGS...]
```

| Opción | Semántica |
|---|---|
| `-e`, `-x`, `--execute` | Todo lo que sigue (incluidos tokens que empiezan por `-`) es el comando y sus argumentos, sin interpretar. Se ejecuta con `execvp` directo (SpawnSpec), sin shell. `--` es equivalente. Sin argumento tras `-e`: error de uso. No se parte un argumento único por espacios: `-e "ls -la"` falla con "no se encontró `ls -la`; usa `-e sh -c '...'` o `-c`". |
| `-c`, `--shell-command CADENA` | Ejecuta `$SHELL -c CADENA` (la forma explícita de "con shell"). Incompatible con `-e`. |
| `--hold` | El pane se queda mostrando el resultado al salir el comando (exit_action = hold solo para ese pane). Por defecto con `-e`: `close`. |
| `--working-directory DIR`, `--cwd DIR` (acepta `=`) | Directorio inicial. Defecto: cwd del proceso cliente. Si no existe o no es directorio: aviso en stderr y se usa el directorio por defecto de `[terminal]` (no es error, para que "abrir terminal aquí" nunca falle). |
| `-l`, `--layout NOMBRE` | Carga `layouts/NOMBRE.toml` (`saved_layouts::load_layout`). No existe: error (código 4 si lo rechaza la primaria, 2 si se detecta en el cliente). Con `-e`: se ignora el layout y se avisa. |
| `-p`, `--profile NOMBRE` | Perfil de `profiles/NOMBRE.toml` (`monkeyshell_config::load_profile`). La `Config` es global a la instancia: un perfil distinto del activo implica `--new-instance` automáticamente (aviso en stderr). |
| `-T`, `--title TEXTO` | Nombre de la pestaña (`custom_name = true`; el título de ventana ya sigue a la pestaña activa en `desired_window_title`). Pasa por `sanitize_text`. |
| `-m`, `--maximize` | Ventana maximizada (solo instancia nueva). |
| `-f`, `--fullscreen` | Pantalla completa (solo instancia nueva). |
| `-b`, `--borderless` | Sin decoración (solo instancia nueva). |
| `--geometry COLSxFILAS[+X+Y]` o `ANCHOxALTOpx` | Tamaño inicial. La posición `+X+Y` se parsea y se ignora con aviso (Wayland no permite posicionar). |
| `--new-tab` | Fuerza pestaña nueva (es el defecto cuando hay primaria). |
| `--split h\|v` | En la primaria: divide el pane enfocado de la pestaña activa en vez de abrir pestaña. `h` = divisor horizontal. |
| `--new-window`, `--new-instance` | Proceso nuevo con ventana propia; no reenvía. `--no-single-instance` es alias. |
| `--wait` | El cliente no termina hasta que sale el proceso del pane; sale con su código. |
| `--config RUTA` | Sustituye a `MONKEYSHELL_CONFIG` (la opción gana al entorno). |
| `--list-profiles`, `--list-layouts` | Imprimen un nombre por línea (de `list_profiles` / directorio de layouts) y salen 0 sin abrir ventana ni contactar la primaria. |
| `-V`, `--version` | `monkeyshell 0.3.0` (`env!("CARGO_PKG_VERSION")`), sale 0. |
| `-h`, `--help` | Ayuda de clap, sale 0. |

Precedencia de opciones de ventana: `--fullscreen` > `--maximize` > `--geometry`.

### Reglas de `-e` con clap

Campo: `#[arg(short = 'e', visible_short_alias = 'x', long = "execute", num_args = 1.., allow_hyphen_values = true, trailing_var_arg = true, value_name = "COMANDO")] execute: Option<Vec<OsString>>`. Usar `OsString` (rutas no UTF-8). `--` se mapea a un positional `trailing: Vec<OsString>` con `last = true`. Normalizar: `command = execute.or(trailing)`.

`trailing_var_arg` formalmente aplica a positionals; el comportamiento de "todo tras `-e`" depende de `allow_hyphen_values`. Por eso la tabla siguiente es un test obligatorio (tarea 1) y, si clap no la cumple, se sustituye por un pre-escáner propio (recorre `argv`, conoce las opciones que llevan valor, y corta en el primer `-e/-x/--execute/--` en posición de opción):

| Entrada | `command` | resto |
|---|---|---|
| `-e vim a.txt` | `[vim, a.txt]` | defecto |
| `-e ls -la` | `[ls, -la]` | defecto |
| `--cwd /tmp -e ls --cwd x` | `[ls, --cwd, x]` | `cwd=/tmp` |
| `-x sh -c "echo hi"` | `[sh,-c,"echo hi"]` | |
| `-- vim` | `[vim]` | |
| `-e` | error de uso | exit 2 |
| `-e --version` | `[--version]` | no imprime versión |
| `-T t -e htop -p x` | `[htop,-p,x]` | `title=t` |
| `-c "a; b" -e x` | error (incompatibles) | exit 2 |

### Códigos de salida

| Código | Significado |
|---|---|
| 0 | OK (ventana cerrada normalmente, o petición aceptada por la primaria sin `--wait`). |
| 1 | Fallo de arranque (sin GPU, event loop). Ya es el comportamiento actual (`expect` hoy hace panic = 101; se reemplaza por salida 1 con mensaje). |
| 2 | Error de uso (clap, opciones incompatibles, geometría inválida). |
| 3 | La primaria existe pero no respondió en 10 s o el protocolo falló. |
| 4 | La primaria rechazó la petición (layout/perfil inexistente, no pudo lanzar el comando). El mensaje va a stderr. |
| 127 | Con `--wait`: el comando no se encontró. |
| N | Con `--wait`: código del hijo; muerte por señal S = 128+S. |

## (b) Instancia única

### Archivos

Directorio `runtime_base_dir()/monkeyshell/` (reutilizar `runtime_base_dir()` y los permisos 0700 de `control_socket.rs`; moverla a `pub(crate)`).

- `main.lock`: `flock(LOCK_EX | LOCK_NB)` mientras viva la primaria. Contiene el pid (informativo).
- `main.sock`: socket de rendezvous, 0600.
- Se sigue usando `control-<pid>.sock` por proceso para el control; no se toca.

### Elección de la primaria

Algoritmo del cliente (módulo nuevo `single_instance.rs`):

1. `connect(main.sock)`. Si conecta: enviar petición, esperar respuesta (timeout 10 s). Fin.
2. Si `ENOENT`/`ECONNREFUSED`: abrir/crear `main.lock` y `flock(LOCK_EX|LOCK_NB)`.
   - Éxito: soy primaria. Enlazar `main.sock.<pid>` y `rename` sobre `main.sock` (atómico, sustituye un huérfano sin ventana de carrera), `chmod 0600`, arrancar el hilo de aceptación, conservar el `File` del lock en el struct `SingleInstance` (Drop: borrar `main.sock` solo si el inode sigue siendo el propio; el flock se libera solo al morir el proceso, incluso con SIGKILL).
   - `EWOULDBLOCK`: otra está arrancando o viva. Reintentar el paso 1 con espera 25 ms, hasta 3 s en total.
3. Si tras 3 s no hay socket pero el lock sigue tomado: primaria colgada o arrancando muy lento. Comportamiento: arrancar instancia independiente sin registrarse, con aviso en stderr con el pid del lock. No se mata nada.
4. Si conecta pero no hay respuesta en 10 s: exit 3 con "la instancia (pid N) no responde; usa --new-instance". No se reintenta ni se abre otra automáticamente.

Orfandad: un `main.sock` sin proceso detrás implica lock libre (el kernel lo soltó), así que el siguiente cliente toma el lock y lo sobrescribe. No hay `kill -0` ni lectura de pid para decidir. Carrera de dos lanzamientos simultáneos: el que gana el flock es primaria y aplica su propia petición como pestaña inicial; el otro reintenta, conecta y su petición llega como pestaña adicional. Resultado: una ventana, dos pestañas, ambos exit 0.

La primaria llama a `SingleInstance::acquire` en `main()` antes de crear el event loop (el socket existe pronto y las peticiones se encolan en el canal hasta que `App` las atienda; el hilo de aceptación no toca la GUI).

Registro de instancias nuevas: `--new-instance` no toma el lock si ya está tomado. Si el lock está libre (no hay primaria), la instancia nueva se convierte en primaria.

### Protocolo

JSON por líneas, igual que el control socket (un request, un response, `v` obligatorio). Línea máxima 64 KiB (lectura acotada con `take`), timeout de lectura de la línea 2 s en el servidor, par verificado con `peer_is_same_user`.

Petición:

```
{"v":1,"op":"open","target":"tab","cwd":"/home/u/x","argv":["htop"],"shell_command":null,
 "title":null,"layout":null,"profile":null,"split":null,"hold":false,"wait":false,
 "activation_token":"..."}
```

`target`: `tab` | `pane` (con `split`) . No hay `window` en el protocolo: lo resuelve el cliente creando proceso nuevo. Respuesta inmediata: `{"v":1,"ok":true,"result":{"tab_id":3,"pane_id":17,"focused":true}}` o `{"v":1,"ok":false,"error":"...","code":4}`. Con `wait:true`, la primaria mantiene el stream y escribe una segunda línea `{"event":"exit","code":N}` cuando el pane termina (se guarda `WaitReg{pane_id, stream}` en `App`; `handle_exit` lo notifica, y si el pane se cierra sin código, `code:129`). El hilo cliente ya bloqueado en lectura espera sin plazo en esa segunda línea.

Entorno: el hijo hereda el entorno de la primaria, no el del cliente (igual que Terminator y gnome-terminal-server). Consecuencia documentada: `VIRTUAL_ENV`, `PATH` modificada o variables de un script no viajan. Extensión futura posible: campo `env` con lista blanca. No incluida.

### Código en la primaria

- `single_instance.rs`: struct `SingleInstance { requests: Receiver<OpenRequest>, ... }`, `OpenRequest { req: LaunchRequest, reply: Sender<Value>, wait: Option<UnixStream> }`.
- `App` (app.rs): campo `single_instance: Option<SingleInstance>`; `drain_single_instance()` llamado en el mismo sitio que `drain_control_requests` (event_handler.rs:66); `handle_open(req) -> Value` que aplica layout/perfil y abre tab o split.
- `Pane` (session.rs): `spawn_with(rows, cols, config, &PaneLaunch)` donde `PaneLaunch { cwd: Option<PathBuf>, spec: Option<SpawnSpec>, exit_action: Option<ExitAction> }`; guarda `launch: Option<PaneLaunch>` para que `handle_exit` reinicie/mantenga con el mismo comando.
- `features.single_instance: bool` (defecto `true`) en `Features` y en el panel de Preferencias; `--new-instance` lo anula por ejecución.

### Foco de la ventana existente en Wayland

Realidad con winit 0.30:

- Primera ventana: se puede heredar el token del lanzador. `winit::platform::startup_notify::EventLoopExtStartupNotify::read_token_from_env()` lee `XDG_ACTIVATION_TOKEN`/`DESKTOP_STARTUP_ID` y `WindowAttributesExtStartupNotify::with_activation_token` lo pasa al crear la ventana. Tarea 8.
- Ventana ya existente: winit 0.30 no expone `xdg_activation_v1.activate(token, surface)` para una ventana viva (solo `request_activation_token` para pedir tokens), y `Window::focus_window` en Wayland no tiene efecto. Lo que sí hay: `request_user_attention(Some(Informational))`, que ya se usa para la campana urgente (app.rs:3117); en GNOME muestra la notificación "MonkeyShell está listo" y no roba el foco. Es el comportamiento del lote: la pestaña se abre, la ventana se marca como "pide atención" y se llama `set_minimized(false)`.
- El `activation_token` del cliente igualmente viaja en la petición y se guarda para la fase 2.
- Fase 2 (decisión del dueño, fuera de este lote): foco real. Opciones: (i) usar `wayland-client` + `wayland-protocols` con el `display_handle`/`window_handle` de raw-window-handle y llamar `xdg_activation_v1.activate`; unsafe y 2 dependencias; (ii) `org.freedesktop.Application` por D-Bus con `DBusActivatable=true` (GNOME entrega el token y enfoca por sí mismo); exige `zbus` (árbol grande) o libdbus. Sin una de estas dos, en GNOME el foco de la ventana existente queda limitado a la notificación; no se puede prometer más.
- GNOME aplica prevención de robo de foco: un token solo vale si nace de una interacción reciente del usuario. Desde un script en una terminal o un atajo personalizado, el foco puede ser denegado aunque el token exista.

## (c) Integración de escritorio

`assets/monkeyshell.desktop` (y la heredoc de `install.sh`, que hoy usa `Exec=$BIN_DIR/monkeyshell`; se mantiene la ruta absoluta porque la sesión de GNOME puede no tener `~/.local/bin` en `PATH`):

```
[Desktop Entry]
Type=Application
Name=MonkeyShell
GenericName=Terminal
Comment=GPU-accelerated terminal emulator
Exec=<abs>/monkeyshell
Icon=monkeyshell
Terminal=false
Categories=System;TerminalEmulator;
Keywords=shell;prompt;command;commandline;cmd;
StartupNotify=true
StartupWMClass=monkeyshell
Actions=new-window;new-tab;
X-ExecArg=-e
X-TerminalArgExec=-e
X-TerminalArgTitle=--title=
X-TerminalArgDir=--working-directory=

[Desktop Action new-window]
Name=New Window
Exec=<abs>/monkeyshell --new-instance

[Desktop Action new-tab]
Name=New Tab
Exec=<abs>/monkeyshell --new-tab
```

- `Exec` sin `%U`: un terminal no abre archivos; `%U` haría que lanzadores pasaran URIs como argumentos desconocidos y fallase el parseo. No se declara `MimeType` (reclamaría tipos que no gestiona).
- Los ids de acción `new-window`/`new-tab` son los que GNOME reconoce por convención; se escriben así en vez de `NewWindow` (el spec permite cualquier id). Verificar en GNOME real que el menú de clic derecho del dock los muestra (no probado aquí).
- Las claves `X-TerminalArg*`/`X-ExecArg` son las del estándar `xdg-terminal-exec`; revisar la versión del spec antes de fijarlas (no se pudo comprobar sin red en este diseño).

### Terminal predeterminado, qué necesita sudo

| Mecanismo | Sin sudo | Nota |
|---|---|---|
| `xdg-terminal-exec` | Sí | `~/.config/xdg-terminals.list` con `monkeyshell.desktop`. Solo lo respetan las apps que usan esa herramienta. |
| gsettings GNOME | Sí | `gsettings set org.gnome.desktop.default-applications.terminal exec '<abs>/monkeyshell'` y `... exec-arg '-e'`. Lo usan `Ctrl+Alt+T` de Ubuntu y apps legado que consultan esa clave. |
| `x-terminal-emulator` (Debian/Ubuntu alternatives) | No | `/usr/bin/x-terminal-emulator` apunta a `/etc/alternatives`. `update-alternatives` con `--altdir`/`--admindir` bajo `~/.local` es posible pero no afecta a `/usr/bin`, así que no sirve. Hace falta `sudo update-alternatives --install /usr/bin/x-terminal-emulator x-terminal-emulator <abs>/monkeyshell 50` (+ `--set`). Una ruta bajo `$HOME` en alternatives del sistema es frágil. |
| `nautilus-open-any-terminal` | Sí | Se configura con su propia clave gsettings; no se pudo verificar sin red qué argumento envía para un terminal desconocido. Se garantiza compatibilidad aceptando `--working-directory=DIR`, `--working-directory DIR` y `--tab`/`--new-tab`. Verificar a mano. |

`install.sh`: tras instalar, imprimir (no ejecutar) los comandos gsettings y `sudo update-alternatives`, y añadir `--set-default` opcional que ejecuta solo la parte sin sudo (`xdg-terminals.list` + gsettings si `gsettings` existe). Nunca llamar a `sudo` desde el script. `install.sh` debe seguir siendo idempotente y sin comentarios nuevos en código Rust (el script shell sí puede documentar con mensajes impresos).

## (d) Opciones de ventana

Se aplican en `event_handler.rs::resumed` mediante `WindowAttributes`, solo en instancia nueva o primera:

- Maximizado: `with_maximized(true)`.
- Pantalla completa: `with_fullscreen(Some(Fullscreen::Borderless(None)))`. En ejecución, `Window::set_fullscreen`. Nuevo `KeyAction::ToggleFullscreen`, etiqueta "Toggle fullscreen", clave `toggle_fullscreen`, atajo por defecto `F11` (configurable por el mismo mapa de `Keybindings`; hoy los defectos se declaran en `monkeyshell_config/src/lib.rs` ~línea 264). El atajo `F11` debe seguir llegando al programa del pane cuando no hay binding: ya es así por el mecanismo existente; el test cubre que con binding no se envía `\x1b[23~`.
- Sin decoración: `with_decorations(false)`. En GNOME/Wayland no hay decoraciones del servidor; winit dibuja CSD, y con `false` se quitan, pero se pierde el arrastre/redimensionado por borde (no hay otro manejador). Documentar; el ratón con Alt+arrastre no se añade en este lote.
- Geometría: `COLSxFILAS` se traduce con la inversa de `size_to_grid` (nueva `grid_to_size(rows, cols, cell_size) -> (w,h)`) más el relleno de contenido y barra de pestañas. La métrica de celda depende de `scale_factor`, que solo se conoce tras crear la ventana: crear con tamaño provisional, medir (`resumed` ya lo hace) y llamar `request_inner_size(PhysicalSize)`. Límites de seguridad: 2..=1000 columnas, 1..=500 filas. Píxeles: `LogicalSize`.
- Título: ver `--title` en (a).
- No posible en GNOME/Wayland (documentar en README y `--help`): ventana "siempre encima" (`set_window_level` no tiene efecto, GNOME no ofrece el protocolo), posicionar la ventana (`+X+Y`), mover por programa. No se añade `--always-on-top`.

### Foco con ratón

Nuevo ajuste `[terminal] focus = "click" | "sloppy"` (defecto `click`) en `TerminalSettings` y `RawTerminal` (sanitizado, valor desconocido = `click`), selector en `terminal_prefs.rs`. En `event_handler.rs` rama `WindowEvent::CursorMoved`: si `focus == sloppy`, no hay overlay modal abierto, ningún botón pulsado ni selección/arrastre en curso, y `hit_test_pane(rects, x, y)` (layout.rs:425) da un pane distinto del enfocado, llamar a `focus_pane_at` (app.rs:2140). Solo al cambiar de pane (sin trabajo por cada movimiento). `CursorEntered` no se usa: llega por ventana, no por pane. Con zoom de pane activo no cambia el foco.

## (e) Soltar archivos y IME

### Soltar archivos y URLs

Hoy `WindowEvent::DroppedFile(path) => self.import_plugin(&path)` (event_handler.rs:309), y `import_plugin` abre Preferencias > Plugins. Riesgo a verificar primero (tarea 12, paso 0): winit 0.30 documenta `DroppedFile`/`HoveredFile` pero no se pudo confirmar aquí que el backend Wayland los emita; si no los emite, el flujo actual de plugins y esta función no funcionan en GNOME/Wayland. Comprobarlo con un log temporal en una sesión real antes de invertir. Alternativas si no llegan: pegar `text/uri-list` del portapapeles con `Ctrl+Shift+V` (comprobar si `arboard` 3.7 ofrece lista de archivos en Wayland); no hay otra vía en winit 0.30.

Diseño (válido si el evento llega):

1. Función pura `drop_payload(paths: &[PathBuf]) -> Option<String>` en un módulo nuevo `drop_paste.rs`.
2. Cada ruta se cita con comillas simples POSIX: `'` -> `'\''`. Valido en bash, zsh, dash y fish. Rutas unidas con un espacio y un espacio final. URLs `http(s)://` se citan igual.
3. Rutas con caracteres de control (`< 0x20` o `0x7f`, incluidos `\n` y `ESC`) se rechazan: no se pega nada y se muestra aviso. No se intenta `$'..'` (no es portable a fish antiguo).
4. Prioridad: si el archivo termina en la extensión de paquete de plugins que acepta `install_from_archive`, o es un directorio con el manifiesto de plugin, se mantiene `import_plugin`; en otro caso se pega. Regla exacta: probar el manifiesto, no la extensión suelta, para no secuestrar el arrastre de archivos genéricos.
5. Destino: pane bajo `self.mouse_pos` (`hit_test_pane`), si no el enfocado. Se escribe por `paste_payload(bracketed_paste_active, text)`; sin `\r` final. Con la mitigación de la tarea 13 (eliminar `ESC[201~` del texto).
6. Varios `DroppedFile` consecutivos del mismo gesto se acumulan en un búfer y se vuelcan en el siguiente `AboutToWait`/tick (winit emite un evento por archivo).

### IME y teclas muertas

Estado actual: no hay `set_ime_allowed` ni manejo de `WindowEvent::Ime`; los acentos funcionan (si funcionan) porque winit compone con xkb compose y entrega `KeyEvent.text`. Cualquier cambio puede duplicar o romper eso y el protocolo kitty (`kitty_keyboard.rs`, `key_input.rs`).

Diseño conservador:

- Ajuste `[terminal] ime = true|false`. Defecto decidido tras la validación manual de la tarea 14; si aparece duplicación en cualquier prueba, el defecto es `false`.
- Con `ime = true`: `window.set_ime_allowed(true)` al crear la ventana y tras volver el foco.
- `WindowEvent::Ime(Ime::Commit(text))`: escribir `text` en el pane enfocado como texto UTF-8 plano (no bracketed paste), por el mismo canal que el texto de teclado normal, respetando `scroll_on_keystroke`. Con kitty keyboard activo, el texto de un commit se envía como texto plano; el programa que pidió `report all keys as escape codes` no recibe CSI u para IME (limitación documentada).
- `Ime::Preedit(text, cursor)`: guardar `app.preedit: Option<(String, Option<(usize,usize)>)>`; mientras `Some(non-empty)`, ignorar `KeyboardInput.text` de eventos `Pressed` para no duplicar con el `Commit` posterior. `Preedit("", None)` lo limpia.
- `Ime::Enabled/Disabled`: limpiar `preedit`.
- Posición de la ventana de candidatos: `window.set_ime_cursor_area(PhysicalPosition, PhysicalSize)` con la celda del cursor (origen del pane + columna*ancho celda, fila*alto celda), actualizada en `redraw` solo cuando cambia.
- Dibujo del preedit subrayado en el cursor: renderer, fase posterior (tarea 14b, opcional); sin eso el usuario no ve el texto en composición pero el commit funciona.
- Overlays egui (paleta, búsqueda, renombrar): ya reciben los eventos antes (`egui_on_window_event`, event_handler.rs:170 y siguientes); el manejo IME del terminal se salta cuando el overlay consume el evento.
- Matriz de validación manual (no automatizable): teclado `es` con tecla muerta acento (`´`+`a`, `´`+`e`), `ñ`, `Ç`, AltGr+`e` (euro), `es-latam`, Compose key, ibus con un método de entrada (pinyin/anthy), ordenar `vim` en modo insertar, `fzf`, y un programa con kitty keyboard (`kitty +kitten show_key -m kitty`). Repetir con `ime=false`.

## (f) Tareas en orden de implementación

Cada tarea: tests primero (TDD), `cargo clippy --workspace --all-targets -- -D warnings` y tests del crate limpios, sin comentarios nuevos, commit en inglés imperativo sin atribución. No ejecutar la suite completa del renderer (500 s).

1. **CLI y parseo.** `monkeyshell/Cargo.toml` (clap), nuevo `monkeyshell/src/cli.rs` con `struct Cli` y `fn parse_from<I: IntoIterator<Item = OsString>>(args) -> Result<Cli, clap::Error>`; `fn into_launch(self, cwd: PathBuf) -> LaunchRequest`. Tests: la tabla de `-e`, `--geometry` válido/ inválido (`80x24`, `1200x800px`, `80x24+10+10`, `0x0`, `5000x5000`), incompatibilidades, `--version`/`--help` (`Err` con `kind() == DisplayVersion/DisplayHelp`). Riesgo: `-e` con clap (plan B arriba).
2. **Salida de `main()`.** `main.rs::main` usa `cli::parse_from(std::env::args_os())`; `--list-*`, `-V`, `-h` salen antes de abrir nada; error de uso exit 2. Sustituir `expect` de EventLoop por mensaje + exit 1. Tests: funciones puras `list_profiles_output`, `exit_code_for_clap_error`.
3. **`PaneLaunch` y pane con comando propio.** `session.rs`: `Pane::spawn_with`, campo `launch`, `handle_exit` y reinicio usan `launch` si existe. Tests (con `/bin/sh` según plan de fiabilidad): `-e` ejecuta `sh -c 'exit 7'` y `exit_code == Some(7)`; `hold` mantiene el pane; restart relanza el mismo comando; comando inexistente devuelve error con mensaje claro y no cae en `$SHELL`.
4. **`App::with_launch` y `new_tab_with`.** `app.rs`: refactor de `new_tab()` y `split_focused()` hacia `new_tab_with(&PaneLaunch, title)` / `split_with(orientation, &PaneLaunch)`; `new_tab()` y los tests existentes siguen verdes. Tests: pestaña con cwd y título dados; split hereda foco.
5. **Perfil y layout por petición.** `handle_open` aplica `load_saved_layout` y errores 4; perfil distinto del activo marca instancia nueva en el cliente. Tests con directorios temporales únicos.
6. **Rendezvous.** Nuevo `single_instance.rs`: `Rendezvous::new(dir)` (dir por parámetro), `try_forward(req) -> Forward::{Done(reply), NoPrimary, Timeout}`, `acquire() -> Result<SingleInstance, Busy>`, servidor con límites (línea 64 KiB, timeout 2 s, par verificado). Mover `runtime_base_dir`/`peer_is_same_user` a `pub(crate)`. `nix` con feature `fs` (`Flock`). Tests con dir temporal único: primaria + cliente en hilos; huérfano (socket de un proceso muerto simulado con un archivo socket sin lock) se sobrescribe; dos `acquire` simultáneos: exactamente uno gana; cliente con lock tomado pero sin socket cae al plazo (usar plazo inyectable de 200 ms); línea de 100 KiB rechazada; par con uid ajeno rechazado (reutilizar `is_same_user`).
7. **Integración en `App` y `main()`.** `App.single_instance`, `drain_single_instance` en el tick, `handle_open`, `--wait` (`WaitReg`), `features.single_instance`. Flujo de `main()`: parse, cargar config, `try_forward` si procede, si `NoPrimary` -> `acquire` y arrancar con la petición como pestaña inicial. Tests: `handle_open` por llamada directa (patrón de `control_socket_app_tests`), no por proceso.
8. **Opciones de ventana.** `event_handler.rs::resumed`: maximized/fullscreen/decorations/geometría tras medir celdas; `read_token_from_env` + `with_activation_token`; `grid_to_size`. Tests: `grid_to_size` inversa de `size_to_grid` (propiedad para varias celdas), `Geometry::parse`, precedencia.
9. **F11 y pantalla completa.** `monkeyshell_config/src/lib.rs`: `KeyAction::ToggleFullscreen` (etiqueta, clave, defecto F11, lista `ALL`), `perform_key_action`. Tests del crate config (la lista de acciones tiene test de recorrido) y de dispatch; exponerlo en `ui_state`.
10. **Foco con ratón.** `monkeyshell_config` (`terminal.focus`), `terminal_prefs.rs`, `event_handler.rs`. Tests: parseo tolerante, función pura `pane_to_focus_on_hover(mode, rects, pos, focused, blockers) -> Option<PaneId>`.
11. **Escritorio.** `assets/monkeyshell.desktop`, `install.sh` (acciones, `--set-default`, mensajes de sudo), test de shell mínimo en `tools/` que valide el `.desktop` con `desktop-file-validate` si existe. README y CHANGELOG (sección Unreleased).
12. **Soltar archivos.** Paso 0: verificar en GNOME real si llega `DroppedFile`. Después `drop_paste.rs` (`quote_path`, `drop_payload`), enlace en `event_handler.rs`. Tests: comillas con `'`, espacios, `$`, backticks, `;`, unicode, ruta con `\n` rechazada, varias rutas.
13. **Endurecer `paste_payload`.** Eliminar `\x1b[201~` del texto (y `\x1b[200~`) antes de envolverlo; test con texto malicioso. Es un cambio de comportamiento del pegado actual: avisar al dueño.
14. **IME.** `[terminal] ime`, `set_ime_allowed`, `WindowEvent::Ime`, `set_ime_cursor_area`, estado `preedit`. Tests puros: la función `text_to_send(preedit_active, key_text, commit)` decide sin duplicados; el resto es matriz manual. 14b: dibujo del preedit en el renderer.

## (g) Tests con riesgo de fragilidad y cómo evitarlo

- Rutas y sockets fijos: `main.sock` debe recibir la ruta por parámetro; en tests, directorio `std::env::temp_dir().join(format!("ms-{tag}-{pid}-{nanos}"))`. Nunca `XDG_RUNTIME_DIR` real ni `set_var` (edición 2024).
- Cualquier test que haga `connect` + esperar respuesta: usar `recv_timeout` generoso (10 s) y sondeo corto, nunca `sleep` fijo (ver plan de fiabilidad, helper `wait_until`).
- Carrera de arranque simultáneo: probarla con `std::sync::Barrier` y 8 hilos llamando `acquire`; asertar "exactamente uno", sin depender de tiempos.
- Pruebas con el binario real y ventana: no entran en la suite rápida (necesitan compositor). Ir por `tools/headless.py` + `tools/msui.py` (existen desde b5aa381) como e2e manual/nocturno.
- Tests que lancen un pane: `/bin/sh` mediante `Config.terminal.shell`, nunca el zsh del usuario (plan de fiabilidad).
- `--wait`: probar el código con `sh -c 'exit 7'`; no con `sleep` calibrado.
- Tests de `-e` con clap: dependen de la versión de clap; fijar `Cargo.lock` y mantener la tabla como fuente de verdad.
- F11 y atajos: test de dispatch sin ventana (`window = None`), `set_fullscreen` queda tras `if let Some(window)`.
- IME: no automatizable; solo la lógica pura. Cualquier test que simule `Ime` con `App::window` vacío debe ser puro.

## Riesgos y decisiones para el dueño

1. Foco de la ventana existente en GNOME/Wayland: con winit 0.30 solo hay "pide atención". Foco real = D-Bus o `xdg_activation` manual (fase 2). Decidir si merece una dependencia.
2. `DroppedFile` puede no existir en Wayland con winit 0.30: verificar antes de la tarea 12; afecta también a la importación de plugins actual.
3. `paste_payload` no sanea `ESC[201~`: pegado y soltado de archivos son vectores de inyección (tarea 13 cambia comportamiento).
4. `x-terminal-emulator` requiere sudo; el resto (xdg-terminal-exec, gsettings) no.
5. `-p` con instancia viva implica instancia nueva porque `Config` es global.
6. Ventanas múltiples = procesos múltiples; si la primaria se cierra, las demás siguen sin rendezvous.
7. Sin `always on top` ni posición de ventana en GNOME/Wayland: límite del protocolo.
8. Añadir `clap` con `derive` suma `clap_derive` y `heck`; confirmar `cargo audit` antes de fusionar.
9. Entorno del hijo: el de la primaria, no el del cliente.

## Checklist de aceptación

- [ ] `monkeyshell --version` y `--help` salen 0 sin abrir ventana ni tocar sockets.
- [ ] La tabla de `-e/-x/--` pasa íntegra; `-e` sin comando sale 2.
- [ ] `cargo audit` limpio y `Cargo.lock` solo suma `clap_derive` y `heck`.
- [ ] Segundo lanzamiento con primaria viva abre pestaña y sale 0 en menos de 1 s sin crear ventana.
- [ ] Dos lanzamientos simultáneos dan una ventana con dos pestañas.
- [ ] Matar la primaria con SIGKILL y relanzar funciona sin limpiar a mano.
- [ ] `--new-instance` abre ventana nueva aunque haya primaria.
- [ ] `-e` ejecuta sin shell, respeta `--working-directory`, `--hold`, `--title`; `--wait` devuelve el código.
- [ ] `-l`/`-p` inexistentes dan error 4 con mensaje; el perfil distinto abre instancia nueva.
- [ ] `-m`, `-f`, `-b`, `--geometry` verificados en GNOME real; la posición se ignora con aviso.
- [ ] F11 alterna pantalla completa y es reasignable.
- [ ] `focus = "sloppy"` cambia el foco por pane sin cambiar `click` por defecto.
- [ ] Soltar rutas con espacios, comillas, `$` y saltos de línea: citadas o rechazadas, nunca ejecutadas.
- [ ] `ñ`, `á` con tecla muerta e IME probados con `ime = true` y `false` sin duplicados.
- [ ] `.desktop` valida; acciones visibles; `install.sh` no invoca sudo y es idempotente.
- [ ] Tests nuevos sin `sleep` fijo, sin rutas fijas y sin zsh del usuario.
- [ ] `cargo test` de los crates rápidos y `cargo clippy --workspace --all-targets -- -D warnings` limpios; README y CHANGELOG actualizados.
