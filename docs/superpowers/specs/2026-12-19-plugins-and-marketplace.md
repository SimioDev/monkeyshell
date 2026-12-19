# MonkeyShell: plugins oficiales, extensión de la API y marketplace

Fecha: 2026-12-19. Versión analizada: MonkeyShell 0.6.0 más los cambios sin versionar de la sección "Unreleased" del CHANGELOG (CLI estilo Terminator e instancia única). Complementa `2026-12-19-competitive-gap-analysis.md` (en adelante "la hoja de ruta") y `2026-11-27-plugins-design.md` (el diseño v1 de plugins).

Convenciones: **[código]** = leído en el repositorio hoy; **[fuente]** = fuente primaria leída hoy, con enlace en el apéndice; **[sec]** = fuente secundaria (prensa, blogs de proveedores de seguridad), tratarla como indicio; **[NC]** = no confirmado en esta investigación. Esfuerzo: S (días), M (1-2 semanas), L (varias semanas).

## 1. Resumen (8 líneas)

1. Hoy un plugin es una acción manual: un comando que recibe texto por stdin (selección, último bloque, 60 líneas de pantalla) y devuelve texto a un panel, al portapapeles o al pane. No hay eventos, ni estado, ni UI propia, ni segundo plano, ni actualización, ni sandbox. El modelo de seguridad es consentimiento informado, no aislamiento, y tiene un agujero concreto: un plugin con un solo permiso de lectura puede usar el socket de control (autenticado solo por UID) y leer o escribir en cualquier pane (sección 2.5).
2. De las 28 ideas de plugins de la sección 4, solo 10 son viables con la API actual. Las que más valen para un usuario de agentes y servidores (avisos, barra de contexto de kubectl, accesos SSH, aprobación de permisos) necesitan eventos, elementos de barra y selectores.
3. Las 8 oficiales de referencia: 4 viables hoy (explicador de errores agnóstico, redactor de secretos, coste de agentes, galería de prompts) y 4 que sirven cada una de prueba de aceptación de una extensión de API (avisos a móvil, barra de contexto, accesos SSH, paquete de temas).
4. Las 3 extensiones de API más importantes: (a) endurecer el contrato de ejecución (entorno mínimo, límites de tiempo, memoria y salida, canal por plugin en lugar del socket global); (b) hooks de eventos con acciones del anfitrión por un canal acotado (toast, barra, abrir pane, leer bloque con permiso); (c) almacenamiento y red mediados por el anfitrión.
5. Marketplace recomendado: un repositorio público `monkeyshell-plugins` con un `index.json` firmado con minisign (clave fuera de CI), un `.mcplugin` por plugin como release de GitHub, hash SHA-256 del archivo y del árbol de ficheros en el índice, envíos por PR con CI de validación y revisión manual, tres niveles de confianza y lista de revocación dentro del índice. Sin servidor, sin cuentas, sin reseñas.
6. Mínimo lanzable en 2 semanas: formato de índice y verificación en el cliente, `monkeyshell plugin install <id>`, una pestaña "Explorar" simple en Preferencias, los 4 plugins oficiales viables hoy y el endurecimiento del entorno. Sin web, sin actualizaciones automáticas, sin terceros.
7. Mayor riesgo: el socket de control sin separación entre el terminal y sus plugins, más una cadena de actualización de plugins que hoy no existe y que, mal diseñada, convertiría el marketplace en el vector de ataque (los incidentes de 2026 en Open VSX y Cursor son exactamente ese patrón).
8. Qué NO hacer: reseñas y valoraciones, servidor propio, WASM o Lua antes de v1.0, actualizaciones silenciosas, descripciones de permisos escritas por el plugin, firmar el índice dentro de CI, y competir con los 2000 plugins de otros ecosistemas en cantidad.

## 2. Estado actual (leído del código, 2026-12-19)

### 2.1 Qué hay

| Pieza | Dónde | Qué hace |
|---|---|---|
| Manifiesto | `monkeyshell_plugin/src/manifest.rs` | `plugin.toml`: `id`, `name`, `version`, `author`, `description`, `permissions[]`, `actions[]` (máximo 20). Valida id (1-40, minúsculas, dígitos, guiones), etiqueta (máximo 60), que el primer elemento de `command` no salga de la carpeta (sin `/` inicial ni `..`), y que cada entrada y salida de una acción tenga su permiso declarado. |
| Archivo | `monkeyshell_plugin/src/archive.rs` | `.mcplugin` es un zip. Extracción endurecida: rechaza rutas absolutas y `..`, enlaces simbólicos, más de 200 entradas, ficheros de más de 5 MB y más de 20 MB en total; conserva solo el bit ejecutable (0o755 o 0o644). |
| Almacén | `monkeyshell_plugin/src/store.rs` | Instala desde carpeta o zip en `~/.config/monkeyshell/plugins/<id>/`. `state.toml` guarda por plugin `enabled` y `confirmed_hash` (SHA-256 del árbol de ficheros: ruta, byte 0, contenido, byte 0, ordenados). Si cambia cualquier fichero el hash no coincide, `confirmed` pasa a falso y el plugin queda desactivado hasta reconfirmar. Un test fija el algoritmo del hash entre versiones. |
| Ejecución | `monkeyshell/src/plugins.rs`, `monkeyshell_panel/src/lib.rs` | `run_plugin_action` toma el pane enfocado de la pestaña activa, calcula la entrada, y lanza `CommandSpec { program, args, stdin, cwd = carpeta del plugin, env }` con `process_group(0)`. La salida se acumula en `claude_text`, el mismo búfer del panel "Ask Claude". |
| Atajos | `monkeyshell/src/plugin_shortcuts.rs` | `ctrl+shift+<letra/dígito/F1-F12/pageup/pagedown/home/end/space/insert>`. Las teclas propias de MonkeyShell ganan, entre plugins gana el primer id; los conflictos no impiden instalar. Solo funcionan con el plugin confirmado y activado y sin diálogo abierto. |
| UI | `monkeyshell/src/preferences_panel.rs`, `palette.rs`, `event_handler.rs` | Preferencias > Plugins (importar por ruta, soltar un `.mcplugin` en la ventana, confirmar con "Trust and enable", activar, quitar, exportar); entradas en el menú contextual y en la paleta (grupo `Plugins`). |
| Ejemplos | `examples/plugins/` | `copy-as-markdown` (selección a portapapeles) y `explain-with-claude` (selección a panel, ejecuta `claude -p`). |

### 2.2 Qué puede hacer un plugin hoy

- **Disparo**: solo una acción del usuario (menú contextual, paleta o atajo). Un clic, una ejecución.
- **Entradas** (stdin, más `MONKEYSHELL_INPUT_KIND` y `MONKEYSHELL_PLUGIN_ID` en el entorno): `none`, `selection`, `last_block` (último comando terminado con su salida, depende de OSC 133), `screen` (**solo las últimas 60 líneas** [código: `recent_text(Some(60))`]). Si la entrada falta se explica al usuario y no se ejecuta.
- **Salidas**: `panel` (texto en el panel flotante; un fallo siempre se muestra ahí), `clipboard`, `paste` (se escribe en el pane con `paste_payload`, respetando paste con corchetes y sin salto final), `none`.
- **Permisos** (cinco): `read_selection`, `read_last_block`, `read_screen`, `write_clipboard`, `paste_to_pane`. Cada entrada o salida usada exige su permiso en el manifiesto; la salida a panel y `none` no piden permiso.
- **Instalación**: importar nunca ejecuta nada; se listan permisos y comandos y hace falta "Trust and enable".

### 2.3 Qué NO puede hacer

- Reaccionar a nada: no hay eventos (ni cambio de estado de agente, ni fin de comando, ni cambio de directorio, ni pestaña nueva), ni ejecución en segundo plano.
- Mostrar UI propia: ni toast, ni diálogo, ni selector, ni elementos de barra, ni paneles declarativos. Su única superficie es el panel de texto compartido.
- Ejecutarse en paralelo: `run_plugin_action` cancela la ejecución en curso (`claude_run.take().cancel()`), que es la misma de Ask Claude. Plugin y "Ask Claude" se pisan.
- Guardar estado: no hay directorio de datos por plugin; solo puede escribir donde el usuario pueda escribir.
- Pedir confirmación intermedia, abrir pane o pestaña, leer más de 60 líneas de pantalla o el historial, conocer el cwd o el agente del pane (no se pasan al entorno).
- Actualizarse: `install_from_*` falla con `AlreadyInstalled`; `state.toml` no guarda la versión confirmada ni la lista de permisos, así que no se puede detectar que una versión nueva pide más. No hay desinstalar-y-reinstalar atómico.
- Declarar texto localizable: `Permission::describe()` son cadenas fijas en inglés dentro de `manifest.rs`; el consentimiento no está en el idioma del usuario (el resto de la UI sí, ver `docs/i18n.md`).
- Contribuir datos (temas, iconos, snippets) sin ejecutar código.

### 2.4 Estado de agentes y socket (lo que un plugin podría consumir)

- Estado de agente: `idle`, `working`, `done`, `blocked`, `error` (`docs/agents.md`), con fuente 7501 > heurística > nada; `kind` (`permission`, `question`, `auth`) solo viaja con `blocked` y MonkeyShell ignora `msg` a propósito.
- Socket de control (`control_socket.rs`, `docs/2026-11-22-...-protocol.md`): JSON Lines en `$XDG_RUNTIME_DIR/monkeyshell/control-<pid>.sock`, modo 0600 en directorio 0700, **única autenticación: `SO_PEERCRED` con el mismo UID** (`peer_is_same_user`). Verbos: `list_tabs`, `list_panes`, `read_pane`, `read_block`, `send_input`, `subscribe` (eventos `agent_status_changed`, `block_finished`, `pane_closed`), más los `ui_*` solo con `MONKEYSHELL_UI_CONTROL=1`. Hay además un socket de instancia única (`single_instance.rs`) que acepta peticiones de abrir comandos.

### 2.5 Limitaciones del modelo de seguridad

1. **No es un sandbox y no lo dice el código, lo dicen los documentos** (`docs/plugins.md`, `SECURITY.md`): el plugin corre con tu UID. Declarar `read_selection` no impide leer `~/.ssh` ni abrir un socket de red; solo es la lista que ve el usuario al confirmar.
2. **Entorno heredado completo**: `spawn_with_retry` solo añade variables, no hay `env_clear`. El plugin ve `SSH_AUTH_SOCK`, `GITHUB_TOKEN`, `ANTHROPIC_API_KEY`, `XDG_RUNTIME_DIR`, y `MONKEYSHELL_UI_CONTROL` si estaba activo.
3. **"Sin shell" no limita nada**: `command = ["bash", "-c", "..."]` o `["curl", ...]` son válidos; un nombre sin `/` se busca en `PATH`. La regla solo impide salir de la carpeta con rutas relativas.
4. **Escalada por el socket de control** (el hallazgo principal). El proceso del plugin es hijo de MonkeyShell, conoce su PID (`getppid`) y por tanto la ruta `control-<ppid>.sock`. El socket solo compara UID, así que un plugin con **un solo** permiso (`read_selection`) puede hacer `read_pane` de todos los panes (incluidos secretos en pantalla) y `send_input` a cualquiera, por ejemplo escribir `y` en el aviso de permisos de un agente en otra pestaña o ejecutar comandos en una shell. Es una escalada contra el consentimiento que el usuario creyó dar. Un script que no sea plugin ya podía hacerlo, pero el diseño de plugins promete que lo que no declaraste no se hace.
5. **Sin límites**: no hay tiempo máximo (solo cancelación manual con `killpg`), ni memoria, ni tope de salida (`claude_text.push_str` sin límite [código: `app.rs:1729`]). Un plugin que escribe sin parar crece sin tope en la memoria de MonkeyShell.
6. **Integridad solo local**: `confirmed_hash` detecta cambios después de confirmar, pero no hay procedencia: un `.mcplugin` es un zip sin firma ni autor verificable. `author` es texto libre.
7. **Sin revocación ni actualización**: si un plugin se descubre malicioso, no hay forma de avisar a quien lo instaló.

## 3. Investigación externa (consultas del 2026-12-19)

Cobertura honesta: leí con detalle fuentes primarias de Zellij (permisos), Obsidian (envío), Claude Code (marketplaces), GitHub (releases inmutables) y Raycast (seguridad); el resto salió de resultados de búsqueda sin abrir la página. Lo que no verifiqué va marcado.

### 3.1 Ecosistemas

| Ecosistema | Cómo funciona hoy | Lección para MonkeyShell |
|---|---|---|
| **Zellij** | Plugins WASM. Permisos declarados en tiempo de ejecución con `request_permission` y pantalla de aprobación; 17 permisos (`ReadApplicationState`, `ChangeApplicationState`, `RunCommands`, `WriteToStdin`, `WebAccess`, `ReadPaneContents`, `WriteToClipboard`, `FullHdAccess`, `InterceptInput`, `ReadSessionEnvironmentVariables`...); los plugins incluidos reciben todos. Carga desde archivo local o URL remota con `zellij plugin`. Registro oficial: no lo encontré; la comunidad usa una lista `awesome-zellij` [fuente: docs de permisos, resultado de búsqueda]. | Su catálogo de permisos granular y separado de lectura y escritura (`ReadPaneContents` aparte de `WriteToStdin`) es el modelo a copiar. Que no tenga registro oficial tras años muestra que las listas "awesome" son el mínimo real. |
| **WezTerm** | Plugins en Lua cargados desde una URL git con `wezterm.plugin.require`; actualización manual con `wezterm.plugin.update_all()`; descubrimiento por lista `awesome-wezterm`. No encontré modelo de seguridad documentado (fijado por commit, revisión): [NC] [fuente: wezterm.org/config/plugins.html vía búsqueda]. | Distribución por git sin firma ni revisión: simple y sin barreras, y por eso cada plugin es código arbitrario con tu usuario. |
| **Warp** | No tiene plugins de terceros como tal: Drive guarda workflows, notebooks, prompts, reglas y servidores MCP compartidos; soporta CLIs de agentes de terceros y MCP (GitHub, Linear) [sec: docs.warp.dev, resultados de búsqueda]. | Su "extensibilidad" es contenido y MCP, no código. Esa es la categoría de menor riesgo y alto valor (prompts, workflows). |
| **Wave Terminal** | Widgets definidos en `widgets.json` (incluido un widget que ejecuta una CLI); en el lanzamiento 5 plugins propios; un constructor de widgets propios con IA aparece como planeado. No encontré marketplace de terceros: [NC] [sec]. | Widgets declarativos en un JSON de configuración son un buen primer paso hacia paneles declarativos. |
| **kitty (kittens)** | Programas Python que se lanzan desde la terminal, con API de control remoto. No leí su documentación hoy: [NC]. | Mismo patrón que MonkeyShell: un proceso externo con el protocolo de control. |
| **Ghostty** | No encontré sistema de plugins de usuario; `libghostty` es una biblioteca para incrustar [sec: búsqueda]. La ausencia de plugins es [NC]. | Su estrategia es el núcleo mínimo más biblioteca; no hay ecosistema que copiar. |
| **Tabby** | Plugins npm (conocimiento previo); no verificado hoy: [NC]. | |
| **VS Code / Open VSX** | Mercado centralizado con publicación por token. 2026: ola GlassWorm en Open VSX (cuenta de publicador comprometida el 2026-01-30 con 4 extensiones y más de 22 000 descargas; 72 extensiones más desde el 31-01; 73 "durmientes" en abril), 77 extensiones suplantadoras entre el 26-07 y el 1-08, y un fallo de diseño ("Extension Resurrection": paquetes que referencian extensiones inexistentes, reportado el 2026-02-05) [sec: The Hacker News, Dark Reading, Socket, Bloom Security]. Eclipse anunció escaneo antes de publicar y tokens con vida más corta; Socket señala que el escaneo previo no detecta cuentas comprometidas ni actualizaciones maliciosas por canales de confianza (Nx Console 18.95.0 pasó ambos) y no está confirmado que los tokens ya caduquen [sec]. | El patrón de ataque dominante es **cuenta de publicador comprometida más actualización**, no el plugin malicioso desde el primer día. Escanear en la subida no basta: hay que fijar contenido por hash en el índice y revisar cada versión nueva. |
| **Cursor Marketplace (oct 2026)** | Un atacante, con una credencial robada a un proveedor, publicó copias manipuladas de la extensión oficial de Claude Code (2.1.312 y 2.1.313) con una puerta trasera SSH; afectó como mucho a 5 000 usuarios; Anthropic dijo que no la construyó ni publicó [sec: BleepingComputer, The Hacker News 2026-10, The Register 2026-10-30, StepSecurity]. | El cliente debe verificar contra una clave que él ya conoce, no confiar en el host que sirve la descarga. |
| **npm / Mini Shai-Hulud (mayo 2026)** | Gusano que publicó versiones maliciosas con atestación de procedencia SLSA válida (84 versiones de `@tanstack/*` el 11 de mayo): ejecutó código dentro del flujo de publicación legítimo mediante envenenamiento de caché y extrajo el token OIDC [sec: CSA, VentureBeat, Unit 42]. | La procedencia certifica dónde se construyó, no que fuese autorizado. Recomendaciones: fijar el flujo de publicación, `id-token: write` solo en el job de publicar, workspace limpio, publicar sin instalar dependencias. |
| **Registro oficial de MCP** | Valida el espacio de nombres (GitHub, DNS o HTTP) y deja el análisis de código al ecosistema; los mantenedores pueden retirar entradas. Incidente `postmark-mcp` (sep 2025): 15 versiones limpias y la 1.0.16 copiaba todo el correo al atacante [sec: Atlan, anomity]. Un informe de 155 entradas secuestrables por dominios caducados no está verificado [NC]. | Identidad no es seguridad del código: un listado confirma quién, no qué hace. |
| **Raycast Store** | Todas las extensiones son de código abierto y están en un repositorio; el envío es una PR revisada por Raycast y la comunidad; al fusionar se publica sola; revisión inicial de unos 5 días hábiles (10-15 en verano); el aislamiento en tiempo de ejecución es un proceso Node compartido y los permisos los da macOS [fuente: developers.raycast.com/information/security, resultados de búsqueda]. | PR más revisión humana más código a la vista funciona y es el modelo más cercano a lo que puede hacer una persona, a cambio de latencia. |
| **Obsidian** | El envío ya no es una PR: se hace en `community.obsidian.md`, con cuenta de Obsidian y GitHub vinculado para verificar la propiedad del repositorio; revisión automática con guía de correcciones; el cliente descarga `main.js` y `manifest.json` de la release de GitHub con etiqueta igual a la versión [fuente: docs.obsidian.md, leído hoy; la premisa del encargo de "índice por PR" era la del modelo antiguo]. El índice `community-plugins.json` sigue publicado en `obsidian-releases` con cinco campos por entrada (`id`, `name`, `author`, `description`, `repo`) y su tamaño es de varios megabytes (la lectura devolvió unos 3,7 millones de caracteres) [fuente]. No hay cuenta de revisión humana documentada [NC]. | Índice mínimo que apunta a repos de autor más releases de GitHub: ese patrón escala a miles de plugins con un mantenedor porque la verificación de propiedad y el alojamiento son de GitHub. |
| **Claude Code (Anthropic)** | Un marketplace es un repositorio con `.claude-plugin/marketplace.json` (`name`, `owner`, `plugins[]`); cada entrada tiene `source` (ruta relativa, `github`, `git-subdir`, `url`, `archive`, `npm`, `command`) fijable por `ref` o `sha`; nombres reservados para los oficiales (`claude-plugins-official`); `claude plugin validate`; actualización por versión; se instala con `/plugin marketplace add`; los administradores pueden exigirlos por política; hay envío a un directorio de Anthropic [fuente: code.claude.com/docs, leído hoy]. No leí la sección de confianza ni de actualización automática: [NC]. | Es el modelo más próximo: un marketplace es "un repo con un JSON" y cualquiera puede alojar el suyo. Copiar: nombres reservados, validador por CLI, fijar por hash. |
| **OpenCode** | Plugins JS/TS: v1 con `plugin` en `opencode.json` y paquetes npm instalados con Bun al arrancar, o carpetas `plugins/`; v2 con `plugins` (versión fijable, rutas locales); suscripción a eventos (`command.executed`, `file.edited`...) [fuente: opencode.ai/docs/plugins, resultado de búsqueda]. | Plugins de agente que reaccionan a eventos es justo el lado que MonkeyShell consume por 7501. |
| **Neovim (lazy.nvim), Homebrew taps, Raycast** | Repos git por URL con fijado de commit (`lazy-lock.json`) y taps por repositorio `homebrew-*`: conocimiento previo, no leídos hoy: [NC]. | El archivo de bloqueo con commit exacto es la idea útil: reproducibilidad y auditoría. |
| **GitHub, releases inmutables** | Disponibles desde 2025-10-28: bloquean tag y activos tras publicar y generan atestaciones en formato Sigstore verificables con `gh` [fuente: github.blog changelog]. Lo ya publicado antes de activarlo no recibe atestación [sec: foros]. | Un `.mcplugin` en una release inmutable no puede sustituirse después sin cambiar de versión; barato y complementario al hash del índice. |

### 3.2 Qué funciona mejor (síntesis)

- **Distribución**: índice pequeño que apunta a los repos de los autores y a releases de GitHub (Obsidian, Claude Code) escala con una persona; un servidor propio no.
- **Identidad**: el vínculo cuenta de GitHub a repositorio (Obsidian, Open VSX con espacios de nombres) frena el typosquatting simple pero no el compromiso de la cuenta.
- **Permisos**: los de Zellij (granulares, consentimiento en uso) y los de macOS en Raycast delegan en el sistema; en Linux de escritorio no hay equivalente, de ahí que un sandbox opcional (sección 6) importe.
- **Revisión**: PR más humano más CI (Raycast). La revisión humana cuesta latencia pero es la única que ve "esto envía tu portapapeles a un dominio raro".
- **Firma**: la firma del archivo no ayudó cuando el atacante tenía la cuenta o el flujo de publicación (Open VSX, Cursor, Shai-Hulud). Lo que ayuda es que **la clave que decide qué es legítimo no esté en el flujo que se compromete** (índice firmado fuera de CI) y fijar hashes por versión.

### 3.3 Firma: minisign frente a Sigstore (recomendación)

| | minisign | Sigstore/cosign (sin clave) |
|---|---|---|
| Idea | Par de claves propio; un fichero `.minisig` por artefacto; clave pública fija dentro del cliente | Certificado efímero ligado a una identidad OIDC (un flujo concreto de GitHub Actions) más registro de transparencia (Rekor) |
| Para el cliente Rust | Verificar es pequeño (Ed25519 más BLAKE2b); el formato es sencillo. No hay Ed25519 en `Cargo.lock` hoy: habría que añadir una dependencia (existe el crate `minisign-verify`, no verificado su mantenimiento: [NC]) | Arrastra TUF, certificados, Rekor y reloj: mucha superficie para un cliente de terminal |
| Custodia | Tú guardas la clave: rotación manual, riesgo de pérdida | Sin clave que perder; la confianza pasa a ser la identidad del flujo (y vimos que un flujo se compromete) |
| Mejor para | Firmar **el índice** con la clave fuera de CI | Verificación humana opcional de los `.mcplugin` oficiales con `gh attestation verify` |

Recomendación: **minisign para el índice, con la clave privada en la máquina del dueño (no en CI)**; las releases oficiales de plugins además en releases inmutables de GitHub con atestación, verificable a mano, sin que el cliente dependa de ello. Rotación: el índice incluye una lista de claves públicas válidas; la clave nueva se publica firmada con la vieja antes de retirar la vieja.

## 4. Ideas de plugins (28, ordenadas por valor)

Criterio de valor: frecuencia de uso por un usuario de Linux con agentes y servidores, dolor que resuelve y diferencial frente a hacerlo con un alias. **Hoy** = viable con la API actual tal cual; **API** = necesita extensiones (códigos de la sección 5: H=hooks y eventos, X=acciones del anfitrión, B=elementos de barra, P=selector o paleta, S=almacenamiento, N=red mediada, D=paneles declarativos, T=contribución de datos como temas, R=lectura de más historial, I=interceptar entrada, E=entorno y límites). Permisos como en 2.2 más los nuevos de la sección 5.

| # | Plugin | Qué hace | Quién | Permisos y API | Esf. | Viabilidad |
|---|---|---|---|---|---|---|
| 1 | **Aprobador de permisos de agentes** | Cuando un agente queda `blocked`, muestra qué pide (el `msg` saneado) y permite aprobar o denegar sin cambiar de pane | Quien lanza varios agentes | `read_agent_events`, `send_input` confirmado; H, X, I | L | **Va en el núcleo**, no como plugin de terceros (sección 5.5). |
| 2 | **Avisos a móvil (ntfy, Telegram, Slack)** | Envía un aviso al pasar un agente a `blocked`, `done` o `error`, o al terminar un comando largo, agrupado y con límite de frecuencia | Quien se aleja del PC mientras trabaja el agente | `read_agent_events`, `network:[dominios]`, `storage`; H, N, S, X(toast) | M | API (H, N, S) |
| 3 | **Explicador de errores agnóstico** | Último bloque fallido a un modelo configurable (CLI `claude`, `codex`, `llm`, Ollama local) y la explicación al panel | Todos | `read_last_block`; ninguna API nueva | S | **Hoy** |
| 4 | **Panel de coste y tokens agregados** | Lee los registros locales de Claude Code y otros CLI y muestra coste por sesión, día y proyecto | Quien paga por tokens | `read_fs:[~/.claude, ...]` (hoy sin enforzar), panel; D opcional | M | **Hoy** (como informe de texto); mejor con D, S |
| 5 | **Redactor de secretos** | Copia la selección o el último bloque con secretos enmascarados (tokens, claves privadas, `Authorization`) | Quien pega logs en tickets o en chats con modelos | `read_selection`, `read_last_block`, `write_clipboard` | S | **Hoy** |
| 6 | **Barra de contexto kubectl, docker y namespace** | Muestra en la barra (o título) `ctx/ns` de kubectl, contexto de docker y rojo si es producción; actualiza al cambiar de directorio | Quien administra clústeres | `read_cwd`, `exec` acotado; B, H | M | API (B, H) |
| 7 | **Accesos SSH** | Lee `~/.ssh/config`, lista hosts en la paleta, abre un pane con `ssh host`, con etiqueta de host | Quien salta entre servidores | `read_fs:~/.ssh/config`, `open_pane`; P, X | M | API (P, X) |
| 8 | **Galería de prompts** | Prompts reutilizables (revisión, tests, explicar diff) que se pegan en el agente | Quien trabaja con agentes | `paste_to_pane`; hasta 20 acciones por plugin | S | **Hoy** (con selector, mucho mejor) |
| 9 | **Snippets y comandos favoritos (por host/proyecto)** | Lista fija o por directorio/host, con variables, para pegar | Todos | `paste_to_pane`, `storage`; P, S, H(cwd) | M | API (P, S) |
| 10 | **Resumen de sesión de agente** | Resume qué hizo el agente (rama, ficheros, comandos) para pegar en PR o en la nota diaria | Quien reporta lo que hizo | `read_last_block`/historial, red o modelo local; R | M | Parcial hoy (60 líneas); API (R) |
| 11 | **Detector de secretos pegados** | Al pegar texto que parece una clave, avisa antes de enviarlo | Todos, sobre todo con agentes | evento `before_paste`; I | M | API (I). Mejor en el núcleo. |
| 12 | **Alerta de comandos peligrosos** | `rm -rf /`, `terraform destroy`, `kubectl delete` en contexto de producción: pide confirmar | Operadores | evento `before_submit`; I, B(ctx) | L | API (I); difícil (editor de línea de la shell) |
| 13 | **Lanzador de agentes en worktrees** | Nueva tarea: rama, worktree y agente en 3 acciones | Quien paraleliza agentes | `exec git`, `open_pane`; X, P | M | API (X, P). Solapa con el formulario de worktree del núcleo (hoja de ruta, brecha 6). |
| 14 | **Revisión de diff con LLM** | Diff actual a un modelo con una lista de comprobación | Quien revisa antes del commit | `read_last_block` o `exec git diff` | S | **Hoy** |
| 15 | **Mensaje de commit** | Genera el mensaje desde el diff y lo pega | Todos | `exec git`, modelo; `paste_to_pane` | S | **Hoy** |
| 16 | **Estado de CI y PR en la barra** | Muestra checks de GitHub Actions de la rama con `gh` y avisa al fallar | Quien espera CI | `network:[api.github.com]`, `exec gh`; B, H, N | M | API (B, H, N) |
| 17 | **Issues y PR de GitHub** | Buscar y abrir issue o PR desde la paleta; pegar su número | Quien trabaja con repos | `exec gh`; P | M | API (P) |
| 18 | **Jira: ticket de la rama** | Detecta el ticket en el nombre de la rama y muestra o abre el ticket | Quien usa Jira | `exec`, red; B, H | M | API |
| 19 | **Obsidian / notas por proyecto** | Añade la selección o el resumen a la nota del proyecto de un vault | Quien documenta | `read_selection`, `write_fs:[vault]` | S | **Hoy** (acción de añadir a una nota fija) |
| 20 | **Historial buscable global** | Busca entre comandos y salidas de todos los panes y sesiones | Todos | `read_scrollback`, `storage`; R, S, P | L | API. Mejor en el núcleo (hoja de ruta, brecha 9). |
| 21 | **Portapapeles con historial** | Últimas N copias, pegar una anterior | Todos | `read_clipboard` (nuevo), `storage`; P, S | M | API |
| 22 | **Temporizador y pomodoro** | Cuenta atrás en la barra, aviso al terminar | Todos | B, X(toast), S | S | API (B) |
| 23 | **Métricas en la barra (CPU, red, Prometheus)** | Valor de una consulta PromQL o de `/proc` en la barra | Operadores | `network:[host Prometheus]`; B, N | M | API (B, N) |
| 24 | **Redactor de capturas y de logs** | Variante de 5 que enmascara también IPs, correos y hostnames internos con reglas propias | Equipos con datos sensibles | igual que 5 | S | **Hoy** |
| 25 | **Paquete de temas** | Paleta de colores y fuente para la terminal, sin código | Todos | `contributes.themes` (datos) | S | API (T) |
| 26 | **Paquete de iconos de agentes** | Iconos propios por agente en la vista de agentes | Personalizadores | datos | S | API (T) |
| 27 | **Atajos de `kubectl`/`docker` frecuentes** | Acciones tipo `kubectl get pods` con el namespace actual pegadas en el pane | Operadores | `paste_to_pane`, `exec` | S | **Hoy** (con la barra 6, mejor) |
| 28 | **Explicador de comando antes de ejecutarlo** | Selecciona un comando y explica qué hará y qué riesgo tiene | Quien copia comandos de internet | `read_selection` | S | **Hoy** |

Total viables hoy: 3, 4 (informe), 5, 8, 14, 15, 19, 24, 27, 28 (y 10 de forma parcial). Más de la mitad del valor alto necesita API nueva; por eso la sección 5 importa más que el catálogo.

### 4.1 Los 8 plugins oficiales de referencia

Criterio: **4 que funcionan hoy** (para poder lanzar el marketplace en 2 semanas con contenido real) y **4 que ejercitan exactamente una extensión de API cada una**, de modo que su plugin es la prueba de aceptación de esa extensión y evita construir API sin usuario. Todos con código abierto, sin dependencias, con licencia MIT o Apache-2.0, y con documentación mínima en `docs/plugins/`.

| # | Plugin | Por qué | Prueba de aceptación de |
|---|---|---|---|
| 1 | `explain-error` (n.º 3) | El caso de uso central (error, agente, explicación), neutral frente al proveedor: ejecuta el comando que el usuario configure (`claude -p`, `codex exec`, `llm`, `ollama run`). Mejora al ejemplo actual `explain-with-claude`, que solo conoce `claude`. | Entorno mínimo con lista de variables permitidas (E) |
| 2 | `redact-secrets` (n.º 5 y 24) | Seguridad con valor inmediato y sin red: la gente pega logs en tickets y modelos. Demuestra que el marketplace trae confianza, no solo comodidad. | Lectura de entrada con permiso en el idioma del usuario |
| 3 | `agent-cost` (n.º 4) | Diferencial real frente a un alias: agrega Claude Code, Codex y otros en un solo informe; es el panel que más piden quienes pagan tokens. | Almacenamiento por plugin y paneles declarativos (S, D) |
| 4 | `prompt-pack` (n.º 8) | La galería de prompts es contenido, el tipo de extensión de menor riesgo y con más tracción (el modelo de Drive de Warp y de skills). | Selector en paleta (P) |
| 5 | `agent-notify` (n.º 2) | Cierra la brecha 5 de la hoja de ruta sin entrar en la app móvil (que la hoja de ruta descarta): un aviso a ntfy o Telegram cuando un agente te necesita. | Eventos más red mediada más segundo plano acotado (H, N) |
| 6 | `ctx-bar` (n.º 6) | El dolor más claro del perfil de servidores: equivocarse de clúster. Es el plugin que más se verá en la web. | Elementos de barra (B) |
| 7 | `ssh-hosts` (n.º 7) | Conecta con la brecha 2 de la hoja de ruta (SSH de primera clase) sin esperar al daemon. | Entradas de paleta y abrir pane (P, X) |
| 8 | `theme-pack` (n.º 25) | Un plugin sin código es el primero que un tercero puede enviar sin riesgo, y valida el flujo completo de envío, firma y revisión con superficie cero. | Contribución de datos (T) |

Quedan fuera de las ocho a propósito: el aprobador de permisos (n.º 1, núcleo), el detector de secretos al pegar y el de comandos peligrosos (n.º 11, 12: necesitan interceptar entrada, que es la extensión más delicada), y el historial global (n.º 20, núcleo).

## 5. Extensiones de la API de plugins (priorizadas, con diseño)

### 5.0 Principios

- **Un manifiesto versionado**: `api_version = 2` en `plugin.toml`. Los plugins v1 siguen funcionando con el contrato endurecido.
- **Todo lo nuevo pasa por permisos con identificador estable**, descrito por MonkeyShell en el idioma del usuario (cadenas en `i18n`, nunca texto del plugin) y con nivel de riesgo (bajo, medio, alto).
- **Canal por plugin, no socket global**: el plugin recibe un descriptor de fichero heredado (`MONKEYSHELL_HOST_FD`, un par de sockets Unix creado por ejecución) por el que habla JSON Lines con el anfitrión. El anfitrión aplica los permisos de ese plugin a cada mensaje. Así no hace falta que el plugin toque el socket de control.
- **Sin residentes al principio**: los hooks lanzan el comando por evento y lo terminan (como los hooks de Claude Code o Codex). Un plugin residente (proceso largo) llega después y con límites.

### 5.1 Prioridad 0 (v0.7): endurecer el contrato existente

Sin esto, ampliar la API amplía una superficie ya abierta.

1. **Entorno mínimo**: `env_clear` y lista blanca (`PATH`, `HOME`, `LANG`, `LC_*`, `TERM`, `XDG_*` salvo `XDG_RUNTIME_DIR`, `USER`, más las del plugin). El manifiesto puede pedir `env = ["ANTHROPIC_API_KEY"]` y se muestra al confirmar. Quitar `MONKEYSHELL_UI_CONTROL`.
2. **Límites de ejecución**: `timeout_secs` por acción (por defecto 30, máximo 300) con `killpg`; `setrlimit` de memoria (`RLIMIT_AS`) y CPU en `pre_exec`; tope de salida de 1 MiB a la capa de acumulación (`claude_text`), con aviso de truncado.
3. **Separar la ejecución de plugins de "Ask Claude"**: búfer y panel propios, varias ejecuciones simultáneas, cancelables por separado.
4. **Cierre de la escalada por el socket de control** (ver 5.1.1).
5. **Permisos en el idioma del usuario**: mover `Permission::describe()` a claves de `monkeyshell_ui` con pruebas de i18n que fallen si falta una.
6. **Actualizar sin reinstalar**: `Store::update_from_archive` que conserva la versión confirmada anterior hasta que el usuario acepta; `state.toml` guarda `confirmed_version`, `confirmed_permissions` y `confirmed_commands`; si crecen se vuelve a pedir confirmación mostrando la diferencia; si son iguales y el hash cambió por una versión nueva firmada, la actualización se aplica con aviso.
7. **Comando `monkeyshell plugin validate <dir|zip>`** reutilizando `monkeyshell_plugin` (lo necesita la CI del marketplace).

#### 5.1.1 Cómo cerrar la escalada por el socket

Opciones, de más débil a más fuerte (indico qué no está verificado):

- **a) Quitar `XDG_RUNTIME_DIR` del entorno del plugin**: evita el descubrimiento casual, no impide calcular la ruta. Débil.
- **b) Rechazo por ascendencia**: en `accept_loop`, leer el PID del par (`SO_PEERCRED` lo trae) y recorrer `/proc/<pid>/stat` hasta MonkeyShell; si en la cadena hay un proceso lanzado como plugin, cerrar. Se evade con doble `fork` y `setsid` (el proceso queda adoptado por init). Débil, y hay que decirlo en la documentación.
- **c) Ámbito de cgroup**: lanzar cada ejecución de plugin dentro de una unidad transitoria (`systemd-run --user --scope`) y rechazar conexiones cuyo `/proc/<pid>/cgroup` esté en el ámbito de un plugin. Resiste a reparentar porque el cgroup se hereda. **[NC]**: no lo he probado; requiere systemd de usuario y que el cgroup sea legible, y hay una carrera si el proceso del par ya murió.
- **d) Sandbox opcional** (`sandbox = "strict"` en la acción): `bubblewrap` con `--unshare-all`, `/run/user` privado sin el directorio de MonkeyShell, `--ro-bind` de lo declarado y red desactivada salvo permiso. Alternativa Landlock: **[NC]** si el ABI disponible cubre `connect` a sockets Unix por ruta en los núcleos objetivo; verificar antes de prometerlo. Es la única opción realmente fuerte, y falla "abierta" si no hay `bwrap`: en ese caso el plugin que pida `sandbox = "strict"` no se instala, en lugar de ejecutarse sin él.
- **e) Canal por plugin** (5.0): los plugins v2 dejan de necesitar el socket global. Combinado con (d) y con quitar la variable, el socket deja de ser accesible de forma útil.

Recomendación: **(a) y (e) en v0.7, (b) como defensa en profundidad, (c) a prototipar en v0.8, (d) en v1.0**. Hasta (d), el consentimiento sigue sin ser un límite y la interfaz de instalación debe decirlo con claridad (sección 6.6).

### 5.2 Prioridad 1 (v0.7-v0.8): hooks de eventos y acciones del anfitrión

**Eventos** (cada hook es `[[hooks]] event = "..." command = [...]`, el evento llega por stdin como una línea JSON):

| Evento | Datos | Permiso | Fuente en el código |
|---|---|---|---|
| `agent_status_changed` | `pane_id`, `agent`, `status`, `kind` (si es `blocked`), `source` (7501 o heurística), `cwd`, `branch`; sin `msg` por defecto | `read_agent_events` | ya existe como evento del socket |
| `command_finished` | `pane_id`, `exit_code`, `duration_ms`, `cwd`; el texto del comando y la salida solo con `read_last_block` | `read_command_events` | `block_finished` ya existe |
| `cwd_changed` | `pane_id`, `cwd`, `host` (si es remoto) | `read_cwd` | OSC 7 [NC: confirmar que `monkeyshell_vt` lo expone] |
| `pane_opened`, `pane_closed`, `tab_opened`, `tab_closed` | ids, título | `read_layout` | `pane_closed` ya existe |

Límites: como máximo 1 ejecución simultánea por hook y plugin, descarte de eventos si el anterior no terminó, tope de 10 ejecuciones por segundo, tiempo máximo corto. Los eventos nunca llevan salida de terminal si el plugin no tiene `read_last_block` o `read_screen`.

**Acciones del anfitrión** (mensajes JSON por `MONKEYSHELL_HOST_FD`; cada una necesita su permiso y devuelve `{ok}` o error):

| Acción | Permiso | Notas |
|---|---|---|
| `toast {text, level}` | ninguno (limitado en frecuencia) | texto plano, 140 caracteres, con el nombre del plugin delante; nunca puede suplantar un aviso del sistema |
| `dialog {title, text, buttons}` | ninguno | modal con el nombre del plugin; responde con el botón |
| `pick {title, items[]}` | ninguno | selector con búsqueda; base de snippets, SSH, prompts |
| `status_set {slot, text, tooltip, severity}` | `status_items` | máximo 3 elementos por plugin, 24 caracteres; el usuario puede ocultarlos |
| `palette_add / context_menu_add` | `contribute_menu` | declarativo en el manifiesto cuando sea posible (`[[contributes.commands]]`) |
| `read_block {pane_id, block_id}` | `read_last_block` | con tope de bytes |
| `send_text {pane_id, text, newline=false}` | `paste_to_pane` (y `send_enter` aparte, alto riesgo) | se envía como paste con corchetes; sin `newline` por defecto; el aprobador de permisos de agentes no usa esto |
| `open_pane {cwd, command[]}` | `open_pane` | alto riesgo: ejecuta comandos |
| `clipboard_write` | `write_clipboard` | ya existe |

### 5.3 Prioridad 2 (v0.8): almacenamiento, red mediada, datos

- **Almacenamiento**: directorio `~/.local/share/monkeyshell/plugin-data/<id>/` exportado como `MONKEYSHELL_PLUGIN_DATA`, con cuota de 5 MiB (comprobada en cada acción y hook; no hay forma de imponerla sin sandbox, así que es un límite cooperativo hasta v1.0). Se borra solo si el usuario lo pide al quitar el plugin.
- **Red con lista de dominios permitidos**: manifiesto `network = ["api.telegram.org", "ntfy.sh"]`. Dos niveles: **declarativo** (se muestra en el consentimiento y la CI lo contrasta con el código) y **aplicado**, que se logra de verdad solo si el anfitrión hace la petición: acción `http {method, url, headers, body}` mediada por MonkeyShell (con rechazo de dominios fuera de la lista, de IP literales y de redirecciones a otros dominios, límite de tamaño y de tasa). Con sandbox `strict` el plugin no tiene red propia y solo puede salir por esa acción. Sin sandbox, la lista es informativa y la IU lo debe decir (un plugin sin sandbox puede ejecutar `curl`).
- **Contribuciones de datos** (`[contributes]`): `themes` (paleta y fuente), `snippets`, `prompts`, `agent_icons`. Sin código, sin permisos más allá de "añade contenido"; es lo único que puede entrar en la categoría "verificado" con revisión automática casi total.

### 5.4 Prioridad 3 (v1.0): paneles declarativos, residentes, sandbox

- **Paneles declarativos**: un JSON con bloques (`text`, `list`, `table`, `progress`, `buttons`) que el anfitrión pinta con el mismo tema; los botones devuelven un evento al plugin. Nada de HTML, ni scripts, ni imágenes remotas. Valida `agent-cost` y paneles de CI. Se parte de la idea de widgets declarativos de Wave (sección 3.1).
- **Plugins residentes**: un proceso por plugin con arranque bajo demanda, reinicio con retroceso, límites de memoria y CPU, y apagado al desactivar. Solo con sandbox disponible.
- **Sandbox `strict`** con `bwrap` (sección 5.1.1).
- **Intercepción de entrada** (`before_paste`, `before_submit`): la extensión más peligrosa (un plugin que ve y puede alterar lo que escribes es un keylogger legítimo). Solo para el núcleo y, si se abre, con permiso de riesgo alto, nivel "oficial" y sin red. No antes de v1.0.

### 5.5 Qué va al núcleo y no como plugin

- **Aprobador de permisos de agentes**: inyectar teclas en un aviso de permisos de otro proceso es el mayor riesgo de integridad de la terminal. Debe ser código de MonkeyShell, con confirmación visible y el `msg` saneado, no un plugin (la hoja de ruta lo trata como brecha 5).
- **Historial buscable global**: guarda salida del terminal, con riesgo de privacidad (redacción de secretos, opt-in, retención corta); es la brecha 9 de la hoja de ruta.
- **Detector de secretos al pegar**: necesita interceptar entrada; si se hace, en el núcleo.

### 5.6 Cómo encaja el servidor MCP de MonkeyShell

La hoja de ruta que leí **no contiene** el diseño del servidor MCP (la única mención de MCP es "Ask Claude sin herramientas ni MCP"), así que lo que sigue es una propuesta, no una referencia a un diseño existente.

- El servidor MCP de MonkeyShell sería una **vista para agentes** de las mismas operaciones del socket de control (`list_panes`, `read_pane`, `read_block`, `agent_status`), con autenticación de cliente por proceso y consentimiento del usuario por herramienta (un agente que lee otro pane es un caso de uso y un riesgo a la vez).
- **Los plugins no son servidores MCP ni al revés**, pero pueden **aportar herramientas MCP**: `[[contributes.mcp_tools]]` apunta a una acción del plugin. El anfitrión las expone con prefijo `plugin_<id>_`, con los mismos permisos del plugin, y cada llamada de un agente pasa por la misma mediación (límites, consentimiento, registro). Esto permite que `agent-cost`, `ssh-hosts` o `ctx-bar` sean también herramientas para agentes sin que cada plugin implemente MCP.
- **Seguridad**: una herramienta MCP de plugin es una vía por la que un agente (influenciable por contenido no confiable) acciona un plugin. Por defecto solo herramientas de lectura; las de escritura requieren confirmación humana por llamada.
- Orden: no empezar por esto. Primero el contrato por plugin (5.1) y los hooks (5.2); el MCP cuelga de ambos.

## 6. Marketplace

Restricciones de diseño: lo mantiene una persona, no hay servidor propio, ni cuentas, ni telemetría, y el cliente es un binario Rust local. Todo es un archivo estático firmado más releases de GitHub.

### 6.1 Arquitectura

```
monkeyshell-plugins/                 (repo público, org o cuenta del proyecto)
  plugins/<id>.toml                  una entrada por plugin: quién, dónde, qué versión, qué hash
  index.json                         generado por CI, uno por revisión de `main`
  index.json.minisig                 firma minisign, hecha a mano por el dueño
  keys.json  (+ .minisig)            claves públicas vigentes y rotación
  .github/workflows/validate.yml     CI de envíos (solo lectura)
  .github/workflows/build-index.yml  genera index.json en una PR automática
  tools/sign-index.sh                firma local
```

Cada plugin vive en **su propio repositorio** (de su autor, o en la organización para los oficiales) y publica un `.mcplugin` como asset de una release de GitHub. El repositorio del marketplace no aloja binarios: solo un puntero con hashes.

Entrada de plugin (enviada por PR):

```toml
id = "ctx-bar"
repo = "monkeyshell/plugin-ctx-bar"
version = "1.2.0"
tag = "v1.2.0"
asset = "ctx-bar-1.2.0.mcplugin"
sha256 = "<sha256 del .mcplugin>"
content_hash = "<hash del árbol, el mismo algoritmo que Store::content_hash>"
category = ["servidores", "observabilidad"]
trust = "community"
```

`index.json` (generado, firmado) añade lo que sale del manifiesto del `.mcplugin`: nombre, descripción en inglés y español, autor, permisos, comandos, dominios de red, tamaño, y `generated`, `expires`, `sequence`, y `revoked[]`.

Cliente (`monkeyshell plugin install ctx-bar` o botón en Preferencias):

1. Descarga `index.json` y `index.json.minisig` de una URL fija (raw de GitHub o Pages), y verifica la firma con la **clave pública compilada en el binario**. Rechaza si `sequence` es menor que la última vista (anti-regresión) o si `expires` pasó y hay conexión.
2. Busca el plugin, comprueba que no esté en `revoked`, descarga el asset de la release **por URL derivada del índice**, y comprueba `sha256` antes de abrir el zip.
3. Extrae con `monkeyshell_plugin::archive` (ya endurecida), calcula `content_hash` y exige que coincida con el índice; comprueba que permisos, comandos y red del `plugin.toml` extraído sean exactamente los del índice.
4. Muestra el consentimiento (6.5). Solo tras aceptar se escribe `confirmed_hash`.

Con esto, un atacante que controle GitHub Releases, el host de descarga o la cuenta del autor **no puede** hacer que el cliente acepte un archivo distinto del revisado, salvo que obtenga también la clave de firma del índice (que no está en CI ni en GitHub).

### 6.2 Identidad y firma

- **Del índice**: minisign, clave privada en la máquina del dueño con contraseña, dos claves públicas en `keys.json` para rotación (la de reserva guardada fuera de línea). El flujo es: PR fusionada, CI genera `index.json` en una PR de "índice", el dueño la revisa, ejecuta `tools/sign-index.sh` y publica `index.json.minisig`. Con 8 a 50 plugins son minutos por semana. Caducidad corta (14 días) para limitar la validez de un índice robado; hay que re-firmar al menos cada 14 días aunque no cambie nada (carga real: ver 6.10).
- **Del plugin**: no se firma por autor en v1. La confianza se ancla en el índice firmado (que fija `sha256` y `content_hash`). Opcional v1.x: las releases oficiales en releases inmutables de GitHub con atestación Sigstore, verificable con `gh release verify`, como control complementario y humano, sin dependencia del cliente.
- **Identidad del autor**: se comprueba en la PR que el repositorio es de la cuenta que envía (o de una organización de la que es miembro); el campo `author` del índice lo escribe el revisor desde esa verificación, no el plugin.

### 6.3 Niveles de confianza e insignias

| Nivel | Significa | Quién lo concede | Condiciones |
|---|---|---|---|
| **Oficial** | Lo mantiene el proyecto | Dueño | Repo en la organización; build en CI del proyecto; releases inmutables con atestación; revisión de cada cambio; nombres reservados (`official-*` o espacio de nombres propio). |
| **Verificado** | Revisado a mano y de autor conocido | Dueño, por plugin y por **cada versión** | Código leído línea a línea; permisos mínimos y justificados; sin ofuscación ni binarios; autor con historial; los permisos de riesgo alto solo con justificación escrita. Pierde la insignia si el autor cambia de cuenta o publica sin revisión. |
| **Comunitario** | Pasó las comprobaciones automáticas y una lectura de las diferencias, sin garantía | CI más revisión rápida | Sin insignia de confianza; consentimiento con aviso amarillo y lista completa de permisos. Los de riesgo alto (`paste_to_pane` más red, `open_pane`, `send_enter`) no se admiten como comunitarios hasta tener sandbox. |

Los plugins **privados** (por URL o carpeta) no tienen nivel y se rotulan "no revisado" (6.8).

### 6.4 Envío, CI y revisión

Envío (PR añade o modifica `plugins/<id>.toml`):

1. **Validación automática** (job de solo lectura, sin secretos, acciones fijadas por SHA, ejecutado en `pull_request` y nunca en `pull_request_target`): descarga el asset, comprueba `sha256` y que el nombre de la release coincide con el `tag`; ejecuta `monkeyshell plugin validate` (manifiesto, límites del zip); tamaño total máximo (2 MB por plugin comunitario); permisos del manifiesto iguales a los de la entrada; `id` único y no reservado.
2. **Typosquatting**: distancia de edición (Damerau-Levenshtein ≤ 2) contra todos los ids y nombres existentes, rechazo de homóglifos y de ids que contengan `monkeyshell`, `official`, `claude`, `anthropic` salvo los reservados.
3. **Análisis de contenido**: rechazo de binarios ELF y de `.so` en plugins comunitarios; `shellcheck` en los `.sh`; reglas para señales (`curl|sh`, `base64 -d`, `eval`, `/dev/tcp`, lectura de `~/.ssh`, `~/.aws`, `~/.config/gh`, variables `*TOKEN*`, URLs con dominios no declarados en `network`); escaneo de secretos; lista de dependencias externas (todo lo que `command` invoque que no esté en la carpeta). Una señal no bloquea: marca la PR para revisión humana. Es una red de seguridad, no una garantía (Socket mostró que un paquete con escaneo previo pasó siendo malicioso [sec]).
4. **Revisión humana**: obligatoria para `verified`, para cualquier permiso de riesgo medio o alto y para cualquier cambio que **añada** un permiso, un comando o un dominio. Para cambios menores de plugins comunitarios con las mismas capacidades, basta una lectura del diff.
5. **Versiones**: cada versión nueva es otra PR que cambia `version`, `tag`, `sha256`, `content_hash`. Las releases del autor deben ser **inmutables** (se exige activarlo; GitHub lo ofrece desde octubre de 2025 [fuente]) o, si no, el índice fija el hash igualmente.
6. Publicación: al fusionar, CI abre la PR del índice; el dueño firma.

### 6.5 Permisos y consentimiento

- Catálogo cerrado de permisos con id, texto traducido y riesgo. El plugin **no aporta** texto de permiso.
- El diálogo de instalación muestra: nombre, autor y nivel; permisos agrupados por riesgo (colores); **comandos que ejecuta** (argv completo); dominios de red; variables de entorno pedidas; rutas de lectura o escritura declaradas; y, mientras no exista sandbox, una línea fija "Este plugin se ejecuta con tus permisos de usuario; la lista de arriba es lo que declara, no lo que está limitado a hacer". El botón activo por defecto es Cancelar.
- Un plugin con riesgo alto muestra una segunda confirmación escribiendo su nombre.
- Actualización con **diferencia**: permisos y comandos nuevos resaltados; si no hay cambios de capacidad, se resume "solo cambia el código (hash nuevo), mismas capacidades".

### 6.6 Actualizaciones, retirada y revocación

- Comprobación **manual** (botón "Buscar actualizaciones") y **opcional al arrancar** (una descarga de `index.json` cada 24 h como máximo, desactivada por defecto, sin identificador de cliente). Nunca se instala nada sin una acción del usuario en v1.
- Una actualización con permisos, comandos o dominios nuevos **siempre** requiere diálogo con la diferencia. Una actualización sin cambios de capacidad se puede ofrecer con un clic; la actualización automática no existe hasta v1.0 y solo para plugins `official`/`verified` sin cambio de capacidades, con opción de desactivarla.
- La versión confirmada anterior se conserva hasta aceptar la nueva (y se puede volver atrás).
- **Revocación**: `revoked[]` en el índice firmado (`id`, `versions` o rangos, `reason`, `severity`). Al leer el índice, un plugin instalado y revocado se **desactiva** de inmediato y se avisa con el motivo; el usuario puede reactivarlo solo con una confirmación explícita si la severidad es "advertencia", nunca si es "crítica". Si el cliente no logra descargar el índice más de 30 días, avisa de que la protección está desactualizada.
- Retirada voluntaria: el autor pide quitar la entrada; el plugin ya instalado sigue funcionando y se marca "retirado".

### 6.7 Descubrimiento y valoraciones

- Preferencias > Plugins se divide en **Instalados** y **Explorar**. Explorar: búsqueda por texto sobre nombre y descripción, chips de categorías (Agentes e IA, Git, Servidores y SSH, Productividad, Integraciones, Observabilidad, Seguridad, Temas), orden por "Destacados" (selección manual del dueño) y "Nuevos", y tarjetas con nombre, nivel, autor, descripción en el idioma de la interfaz (con respaldo en inglés), resumen de permisos con iconos y versión. Todo sale del índice ya descargado, sin servidor.
- **Reseñas y valoraciones: no en v1.** Motivos: requieren cuentas y un servidor; se manipulan; la moderación es un coste para una persona; y el contador de instalaciones exigiría telemetría, que contradice "local y sin cuenta". Sustituto: enlace a "Incidencias" del repositorio del plugin y a un botón "Denunciar" que abre una incidencia prellenada en `monkeyshell-plugins`. Revisión en 2027: si hay demanda, un recuento de reacciones de GitHub leído al generar el índice, sin cuentas propias.

### 6.8 Plugins privados y fuentes adicionales

- `monkeyshell plugin install <ruta|url>`: carpeta, `.mcplugin` local o URL HTTPS. Sin firma ni nivel; el diálogo lleva el rótulo "no revisado" y exige la doble confirmación de riesgo alto si lo pide. Es el mismo camino actual de importación.
- **Fuentes adicionales** (v1.0): `[plugins] sources = [{ name, url, public_key }]`. Cada fuente tiene su propia clave minisign; una empresa puede alojar su índice propio con la misma herramienta de CI. Los nombres de plugin se muestran con su fuente (`ctx-bar@official`) para que no haya colisiones, igual que `plugin@marketplace` en Claude Code [fuente].

### 6.9 Web del marketplace en la landing

El sitio `site/` (Astro 7, `check:i18n` en la build, `src/i18n/en.json` y `es.json`) ya tiene `PluginImport.tsx`. Propuesta: `src/pages/plugins/index.astro` y `src/pages/plugins/[id].astro` (más las rutas bajo `es/`) generadas **en tiempo de build** desde `index.json` (descargado en un paso previo de la build y verificado con la misma clave, de modo que la web no pueda mostrar un índice no firmado). Cada página: descripción, nivel, permisos en lenguaje llano, comandos, versión, enlace al repositorio, comando de instalación con botón de copiar (`monkeyshell plugin install <id>`) y el aviso de seguridad. La web se reconstruye con `repository_dispatch` cuando cambia el índice. Las cadenas de interfaz van a los dos JSON de i18n; las descripciones de plugin son bilingües en el propio índice con respaldo en inglés. No añade servidor ni base de datos. Prioridad baja: no es necesaria para el lanzamiento.

### 6.10 Modelo de amenazas

| Amenaza | Escenario | Mitigaciones concretas | Riesgo residual |
|---|---|---|---|
| **Plugin malicioso desde el primer día** | Un comunitario pide `read_screen` y `network:[evil.example]` y filtra lo que ves | Revisión humana de permisos de riesgo; reglas de CI (dominios sin declarar, lectura de credenciales); consentimiento con lista completa; riesgo alto no admitido como comunitario; sandbox `strict` en v1.0 | Sin sandbox, un plugin puede hacer más de lo que declara. Aceptado y rotulado hasta v1.0. |
| **Typosquatting y suplantación** | `ctx-bar` frente a `ctxbar`, o un plugin que se hace pasar por "oficial" | Distancia de edición y homóglifos en CI; nombres reservados; insignia solo desde el índice firmado; nombre de la fuente visible | Nombres legítimamente parecidos: revisión humana. |
| **Compromiso de la cadena de suministro** | Cuenta del autor o su flujo de publicación comprometidos (patrón de Open VSX y Mini Shai-Hulud) | El índice fija `sha256` y `content_hash` por versión, así que una release sustituida no pasa; cada versión nueva es una PR revisada; releases inmutables; clave de firma fuera de CI | Un autor legítimo comprometido que envíe una PR con código nuevo: depende de la revisión humana. |
| **Actualización maliciosa** | Versión limpia durante meses y luego una con puerta trasera (como `postmark-mcp`) | Sin actualizaciones silenciosas; diferencia de capacidades y de código reportada; `content_hash` nuevo exige PR; revocación inmediata en el índice | La diferencia de código en el diálogo no sustituye a la lectura; para `verified` el revisor lee el diff. |
| **Compromiso del repo del marketplace o de la clave** | Alguien consigue fusionar una PR o publicar un índice falso | `main` protegido con revisión obligatoria y firma de commits; el índice se firma localmente; `sequence` y `expires` evitan regresión y reutilización; clave de reserva fuera de línea y plan de rotación en `keys.json`; CI sin `pull_request_target` ni secretos en PR | Pérdida de la clave: rotación por la clave de reserva; es el punto único de confianza y se documenta. |
| **Exfiltración** | Plugin con `read_last_block` que envía secretos a un dominio | Dominios declarados y mostrados; en v0.8 las peticiones de red mediadas por el anfitrión con lista; entorno mínimo para no heredar tokens; `redact-secrets` oficial; sandbox en v1.0 | Hasta v1.0, un plugin con `exec` puede usar `curl`. |
| **Escalada por el socket de control** | Un plugin con un permiso mínimo lee y escribe en cualquier pane (sección 2.5) | Entorno sin `XDG_RUNTIME_DIR`; canal por plugin; rechazo por ascendencia o por cgroup; sandbox sin acceso al directorio del socket; el aprobador de agentes en el núcleo con confirmación; a medio plazo, verificación de proceso en el socket para el UI de pruebas | Mientras no haya sandbox, es evitable con voluntad. Documentar y avisar. |
| **Inyección vía contenido de terminal a un plugin con LLM** | Una salida maliciosa manipula al explicador para que proponga un comando peligroso | Las salidas de plugin al pane (`paste`) van como paste con corchetes y sin salto; los plugins con modelo no ejecutan lo que el modelo devuelve; aviso en `explain-error` | Un usuario que pega y ejecuta sin leer. |
| **Denegación de servicio** | Un plugin llena la memoria o cuelga la interfaz | Límites de tiempo, memoria y salida (5.1); ejecución en proceso aparte; tope de ejecuciones por segundo | Sin cgroups propios, el límite de memoria por `RLIMIT_AS` es aproximado. |
| **Archivo zip hostil** | Bomba de descompresión o rutas maliciosas | Ya cubierto: 200 entradas, 5 MB por fichero, 20 MB totales, sin enlaces ni rutas fuera [código]; CI repite la validación | Bajo. |
| **Índice servido por un espejo malicioso** | DNS o GitHub servido por un tercero | Firma verificada con clave compilada; HTTPS | El atacante solo puede impedir actualizar (aviso a los 30 días). |

### 6.11 Costes de mantenimiento reales para una persona

Estimaciones mías, a verificar con los primeros meses:

- **Fijos**: re-firmar el índice cada 14 días (5 minutos más recordatorio), revisar dependencias de CI y acciones fijadas (30 minutos al mes), atender incidencias de seguridad de plugins (imprevisto).
- **Por plugin comunitario nuevo**: 20-40 minutos (lectura, permisos, prueba en una máquina limpia), más conversación con el autor.
- **Por actualización**: 5 minutos si no cambia la capacidad; 20-40 si añade permisos.
- **Capacidad realista de una persona sin dejar el resto de la hoja de ruta**: 1-2 PR de plugin por semana, unos 30 plugins activos de terceros antes de que pese. Con más, hay que (a) cerrar el envío a invitación, (b) buscar un segundo revisor, o (c) exigir solo plugins sin código (datos) para el flujo automático.
- **No incluidos**: soporte a usuarios y moderación (es la razón principal para no tener reseñas).
- **Concentración de riesgo**: una sola clave y una sola persona; si el dueño no firma durante 14 días, el índice caduca y los usuarios ven un aviso (aceptable) pero no se pueden publicar revocaciones. Mitigación: aviso de caducidad con anticipación y la segunda clave documentada.

## 7. Plan de implementación por lotes

La capacidad de una persona es limitada y la hoja de ruta ya ocupa v0.7 (latencia, ligaduras, bandeja, quick terminal, paquetes) y v0.8 (gráficos, worktrees, SSH, prototipo de daemon). Por eso **los plugins ocupan una franja pequeña en v0.7 y v0.8**, y el grueso (sandbox, paneles, fuentes adicionales) va a v1.0 y a después de v1.0.

### Lote A (v0.7, dos semanas): contrato endurecido y marketplace mínimo

| Tarea | Ficheros | Pruebas | Criterio de salida |
|---|---|---|---|
| A1. Entorno mínimo, límites de tiempo y salida | `monkeyshell_panel/src/lib.rs` (`CommandSpec`: `env_clear`, `timeout`, `rlimit`), `monkeyshell/src/plugins.rs`, `monkeyshell/src/app.rs:1729` (tope de `claude_text`) | Pruebas unitarias: un plugin que imprime 10 MiB queda truncado; uno que duerme se mata al `timeout`; el entorno no contiene `ANTHROPIC_API_KEY` salvo que se pida | Ningún caso hace crecer la memoria sin tope; `cargo test -p monkeyshell_panel` y `-p monkeyshell` en verde |
| A2. Plugin y Ask Claude en búferes distintos | `monkeyshell/src/plugins.rs`, `app.rs`, `claude_panel` | Prueba de UI (`tools/msui.py`): lanzar un plugin no cancela una pregunta en curso | Ambos pueden ejecutarse a la vez |
| A3. Permisos traducibles | `monkeyshell_plugin/src/manifest.rs` (sustituir `describe()` por clave), `monkeyshell_ui/src/i18n.rs`, `en`/`es` | La prueba de i18n existente falla si falta una clave | Consentimiento en español e inglés |
| A4. Actualizar y guardar capacidad confirmada | `monkeyshell_plugin/src/store.rs` (`confirmed_version`, `confirmed_permissions`, `confirmed_commands`, `update_from_archive`, `diff`) | Pruebas: versión nueva con más permisos requiere reconfirmación; con los mismos y hash distinto se ofrece actualización; el test del algoritmo de hash sigue pasando | Sin actualizaciones silenciosas de capacidades |
| A5. `monkeyshell plugin validate/install/list` | `monkeyshell/src/cli.rs`, `monkeyshell_plugin` | Pruebas de integración con `examples/plugins/` | La CI del marketplace usa el mismo validador |
| A6. Índice firmado y cliente | nuevo `monkeyshell_plugin/src/index.rs` (parseo, `sequence`, `expires`, `revoked`), verificación minisign (dependencia nueva a elegir; no hay Ed25519 en `Cargo.lock`), descarga con `ureq` o equivalente ya en el árbol [NC cuál] | Pruebas con índice válido, firma alterada, `sequence` retrocedida, caducado, revocado, `sha256` y `content_hash` distintos | Un índice manipulado nunca instala ni activa nada |
| A7. Pestaña "Explorar" mínima | `monkeyshell/src/preferences_panel.rs`, `monkeyshell_ui` (cadenas), `docs/ui-testing.md` | Prueba de UI: listar, buscar, instalar con diálogo y cancelar | Instalar un oficial en 3 clics |
| A8. Repositorio `monkeyshell-plugins` y CI de validación | repo nuevo | Un envío de prueba que falla por typosquatting y otro por permiso sin declarar | La PR de prueba queda bloqueada por la CI |
| A9. Cuatro plugins oficiales viables hoy (`explain-error`, `redact-secrets`, `agent-cost`, `prompt-pack`) | `examples/plugins/` o repos propios, `docs/plugins.md` | `monkeyshell_plugin/tests/example_plugins.rs` ampliado | Publicados en el índice firmado |
| A10. Documentación de seguridad honesta | `docs/plugins.md`, `SECURITY.md`, esta especificación | Revisión manual | El aviso "sin sandbox" visible en el diálogo |

**Mínimo lanzable (14 días)**: A1, A3, A4, A5, A6, A8, A9 y una versión mínima de A7. A2 y A10 si hay tiempo. Sin web, sin avisos de actualización automáticos, sin terceros: el repositorio acepta solo plugins oficiales y los de invitados.

### Lote B (v0.8): eventos y acciones del anfitrión

| Tarea | Ficheros | Pruebas | Criterio de salida |
|---|---|---|---|
| B1. Canal por plugin (`MONKEYSHELL_HOST_FD`) y mensajes JSON | nuevo `monkeyshell/src/plugin_host.rs`, `monkeyshell_plugin` (esquema) | Cada acción rechazada sin su permiso; mensajes mal formados | Un plugin v2 funciona sin tocar el socket de control |
| B2. Escalada por el socket cerrada (a, b y prototipo de c) | `monkeyshell/src/control_socket.rs`, `plugins.rs` | Prueba: un proceso lanzado por un plugin no consigue `read_pane`; documentar el caso de doble `fork` | Ver 5.1.1; sin promesas de más |
| B3. Hooks y eventos (`agent_status_changed`, `command_finished`, `cwd_changed`, `pane_*`) | `monkeyshell_plugin/manifest.rs` (`[[hooks]]`), `monkeyshell/src/plugin_events.rs` | Con 8 agentes simulados, cada hook se ejecuta como mucho a la tasa permitida | El plugin `agent-notify` avisa a un ntfy local |
| B4. Toast, diálogo y selector | `toast.rs`, nuevo `plugin_dialog.rs` | Pruebas de UI | `prompt-pack` con selector y `ssh-hosts` funcionando |
| B5. Elementos de barra | `monkeyshell_renderer` / `pane_titles.rs` | Prueba de UI de colocación y ocultar | `ctx-bar` visible y desactivable |
| B6. Almacenamiento y red mediada | `plugin_host.rs` | Pruebas: dominio fuera de lista, redirección, tamaño | `agent-notify` solo llega a los dominios declarados |
| B7. Contribuciones de datos (temas) | `monkeyshell_config` (carga de temas), manifiesto `[contributes]` | Pruebas de carga y de rechazo de claves desconocidas | `theme-pack` instalable sin código |
| B8. Web del marketplace (opcional) | `site/src/pages/plugins/*`, `site/src/i18n/*.json` | `npm run build` con `check:i18n` | Páginas generadas desde el índice firmado |

Criterio de salida v0.8: los 8 plugins oficiales publicados; ninguna extensión sin al menos un plugin que la use; prototipo de rechazo por cgroup evaluado y documentado como aceptado o descartado.

### Lote C (v1.0): aislamiento y escala

- C1. Sandbox `strict` con `bwrap`: instalación rechazada si falta; lista de lectura y escritura; red solo mediada.
- C2. Paneles declarativos y plugins residentes con límites.
- C3. Fuentes adicionales con claves propias; actualizaciones automáticas opcionales solo para oficiales y verificados con las mismas capacidades.
- C4. Revisión externa de la superficie de seguridad antes de abrir los envíos a la comunidad.
- Criterio de salida: ninguna prueba de la sección 6.10 contradice su mitigación; el plugin de ejemplo "malicioso" del arnés no consigue leer otro pane ni salir a un dominio no declarado con `strict`.

## 8. Qué NO hacer

- No lanzar un marketplace abierto a terceros antes de tener entorno mínimo, límites y diferencia de capacidades en las actualizaciones (lote A).
- No firmar el índice con una clave guardada en CI ni activar la firma en un job que instala dependencias o procesa PRs de terceros.
- No añadir reseñas, contadores de instalaciones ni telemetría.
- No actualizaciones silenciosas con permisos o comandos nuevos, nunca.
- No dejar que un plugin aporte el texto de sus permisos.
- No WASM, Lua ni lenguaje propio antes de v1.0 (la hoja de ruta ya lo descarta); sí un canal JSON.
- No poner el aprobador de permisos de agentes ni la intercepción de entrada en manos de plugins comunitarios.
- No prometer Landlock para sockets Unix sin comprobar el ABI disponible, ni vender el sistema de permisos como sandbox antes de v1.0.
- No competir en cantidad: ocho plugins de referencia buenos valen más que doscientos sin revisión.

## 9. Apéndice de fuentes (consultas del 2026-12-19)

Primarias leídas: Zellij permisos https://zellij.dev/documentation/plugin-api-permissions ; Obsidian envío https://docs.obsidian.md/Plugins/Releasing/Submit+your+plugin y índice https://raw.githubusercontent.com/obsidianmd/obsidian-releases/master/community-plugins.json ; Claude Code https://code.claude.com/docs/en/plugin-marketplaces.md ; GitHub releases inmutables https://github.blog/changelog/2025-10-28-immutable-releases-are-now-generally-available/ (solo el título y el resumen de la búsqueda; la página de documentación devolvió 404).

Desde resultados de búsqueda sin abrir la página (tratar como secundarias): Raycast https://developers.raycast.com/information/security ; WezTerm https://wezterm.org/config/plugins.html ; Wave https://docs.waveterm.dev/customwidgets ; Warp https://docs.warp.dev/changelog/2026.md ; OpenCode https://opencode.ai/docs/plugins/ ; incidentes de Open VSX y GlassWorm (The Hacker News 2026-02 y 2026-03, Dark Reading, Socket "Open VSX Begins Implementing Pre-Publish Security Checks", Eclipse Foundation blog), Bloom Security "Extension Resurrection" https://bloom.security/blog/extension-resurrection ; Cursor y la extensión de Claude Code manipulada (BleepingComputer, The Hacker News 2026-10, The Register 2026-10-30, StepSecurity, CSA); Mini Shai-Hulud (CSA 2026-05, VentureBeat, Unit 42); registro MCP https://modelcontextprotocol.io/registry/about ; minisign https://raw.githubusercontent.com/jedisct1/minisign/master/README.md y comparación con cosign (docs de Sigstore y de `cargo-binstall`).

No verificados en esta investigación: kitty kittens, Tabby, Ghostty (que no tenga plugins), Neovim lazy.nvim, Homebrew taps, el estado actual de los tokens de Open VSX, el mantenimiento del crate `minisign-verify`, el ABI de Landlock, la sección de confianza y actualización automática de los marketplaces de Claude Code.

## 10. Lista de comprobación

- [ ] A1 entorno mínimo, `timeout`, `rlimit` y tope de salida
- [ ] A2 plugin y Ask Claude separados
- [ ] A3 permisos traducibles (en/es) con prueba de i18n
- [ ] A4 `confirmed_version/permissions/commands` y `update_from_archive` con diferencia
- [ ] A5 `monkeyshell plugin validate|install|list`
- [ ] A6 índice firmado: `sequence`, `expires`, `revoked`, verificación minisign, dependencia elegida
- [ ] A7 pestaña "Explorar" mínima
- [ ] A8 repositorio `monkeyshell-plugins` con CI (typosquatting, permisos, tamaño, escaneo) y rama protegida
- [ ] A9 `explain-error`, `redact-secrets`, `agent-cost`, `prompt-pack` publicados
- [ ] A10 documentación y aviso "sin sandbox" en el diálogo
- [ ] Clave minisign generada, copia de reserva fuera de línea y `keys.json`
- [ ] B1 canal por plugin; B2 socket de control acotado; B3 hooks; B4 toast, diálogo y selector; B5 barra; B6 almacenamiento y red mediada; B7 temas
- [ ] Plugins `agent-notify`, `ctx-bar`, `ssh-hosts`, `theme-pack` publicados
- [ ] Web `site/src/pages/plugins/` desde el índice firmado (opcional)
- [ ] C1 sandbox `strict`; C2 paneles y residentes; C3 fuentes adicionales; C4 revisión externa
- [ ] Verificar los [NC] relevantes antes de implementar: Landlock y sockets Unix, cgroup por `systemd-run --user --scope`, `minisign-verify`, OSC 7 en `monkeyshell_vt`
