# Plan de fiabilidad de tests

Fecha: 2026-12-17. Estado: plan listo para implementar. Sin código tocado.

## Resumen

1. Los fallos intermitentes bajo carga (load > 6) vienen de tres causas: tests que arrancan el zsh del usuario (starship + oh-my-zsh) en vez de un shell controlado, plazos fijos o espera sin sondeo, y estado global compartido (socket de control `control-<pid>.sock` y archivos fijos en `temp_dir()`).
2. Casi todos los tests de `App` (unos 160 `App::new`) crean un pane con `$SHELL` aunque no usen el pty, y crean un socket de control en el `XDG_RUNTIME_DIR` real: se corrige con un `test_config()` común (`/bin/sh`, `control_socket = false`).
3. Los tests de "comando en primer plano" dependen de que `tcgetpgrp != child_pid`, lo que zsh puede cumplir o incumplir por procesos auxiliares de arranque: se sustituye por `sh` + `sleep` verificado por `/proc/<pgid>/comm`.
4. Un helper único `wait_until(cond, timeout)` (sondeo 5 ms, plazo 30 s configurable) reemplaza bucles manuales; los tests "no pasa nada" usan un centinela positivo en vez de `sleep`.
5. Verificación: 10 ejecuciones bajo carga 8 con `taskset`/procesos `yes` (no hay `stress-ng`), criterio de aceptación 0 fallos; efecto esperado en el tiempo total, a medir: de ~25-30 s a ~12-18 s.

## 1. Causas raíz (leídas en el código)

### 1.1 Shell real del usuario

- `App::new` (app.rs:236) hace `Pane::spawn(rows, cols, &config).expect(...)`: con `Config::default()` el shell es `$SHELL` (zsh del usuario). Todos los tests que crean `App` arrancan zsh con starship y oh-my-zsh aunque no toquen el pty. Distribución de `App::new(`/`test_app()` en `main.rs`: `app_wiring_tests` 42, `search_tests` 38, `control_socket_app_tests` 28, `agent_worktree_app_tests` 6, `prompt_and_output_action_tests` 6, `app_pane_lifecycle_tests` 5; más 2 en `layout_sync.rs`, 7 en `pane_titles.rs`, 2 en `pane_arrange.rs`, 2 en `tab_bar.rs`, 3 en `terminal_prefs.rs`, 2 en `plugins.rs`, 1 en `palette.rs`, 1 en `agents_panel.rs`, 1 en `changes_panel.rs`, 1 en `saved_layouts.rs`, 2 en `ui_control.rs`. Cada `new_tab()` añade otro shell.
- `session.rs::tests` (líneas 252-495): `spawn_creates_a_pane...`, `queue_write_*` (3), `spawn_in_starts_the_pane_in_the_requested_directory` (343), `a_missing_configured_shell_falls_back...` (394), `a_configured_shell_that_exists_but_cannot_be_executed...` (413), `a_configured_command_runs_in_the_pane...` (428), el de restart `restarted-7` (488). Algunos ya usan `/bin/sh` con `terminal.command` (`pane_whose_shell_dies_in_the_alternate_screen`, línea 306); el patrón existe y es el correcto.
- `monkeyshell_pty/tests/`: `spawn_echo.rs`, `spawn_cwd.rs`, `foreground_job.rs`, `backpressure.rs`, `reap_on_drop.rs` usan `Pty::spawn`/`spawn_in_dir`, que resuelven `$SHELL`. `spawn_spec.rs` ya usa especificaciones explícitas (11 spawns).
- `monkeyshell/tests/e2e_shell_session.rs::real_shell_roundtrip_lands_in_vt_grid`: `Pty::spawn`, plazo 8 s.
- `main.rs::control_socket_app_tests::a_real_bell_*` (2348 y 2366): `printf '\a'` en el shell del usuario.

### 1.2 Plazos fijos y esperas

- Plazo de 8 s con zsh, bucle de lectura sin pausa: `session.rs` 343-360 y 394-408 hacen `pty.read` no bloqueante en bucle apretado (si no hay datos, `Err` y vuelta inmediata): consumen un núcleo entero, lo que agrava la carga que provoca el fallo.
- `main.rs::search_tests::start_a_foreground_job` (3017-3026): escribe `sleep 30\n` y sondea `has_foreground_job()` cada 50 ms con plazo de 8 s. Es el helper de los cuatro tests citados.
- Otros sondeos manuales con plazo propio: `palette.rs:420` (8 s, `wait_for_run`), `plugins.rs:312` (8 s, `reap_until`), `terminal_prefs.rs:125` (8 s, shell real), `pane_titles.rs:431` (5 s), `changes_panel.rs:372` y `:396` (5 s, git real), `branch_cache.rs::settle` (5 s, hilo real, ya estabilizado), `main.rs:2125` (`read_pty_until_contains`, 1000 x 20 ms), `main.rs:2354` (400 x 20 ms), `main.rs:1941`/`1966` (broadcast), `tests/e2e_shell_session.rs:21`.
- Esperas fijas: `main.rs:1918` (`sleep(200 ms)` y luego aserción), `layout_sync.rs:189` (`sleep(60 ms)`).
- Tests negativos con bucle (`a_real_bell_never_starts_the_bell_flash...`, `write_to_tab_panes_does_nothing_in_group_mode...`): comprueban ausencia tras un tiempo. Con carga pasan por falta de tiempo, no por correcto; es un falso verde, no un fallo, pero ocultan regresiones.
- Pruebas puras con `Instant::now() + Duration` sintético (clics múltiples, flash de campana, `bell.rs`, `long_command.rs`, `touch.rs`, `pane_titles.rs:343-358`): no tocan el reloj real, no son frágiles. No se tocan.

### 1.3 Estado compartido

- **Socket de control.** `ControlSocketServer::spawn()` usa `default_socket_path()`: `$XDG_RUNTIME_DIR/monkeyshell/control-<pid>.sock`, igual para todas las `App` del mismo proceso de test. `bind_and_serve` hace `remove_file` y luego `bind` sin exclusión: dos tests en paralelo pueden pisarse (el `bind` falla con `AddrInUse` entre el `remove_file` del otro y el propio, o la `Drop` de una `App` borra el archivo de otra). El test `control_socket_is_spawned_by_default` usa `(0..8).any(...)` para taparlo. Además estos sockets viven en el `XDG_RUNTIME_DIR` real del usuario durante los tests (visibles para `tools/msui.py` y similares). `App::new` con `Config::default()` activa `features.control_socket = true`.
- **Rutas de config fijas.** `std::env::temp_dir().join("monkeyshell-test-config.toml")` (main.rs: 1339, 1350, 1361, 1384, 1404, 1424), `monkeyshell-agent-worktree-test-config.toml`, `monkeyshell-control-test-config*.toml`, `monkeyshell-prompt-actions-test-config.toml`, `monkeyshell-test-prefs-section.toml`, `monkeyshell-test-terminal-prefs.toml`, `monkeyshell-ui-control-test.toml`. Peor: `plugins_dir_for`, `layouts_dir_for` y `profiles_dir` cuelgan del padre de la ruta de config, es decir `temp_dir()/plugins`, `temp_dir()/layouts`, `temp_dir()/profiles` compartidos por todos los tests, todos los procesos de test y cualquier otro agente que ejecute la suite a la vez. `App` guarda config (`self.config.save(&self.config_path)`, app.rs:506) en ese archivo fijo. Ya existe `unique_config_path(tag)` en `search_tests` y `layout_sync`, pero con el padre `temp_dir()/monkeyshell-test-search-<tag>-<nanos>/` solo en esos dos módulos.
- Rutas fijas en tests de directorio inexistente (`saved_layouts.rs:293`, `git_changes.rs:1156`, `:1229`) y en `monkeyshell_config/tests/load.rs` (`monkeyshell_config_*.toml` en `temp_dir()` con nombre fijo, un archivo por test: no se pisan entre sí, pero sí entre dos ejecuciones simultáneas de la suite).
- Estáticos: `branch_cache.rs` `CALLS` (sin aserción, borrar) y `TTL_CALLS` (usado por un solo test, correcto); `bell.rs` `OnceLock<Option<SoundCommand>>` (global de producción: cualquier test que haga sonar la campana audible la inicializa; hoy los tests no activan `audible`, mantenerlo). No hay `set_var`/`remove_var` en el árbol (la edición 2024 lo hace `unsafe`): mantener esa regla.

### 1.4 Por qué falla `has_foreground_job`

`Pty::has_foreground_job` = `tcgetpgrp(master) != child_pid`. En un zsh con starship/oh-my-zsh, el arranque puede lanzar procesos auxiliares en su propio grupo de procesos en primer plano (por ejemplo la comprobación de actualizaciones de oh-my-zsh, `git` de un prompt, `compinit` con subshell). Hipótesis fundada, no reproducida aquí:

- Falso positivo: el helper ve "hay trabajo en primer plano" por un auxiliar de arranque y regresa antes de que `sleep 30` exista; cuando el test llama a `request_close_tab`, ese auxiliar ya terminó, `has_foreground_job()` es `false` y no se abre el diálogo. Falla `closing_a_tab_with_a_running_command_asks_first_and_cancel_keeps_it` y hermanos.
- Falso negativo: `sleep 30\n` se escribe antes de que zsh lea (tipeo anticipado); bajo carga zsh tarda más que el plazo.

Con `sh` (dash) no hay auxiliares de arranque. Y `terminal.command = "sleep 30"` no sirve: dash/bash ejecutan el último comando de `-c` con `exec`, el grupo de procesos coincide con `child_pid` y `has_foreground_job` da `false`. Hay que usar shell interactivo (sin `-c`) y lanzar `sleep` como trabajo.

## 2. Infraestructura común

### 2.1 `monkeyshell/src/test_support.rs` (nuevo, `#[cfg(test)] mod test_support;` en `main.rs`)

API (sin comentarios en el código):

- `pub fn test_config() -> Config`: `Config::default()` con `terminal.shell = "/bin/sh"`, `terminal.command = ""`, `features.control_socket = false`, `terminal.exit_action` por defecto. Un shell mínimo que no lee `~/.zshrc` ni oh-my-zsh.
- `pub struct TestDir { path }` con `TestDir::new(tag)` (`temp_dir()/monkeyshell-test-<tag>-<pid>-<nanos>-<contador atómico>`), `path()`, `config_path()` (`path/monkeyshell.toml`) y `Drop` que borra el árbol. Así `plugins/`, `layouts/`, `profiles/` quedan dentro y son únicos.
- `pub fn test_app(tag: &str) -> (App, TestDir)` (el `TestDir` debe vivir tanto como `App`; alternativa: `App` + `Box::leak`-free guard en una tupla que el test mantiene). Los módulos con `fn test_app()`/`new_app()`/`app_with_*()` locales los reimplementan sobre este.
- `pub fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool`: bucle con `Instant`, sondeo 5 ms (`sleep(5 ms)` solo si `cond()` es falso), devuelve `true` apenas se cumple. Plazo por defecto `test_timeout()` = 30 s, sobreescribible con la variable `MONKEYSHELL_TEST_TIMEOUT_SECS`. Los tests que pasan no esperan; solo los que fallan tardan 30 s.
- `pub fn read_until_contains(pane: &mut Pane, needle: &str) -> bool`: sobre `wait_until`, drena la salida con `pane.drain_output()` y busca en `pane.vt.recent_text(...)`; con pausa de 5 ms entre intentos (elimina los bucles apretados).
- `pub fn start_foreground_job(app: &mut App, tab: usize)`: ver 2.2.
- `pub fn sentinel(app: &mut App, pane_id: PaneId) -> bool`: escribe `echo __S_<n>__` y espera su eco; ordena "todo lo anterior ya fue procesado" para pruebas negativas.

En `monkeyshell_pty/tests/common/mod.rs`: `sh_pty(rows, cols)` (`Pty::spawn_spec` con `shell_spec("/bin/sh", false, "")`), `wait_until` equivalente y `foreground_command_name(&Pty)`.

### 2.2 Primer plano determinista

Añadir a `monkeyshell_pty` una función pública pequeña `Pty::foreground_pgid(&self) -> Option<i32>` (`tcgetpgrp`). `has_foreground_job` pasa a usarla (mismo comportamiento). El helper de tests:

1. No usar `exec sleep 30` (reemplazaría al shell y `pgid == child_pid`). Se escribe `sleep 30\n` en un shell interactivo `/bin/sh`.
2. `wait_until` hasta que `foreground_pgid()` sea `Some(g)` con `g != child_pid` **y** `/proc/<g>/comm` valga `sleep`. La segunda condición es la que descarta auxiliares de arranque.
3. No hay carrera con el cierre: el helper devuelve solo con el `sleep` confirmado; luego la aserción de `has_foreground_job()` es verdadera mientras viva `sleep` (30 s, mayor que cualquier test).

Test de sanidad en `monkeyshell_pty/tests/foreground_job.rs`: shell `sh` interactivo, `sleep 30`, espera con el criterio de arriba, `Ctrl+C`, espera a que vuelva a ser `child_pid`. Si algún sistema da `sh` sin control de trabajos, este test lo detecta con un mensaje claro (alternativa: `SpawnSpec` con argv `["sh","-i"]` en los tests del crate pty, que sí puede fijar argv; desde `Config.terminal.shell` solo se elige el ejecutable).

## 3. Inventario y corrección por grupo

| Grupo | Tests (ubicación) | Causa | Corrección |
|---|---|---|---|
| A. Primer plano / cierre con confirmación | `search_tests`: `closing_a_tab_with_a_running_command_asks_first_and_cancel_keeps_it` (3029), `confirming_the_close_of_a_busy_tab_closes_it` (3045), `quitting_with_a_running_command_asks_and_confirming_requests_the_exit` (3058), `close_other_tabs_asks_when_another_tab_is_busy`, `start_a_foreground_job` (3017) | zsh + `has_foreground_job` ambiguo (1.4) | `test_app` con `/bin/sh`; `start_foreground_job` de 2.2. |
| B. Pane con shell real, marcador en la salida | `session.rs` 252, 269, 279 (retropresión, plazos 10/15 s), 343 (`spawn_in_starts_the_pane_in_the_requested_directory`), 394 (`a_missing_configured_shell_falls_back...`, el fallback usa `$SHELL` a propósito), 413, 428, 488; `main.rs` 2125 `read_pty_until_contains`, `send_input_on_a_real_pane_reaches_its_shell` (2300), `send_input_on_a_real_pane_starts_its_external_input_flash`, `a_real_bell_*` (2348, 2366), `write_to_tab_panes_*` (1908, 1929, 1956) | zsh; bucles apretados; plazos fijos | `test_config` con `/bin/sh`; `read_until_contains`. Excepción: el test 394 necesita un fallback controlado: el fallback usa `resolve_shell("", $SHELL)`; el test fija el entorno vía parámetro (ver 4.4) o acepta que el fallback sea `$SHELL` y solo comprueba el aviso y que el pane responde con un comando agnóstico (`echo fallback-pane-$((1+1))` ya es POSIX; aceptar zsh aquí con plazo `test_timeout()` es admisible porque el test mide precisamente el fallback). |
| C. Pty directo | `monkeyshell_pty/tests/spawn_echo.rs`, `spawn_cwd.rs`, `foreground_job.rs`, `backpressure.rs`, `reap_on_drop.rs`; `monkeyshell/tests/e2e_shell_session.rs` | `Pty::spawn` usa `$SHELL` | `sh_pty` del helper. `e2e_shell_session.rs`: conservar UN smoke con `$SHELL` real (es el shell diario del dueño) con `test_timeout()`, el resto con `sh`. |
| D. App sin pty usado | los ~160 `App::new` de la sección 1.1 | arrancan shell y socket innecesarios | `test_app` / `test_config()`; los tests que necesitan flags concretos parten de `test_config()` y modifican el campo. |
| E. Socket de control | `control_socket_is_spawned_by_default`, `control_socket_is_never_spawned_when_the_feature_is_disabled`, `control_socket_app_tests` (28, la mayoría usan `app.control_*` directo, sin socket), tests de `control_socket.rs` (usan `bind_and_serve` con ruta propia: correctos) | ruta fija por pid y `remove_file`+`bind` sin exclusión | Ver 4.1. |
| F. Config/plugins/layouts/profiles en `temp_dir()` fijo | las rutas de 1.3 | colisión entre tests y entre procesos | `TestDir` único con `Drop`. `monkeyshell_config/tests/load.rs` y los de `saved_layouts`/`git_changes`: `TestDir`. |
| G. Esperas con git real | `changes_panel.rs` 372, 396; `git_changes.rs` (temp repos con `unique_dir`: correcto) | plazo 5 s con carga | `wait_until` 30 s. |
| H. Procesos falsos | `monkeyshell_panel/src/lib.rs` (`fake_binary`, `sleep 30`, `thread::sleep(20 ms)` en 469 y 580) | esperas con sondeo manual | `wait_until` (copia en el crate panel: `#[cfg(test)]`, no se comparte entre crates). |
| I. Negativos con espera | 1918 (200 ms), `a_real_bell_never_*` (4 s), `layout_sync.rs:189` | falso verde bajo carga | Patrón centinela (4.3). |
| J. Ya estabilizados | `branch_cache` (hilo real + `settle` con plazo 5 s y reloj sintético), `agent_worktree_app_tests` (usan `TempRepo` con nombre único por nanos), pestaña central (commit 2c53736) | correctos | Solo subir plazo `settle` a `test_timeout()`. `TempRepo` solo cambia a `TestDir`. |
| K. Puros con reloj sintético | `bell.rs`, `long_command.rs`, `touch.rs`, `pane_titles.rs` 343-358, clics múltiples, flashes | deterministas | No tocar. |

## 4. Correcciones concretas

### 4.1 Aislar el socket de control

1. `ControlSocketServer::spawn_at(path: PathBuf)` (público al crate) y `spawn()` = `spawn_at(default_socket_path())`. `App::new` mantiene su comportamiento de producción.
2. Tests que no usan el socket: `features.control_socket = false` vía `test_config()` (es la inmensa mayoría; usan `app.control_*` directos o `handle_control_request`).
3. Tests que sí necesitan el socket (`control_socket_is_spawned_by_default`): crear `ControlSocketServer::spawn_at(TestDir.path().join("control.sock"))` y comprobarlo; eliminar el `(0..8).any(...)`. Para el test de "por defecto" bastan los dos aserts: `Config::default().features.control_socket` y que `spawn_at` en un directorio de test devuelve `Ok`.
4. `bind_and_serve`: sustituir `remove_file` ciego por `bind` a `*.tmp-<n>` + `rename`, o ignorar `AddrInUse` con un reintento único; con rutas únicas deja de importar en tests, pero endurece producción para la instancia única del lote T2 (ver `2026-12-17-cli-and-single-instance-design.md`). Esta mejora es opcional aquí y obligatoria allí.

### 4.2 Un solo `wait_until`

Reemplazar, en este orden, los bucles manuales de la sección 1.2 por `wait_until`. Reglas: pausa solo dentro del helper; plazo `test_timeout()` (30 s); jamás `thread::sleep` en el cuerpo del test salvo para simular lentitud en un doble (`branch_cache::slow`).

### 4.3 Negativos con centinela

Patrón para "este pane no recibe nada":

1. Enviar la acción bajo prueba.
2. Escribir un centinela por el MISMO pty del pane que no debe recibir el dato, y esperar su eco (`sentinel`). El pty es FIFO: si el dato prohibido hubiese llegado, ya estaría antes del centinela.
3. Aserción de ausencia sobre `recent_text`.

Aplicar a `write_to_tab_panes_does_nothing_in_group_mode...` (1908), `write_to_tab_panes_only_reaches_group_members_in_group_mode` (1929), `a_real_bell_never_starts_the_bell_flash_when_the_feature_is_disabled` (2366: tras `printf '\a'`, centinela, luego aserción) y `layout_sync.rs:189`.

### 4.4 Shell del fallback

`spawn_pty` consulta `std::env::var("SHELL")`. Hacer el entorno inyectable: `spawn_pty_with(rows, cols, terminal, cwd, env_shell: Option<&str>)` (la función pública mantiene su firma). El test 394 pasa `Some("/bin/sh")`. Evita `set_var`.

### 4.5 Medición del coste del arranque

Hipótesis a medir antes y después: `Pane::spawn_in` llama `Renderer::measure_cell_size(&font_family, font_size)` en cada pane; si construye un `FontSystem` cada vez, es un coste fijo por pane (carga de fuentes) independiente del shell. Medir con `perf`/`time` sobre un test de `App::new` aislado (`cargo test -p monkeyshell app_wiring -- --test-threads=1`). Si domina, memoizar por `(familia, tamaño)` en un `Mutex<HashMap>` dentro del renderer (`monkeyshell_renderer`, fuera del alcance de este plan salvo que la medición lo justifique).

## 5. Efecto estimado en el tiempo

Hoy: ~25-30 s en frío y con CPU libre, y mucho más con carga. Estimación (no medida): unos 160 arranques de zsh con starship y oh-my-zsh, del orden de 0,1-0,4 s de CPU cada uno, es decir 16-64 s de CPU repartidos en 8 núcleos; dash arranca en ~1-3 ms. Resultado esperado: suite de 12-18 s sin carga (a confirmar: la medición `cell_size` de 4.5 puede dejar un piso fijo), y la dispersión bajo carga cae porque desaparecen los plazos de 8 s que dependían de zsh. Línea base obligatoria antes de empezar: `for i in 1 2 3; do /usr/bin/time -f %e cargo test -p monkeyshell ... 2>&1 | tail -1; done`, anotar mediana.

## 6. Orden de refactor

Un commit por paso; la suite rápida debe quedar verde en cada uno.

1. `test_support.rs` con `wait_until`, `TestDir`, `test_config`, `sentinel`, `read_until_contains` y sus propios tests (con relojes cortos inyectados). Sin cambiar tests aún.
2. `Pty::foreground_pgid` + sanidad en `monkeyshell_pty/tests/foreground_job.rs` con `sh_pty` (`tests/common/mod.rs`).
3. Grupo A (los cuatro tests de cierre con confirmación) con `start_foreground_job`. Es el fallo observado más frecuente.
4. `ControlSocketServer::spawn_at` + grupo E; borrar `(0..8).any`.
5. Grupos D y F en `main.rs` (mecánico: `test_app` local pasa a delegar en `test_support`), luego `layout_sync`, `pane_titles`, `pane_arrange`, `tab_bar`, `terminal_prefs`, `plugins`, `palette`, `agents_panel`, `changes_panel`, `saved_layouts`, `ui_control`.
6. Grupo B (`session.rs`) y 4.4.
7. Grupo C (`monkeyshell_pty/tests`, `e2e_shell_session.rs` con un smoke con `$SHELL`).
8. Grupos G, H, I, J.
9. Guardia de regresión: script en `tools/` que falle si aparece `App::new(Config::default()` o `Pty::spawn(` en archivos de test fuera de `test_support`/smoke (grep sencillo ejecutado en CI antes de `cargo test`).
10. Medición de 4.5 y decisión sobre el caché de métrica de celda.

## 7. Cómo verificar

No está instalado `stress-ng` ni `cargo nextest`; sí `taskset` y `nice`. Verificado en esta máquina: 8 núcleos, `/bin/sh -> dash`.

Script de verificación (crearlo como `tools/test-stress.sh` en la tarea 9; aquí solo el contenido de referencia):

```
#!/usr/bin/env bash
set -u
RUNS=${RUNS:-10}
LOAD=${LOAD:-8}
pids=()
for _ in $(seq "$LOAD"); do yes >/dev/null & pids+=($!); done
trap 'kill "${pids[@]}" 2>/dev/null' EXIT
fail=0
for i in $(seq "$RUNS"); do
  echo "run $i loadavg: $(cut -d' ' -f1 /proc/loadavg)"
  cargo test -p monkeyshell -p monkeyshell_vt -p monkeyshell_config -p monkeyshell_pty -p monkeyshell_panel -p monkeyshell_plugin >"/tmp/ms-stress-$i.log" 2>&1 || { fail=$((fail+1)); grep -E '^test .* FAILED|panicked' "/tmp/ms-stress-$i.log"; }
done
echo "failed runs: $fail/$RUNS"
exit $((fail>0))
```

Matriz:

1. Carga 8: 8 procesos `yes > /dev/null` activos en todos los núcleos (carga media ~8 más la propia suite); 10 ejecuciones.
2. Carga concentrada: `taskset -c 0,1 cargo test ...` con 8 `yes` fijados a esos 2 núcleos (`taskset -c 0,1 yes >/dev/null`): contención fuerte y reproducible; 5 ejecuciones.
3. Concurrencia entre suites: lanzar 3 `cargo test` de los mismos crates a la vez con distinto `CARGO_TARGET_DIR` no es necesario (comparten binarios ya compilados): ejecutar el binario de test ya construido 3 veces en paralelo para detectar colisiones de rutas/sockets (`cargo test --no-run` y luego lanzar los ejecutables).
4. Línea base (antes del refactor) con el mismo script para confirmar que reproduce los fallos citados; si no los reproduce, subir `LOAD` a 16 antes de aceptar el criterio.
5. Con el equipo cargado por otros agentes: registrar `cut -d' ' -f1 /proc/loadavg` al inicio de cada ejecución; una ejecución con carga < 6 no cuenta.

No se detiene ningún proceso ajeno: el script mata solo los `yes` que lanzó por PID.

Criterio de aceptación numérico: 0 fallos en 10 ejecuciones consecutivas con carga 8 (matriz 1), 0 fallos en 5 con carga concentrada (matriz 2) y 0 en la matriz 3. Un solo fallo reabre el análisis: se archiva el log y se localiza el test antes de subir plazos.

## 8. Riesgos

- `/bin/sh` puede no ser dash en otras máquinas (bash en modo sh): el helper de primer plano ya valida por `/proc/<pgid>/comm`, no por nombre de shell.
- `has_foreground_job` seguirá siendo heurístico en producción (compara contra `child_pid`); este plan solo arregla los tests, no el diálogo de cierre con shells que lancen auxiliares: si en uso real el diálogo aparece sin trabajo visible, es una incidencia de producto separada (comparar el nombre en `/proc/<pgid>/comm`).
- Un `test_config()` con `/bin/sh` deja de ejercitar zsh en la suite: por eso se conserva un smoke con `$SHELL` (`e2e_shell_session`) y el de fallback.
- `TestDir` con `Drop` puede dejar basura si el test hace panic antes de crearse; aceptable, nombre único por proceso y limpieza en `/tmp` del sistema.
- Subir el plazo a 30 s alarga los fallos reales a 30 s: aceptable; configurable con `MONKEYSHELL_TEST_TIMEOUT_SECS`.

## Checklist de aceptación

- [ ] `test_support.rs` con `wait_until`, `TestDir`, `test_config`, `sentinel`, `read_until_contains` y tests propios.
- [ ] `Pty::foreground_pgid` y test de sanidad con `sh` interactivo y `/proc/<pgid>/comm`.
- [ ] Los cuatro tests de cierre con confirmación usan `start_foreground_job` y `/bin/sh`.
- [ ] Ningún test crea `ControlSocketServer` en `XDG_RUNTIME_DIR` real; `(0..8).any` eliminado.
- [ ] Ninguna ruta fija en `temp_dir()` en tests de `monkeyshell` (config, plugins, layouts, profiles); `monkeyshell_config/tests/load.rs` con `TestDir`.
- [ ] Ningún test salvo `e2e` smoke y el de fallback arranca el shell del usuario; guardia en `tools/` activa en CI.
- [ ] Cero bucles de lectura sin pausa; cero `thread::sleep` fijos en cuerpos de test.
- [ ] Los tests negativos usan centinela.
- [ ] `branch_cache::settle` y plazos de 5/8 s pasan a `test_timeout()`.
- [ ] Línea base y tiempo final de la suite rápida anotados en el commit; objetivo de mejora confirmado o corregido con medición.
- [ ] 10 ejecuciones bajo carga 8 sin fallos; 5 con `taskset -c 0,1`; 3 binarios en paralelo sin fallos.
- [ ] `cargo test` de los crates rápidos y `cargo clippy --workspace --all-targets -- -D warnings` limpios.
