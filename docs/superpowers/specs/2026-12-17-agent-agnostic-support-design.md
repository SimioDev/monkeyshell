# Lote T3: soporte agnóstico de agentes de código

Fecha: 2026-12-17. Estado: diseño listo para implementar. Sin código tocado. Fuentes web consultadas el 2026-12-17; lo que no se pudo confirmar está marcado **[NO CONFIRMADO]** y exige verificación contra el binario real antes de dar el comportamiento por bueno.

## Resumen

1. El estado de agente (punto, vista Ctrl+Shift+D, `agent_status` en el socket) ya es neutral (OSC 7501), pero hoy solo se enciende si el agente lo emite y, según la documentación oficial de Claude Code, éste solo lo emite si la terminal responde a la sonda `OSC 7501 ; ?`, que MonkeyShell no contesta. Primera tarea: contestarla.
2. Capa A (sin cooperación): reconocer el agente por el proceso en primer plano (`/proc/<pgid>/comm` + `cmdline`, tabla `[agents]` configurable) y derivar un estado aproximado de títulos OSC 0/2, OSC 9;4, OSC 9/777 y actividad de salida. OSC 7501 manda siempre; las heurísticas se apagan solas cuando llega un 7501 y se pueden desactivar.
3. Capa B (cooperación): subcomando `monkeyshell agent-status <estado>` más fragmentos de hooks para Claude Code, Codex, Gemini CLI, Antigravity CLI, OpenCode y Aider, documentados en `docs/agents.md`.
4. Capa C/D: el panel "Ask Claude" pasa a "Ask AI" con proveedores (`claude`, `codex`, `gemini`, `antigravity`, `amp`, `opencode`, `custom`), parser por proveedor, `[assistant]` con compatibilidad con `[claude]`, y el lanzador de worktrees usa una plantilla por agente. Donde no hay garantía de solo lectura se dice en la UI y se exige un reconocimiento explícito.
5. Hallazgos que cambian el plan: Gemini CLI dejó de servir a usuarios consumidores el 2026-06-18 (lo sustituye Antigravity CLI, binario `agy`); `claude_launch_keystrokes` teclea `claude -p`, que es modo no interactivo; el scanner actual descarta todo OSC 7501 con `id=`.

## 0. Hallazgos del código (verificados leyendo el repo)

- `monkeyshell_vt/src/lib.rs`: `AGENT_STATUS_OSC_CODE = b"7501"`, `AgentStatusScanner` (máquina de estados propia, tolera BEL y `ESC \`, topes 16 B de código y 8192 B de payload). `apply_payload` separa campos por `:`, lee `state=` y **descarta el reporte entero si hay `id=`**. Estados: `idle|working|done|blocked|error|clear` (`clear` = Idle). No hay `kind`, `progress`, `app`, `title`, `msg`.
- No existe respuesta a la sonda `OSC 7501 ; ?`. El payload `?` no tiene `=`, así que hoy se ignora en silencio. Las respuestas a consultas salen por `Vt::pending_writes` (`take_pending_writes`), ya usado para kitty y para `Event::PtyWrite` del motor.
- `Vt::title()` guarda el último título OSC 0/2 saneado (`sanitize_title`, sin controles, tope `TITLE_MAX_CHARS`). Es la base de la heurística de títulos.
- `monkeyshell_pty::Pty`: `has_foreground_job()` y `foreground_pgid()` (`tcgetpgrp`). `child_pid` es el shell. `build_child_envp` borra `TERM_PROGRAM`, `MONKEYSHELL_UI_CONTROL`, etc. y fija `TERM=xterm-256color`; no hay variable que diga "estás dentro de MonkeyShell" ni id de pane.
- `agents.rs`/`agents_panel.rs`: `PaneSnapshot { title, status, cwd, .. }`, orden por prioridad, refresco cada 250 ms (`AGENTS_REFRESH`). Neutral: no menciona Claude salvo el flag `claude_open` en el cierre de overlays.
- `main.rs`: `agent_status_for_panel`, `should_notify_agent_status_transition` (Working a Done/Blocked/Error), `notify_agent_status_change`, `Pane.last_notified_agent_status`. Neutrales.
- `long_command.rs`: neutral (notificación por duración de comando vía OSC 133). Sin cambios.
- `control_socket.rs`: `list_panes` devuelve `agent_status`; evento `agent_status_changed`. Neutral. El protocolo documenta `ui_state.overlays.claude` (`ui_control.rs:662`).
- Acoplamiento a Claude (grep `-i claude`, 439 coincidencias en 20 ficheros de código, sobre todo tests):
  - `monkeyshell_panel/src/lib.rs`: `ClaudeEvent`, `ClaudeUsage`, `ClaudeRun`, `StreamParser` (stream-json de Claude), `ask_args` (`-p --output-format stream-json --verbose --include-partial-messages --tools "" --strict-mcp-config --no-session-persistence --disable-slash-commands --setting-sources ""`), `build_prompt` (texto neutral en inglés). `ClaudeRun::start_command(CommandSpec)` ya sirve a los plugins con salida de texto plano, y `CommandSpec` ya soporta `stdin`, `cwd`, `env`.
  - `monkeyshell_config/src/lib.rs`: `KeyAction::AskClaude` (`ask_claude`, `Ctrl+Shift+Y`, descripción "Ask Claude about the last command"), `ClaudeSettings { model, show_usage }`, `Config.claude`, tabla `[claude]`.
  - `monkeyshell/src/app.rs`: `ClaudeStatus`, `claude_header` (tokens, coste, % de contexto), 13 campos `claude_*`, `claude_binary` (`MONKEYSHELL_CLAUDE_BIN`), `ask_claude()`, `claude_context_for`, texto de Preferencias "Ask Claude" y texto del lanzador `claude -p "..."` (línea ~1280).
  - `context_menu.rs`: `MenuAction::AskClaude` ("Ask Claude"). `palette.rs`, `event_handler.rs`, `layout_sync.rs`, `ui_control.rs`, `agents_panel.rs`: solo usan los campos `claude_open/claude_dirty/poll_claude`. `plugins.rs` reutiliza `ClaudeRun`/`claude_*` como infraestructura del panel (los plugins no dependen de Claude, el nombre sí).
  - `agent_worktree.rs::claude_launch_keystrokes`: teclea `claude -p '<tarea>'`, sin newline final. **`claude -p` es modo impresión no interactivo**: ejecuta y sale, sin sesión interactiva, sin permisos y sin estado 7501 visible. Probablemente se quiso `claude '<tarea>'`. Decisión pendiente del dueño (ver §E).
  - `examples/plugins/explain-with-claude/` (plugin de ejemplo, llama a `claude`), `tools/soak.py`, `SECURITY.md`, `README.md` (líneas 26, 45, 150), `monkeyshell/README.md`, `site/src/` (`data.ts`, `docs.ts`, `changelog.ts`, `Landing.astro`, `AskDemo.tsx`, `TerminalDemo.tsx`, `i18n/en.json`, `i18n/es.json`, `i18n/docs/{en,es}.json`, página `docs/claude`).
- Hay otro diseño en curso, `2026-12-17-cli-and-single-instance-design.md`, que convierte `main()` en CLI con `clap`. `monkeyshell agent-status` debe ser un subcomando de esa CLI; si T2 aún no está, implementarlo con un `match` de argumentos mínimo en `main()` y migrarlo luego.

## 1. Lo que dicen las fuentes (investigación web)

### 1.1 OSC 7501 (Program Status Protocol)

Fuente: https://superlogical.com/rex/docs/build/program-status y https://pkg.go.dev/github.com/buildkite/osc7501 (rev. 0.4; otros paquetes citan 0.2; consultadas 2026-12-17). Resumen verificado:

- Sintaxis `ESC ] 7501 ; clave=valor:clave=valor (ST|BEL)`; tope 4096 B por secuencia; un reporte que rompe un límite se descarta entero.
- Claves: `state` (obligatoria), `id` (ruta con `/`, hasta 8 niveles, 128 B), `kind` (solo con `blocked`: `permission|question|auth`), `progress` (0..100 con `working`/`blocked`), `app`, `title`, `msg` (base64 UTF-8). Sin `id` = registro raíz; con `id` = registros hijo. Cada reporte reemplaza su registro completo.
- `working` y `blocked` se descartan cuando el proceso sale o empieza un prompt nuevo (OSC 133 `A`); `done` y `error` persisten.
- Detección: el programa envía `ESC ] 7501 ; ? ST`; la terminal responde por stdin con un cuerpo que empieza por `?` y puede listar `states` y `kinds` (formato citado por el paquete Go: `?:states=idle,working,done,blocked,error:kinds=permission,question,auth`). Si no hay respuesta, el programa manda `CSI c` y, si la respuesta de DA1 llega primero, concluye "no soportado". **El orden de las respuestas importa.**
- Seguridad: contenido no confiable, sin eco de ids/títulos/mensajes, limitar efectos externos (notificaciones).

Claude Code: https://code.claude.com/docs/en/terminal-config (2026-12-17) dice que el reporte de estado requiere v2.1.295 o posterior (v2.1.326 estando adjunto a sesión en segundo plano), que "Claude Code comprueba si hay soporte" (no se documenta el mecanismo exacto; se asume la sonda de la spec **[NO CONFIRMADO]**), que dentro de tmux comprueba tmux en vez de la terminal, que `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1` apaga la comprobación y el reporte, y que **si la terminal declara soporte, Claude NO pone el glifo de estado delante del título**. Consecuencia: la heurística de títulos no sirve para Claude cuando 7501 funciona, y hay que implementar la sonda para que 7501 funcione.

Cursor CLI: hilo https://forum.cursor.com/t/emit-osc-7501-program-status-in-cursor-agent-idle-working-blocked-done/177003 pide emitir 7501; la respuesta del equipo es "lo estamos mirando", sin fecha (consultado 2026-12-17). Otro hilo (https://forum.cursor.com/t/cli-show-idle-working-needs-approval-in-the-terminal-tab-title-like-codex/169352) sugiere que Codex ya muestra idle/working/needs-approval en el título de pestaña **[NO CONFIRMADO: solo el título del hilo]**.

### 1.2 Estado y no interactivo por agente

| Agente | Cómo enterarse del estado | Salida no interactiva |
|---|---|---|
| Claude Code | Hooks en `settings.json` (https://code.claude.com/docs/en/hooks): `UserPromptSubmit`, `PreToolUse`, `PermissionRequest`, `Notification` (matchers `permission_prompt`, `idle_prompt`, `elicitation_dialog`, `agent_needs_input`, `agent_completed`...), `Stop`, `StopFailure`, `SessionEnd`. Nativo OSC 7501 (v2.1.295+). Título OSC 0/2 con spinner braille (U+2800-28FF) al trabajar y `✳` al reposo, reescrito cada ~960 ms; OSC 9;4 (progreso). Los detalles de glifos vienen de issues de usuarios, no de docs: https://claudeissues.com/issue/68643 , https://claudeissues.com/issue/88360 , https://claudeissues.com/issue/55111 | `claude -p --output-format stream-json` (ya implementado) |
| Codex CLI | `notify = ["prog","args"]` en `config.toml`: solo `agent-turn-complete`, JSON como último argumento (`type`, `thread-id`, `turn-id`, `cwd`, `input-messages`, `last-assistant-message`). Hooks (https://learn.chatgpt.com/docs/hooks.md): `[[hooks.Stop]]`, `[[hooks.PermissionRequest]]`, `[[hooks.UserPromptSubmit]]`, `PreToolUse`, `PostToolUse`, `SessionStart`, `SessionEnd`...; stdin JSON con `session_id`, `cwd`, `hook_event_name`...; hooks no gestionados requieren revisión de confianza (`/hooks`); en `Stop` el stdout de texto plano es inválido (exige JSON). `tui.notifications`, `tui.notification_method = auto|osc9|bel`, `tui.notification_condition = unfocused|always` (https://learn.chatgpt.com/docs/config-file/config-advanced) | `codex exec --json` JSONL (`thread.started`, `turn.started`, `item.completed` con item `agent_message` y campo `text`, `turn.completed` con `usage`, `turn.failed`, `error`); `--sandbox read-only` es el defecto; `--skip-git-repo-check`, `--ephemeral`, `-o/--output-last-message` (https://learn.chatgpt.com/docs/non-interactive-mode) |
| Gemini CLI | Hooks en `settings.json` (https://geminicli.com/docs/hooks/ y `/hooks/reference/`): `BeforeAgent`, `AfterAgent`, `BeforeTool`, `AfterTool`, `Notification` (solo `notification_type: "ToolPermission"`, informativo), `SessionStart`, `SessionEnd`; stdin JSON con `session_id`, `cwd`, `hook_event_name`; stdout solo JSON, exit 2 bloquea. `ui.dynamicWindowTitle` (defecto true): título con `◇` Ready, `✦` Working, `✋` Action Required (https://geminicli.com/docs/reference/configuration/) | `gemini -p --output-format stream-json` (`init`, `message`, `tool_use`, `tool_result`, `error`, `result` con stats); exit 0/1/42/53 (https://geminicli.com/docs/cli/headless/). **Aviso: el servicio a usuarios de Google AI Pro/Ultra y Code Assist gratuito terminó el 2026-06-18; sigue con API key de pago o licencias Enterprise** (https://developers.googleblog.com/en/an-important-update-transitioning-gemini-cli-to-antigravity-cli/) |
| Antigravity CLI (`agy`, sucesor) | Hooks en `~/.gemini/config/hooks.json` o `.agents/hooks.json` (https://antigravity.google/docs/hooks?tab=cli): `SessionStart`, `PreInvocation`, `PostInvocation`, `PreToolUse`, `PostToolUse`, `Stop` (stdin camelCase con `terminationReason`, `fullyIdle`). **No hay evento de permiso/notificación**. Título configurable por script (https://www.antigravity.google/docs/cli/title) **[NO CONFIRMADO el formato]** | `agy -p --output-format stream-json` (eventos `init`, `step_update`, `result`); permisos `request-review` por defecto, lo que requiere aprobación y no se puede dar se deniega en blando; `--dangerously-skip-permissions`, `--sandbox`; no documenta modo solo lectura (https://antigravity.google/docs/cli/headless.md) |
| OpenCode | Plugins JS/TS en `.opencode/plugins/` o `~/.config/opencode/plugins/` (https://opencode.ai/docs/plugins/). Eventos citados por fuentes secundarias: `session.idle`, `session.status`, `session.error`, `permission.asked` (versiones antiguas `permission.updated`). La documentación v2 (`Plugin.define`, `ctx.event.subscribe`, hooks `execute.before/after`) cambió la API y **no lista los eventos** (https://opencode.ai/docs/build/plugins/server); push experimental con `attention` **[NO CONFIRMADO]** | `opencode run --format json` (NDJSON; el esquema **no está documentado**; un adaptador de terceros cita `step_start`). `--auto` auto-aprueba permisos no denegados (https://opencode.ai/docs/cli/commands/); una fuente de terceros dice que `run` aprueba todo solo **[contradicción, NO CONFIRMADO]** |
| Aider | `--notifications` (bell de terminal por defecto) y `--notifications-command` (también `notifications_command` en `.aider.conf.yml` y `AIDER_NOTIFICATIONS_COMMAND`); se dispara cuando el LLM terminó y espera entrada (https://aider.chat/docs/usage/notifications.html, https://aider.chat/docs/config/options.html). Solo "listo" | `aider --message/-m` o `--message-file/-f` (responde y sale); sin JSON; `--no-stream --no-pretty --yes-always --dry-run --no-auto-commits --no-git` |
| Goose | No encontré hooks ni notificaciones documentados **[NO CONFIRMADO que no existan]** | `goose run -t/--text` o `-i`; `--output-format text|json|stream-json`; `-q/--quiet`, `--no-session`, `--max-turns` (https://goose-docs.ai/docs/guides/goose-cli-commands). El esquema de stream-json no está documentado. Modos de permiso `auto|approve|chat|smart_approve` solo documentados para `/mode` interactivo |
| Amp | No encontré hooks documentados. Setting `amp.notifications.system.enabled` y flag `--notifications` según una referencia de terceros **[NO CONFIRMADO]** | `amp --execute --stream-json` (esquema casi igual al de Claude: `system/init`, `user`, `assistant` con bloques `text`/`tool_use` y `usage`, `result` con `success|error_during_execution|error_max_turns`) (https://ampcode.com/docs/cli/streaming-json). No documenta flags para restringir herramientas |
| Cursor CLI | Sin 7501 (ver arriba) | Referencia en https://cursor.com/docs/cli/reference/output-format **redirigió a otro dominio y no la pude leer**: **[NO CONFIRMADO]** |

## (A) Detección de agentes sin cooperación

### A.1 Tabla `[agents]`

```toml
[agents]
detect = true
heuristics = true
launcher = "claude"

[[agents.known]]
id = "codex"
label = "Codex"
processes = ["codex"]
cmdline_contains = ["/@openai/codex/"]
color = "#10a37f"
```

- `monkeyshell_config`: `AgentsSettings { detect: bool, heuristics: bool, launcher: String, known: Vec<AgentProfile> }`; `AgentProfile { id, label, processes: Vec<String>, cmdline_contains: Vec<String>, color: Option<Rgb>, icon: Option<String>, launch: Vec<String>, initial_prompt: bool, title_working: String, title_idle: String, title_blocked: String }`. Todo con `#[serde(default)]`; valores rotos caen al defecto sin panic. Las entradas del usuario se **fusionan por `id`** sobre los predeterminados (campo a campo no vacío); un `id` nuevo añade un agente. `known = []` no borra los defectos; para ocultar uno: `enabled = false` por entrada.
- Predeterminados (`default_known_agents()`), con `processes` comparados contra el basename de `comm` y de `argv[0]`/`argv[1]` (los agentes en Node/Bun muestran `comm = node`/`bun`, por eso también `cmdline_contains`):

| id | label | processes | cmdline_contains | title_working / idle / blocked (caracteres iniciales) |
|---|---|---|---|---|
| `claude` | Claude Code | `claude` | `/@anthropic-ai/claude-code/` | braille U+2800-28FF / `✳` / vacío |
| `codex` | Codex | `codex` | `/@openai/codex/` | vacío hasta capturar **[NO CONFIRMADO]** |
| `gemini` | Gemini CLI | `gemini` | `/@google/gemini-cli/` | `✦` / `◇` / `✋` |
| `antigravity` | Antigravity | `agy` | `antigravity` | vacío |
| `opencode` | OpenCode | `opencode` | `/opencode-ai/` | vacío |
| `amp` | Amp | `amp` | `/@sourcegraph/amp/` | vacío |
| `aider` | Aider | `aider` | `aider` (con `python`) | vacío |
| `goose` | Goose | `goose` | vacío | vacío |
| `cursor` | Cursor CLI | `cursor-agent` | `cursor-agent` | vacío |

Los glifos de Claude y Gemini salen de las fuentes de §1.2; **el implementador debe verificarlos y completar los vacíos grabando sesiones reales** (`script -q -c codex /tmp/cap.typescript`, luego `cat -v /tmp/cap.typescript | grep -a ']0;'`) y guardar fragmentos como fixtures de test. No publicar glifos sin captura.

### A.2 Lectura del proceso en primer plano

Nuevo módulo `monkeyshell/src/agent_detect.rs`:

- `struct ForegroundProc { comm: String, argv: Vec<String> }`.
- `fn read_foreground(proc_root: &Path, pgid: i32) -> Option<ForegroundProc>`: lee `<proc_root>/<pgid>/comm` y `cmdline` (separado por NUL; tope 4096 B y 16 argumentos). Si el líder del grupo ya no existe (ENOENT), recorre `<proc_root>/*/stat` buscando procesos con `pgrp == pgid` y toma el primero (solo en ese caso raro). Cualquier error devuelve `None`.
- `fn match_agent<'a>(known: &'a [AgentProfile], proc: &ForegroundProc) -> Option<&'a AgentProfile>`: pura. Comparación insensible a mayúsculas del basename; `cmdline_contains` sobre `argv.join(" ")`.
- `proc_root` es parámetro para poder testear con un directorio temporal (patrón ya usado en el repo con `temp_dir`).
- Un shell envolviendo (`bash -c codex`, `npx`, `bunx`, `uv run aider`): se mira también `argv[1..=2]`. Limitación documentada: wrappers de más niveles no se detectan.
- Coste: dos lecturas pequeñas por pane con job en primer plano, como mucho cada 250 ms (reusa el temporizador de `AGENTS_REFRESH`) y cacheadas por `(pgid)`: si el pgid no cambia no se vuelve a leer.
- `Pane` gana `agent: Option<DetectedAgent { id, label, color, pgid }>`; se limpia cuando `has_foreground_job()` es falso. Se expone en `PaneSnapshot`/`AgentRow` (`agent_label`) y en `list_panes` (`"agent": "codex"`, `"agent_status_source": "osc7501"|"hook"|"heuristic"|null`).

### A.3 Estado: fuentes y prioridad

`enum AgentStatusSource { Osc7501, Heuristic }`. `Vt` guarda `agent_status_source` y `last_7501_pgid`. La función `effective_agent_status(pane) -> (AgentStatus, Option<AgentStatusSource>)` en `agent_detect.rs` aplica:

1. Si el pane recibió algún 7501 desde que empezó el job en primer plano actual (mismo `pgid`), manda 7501 y las heurísticas se ignoran en ese pane hasta que cambie el `pgid` o llegue `clear`. Los hooks de §B emiten 7501, así que son la misma fuente.
2. Si no, y `[agents].heuristics` es true y hay agente detectado, manda la heurística.
3. Sin agente detectado, la heurística nunca actúa (un `make` largo no es un agente). Con `detect = false` no hay detección ni heurística; 7501 sigue funcionando para cualquier programa.
4. Al terminar el job (`has_foreground_job()` pasa a falso, dos sondeos seguidos para evitar parpadeo) o al llegar OSC 133 `A`: `working` y `blocked` pasan a `idle` (regla de la spec); `done` y `error` persisten hasta el siguiente reporte.

### A.4 Heurísticas (solo con agente detectado)

Implementar como máquina pura `HeuristicTracker` con reloj inyectado (`now: Instant`), alimentada por eventos del `Vt`:

- **H1, título**: primer carácter del título contra `title_working`/`title_idle`/`title_blocked` del perfil (conjuntos o rangos). Coincidencia de working a Working; idle a Idle (o Done si venía de Working); blocked a Blocked. Prioridad más alta entre heurísticas. Para Claude sin 7501 (terminal que no responde la sonda o `tmux`): braille/`✳`.
- **H2, OSC 9;4 (progreso ConEmu)**: `9;4;1;N`/`9;4;3` a Working, `9;4;0` a Idle/Done, `9;4;2` a Error. Es estándar y lo emite Claude (https://claudeissues.com/issue/55111). Nuevo scanner en el wrapper de `monkeyshell_vt` (`Vt::take_progress_event()`), mismo estilo que `AgentStatusScanner`.
- **H3, OSC 9 y OSC 777;notify**: notificación puntual = "necesita atención". No distingue "terminé" de "pido permiso": se mapea a `Done` con fuente `Heuristic`, salvo que el texto contenga (insensible) `approval`/`permission`/`approve`, entonces `Blocked` **[NO CONFIRMADO el texto real que emite Codex]**. Excluir `9;4`. Se ignora el contenido del mensaje para mostrarlo (no confiable); solo se usa para clasificar.
- **H4, actividad de salida**: si el agente no da título ni OSC: Working cuando llegan ≥ 256 B de salida en ventana de 1 s, no precedidos de entrada del usuario en los 300 ms anteriores (descarta el eco de teclear); tras 3 s sin salida, Working pasa a **Done**. Nunca produce `Blocked` ni `Error`.
- Desactivables: `[agents] heuristics = false` apaga H1-H4. Hay que dar granularidad mínima: `heuristics_output = false` apaga solo H4 (la más propensa a falsos positivos).

Honestidad sobre errores (documentar en `docs/agents.md`):

- H4 confunde "esperando tu permiso" con "terminé" (ambos silencio): se muestra como Done con la etiqueta de la UI "Done or waiting" cuando la fuente es heurística. Notificar igual es lo correcto (el usuario tiene que mirar), pero no se puede decir cuál de los dos es.
- Un agente que redibuja un spinner en reposo, o una tarea larga en silencio (compilando sin salida), produce Done/Working falsos.
- Un resize o redibujado completo tras mover un divisor genera una ráfaga: ignorar salida durante 500 ms tras `resize`.
- Solo OSC 7501 (nativo o por hook) distingue de forma fiable Blocked.

## (B) Adaptadores de estado

### B.1 Subcomando `monkeyshell agent-status`

```
monkeyshell agent-status <idle|working|done|blocked|error|clear> [--kind permission|question|auth] [--msg TEXTO] [--app ID] [--json-ok] [--tty RUTA]
```

- Construye `ESC ] 7501 ; state=<s>[:kind=<k>][:app=<id>][:msg=<base64>] BEL`. Solo emite lo que `apply_payload` acepta hoy (`state`); el resto de claves se ignoran con seguridad en MonkeyShell y las usan otras terminales. `msg` se limita a 512 B tras sanear controles y se codifica en base64 (sin dependencias nuevas si ya hay `base64` en el lock; si no, escribirlo a mano, 15 líneas).
- Destino, en este orden: `--tty`; `/dev/tty`; si falla, el tty del ancestro más cercano (recorrer `/proc/<ppid>/fd/0..2` con `readlink` hasta encontrar `/dev/pts/N`); si falla, salida silenciosa con código 0 (un hook no debe romper al agente).
- Si `$TMUX` está definido, envuelve en passthrough `ESC P tmux ; <seq con ESC duplicado> ESC \`. Requiere `allow-passthrough on` en tmux. MonkeyShell no desenvuelve DCS; funciona porque tmux reenvía el OSC a la terminal exterior. Limitación: dentro de tmux, Claude Code consulta a tmux y no a la terminal (§1.1).
- Si existe `MONKEYSHELL_ASK=1` en el entorno (lo fija el panel de preguntas, §C) sale sin hacer nada. Evita que los hooks del usuario ensucien el estado cuando MonkeyShell lanza un agente en segundo plano.
- `--json-ok`: imprime `{}` en stdout. Codex exige JSON en el stdout de `Stop`; Gemini exige que el stdout sea solo JSON **[el valor mínimo aceptado `{}` NO CONFIRMADO en ambos; verificar]**.
- Siempre código de salida 0.
- Variables nuevas en `build_child_envp`: `MONKEYSHELL=1` (los adaptadores pueden comprobar "estoy en MonkeyShell" sin depender de `TERM_PROGRAM`, que se borra). Opcional futuro: `MONKEYSHELL_PANE_ID` para un respaldo por socket (`{"op":"set_agent_status","pane_id":N,"state":".."}`); fuera de alcance de este lote.
- Script equivalente sin binario: `tools/monkeyshell-agent-status` (sh POSIX), `printf '\033]7501;state=%s\007' "$1" > /dev/tty 2>/dev/null; exit 0`.

### B.2 Fragmentos por agente (documentar en `docs/agents.md`)

Claude Code (`~/.claude/settings.json`). Solo hace falta si la terminal no responde la sonda; con la tarea T1 hecha y v2.1.295+ es innecesario. Se deja como respaldo:

```json
{
  "hooks": {
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status working" }] }],
    "PermissionRequest": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status blocked --kind permission" }] }],
    "Notification": [{ "matcher": "permission_prompt|elicitation_dialog|agent_needs_input", "hooks": [{ "type": "command", "command": "monkeyshell agent-status blocked --kind question" }] }],
    "Stop": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status done" }] }],
    "StopFailure": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status error" }] }],
    "SessionEnd": [{ "hooks": [{ "type": "command", "command": "monkeyshell agent-status clear" }] }]
  }
}
```

Codex (`~/.codex/config.toml`; los hooks piden confirmar confianza con `/hooks` la primera vez; `notify` sirve de respaldo mínimo):

```toml
[[hooks.UserPromptSubmit]]
[[hooks.UserPromptSubmit.hooks]]
type = "command"
command = "monkeyshell agent-status working --json-ok"

[[hooks.PostToolUse]]
[[hooks.PostToolUse.hooks]]
type = "command"
command = "monkeyshell agent-status working --json-ok"

[[hooks.PermissionRequest]]
[[hooks.PermissionRequest.hooks]]
type = "command"
command = "monkeyshell agent-status blocked --kind permission --json-ok"

[[hooks.Stop]]
[[hooks.Stop.hooks]]
type = "command"
command = "monkeyshell agent-status done --json-ok"
```

Respaldo solo "listo": `notify = ["monkeyshell", "agent-status", "done"]` (el JSON llega como último argumento; el subcomando debe tolerar un argumento posicional extra y ignorarlo). `PostToolUse` vuelve a Working tras aprobar un permiso porque no hay evento "aprobado". **[NO CONFIRMADO: sintaxis exacta de `PostToolUse` sin `matcher`, y que el stdout vacío o `{}` sea aceptado]**.

Gemini CLI (`~/.gemini/settings.json`; solo con API key o Enterprise desde 2026-06-18):

```json
{
  "hooks": {
    "BeforeAgent": [{ "hooks": [{ "name": "ms-working", "type": "command", "command": "monkeyshell agent-status working --json-ok" }] }],
    "BeforeTool": [{ "matcher": ".*", "hooks": [{ "name": "ms-working-tool", "type": "command", "command": "monkeyshell agent-status working --json-ok" }] }],
    "Notification": [{ "hooks": [{ "name": "ms-blocked", "type": "command", "command": "monkeyshell agent-status blocked --kind permission --json-ok" }] }],
    "AfterAgent": [{ "hooks": [{ "name": "ms-done", "type": "command", "command": "monkeyshell agent-status done --json-ok" }] }],
    "SessionEnd": [{ "hooks": [{ "name": "ms-clear", "type": "command", "command": "monkeyshell agent-status clear --json-ok" }] }]
  }
}
```

`Notification` solo cubre `ToolPermission`. Además Gemini ya cambia el título (`✦` trabajando, `◇` listo, `✋` acción requerida), que cubre H1 sin hooks.

Antigravity CLI (`~/.gemini/config/hooks.json`; la ruta difiere entre la doc oficial y guías de terceros, usar la oficial):

```json
{
  "monkeyshell": {
    "PreInvocation": [{ "hooks": [{ "command": "monkeyshell agent-status working --json-ok" }] }],
    "Stop": [{ "hooks": [{ "command": "monkeyshell agent-status done --json-ok" }] }],
    "SessionStart": [{ "hooks": [{ "command": "monkeyshell agent-status idle --json-ok" }] }]
  }
}
```

No existe hook de permiso: `Blocked` solo por heurística. `Stop` también se dispara con `USER_CANCELED`.

OpenCode: plugin global `~/.config/opencode/plugins/monkeyshell.js` (forma clásica; la API v2 `Plugin.define` cambió y **los nombres de evento no están en la documentación oficial actual, [NO CONFIRMADO]**; validar con el binario instalado):

```js
import { writeFileSync } from "node:fs"
const emit = (state) => {
  try { writeFileSync("/dev/tty", "\u001b]7501;state=" + state + "\u0007") } catch {}
}
export const MonkeyShell = async () => ({
  event: async ({ event }) => {
    if (event.type === "session.idle") emit("done")
    else if (event.type === "session.error") emit("error")
    else if (event.type === "permission.asked") emit("blocked")
    else if (event.type === "session.status") emit("working")
  },
})
```

Escribe directamente a `/dev/tty` (sin depender de que `monkeyshell` esté en el PATH). `session.status` puede dispararse también al volver a idle; el implementador debe filtrar por el valor de `status` cuando lo vea en una captura real.

Aider (`.aider.conf.yml`): solo "listo".

```yaml
notifications: true
notifications_command: monkeyshell agent-status done
```

Goose y Amp: sin mecanismo documentado; quedan en heurística (A.4). Cursor CLI: igual hasta que emita 7501.

## (C) Panel de preguntas agnóstico

### C.1 Nombres y estructura

- Crate `monkeyshell_panel` se queda con su nombre (evita tocar `Cargo.toml` del workspace). Renombrar tipos: `ClaudeEvent` a `AssistantEvent`, `ClaudeUsage` a `AssistantUsage`, `ClaudeRun` a `AssistantRun`. Sin alias públicos (crate interno, sin consumidores externos); los plugins ya pasan por `AssistantRun::start_command`.
- UI: "Ask Claude" pasa a **"Ask AI"** (menú contextual, Preferencias, descripción de atajo, paleta); el título del panel es la etiqueta del proveedor activo ("Claude", "Codex", ...). Estado en `App`: `claude_*` pasa a `assistant_*` (campos y `ClaudeStatus` a `AssistantStatus`); `claude_header` a `assistant_header`.
- Nuevo `monkeyshell_panel/src/provider.rs`:

```rust
pub enum ProviderKind { Claude, Codex, Gemini, Antigravity, OpenCode, Amp, Custom }

pub struct Guarantees { pub no_tools: bool, pub no_writes: bool, pub note: &'static str }

pub struct ProviderConfig {
    pub kind: ProviderKind,
    pub binary: Option<String>,
    pub model: Option<String>,
    pub extra_args: Vec<String>,
    pub custom: Option<CustomCommand>,
}

pub trait OutputParser: Send {
    fn feed(&mut self, bytes: &[u8]) -> Vec<AssistantEvent>;
    fn finish(&mut self) -> Vec<AssistantEvent>;
}

impl ProviderConfig {
    pub fn command(&self, prompt: &str) -> CommandSpec;
    pub fn parser(&self) -> Box<dyn OutputParser>;
    pub fn guarantees(&self) -> Guarantees;
    pub fn label(&self) -> &'static str;
}
```

- `AssistantRun::start(provider: &ProviderConfig, prompt: &str)` construye `command()` + `parser()` y reutiliza `launch` (hoy ya parametrizado por `stream_json: bool`; pasa a recibir `Box<dyn OutputParser>` o `None` para texto plano con el `push_valid_utf8` existente). `start_command(spec)` de los plugins queda con parser `PlainParser`.
- Todas las ejecuciones fijan en `CommandSpec.env`: `MONKEYSHELL_ASK=1`. El prompt se pasa **por stdin** cuando el proveedor lo permita (no aparece en `ps`/`/proc/*/cmdline`; `CommandSpec.stdin` ya existe). Claude mantiene su forma actual (argumento) para no cambiar el comportamiento verificado.
- Cancelación: igual para todos (`killpg(SIGKILL)` sobre el grupo; `process_group(0)` ya está). Mata también a los hijos que el agente haya lanzado.
- Cabecera de uso (`assistant_header`): se mantiene la lógica actual, pero `AssistantUsage` solo se rellena con lo que dé el proveedor (campos `Option`): Claude: todo; Codex: `input_tokens/output_tokens` de `turn.completed.usage`, sin coste ni ventana de contexto; Gemini: tokens de `result.stats`; Antigravity: `usage` y `duration_seconds`; Amp: `usage` por mensaje. Sin dato, no se muestra el campo (ya es así: cada parte es opcional). Nunca inventar coste.

### C.2 Plantillas de comando y parsers por proveedor

| Proveedor | Comando | Parser | Garantías (honestas) |
|---|---|---|---|
| `claude` | el actual (`ask_args`) | `ClaudeStreamParser` = el `StreamParser` actual, sin cambios de comportamiento | Sin herramientas (`--tools ""`), sin MCP, sin ajustes de usuario, sin persistencia: **sí** |
| `codex` | `codex exec --json --sandbox read-only --ephemeral --skip-git-repo-check [-m MODELO] -` (prompt por stdin: **[NO CONFIRMADO que `-` lea stdin; si no, pasarlo como argumento]**) | `CodexJsonlParser`: `item.completed` con `item.type == "agent_message"` a `Chunk(item.text)` (llega el mensaje completo, no deltas, **[NO CONFIRMADO que no haya deltas]**); `turn.completed.usage` a `Usage`; `turn.failed` y `error` a `Failed` | **Parcial**: sandbox de solo lectura, pero el agente puede **leer cualquier fichero accesible y ejecutar comandos de lectura**; no es "sin herramientas". Red no verificada |
| `gemini` | `gemini -p "" --output-format stream-json [-m MODELO]` con el prompt por stdin **[NO CONFIRMADO]** | `GeminiStreamParser`: `message` con rol asistente a `Chunk`; `result.stats` a `Usage`; `error`/exit ≠ 0 a `Failed` (esquema de campos de `message` **[NO CONFIRMADO]**; el parser debe tolerar campos ausentes) | **No garantizable**: no encontré flag de solo lectura documentado. Cuenta de consumidor ya no sirve desde 2026-06-18 |
| `antigravity` | `agy -p "<prompt>" --output-format stream-json [--model M]` | `AgyStreamParser`: `step_update` con `step_type == "agent_response"` y `text_delta` a `Chunk`; `result` a `Usage`/`Finished`/`Failed` (usa `status` y `error`) | **Parcial**: sin `--dangerously-skip-permissions`, lo que pida aprobación se deniega en blando; los modos `auto` aprueban solos "acciones seguras en el workspace". No hay solo lectura documentado |
| `amp` | `amp --execute --stream-json --no-notifications` (flag `--no-notifications` según tercero **[NO CONFIRMADO]**) | `ClaudeStreamParser` reutilizado (esquema `assistant`/`result` compatible) más lectura de `usage` | **No garantizable**: sin flags de restricción documentados |
| `opencode` | `opencode run [--model M] "<prompt>"` en texto, sin `--auto` | `PlainParser` con eliminación de ANSI. `--format json` solo después de capturar el esquema real y guardar fixtures | **No garantizable**: no está claro si `run` aprueba permisos solo. Probar en vivo |
| `custom` | `[assistant.custom] command = ["mi-agente","--ask"]`, `stdin = true|false`, `parser = "plain"|"claude_stream"|"ndjson_text"`, `text_pointer = "/message/text"` | según `parser`; `ndjson_text` extrae el texto con un JSON Pointer | Ninguna: es del usuario |

Parser `plain` (respaldo universal): acumula bytes y emite `Chunk` en UTF-8 válido (reusar `push_valid_utf8`), elimina secuencias ANSI CSI/OSC, `Finished{success}` al salir. Cubre Aider (`aider --message-file - --no-git --no-auto-commits --dry-run --no-stream --no-pretty --chat-mode ask`, **[NO CONFIRMADO que `ask` esté aceptado por `--chat-mode` ni que `-` lea stdin]**, y mete banner de versión/modelo en la salida) y Goose (`goose run -q --no-session -t "<prompt>"` con `GOOSE_MODE=chat` en el entorno, **[NO CONFIRMADO que sea honrado en no interactivo]**). Estos dos van como proveedores `custom` de ejemplo en `docs/agents.md`, no como variantes con soporte.

Política de seguridad del panel:

- `Guarantees { no_tools, no_writes }` se calcula por proveedor. Si no es `no_tools && no_writes`, la primera vez el panel no ejecuta: muestra "Este proveedor puede usar herramientas y leer su disco. Para continuar activa `acknowledge_tool_access = true` en `[assistant]`" y un checkbox en Preferencias. Con el reconocimiento activo, el panel muestra una insignia fija "puede usar herramientas".
- Nada se envía hasta que el usuario lo pide (se mantiene). El contenido sigue siendo el de `build_prompt`/`claude_context_for` (renombrar a `assistant_context_for`).
- Se declara en `docs/agents.md` que ningún proveedor distinto de Claude cuenta con la garantía "sin herramientas" verificada. Esa afirmación solo se puede hacer tras probar cada binario en vivo; hasta entonces: no prometerla.

### C.3 Configuración `[assistant]` y compatibilidad

```toml
[assistant]
provider = "auto"
model = ""
show_usage = true
acknowledge_tool_access = false

[assistant.codex]
binary = "codex"
extra_args = []
```

- `monkeyshell_config`: `AssistantSettings { provider: String, model: Option<String>, show_usage: bool, acknowledge_tool_access: bool, providers: BTreeMap<String, ProviderOverrides { binary, model, extra_args }>, custom: Option<CustomCommand> }` con `effective_model()` como hoy. `ClaudeSettings` y `Config.claude` se **sustituyen** por `Config.assistant`.
- Carga (`RawConfig`): lee `assistant` y `claude`. Si hay `[assistant]`, manda; si solo hay `[claude]`, se convierte a `AssistantSettings { provider: "claude", model, show_usage }` (mismos valores, mismo comportamiento para quien ya la tenía). Si están las dos, `[assistant]` gana campo a campo por orden: `[assistant]` explícito, luego `[claude]`, luego defecto. Valores rotos caen al defecto sin panic (tests existentes de `claude_settings_tests` se portan).
- Guardado (`to_raw`/save): escribe `[assistant]` y **omite** `[claude]`. Test de round-trip y de que un fichero antiguo con `[claude]` se reescribe sin pérdida.
- `provider = "auto"` (nuevo defecto) resuelve así: agente detectado en el pane enfocado si tiene proveedor; si no, el primer binario encontrado en `PATH` en el orden `claude`, `codex`, `agy`, `gemini`, `opencode`, `amp`. Un usuario que ya tenía `claude` instalado obtiene el mismo comportamiento de antes. Sin ninguno: mensaje claro "no se encontró ningún agente compatible; configura `[assistant]`".
- `MONKEYSHELL_CLAUDE_BIN` se mantiene como alias (aplica solo si el proveedor resuelto es `claude`); nuevo `MONKEYSHELL_ASK_BIN` sobrescribe el binario de cualquier proveedor.
- Atajo: `KeyAction::AskClaude` pasa a `KeyAction::AskAssistant`; `as_str` devuelve `ask_assistant`; el parser de config acepta `ask_claude`, `ask_ai` y `ask_assistant` (alias). Combinación por defecto `Ctrl+Shift+Y` sin cambios. `ui_state.overlays` mantiene `claude` (booleano, compatibilidad del protocolo) y añade `assistant` con el mismo valor; documentar en el protocolo de socket.

## (D) Lanzador de agente / worktree agnóstico

- `AgentProfile.launch: Vec<String>` (argv con el marcador `{prompt}`) y `initial_prompt: bool`. Predeterminados (el implementador debe verificar cada flag con `--help` del binario; los marcados no están confirmados):
  - `claude`: `["claude", "{prompt}"]` (interactivo con prompt inicial)
  - `codex`: `["codex", "{prompt}"]` **[NO CONFIRMADO]**
  - `gemini`: `["gemini", "-i", "{prompt}"]` **[NO CONFIRMADO]**
  - `antigravity`: `["agy", "{prompt}"]` **[NO CONFIRMADO]**
  - `opencode`: `["opencode", "--prompt", "{prompt}"]` **[NO CONFIRMADO]**
  - `amp`, `aider`, `goose`, `cursor`: `initial_prompt = false`: solo se teclea el comando (`amp`, `aider`...) y la tarea no se envía; la UI de Preferencias avisa "este agente no acepta prompt inicial".
- `agent_worktree.rs`: reemplazar `claude_launch_keystrokes(task)` por `launch_keystrokes(profile: &AgentProfile, task: &str) -> Vec<u8>`. Se conservan las reglas actuales (y sus tests renombrados): sin newline final, controles del texto reemplazados por espacio, comillas simples que no pueden romperse (`shell_single_quote`); los tokens de plantilla se citan solo si contienen caracteres fuera de `[A-Za-z0-9_./=:-]`.
- `[agents].launcher` (id del agente) se elige en Preferencias, sección Agents (lista desplegable con los `known` y "Custom"); el texto de esa sección deja de decir `claude -p "..."` y usa la etiqueta del agente elegido. `MenuAction::NewAgentWorktree` ("New Agent Worktree…") y la paleta no cambian de nombre; el diálogo muestra "Agent: <etiqueta>".
- `App::create_agent_worktree_tab` (app.rs ~2990) llama a `launch_keystrokes` con el perfil elegido. Si el binario no existe en `PATH`, se escribe igual (el shell lo dirá) pero la UI avisa antes con una comprobación `which`.
- Decisión de producto (marcar en el informe): cambiar de `claude -p '...'` (impresión, no interactivo) a `claude '...'` (interactivo). Si el dueño quiere conservar el modo impresión, añadir `launch_mode = "print"` por agente. Recomendación: interactivo, porque con `-p` el agente sale y nunca aparece en la vista de agentes.

## (E) Migración y nombres

| Dónde | Cambio |
|---|---|
| `README.md` línea 26 ("Ask Claude") | "Ask AI: envía la selección, el último bloque o la pantalla a tu agente de código (Claude Code, Codex, Gemini, Antigravity, OpenCode, Amp o un comando propio) y lee la respuesta en un panel" |
| `README.md` línea 45 | "OSC 7501 agent-status reporting (the protocol Claude Code uses and any agent can adopt via hooks)"; añadir enlace a `docs/agents.md` |
| `README.md` línea 150 (tabla de atajos) | "Ask AI" |
| `monkeyshell/README.md`, `SECURITY.md`, `AGENTS.md` (descripción de `monkeyshell_panel`: "capa Claude" a "capa de asistente con proveedores") | revisar cada mención; la garantía "sin herramientas" se reescribe por proveedor |
| `site/` | `data.ts`, `docs.ts`, `changelog.ts`, `Landing.astro`, `AskDemo.tsx`, `TerminalDemo.tsx`, `i18n/*.json`, `i18n/docs/*.json`: "Claude" a "agentes/agents" salvo donde se hable de Claude Code concretamente. Página `docs/claude` pasa a `docs/ask-ai` y se deja redirección de `/docs/claude`. Nueva página `docs/agents` (copia de `docs/agents.md`) |
| `CHANGELOG.md` (Unreleased) | entradas: sonda OSC 7501, detección de agentes, `agent-status`, `[assistant]` y proveedores, alias `ask_claude` y `[claude]` |
| `docs/2026-11-22-monkeyshell-control-socket-protocol.md` | `agent` y `agent_status_source` en `list_panes`; `overlays.assistant` |
| Docs históricos (`docs/2026-11-20-...`, planes M0/M1/M2) | no se tocan (son registro de lo decidido entonces) |
| `examples/plugins/explain-with-claude` | se mantiene tal cual (llama a la CLI `claude` por diseño); añadir `examples/plugins/explain-with-agent/` con `run.sh` que usa `$MONKEYSHELL_ASK_CMD` **[opcional, fuera del camino crítico]** |

Se mantienen como alias: clave de config `[claude]`, acción de atajo `ask_claude`, variable `MONKEYSHELL_CLAUDE_BIN`, campo `overlays.claude`. Texto visible y nombres internos pasan a "assistant".

## (F) Tareas en orden de implementación

Cada tarea: TDD (test primero, junto con la lógica), `cargo test --workspace` y `cargo clippy --workspace --all-targets -- -D warnings` limpios, sin comentarios nuevos, commits en inglés sin atribución. No tocar `monkeyshell_vt/src/vendored/`.

1. **Sonda OSC 7501** (`monkeyshell_vt/src/lib.rs`). `AgentStatusScanner` detecta payload `?` y devuelve posiciones; `Vt::feed` divide el chunk en cada sonda, alimenta al motor hasta ahí, apendea la respuesta a `pending_writes` y continúa. Respuesta: `ESC ] 7501 ; ? : states=idle,working,done,blocked,error : kinds=permission,question,auth ESC \` (sin espacios; **verificar el formato exacto contra la spec**). Tests: la sonda sola produce la respuesta; sonda más `ESC[c` en el mismo chunk deja la respuesta 7501 **antes** que la de DA1; sonda partida en dos `feed`; payload `?` con basura no produce respuesta ni panic. Verificación en vivo: arrancar `claude` (≥2.1.295) en un pane y comprobar que el punto aparece.
2. **Semántica 7501 completa**. Aceptar `id=` (registros hijo, tope 64 por pane, el estado del pane es el raíz si existe, si no el más urgente de los hijos) en vez de descartar; parsear `kind`, `app`; `clear` con id borra solo ese registro y sin id limpia todo; descartar el reporte entero si rompe los límites de la spec. `Vt::agent_report()` devuelve `AgentReport { status, kind, app }`; `agent_status()` se conserva. Tests con casos de la spec (límites, base64 inválido ignorado, last-key-wins).
3. **Reset por fin de proceso/prompt**. `Vt::drop_transient_agent_status()` (working/blocked a idle). Se llama al detectar OSC 133 `A` y al terminar el job en primer plano (T5). Test: working, luego 133;A, queda idle; done persiste.
4. **Config `[agents]`** (`monkeyshell_config/src/lib.rs`): structs de A.1, `default_known_agents()`, fusión por `id`, carga tolerante, round-trip. Tests: fichero vacío, entrada con campos rotos, id duplicado, `enabled = false`.
5. **`agent_detect.rs`**: `read_foreground`, `match_agent` con `proc_root` inyectable; tests con árbol `/proc` falso (`comm`, `cmdline` con NUL, `node` con ruta de paquete, líder ausente). Integrar en `Pane` (`agent`), `PaneSnapshot`/`AgentRow` (`agent_label`), `list_panes`. Tabla de la fila en `agents_panel.rs` muestra la etiqueta y el color del agente.
6. **Heurísticas** (`HeuristicTracker`, scanner de OSC 9/9;4/777 en `monkeyshell_vt`): tests con reloj inyectado: ráfaga a Working; silencio 3 s a Done; eco de entrada no cuenta; resize silencia 500 ms; título por glifo; precedencia (7501 anula todo); `heuristics = false` y `heuristics_output = false`; sin agente detectado nada actúa. Calibrar glifos con capturas reales y guardarlas como fixtures.
7. **`effective_agent_status`** y sustitución de los usos directos de `vt.agent_status()` (`main.rs` `agent_status_for_panel`/`notify_agent_status_change`, snapshot de `agents_panel.rs`, evento `agent_status_changed`) más etiqueta "Done or waiting" cuando la fuente es heurística.
8. **`monkeyshell agent-status`** y `tools/monkeyshell-agent-status`, `MONKEYSHELL=1` en `build_child_envp`. Funciones puras `build_sequence(state, kind, app, msg) -> Vec<u8>`, `find_ancestor_tty(proc_root, pid)`, `wrap_tmux(seq)`. Tests: secuencia exacta, msg con controles y base64, tmux, `MONKEYSHELL_ASK=1` sin salida, estado inválido, código 0 siempre. Prueba de ida y vuelta: alimentar la secuencia generada a `Vt` y comprobar el estado.
9. **`docs/agents.md`**: matriz (G), snippets de B.2 (copiados tal cual), limitaciones de A.4, aviso de Gemini CLI/Antigravity, política de garantías de C.2.
10. **Panel: renombrado y trait** (`monkeyshell_panel`): `Assistant*`, `provider.rs`, `ClaudeStreamParser` idéntico al actual (los tests existentes pasan sin cambiar sus aserciones), `PlainParser` con ANSI, env `MONKEYSHELL_ASK=1`. Los tests de `ask_args` se mantienen.
11. **Parsers Codex/Gemini/Antigravity/Amp** con fixtures reales capturadas en vivo (`codex exec --json "hi"`, etc., grabadas por el implementador; no inventar esquemas). Si un agente no está instalado en la máquina, el parser queda tras `#[ignore]` o se omite del conjunto con soporte y se documenta como "no verificado". Tests: stream partido por bytes, línea no JSON, mensaje vacío, error con exit ≠ 0, uso presente y ausente.
12. **Config `[assistant]`** y compatibilidad (C.3), `KeyAction::AskAssistant` con alias, `MONKEYSHELL_ASK_BIN`, resolución `auto`. Tests: `[claude]` antiguo carga igual, `[assistant]` gana, ambos, valores rotos, round-trip sin `[claude]`, `ask_claude` y `ask_ai` en atajos.
13. **App/UI**: `ask_claude()` a `ask_assistant()`, `assistant_header`, textos de Preferencias, `MenuAction::AskAssistant` ("Ask AI"), `overlays.assistant`, insignia "puede usar herramientas", checkbox de reconocimiento. Test de `assistant_header` ya existentes portados.
14. **Lanzador**: `launch_keystrokes`, perfiles `launch`, Preferencias, aviso si falta el binario. Los 5 tests de `claude_launch_keystrokes` se renombran y siguen valiendo para el perfil `claude`.
15. **Docs y sitio** (§E), `CHANGELOG`.
16. **Verificación en vivo** con los agentes instalados: para cada uno, estado por hook, título/heurística y panel de preguntas; actualizar la matriz con "verificado en vivo" o "no verificado". Se hace con el binario real y el socket de control (`ui_state`, `list_panes`).

### Riesgos

- Sondeo y DA1 en el mismo chunk: si el orden falla, Claude concluye "no soportado" y no emite. Test explícito (T1).
- Formato exacto de la respuesta de la sonda y mecanismo real de detección de Claude **[NO CONFIRMADO]**: si no se enciende el punto tras T1, capturar con `script` lo que Claude envía al arrancar.
- Hooks que escriben al tty equivocado o sin tty: el respaldo por ancestro mitiga; sin él, no hay señal (el agente sigue funcionando).
- Hooks de Codex: confianza obligatoria y exigencia de JSON; hooks de Gemini: stdout solo JSON. Un fallo ahí puede ensuciar el agente; `--json-ok` mitiga, verificar.
- Panel con proveedores sin garantía de solo lectura: mitigado con reconocimiento explícito y la mejor aproximación por proveedor, no con una promesa.
- Gemini CLI: la cuenta de consumidor ya no sirve; no invertir en pulir su parser sin verificar que alguien lo use.
- Cambio `claude -p` a `claude`: decisión del dueño.

### Lo que no se puede hacer de forma fiable

- Distinguir "terminó" de "me pide permiso" sin cooperación del agente (solo 7501, título con glifo de bloqueo en Gemini, o hooks).
- Saber que un agente "trabaja" con silencio de salida (tareas largas sin eco).
- Detectar agentes envueltos en varios niveles de wrapper o ejecutándose dentro de `ssh`/contenedores (el proceso en primer plano es `ssh`/`docker`). Con 7501 dentro de ssh sí funciona si el remoto lo emite.
- Garantizar solo lectura o "sin herramientas" en Codex, Gemini, Antigravity, Amp, OpenCode, Aider, Goose con lo que documentan hoy.
- Respuesta del panel con deltas incrementales en proveedores que solo emiten el mensaje completo (Codex).

## (G) Matriz agente por capacidad

Leyenda: Sí = soportado por el diseño y con fuente; Parcial = con limitaciones indicadas; No = no hay mecanismo; V = verificar en vivo (nada de esto está verificado en este lote).

| Agente | Detección por proceso | Estado por hook/protocolo | Estado por heurística | Panel de preguntas | Worktree/lanzador |
|---|---|---|---|---|---|
| Claude Code | Sí (`claude`, ruta `@anthropic-ai/claude-code`) | Sí: 7501 nativo si hay sonda (docs terminal-config) + hooks (docs hooks) | Parcial: título braille/`✳` solo sin 7501, OSC 9;4 (issues, V) | Sí, con garantía "sin herramientas" (código actual) | Sí (`claude "<tarea>"`) |
| Codex CLI | Sí (`codex`; V el nombre real del proceso) | Sí: hooks `UserPromptSubmit`/`PermissionRequest`/`Stop`, `notify` solo "listo" (config-advanced, hooks) | Parcial: OSC 9/BEL vía `tui.notification_method`, título (V) | Parcial: `exec --json`, sandbox solo lectura; no "sin herramientas" | Parcial (`codex "<tarea>"` V) |
| Gemini CLI | Sí (`gemini`, ruta `@google/gemini-cli`) | Sí: `BeforeAgent`/`AfterAgent`/`Notification`(permiso) (docs hooks) | Sí: título `✦`/`◇`/`✋` (config reference) | Parcial: `-p --output-format stream-json`; sin garantía; sin servicio consumidor desde 2026-06-18 | Parcial (`gemini -i`, V) |
| Antigravity CLI (`agy`) | Sí (`agy`) | Parcial: `PreInvocation`/`Stop`; sin evento de permiso (docs hooks) | Parcial: solo actividad; título por script del usuario (V) | Parcial: `-p --output-format stream-json`; denegación en blando; sin solo lectura | Parcial (V) |
| OpenCode | Sí (`opencode`) | Parcial: plugin con `session.idle`/`permission.asked`/`session.error`, nombres no confirmados en docs actuales | Parcial: actividad (V) | Parcial: texto plano; `--format json` sin esquema documentado; permisos no claros | Parcial (`--prompt`, V) |
| Aider | Sí (`python` + `aider`) | Parcial: `--notifications-command` solo "listo" (docs) | Parcial: actividad | Parcial: `--message` + `custom` (V); edita ficheros por naturaleza, mitigado con `--chat-mode ask --dry-run` (V) | No (no acepta prompt inicial interactivo) |
| Goose | Sí (`goose`) | No documentado | Parcial: actividad | Parcial: `goose run -q` texto; esquema stream-json no documentado; permisos no verificados | No (sin prompt inicial documentado) |
| Amp | Sí (`amp`) | No documentado | Parcial: actividad | Parcial: `--execute --stream-json` (esquema compatible con Claude, doc oficial); sin restricción de herramientas documentada | No (V) |
| Cursor CLI | Sí (`cursor-agent`, V) | No (sin 7501; petición abierta en el foro de Cursor) | Parcial: actividad | No verificado (la doc consultada redirigió) | No verificado |

## Checklist de aceptación

- [ ] `OSC 7501 ; ?` recibe respuesta y el orden frente a DA1 está cubierto por test; con `claude` ≥ 2.1.295 el punto de estado se enciende (comprobado en vivo).
- [ ] `id=` ya no descarta reportes; `kind`/`app` parseados; `working`/`blocked` se limpian al terminar el job u OSC 133 `A`.
- [ ] `[agents]` carga, fusiona por `id`, tolera valores rotos; defectos para los 9 agentes de §A.1.
- [ ] Detección por `/proc/<pgid>` con `proc_root` inyectable y tests; etiqueta y color en la vista de agentes y `agent` en `list_panes`.
- [ ] Heurísticas con reloj inyectado, apagables por `heuristics` y `heuristics_output`; ninguna actúa sin agente detectado o con 7501 activo; glifos calibrados con capturas reales.
- [ ] `monkeyshell agent-status` y `tools/monkeyshell-agent-status` con respaldo de tty y tmux, `MONKEYSHELL_ASK=1` lo silencia, siempre exit 0.
- [ ] `docs/agents.md` con los fragmentos de B.2 y la matriz, indicando qué está verificado en vivo y qué no.
- [ ] Panel renombrado a Ask AI; parser de Claude sin cambios de comportamiento; proveedores `codex`, `gemini`, `antigravity`, `amp`, `custom` y `plain` con fixtures reales; sin esquemas inventados.
- [ ] `[assistant]` con compatibilidad: `[claude]` antiguo carga igual, guardado sin `[claude]`, alias `ask_claude`/`ask_ai`, `MONKEYSHELL_CLAUDE_BIN`.
- [ ] Proveedores sin garantía exigen `acknowledge_tool_access` y muestran la insignia; ninguna afirmación de "sin herramientas" para no-Claude sin prueba en vivo.
- [ ] Lanzador por agente configurable, controles saneados, sin newline final, decisión sobre `-p` tomada por el dueño.
- [ ] README, sitio, `CHANGELOG`, protocolo de socket y `AGENTS.md` actualizados según §E.
- [ ] `cargo test --workspace` y `cargo clippy --workspace --all-targets -- -D warnings` limpios; cero comentarios nuevos; sin atribución de IA en los commits.
