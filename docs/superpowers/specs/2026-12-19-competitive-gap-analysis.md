# MonkeyShell: análisis competitivo y brechas para ser "la mejor terminal"

Fecha: 2026-12-19. Versión analizada: MonkeyShell 0.6.0 (commit `3a78cfb`). Alcance: Linux/Wayland, usuario que trabaja con agentes de IA y servidores. El número de usuarios queda fuera de la comparación.

Convenciones: **Sí** = confirmado en fuente primaria o en el código; **Parcial** = existe con límites; **No** = no existe (para MonkeyShell, tras revisar el código); **[NC]** = no confirmado en esta investigación (no pude verificarlo contra una fuente primaria o contra el código). Los números entre corchetes `[n]` remiten al apéndice de fuentes. Las estrellas de GitHub son las que devolvió `gh api` el 2026-12-19; son un dato de contexto, no un criterio.

## 1. Resumen (8 líneas)

1. MonkeyShell 0.6.0 ya es un emulador sólido y poco común: wgpu sin toolkit, paneles, vista de agentes, vista de cambios git, socket de control, plugins, i18n y arnés de UI. Arranca en 0.3-0.4 s frente a 1.26 s de Ghostty en la misma máquina (medición propia del 2026-11-22).
2. La brecha más grande no es de funciones sueltas: es de arquitectura. No hay daemon ni sesiones persistentes (cerrar la ventana mata los procesos), y es lo que ya tienen herdr, Zellij, tmux, Orca y, en parte, kitty.
3. Faltan protocolos que los agentes ya usan: kitty graphics (Claude Code 2.1.353 muestra miniaturas solo en Ghostty y kitty), ligaduras (el renderer usa `Shaping::Basic`), grapheme clustering y XTGETTCAP.
4. OSC 7501 dejó de ser un diferenciador: lo publicó Mitchell Hashimoto el 2026-10-06 y ya lo muestran kitty 0.50 (barra de pestañas) y Zellij 0.46 (bandeja de atención), y lo parsean Ghostty (libghostty) y Rio.
5. Zellij 0.46 (2026-11-11) se convirtió también en terminal de escritorio con bandeja de atención, vistas previas de sesión y sesiones persistentes: es el competidor que más se acerca a la tesis de MonkeyShell desde el otro lado.
6. Los orquestadores (Orca, Paradev/Superset) ya cubren worktrees por tarea, revisión con anotaciones, móvil y SSH. MonkeyShell no debe competir en eso entero, sino ser la terminal que mejor los complementa o integra lo esencial.
7. La atención del usuario es el cuello de botella real en sesiones paralelas (permisos sin ver durante minutos, pestañas idénticas); MonkeyShell tiene la base (vista de agentes, avisos) pero no cierra el ciclo: no se puede responder un permiso desde la bandeja.
8. Orden recomendado: medir latencia y ligaduras (v0.7), gráficos kitty + worktrees/revisión + SSH (v0.8), daemon persistente + accesibilidad (v1.0).

## 2. Tabla comparativa de capacidades

Columnas: MonkeyShell (MS), Ghostty 1.4 (G), kitty 0.51 (K), WezTerm (W), Warp (Wp), Zellij 0.46 (Z), Ptyxis 50 (Pt), Orca (O, orquestador). Las celdas con [NC] son lo que no pude verificar; no las he rellenado de memoria.

| # | Capacidad | MS | G | K | W | Wp | Z | Pt | O |
|---|---|---|---|---|---|---|---|---|---|
| 1 | Render GPU nativo en Wayland | Sí (wgpu+winit, [r1]) | Sí [1] | Sí [3] | Sí [NC versión] | Sí (cliente Rust) [6] | Parcial: terminal propia con UI textual [8] | Sí (GTK4) [NC] | Parcial: Electron/WebGL [10] |
| 2 | Kitty keyboard protocol | Sí (`kitty_keyboard.rs`) | [NC] | Sí (origen) | [NC] | [NC] | [NC] | [NC] | [NC] |
| 3 | Kitty graphics | **No** | Sí, completo desde 1.4 [1] | Sí (origen) | [NC] | [NC] | Sí desde 0.45 (según título de release) [8] | [NC] | [NC] |
| 4 | Sixel / imágenes iTerm2 | **No** | [NC] | No (sin sixel por diseño) [NC] | [NC] | [NC] | [NC] | [NC] | [NC] |
| 5 | Synchronized output (modo 2026) | Sí (`SyncUpdateScanner`) | [NC] (no aparece en notas 1.4) | [NC] | [NC] | [NC] | [NC] | [NC] | [NC] |
| 6 | OSC 133 (marcas de prompt/bloques) | Sí (saltar prompt, copiar salida) | Sí (`click_events=2`) [1] | Sí [NC] | [NC] | Sí (bloques) [NC] | [NC] | [NC] | [NC] |
| 7 | OSC 7501 (estado de programa) | Sí, y la fuente prioritaria de la vista de agentes | Parsea, la GUI lo ignora por ahora [1] | Sí, en barra de pestañas (0.50) [3] | [NC] | [NC] | Sí, bandeja de atención [8] | [NC] | [NC] |
| 8 | OSC 8 hipervínculos y OSC 52 portapapeles | Sí | [NC] | Sí [NC] | [NC] | [NC] | [NC] | [NC] | [NC] |
| 9 | OSC 5522 (portapapeles kitty) | No | Sí (GTK y macOS) [1] | Sí (origen) [NC] | [NC] | [NC] | [NC] | [NC] | [NC] |
| 10 | Ligaduras de tipografía | **No** (`Shaping::Basic`) | [NC] (no mencionado en 1.4) | Sí [NC] | Sí [NC] | [NC] | n/a | [NC] | Sí (WebGL/xterm) [NC] |
| 11 | Grapheme clustering (modo 2027) / Unicode reciente | No (alacritty_terminal 0.25.1 sin evidencia) [NC] | Parcial: solo aparece en una corrección de fallo [1] | [NC] | [NC] | [NC] | [NC] | [NC] | [NC] |
| 12 | Búsqueda en scrollback | Sí (píldora en el panel) | Sí desde 1.3 [2] | Sí [NC] | Sí [NC] | [NC] | [NC] | [NC] | [NC] |
| 13 | Paneles y pestañas integrados | Sí | Sí (splits con arrastre) [1] | Sí (+ pestañas verticales 0.48) [3] | Sí [NC] | Sí | Sí | Sí (pestañas, perfil por pestaña) [5] | Sí (splits infinitos) [10] |
| 14 | Sesiones persistentes / desacoplar y reconectar | **No** (solo `saved_layouts` que recrea shells) | No (solo restauración de ventanas en macOS) [1] | Parcial: `restore_session_after_logout` con scrollback [3] | Sí vía mux (WezTerm mux server) [NC esta sesión] | [NC] | Sí [8] | [NC] | Sí, scrollback sobrevive reinicios; servidor remoto `orca serve` [10] |
| 15 | SSH / máquinas remotas integradas | **No** (agente dentro de `ssh` no se detecta) | No | Parcial: kitten ssh [NC] | Sí (dominios SSH) [NC esta sesión] | [NC] | Sí vía sesiones [NC] | No | Sí, worktrees SSH con reconexión y port forwarding [10] |
| 16 | Vista de todos los agentes y estado | Sí (vista de agentes agrupada, contador, punto por pestaña) | No | Parcial: indicador en barra de pestañas [3] | No | Parcial: barra de agentes de terceros [7] | Sí, bandeja de atención + vistas previas [8] | No | Sí ("Needs you") [10] |
| 17 | Detección de agente por proceso + hooks | Sí (Claude, Codex, Gemini, agy, OpenCode, Aider, Goose, Amp, Cursor) | No | No | No | Sí (CLIs de terceros reconocidos) [7] | No | No | Sí [10] |
| 18 | Worktree por tarea | Parcial (formulario de worktree de agente, rama marcada en el título) | No | No | No | [NC] | No | No | Sí [10][12] |
| 19 | Revisión de diff integrada y feedback al agente | Parcial: vista de cambios de solo lectura | No | No | No | [NC en 2026-Q4] | No | No | Sí, anotar líneas y reenviar al agente [10] |
| 20 | Responder permisos desde la bandeja o el móvil | **No** | No | No | No | [NC] | Parcial: enviar un comando desde la vista previa [8] | No | Sí (app móvil, responde en chat) [10] |
| 21 | Control programático (socket/CLI) | Sí (socket 0600 con UID del par, `list_panes`, `subscribe`) | Parcial: AppleScript solo macOS [1] | Sí (remote control) [NC] | Sí (Lua + CLI) [NC] | Settings file [6] | Sí (`zellij events` + plugins) [9] | No | Sí (CLI, orquestación) [10] |
| 22 | Plugins / scripting | Sí (acciones de menú/paleta, `.mcplugin`, con confianza explícita) | No | Sí (kittens) [NC] | Sí (Lua) [NC] | [NC] | Sí (plugins WASM) [9] | No | Sí (bots, CLI) [10] |
| 23 | Terminal desplegable (quick terminal) | **No** | Sí (GTK y Wayland) [1] | [NC] | [NC] | [NC] | [NC] | [NC] | n/a |
| 24 | Recarga de configuración en caliente | No encontré vigilancia de archivo (Preferencias aplica en vivo; el archivo editado a mano no) [NC] | Sí [NC] | Sí [NC] | Sí [NC] | [NC] | Sí (pantalla de ajustes en ejecución) [8] | Sí (dconf) [NC] | n/a |
| 25 | Accesibilidad (lector de pantalla) | **No** (sin AccessKit) | Parcial: VoiceOver en macOS [1] | [NC] | [NC] | [NC] | [NC] | Parcial vía GTK [NC] | [NC] |
| 26 | Latencia y rendimiento medidos y publicados | Parcial: arranque y RSS propios; latencia no medida (lo admite su propio doc) | Sí, cifras propias de 1.4 (parseo 5,7x, scrollback comprimido) [1] | Sí (+15-35 % en 0.49) [3] | [NC] | [NC] | Énfasis declarado en latencia [8] | [NC] | n/a |
| 27 | IA integrada en el emulador | Parcial: Ask Claude opcional, solo `claude`, sin herramientas | No | No | No | Sí: agentes propios (Oz) + CLIs [6][7] | No | No | Sí: bots, chat o terminal [10] |
| 28 | Revisión de seguridad documentada públicamente | Sí (revisión de seguridad 2026-11-21, SECURITY.md) | Sí (7-10 avisos corregidos en 1.4, el número varía según fuente) [1] | [NC] | [NC] | [NC] | [NC] | [NC] | Sí (página de seguridad de bots) [10] |

Notas de la tabla. Fila 3: Zellij 0.45 con "Kitty graphics" solo consta en el título de release, no leí su contenido [8]. Fila 14, WezTerm: el árbol del repo contiene `wezterm-mux-server` y `wezterm-ssh`, pero el README no describe las funciones [11]. Fila 18/19: Orca documenta worktrees y anotación de diffs en su README [10]; Paradev (antes Superset) también [12]. Fila 24: busqué `notify`, `inotify`, `RecommendedWatcher` y `mtime` en `monkeyshell/src` y `monkeyshell_config` y no hay vigilancia de archivo; no probé el binario. Fila 25: no hay `accesskit` en ningún `Cargo.toml` ni `.rs`. Fila 2: el soporte de kitty keyboard de MonkeyShell está en `monkeyshell/src/kitty_keyboard.rs` (21 KB con tests).

Qué NO pude comprobar y por tanto no afirmo: la lista exacta de protocolos de WezTerm, Ptyxis y Warp en 2026 (sus notas de versión no se pudieron leer: el NEWS de Ptyxis devolvió HTTP 406 y el changelog de Warp de 2026 se leyó solo en parte), y si Ghostty soporta modo 2027 y salida sincronizada (no aparecen en las notas de 1.4).

## 3. Las 10 cosas que más separan a MonkeyShell de "la mejor"

Orden por impacto para un usuario real de Linux con agentes de IA y servidores. Esfuerzo: S (días), M (1-2 semanas), L (varias semanas), XL (un trimestre o rediseño).

### 1. Daemon persistente con clientes (desacoplar y reconectar)
- **Qué es:** los procesos viven en un servidor en segundo plano; la ventana es un cliente. Cerrar la ventana, un fallo de la GUI o una actualización no matan a los agentes. Reiniciar la máquina restaura el diseño y el scrollback.
- **Quién ya la tiene:** herdr ("detach without stopping work", servidor en segundo plano, restaura diseño y reanuda sesiones de agente soportadas) [4]; Zellij y tmux; Orca (scrollback que sobrevive a reinicios) [10]; kitty de forma parcial (`restore_session_after_logout`, 0.50) [3].
- **Por qué importa:** es el dolor central con agentes largos y con SSH inestable; hoy cerrar el panel o crashear pierde horas de contexto. Es también la base para el móvil y el remoto.
- **Esfuerzo:** XL. **Pista técnica:** sacar `Pane` (Pty + Vt) de `monkeyshell/src/session.rs` a un proceso servidor (nuevo crate `monkeyshell_daemon`) que mantenga `monkeyshell_pty` y `monkeyshell_vt` vivos; la GUI (`app.rs`, `layout.rs`) pasa a cliente que recibe snapshots/damage. `control_socket.rs` y `ui_control.rs` ya definen un protocolo local con autenticación por UID del par; sirve de punto de partida, pero hoy es de control, no de streaming de celdas.
- **Riesgo:** alto. Cambia la propiedad de datos en toda la app (45 campos en `App`), añade latencia si se serializa mal y exige versionar el protocolo. Mitigar con un prototipo detrás de un flag y la suite de UI actual (`tools/msui.py`) como red de seguridad.

### 2. Remoto y SSH de primera clase
- **Qué es:** abrir un panel en otra máquina con reconexión, detectar agentes y estado dentro de `ssh`/`docker`, mostrar el host en el título del panel y en la vista de agentes.
- **Quién la tiene:** Orca (SSH worktrees con reconexión y port forwarding) [10]; herdr ("varias máquinas, una ventana", reconexiones independientes) [4]; WezTerm con dominios SSH [NC esta sesión].
- **Por qué importa:** el perfil del dueño es servidores. `docs/agents.md` admite que un agente dentro de `ssh` o `docker` no se detecta (solo sobrevive un 7501 reenviado).
- **Esfuerzo:** M (solo detección y etiquetado de host) a L (dominios con reconexión, dependen del punto 1). **Pista:** `agent_detect.rs` (hoy mira el proceso en primer plano del panel): añadir una rama que reconozca `ssh` como contenedor y marque el panel como remoto; reenviar 7501 ya funciona. Mostrar host en `pane_titles.rs` y `agents_panel.rs`.
- **Riesgo:** medio. Heurísticas de detección remota dan falsos positivos; la reconexión real exige el daemon.

### 3. Protocolo gráfico kitty (y después sixel)
- **Qué es:** imágenes en el terminal (miniaturas, `icat`, gráficos de CLIs).
- **Quién la tiene:** kitty (origen); Ghostty la completó en 1.4, con animación y colocaciones relativas [1]; Rio soporta kitty, sixel e iTerm2 [13]; Zellij 0.45 [8].
- **Por qué importa:** Claude Code 2.1.353 (2026-12-18) ya muestra miniaturas de imagen en pantalla completa solo en Ghostty y kitty [14]. Cada mes más CLIs de agentes asumirán gráficos; sin ellos MonkeyShell se queda con una experiencia degradada en el caso de uso principal del dueño.
- **Esfuerzo:** L. **Pista:** el wrapper `monkeyshell_vt/src/lib.rs` ya intercepta secuencias con escáneres propios (`SyncUpdateScanner`, `AgentStatusScanState`); añadir un escáner APC y un `ImageStore` en `monkeyshell_vt` (sin tocar `vendored/`), y en `monkeyshell_renderer/src/draw_panels.rs` un pase de quads texturizados con la misma tubería wgpu. Empezar por PNG con transmisión directa y límites estrictos.
- **Riesgo:** alto en seguridad y memoria (Rio tuvo que corregir desbordes de memoria compartida y rutas de archivo en kitty graphics, 0.5.29 [13]). Sin rutas de archivo ni memoria compartida en la primera versión.

### 4. Ligaduras y shaping real, más grapheme clustering
- **Qué es:** ligaduras de fuentes de programación (`->`, `!=`, etc.) y renderizado correcto de emoji compuestos y escrituras complejas.
- **Quién la tiene:** kitty y WezTerm [NC esta sesión]; Ghostty parcial [NC].
- **Por qué importa:** es la queja visual más fácil de notar al comparar; el documento de diseño de MonkeyShell las promete ("tipografía con ligatures"), pero el código usa `glyphon::Shaping::Basic` en `monkeyshell_renderer/src/lib.rs` (líneas 1448, 1475, 1505) y `draw_panels.rs` (línea 160), es decir, sin ligaduras ni shaping avanzado.
- **Esfuerzo:** M. **Pista:** cambiar a `Shaping::Advanced` por línea en `draw_panels.rs`, con una opción `font_ligatures` y caché de glifos por clúster en `glyph_cache.rs` (hoy 16384 entradas con LRU). Cuidar que cada celda siga alineada al grid. Para modo 2027, envolverlo en `monkeyshell_vt/src/lib.rs` porque el motor vendoreado no lo trae [NC].
- **Riesgo:** medio. Rendimiento por línea y alineación; los tests del renderer tardan ~8 minutos, así que conviene un conjunto pequeño de golden images.

### 5. Bandeja de atención accionable y sin ruido
- **Qué es:** una cola persistente de "este agente te necesita" con el motivo (permiso, pregunta, autenticación), la posibilidad de aprobar o denegar sin cambiar de panel y avisos deduplicados.
- **Quién la tiene:** Zellij 0.46 (bandeja con vistas previas y envío de comando rápido) [8]; Orca ("Needs you", móvil) [10]; cmux (anillos de notificación, panel, saltar al último no leído, solo macOS) [15]; herdr [4].
- **Por qué importa:** las guías de usuarios repiten el mismo dolor: un agente esperando un permiso nueve o veinte minutos sin que nadie se dé cuenta, y pestañas con la misma etiqueta [16]. Son fuentes de autores de producto, pero coinciden con lo que ya intentan resolver todos los competidores.
- **Esfuerzo:** M. **Pista:** `agents_panel.rs` y `toast.rs` ya existen; añadir un modelo de eventos persistente (`blocked` + `kind` de 7501) con un historial y la acción "responder" que escribe la tecla al pane tras una confirmación visible; reutilizar el escape de caracteres de control de "Insert" de Ask Claude. Notificación de escritorio agrupada por agente, límite de frecuencia en `long_command.rs`.
- **Riesgo:** medio-alto en seguridad: inyectar teclas en un prompt de permisos debe pedir confirmación explícita y mostrar la `msg` saneada (hoy MonkeyShell ignora `msg` a propósito).

### 6. Ciclo completo de worktree por tarea y revisión con feedback al agente
- **Qué es:** crear tarea, rama, worktree y agente en un paso; ver el diff; anotar líneas; devolver el feedback al agente; cerrar con PR o limpieza.
- **Quién la tiene:** Orca (anotar diff, enviar feedback enfocado) [10]; Paradev/Superset (cada tarea con su worktree, rama y terminal) [12]; Claude Code gestiona sus propios worktrees en segundo plano (`claude agents`, `/diff` por sesión en 2.1.352) [14].
- **Por qué importa:** es el patrón dominante del mercado y MonkeyShell solo lo tiene a medias (formulario de worktree y vista de cambios de solo lectura).
- **Esfuerzo:** M-L. **Pista:** `agent_worktree.rs` + `git_changes.rs` + `changes_panel.rs`; añadir anotaciones por línea y un "enviar al agente" que construya un texto y lo inserte como Ask Claude Insert (respetando paste con corchetes). Limpieza de worktrees huérfanos con `git worktree prune`.
- **Riesgo:** medio. Claude Code ya hace gran parte con su propia vista; hay que integrarse con él (leer su estado por 7501) y no duplicarlo.

### 7. Latencia y rendimiento medidos, con un contrato público
- **Qué es:** medir latencia entrada-a-píxel, throughput de `cat` grande y memoria con scrollback lleno, y publicar los números.
- **Quién lo hace:** Ghostty publica parseo 5,7x y compresión de scrollback del 70-90 % [1]; kitty estima 15-35 % de throughput en 0.49 [3]; Zellij declara su foco en la latencia [8].
- **Por qué importa:** "la mejor terminal" se juzga por la sensación al teclear. El propio documento de benchmark de MonkeyShell admite que la latencia real no está medida. Hoy el dato público es de arranque y RSS en una sola máquina.
- **Esfuerzo:** S-M. **Pista:** `tools/soak.py` y `tools/headless.py` ya existen; añadir marcas de tiempo de frame en el renderer expuestas por el socket de control y un modo de CI con umbral. Aplicar la idea de compresión de scrollback solo si el RSS lo pide.
- **Riesgo:** bajo.

### 8. Distribución y arranque en Linux (quick terminal, `xdg-terminal-exec`, paquetes)
- **Qué es:** terminal desplegable con atajo global, integración con `xdg-terminal-exec`, y paquetes (.deb, AUR, Flatpak, aarch64) con actualización.
- **Quién lo tiene:** Ghostty (quick terminal en Wayland, atajos globales por portal, 1.4) [1]; Rio (`xdg-terminal-exec`, 0.5.30) [13]; Warp publica .deb, .rpm, .tar.zst y AppImage para x64 y ARM64 [6]; Orca tiene AppImage y AUR [10].
- **Por qué importa:** quitar fricción de instalación es la diferencia entre probarla y no probarla; hoy hay un tarball x86_64 y `install.sh`. El diseño original ya prevé el quick terminal (portal `GlobalShortcuts` más `--toggle-quick-terminal`), pero no está implementado (no hay coincidencias en `monkeyshell/src`).
- **Esfuerzo:** M. **Pista:** `.github/workflows/release.yml` para los empaquetados; el quick terminal como segunda ventana en `event_handler.rs` más el CLI de `cli.rs`.
- **Riesgo:** bajo-medio (portales distintos entre GNOME, KDE y wlroots).

### 9. Historial y grabación de sesión con búsqueda entre paneles
- **Qué es:** registrar bloques de comando (OSC 133) y la salida de agentes; buscar "qué hizo el agente X ayer"; reproducir.
- **Quién lo tiene:** nadie lo resuelve bien en abierto; Warp lo aproxima con bloques [NC].
- **Por qué importa:** perder contexto es la queja recurrente con agentes; y es una oportunidad porque MonkeyShell ya segmenta por OSC 133.
- **Esfuerzo:** M. **Pista:** `monkeyshell_vt` ya expone las marcas; guardar bloques en un almacén acotado en disco (con redacción de secretos configurable) y exponerlos por el socket de control y la paleta.
- **Riesgo:** medio-alto en privacidad: la salida puede contener secretos; debe ser opt-in, cifrada o con redacción, y con retención corta por defecto.

### 10. Accesibilidad y compatibilidad de protocolos de larga cola
- **Qué es:** soporte de lector de pantalla (AccessKit sobre winit), respuestas a `XTGETTCAP`/`DECRQM`, OSC 5522, y terminfo propio.
- **Quién lo tiene:** Ghostty avisa a VoiceOver cuando cambia la selección (macOS) y soporta OSC 5522 [1]; Ptyxis hereda la accesibilidad de GTK [NC].
- **Por qué importa:** es un requisito de adopción en equipos y administraciones y evita que las aplicaciones degraden por no detectar capacidades. No es lo que más mueve a un usuario individual, de ahí el puesto.
- **Esfuerzo:** L (accesibilidad) y S cada protocolo suelto. **Pista:** AccessKit con winit en `event_handler.rs`; las respuestas a consultas en `monkeyshell_vt/src/lib.rs`.
- **Riesgo:** medio (accesibilidad sobre un renderer propio, sin widgets nativos, es trabajo real).

## 4. Las 5 ventajas diferenciales reales a proteger y potenciar

Honestidad previa: ninguna es inatacable, y 7501 por sí solo ya no cuenta.

1. **Un único binario Rust sin toolkit, rápido de arrancar.** 0.3-0.4 s y ~112 MB frente a 1.26 s y ~149 MB de Ghostty en la misma máquina (medición propia del 2026-11-22, sin repetir en esta investigación). Los orquestadores competidores son Electron (Orca) o macOS (cmux, Conductor) [10][15][12]. Potenciar: publicar latencia y memoria con CI (brecha 7).
2. **Supervisión de agentes agnóstica y por capas, integrada en el emulador.** Tres niveles de señal (7501, heurística, nada), CLI `monkeyshell agent-status`, hooks documentados para Claude Code, Codex, Gemini, agy y otros, y vista de agentes con contador por pestaña. Ninguno de los terminales puros (Ghostty, Ptyxis, WezTerm) la tiene; las que se acercan (Zellij, kitty) solo usan 7501. Potenciar: cerrar el ciclo con respuesta a permisos (brecha 5).
3. **Linux/Wayland como único objetivo.** Paradev en Linux es "experimental" [12], cmux solo macOS [15], Conductor cerrado o solo macOS [12]. Un producto que decida no portarse a otros sistemas puede pulir GNOME mejor (portales, `xdg-terminal-exec`, tema del sistema).
4. **Modelo de confianza y seguridad cuidados.** Socket 0600 con comprobación de UID del par, plugins que no ejecutan nada hasta revisarlos, Ask Claude sin herramientas ni MCP y con vista previa de lo que se envía, revisión de seguridad documentada. Es poco habitual entre herramientas que inyectan teclas en terminales. Potenciar: es el argumento para la bandeja accionable (brecha 5) con confirmaciones.
5. **Capacidad de verificarse a sí misma.** Control por socket, arnés de UI (`tools/msui.py`, `tools/headless.py`), pruebas de i18n que fallan si faltan claves y soak. Permite iterar rápido sin romper, que es justo lo que exige el ritmo del mercado de agentes. Potenciar: convertirlo en la base del daemon (brecha 1) y de el protocolo de control estable v1.

## 5. Amenazas

- **Ghostty (la más peligrosa para el "terminal").** 65 k estrellas, 1.4 con kitty graphics completo y rendimiento medido, `libghostty` reutilizado por terceros (cmux, de 29 k estrellas, es "Ghostty-based") [1][15], y ya parsea 7501 aunque "la GUI lo ignora por ahora" [1]. El día que la GUI muestre una bandeja de 7501, la diferenciación de MonkeyShell se reduce a la integración con git y worktrees. Claude Code además ya optimiza su interfaz para Ghostty y kitty [14].
- **Zellij 0.46.** Terminal de escritorio con bandeja de atención por 7501, vistas previas de sesión, sesiones persistentes, plugins WASM, ajustes en caliente y empaquetable como librería [8]. Su debilidad: la interfaz es textual (no paneles GPU con barras de título, vista de cambios o toasts).
- **Orca y Paradev (orquestadores).** Cubren worktrees, revisión, SSH, móvil y bots; Orca tiene AppImage de Linux y modo servidor sin interfaz [10]. Si el usuario valora más el flujo de tareas que el emulador, elegirá estos y usará cualquier terminal dentro.
- **Warp.** Cliente abierto desde 2026-04-28 (la licencia no consta en la nota oficial; fuentes secundarias dicen AGPLv3 y que Oz sigue cerrado: [NC]) con paquetes Linux y soporte de CLIs de terceros [6][7]. Compite con el mismo discurso "agentic environment born from the terminal".
- **Movimiento de mercado 1: el agente trae su propia supervisión.** Claude Code tiene `claude agents` (sesiones en segundo plano con vista de agentes), `/diff` por sesión, Remote Control desde web y móvil, y notificaciones de escritorio con el nombre de sesión [14]. Eso reduce el valor de una vista de agentes propia para quien solo usa Claude Code; sube el valor de la vista multi-agente y multi-proveedor.
- **Movimiento de mercado 2: la terminal pasa a ser una capa de runtime.** herdr se define como "el runtime en el que viven tus agentes", con servidor, socket y SDK para que los agentes lo manejen [4]; Orca incluye orquestación por agentes. Si el estándar pasa a ser un daemon más clientes, un emulador sin daemon queda como cliente de segunda.
- **Movimiento de mercado 3: estandarización de 7501.** Con un protocolo común, el valor se desplaza de "detectar" a "qué haces con la señal".

## 6. Hoja de ruta recomendada en 3 olas

Orden por valor/esfuerzo (de mejor a peor): (a) medir latencia, (b) ligaduras, (c) recarga en caliente + quick terminal + paquetes, (d) bandeja accionable, (e) gráficos kitty, (f) worktrees con revisión, (g) SSH con detección, (h) daemon, (i) accesibilidad. El daemon es lo de mayor impacto pero también el más caro, por eso se prototipa en v0.8 y se entrega en v1.0.

### v0.7: "se siente la mejor" (brechas 7, 4, 8, 5 en su primera parte)
- Latencia entrada-a-píxel medida y publicada; ligaduras activables; recarga en caliente del archivo de configuración; quick terminal y `xdg-terminal-exec`; .deb y AUR; bandeja de atención con historial y avisos deduplicados.
- **Criterio de salida medible:** (1) `tools/` genera un informe de latencia con p50 y p99 reproducible y se publica en `docs/`; (2) un test golden confirma que `->`, `!=` y `==>` se dibujan como ligadura con la fuente por defecto y siguen alineados al grid; (3) editar el TOML a mano se refleja en menos de 1 s sin reiniciar; (4) instalación con un único comando en Ubuntu 26.04 y Arch; (5) con 8 agentes simulados cambiando de estado, nunca más de 1 aviso por agente y cambio de estado.

### v0.8: "la mejor para agentes" (brechas 3, 6, 2 y prototipo de 1)
- Kitty graphics con límites (PNG, sin rutas ni memoria compartida al principio); worktree por tarea con anotación de diffs que se devuelven al agente; detección de agentes y host dentro de `ssh`; prototipo del daemon tras un flag.
- **Criterio de salida:** (1) las miniaturas de imagen de Claude Code 2.1.353 se ven en MonkeyShell y `kitten icat` pasa un conjunto de pruebas en el arnés de UI; (2) de "nueva tarea" a "agente trabajando en su worktree" en un máximo de 3 acciones, y de la revisión a un mensaje con feedback en el agente en un máximo de 2; (3) un agente lanzado por `ssh host claude` aparece en la vista de agentes con el nombre del host; (4) el prototipo del daemon mantiene 1 sesión viva tras cerrar la GUI y la GUI se reconecta en menos de 2 s.

### v1.0: "no pierdes nada" (brechas 1 completa, 10)
- Daemon persistente con clientes; restauración de diseño y scrollback; protocolo de control estable y versionado; accesibilidad básica con AccessKit; respuestas a XTGETTCAP/DECRQM y OSC 5522.
- **Criterio de salida:** (1) matar la GUI con 5 agentes en marcha y reconectar sin pérdida de procesos ni de scrollback; (2) soak de 72 h con crecimiento de RSS menor del 5 % (usando `tools/soak.py`); (3) un lector de pantalla (Orca de GNOME) anuncia pestañas, paneles y el estado de los agentes; (4) el protocolo del socket tiene versión 1 con pruebas de compatibilidad hacia atrás; (5) `cargo test --workspace` y clippy limpios, y la suite de UI en CI.

### Qué NO intentar

- App móvil propia ni "modo remoto" para el móvil: Orca, Claude Code Remote Control, Amp y Cursor ya lo ofrecen y requieren servicios en la nube. Alcanza con un aviso push por ntfy o webhook desde la bandeja (brecha 5).
- Portar a Windows o macOS: va contra `AGENTS.md` y diluye la ventaja de Linux.
- Un agente de IA propio o un "Oz" en la nube: es el terreno de Warp, Amp y Cursor; la ventaja de MonkeyShell es ser neutral frente a los agentes.
- Un navegador integrado, editor o IDE dentro del emulador (cmux incluye navegador): es el camino de Electron y rompe la ventaja de ligereza.
- Clonar el multiplexor completo de tmux o Zellij (protocolo, plugins WASM): cubrir solo sesiones persistentes con el daemon.
- Lenguaje de scripting propio al estilo Lua de WezTerm antes de v1.0: la API de socket y los plugins actuales bastan.

## 7. Apéndice de fuentes

Fechas = fecha de la fuente o de la consulta (2026-12-19 cuando no hay otra).

- [r1] Repo local MonkeyShell: `AGENTS.md`, `README.md`, `CHANGELOG.md`, `docs/agents.md`, `docs/2026-11-22-monkeyshell-control-socket-protocol.md`, `docs/2026-11-22-monkeyshell-benchmark-vs-competitors.md`, `monkeyshell_vt/src/lib.rs`, `monkeyshell_renderer/src/{lib,draw_panels}.rs`, `monkeyshell/src/*.rs` (consulta 2026-12-19, commit 3a78cfb).
- [1] Ghostty 1.4.0 release notes (2026-10-27): https://ghostty.org/docs/install/release-notes/1-4-0. Cobertura secundaria: https://www.omgubuntu.co.uk/2026/10/ghostty-1-4-released (2026-10).
- [2] Ghostty 1.3 (2026-03): https://www.omgubuntu.co.uk/2026/03/ghostty-1-3-terminal-brings-big-new-features y https://linuxiac.com/ghostty-1-3-terminal-emulator-released-with-native-scrollbars/ (secundarias; las notas oficiales no se leyeron).
- [3] kitty changelog 0.47 a 0.51.1 (2026-05-19 a 2026-11-23): https://sw.kovidgoyal.net/kitty/changelog/ (leído solo el resumen de "novedades"; las notas detalladas de 0.47 y 0.48 no se leyeron). Releases: https://github.com/kovidgoyal/kitty/releases
- [4] herdr README (repo `herdrdev/herdr`, consulta 2026-12-19): https://github.com/ogulcancelik/herdr (el README apunta a https://herdr.dev/docs/).
- [5] Ptyxis 50 (2026-02): https://ubuntuhandbook.org/index.php/2026/02/ubuntus-default-terminal-ptyxis-50-adds-per-tab-profile-support/ (secundaria; el NEWS oficial devolvió HTTP 406). Ubuntu 26.04: https://documentation.ubuntu.com/release-notes/26.04/changes-since-previous-interim/
- [6] Warp abre su cliente (2026-04-28): https://www.warp.dev/newsroom/2026/4/28/warp-open-sources-its-agentic-development-environment. Repo: https://github.com/warpdotdev/warp (66 k estrellas, última actividad 2026-12-19).
- [7] Warp changelog 2026 (leído solo parcialmente, entradas de octubre-noviembre): https://docs.warp.dev/changelog/2026/
- [8] Zellij 0.46 "terminal, inbox, session previews" (2026-11-11): http://zellij.dev/news/terminal-inbox-session-previews/. Releases 0.45.0 (2026-08-20), 0.46.0 (2026-11-11), 0.46.1 (2026-11-24): https://github.com/zellij-org/zellij/releases
- [9] Zellij events CLI en 0.46.1 (2026-11-24): notas de release del [8] repo.
- [10] Orca (stablyai): https://github.com/stablyai/orca (README y releases; v1.4.315 el 2026-12-19; 196 k estrellas según `gh api`, cifra a verificar). Notas sobre Linux y servidor: https://computingforgeeks.com/install-orca-ide-linux/ y https://betterstack.com/community/guides/ai/orca-ai/ (secundarias).
- [11] WezTerm (consulta 2026-12-19): https://github.com/wezterm/wezterm (última publicación estable 2024-02-03; commits recientes hasta 2026-12-18; sin releases en 2026, solo nightly [NC]).
- [12] Paradev (antes Superset): https://github.com/superset-sh/superset (README; Linux AppImage "experimental"; v2.0.21 el 2026-12-18). Comparativas de terceros, de autoría de proveedores y no verificadas: https://www.agentastic.dev/compare/ai-coding-agent-orchestration-tools, https://agentpedia.codes/blog/best-parallel-coding-agent-orchestrators-2026. Conductor "cerrado a nuevos usuarios" y "nube cierra 2026-11-20" según esas fuentes [NC].
- [13] Rio changelog (0.5.29 a 0.5.32, 2026-11-01 a 2026-11-15): https://rioterm.com/changelog
- [14] Claude Code changelog 2.1.345 a 2.1.353 (2026-12-10 a 2026-12-18): https://code.claude.com/docs/en/changelog
- [15] cmux (manaflow-ai): https://github.com/manaflow-ai/cmux (README: terminal basada en Ghostty, solo macOS, 29 k estrellas, 2026-12-19).
- [16] Dolores con agentes en paralelo (anecdóticas, de autores de producto): https://dev.to/chafian/i-built-a-windows-terminal-for-running-ai-coding-agents-in-parallel-heres-what-i-learned-169b, https://deska.dev/blog/best-way-supervise-many-agents, https://getnubby.com/guides/multiple-agents (consultadas 2026-12-19).
- [17] Protocolo OSC 7501 (2026-10-06): https://mitchellh.com/writing/program-status-osc7501. Adopción: kitty 0.50 [3], Rio 0.5.31 [13], Zellij 0.46 [8]. Crítica de interoperabilidad (Muxy): https://github.com/muxy-app/muxy/issues/1201
- [18] Hilos de Hacker News sobre Ghostty (sin fecha clara; anteriores a 2026 en su mayoría): https://news.ycombinator.com/item?id=47206009. Los resúmenes "mejor terminal 2026" (nexasphere, jpk.io, terminal.ninja) son SEO y no se usaron como evidencia.
- Alacritty 0.17.0 (2026-04-06) y tmux 3.8/3.8a (2026-09-09, 2026-12-09), Wave 0.14.5 (2026-04-16), Tabby 1.0.238 (2026-10-07): solo fechas de release leídas por `gh api`; no revisé sus novedades, así que no entran en la tabla.
