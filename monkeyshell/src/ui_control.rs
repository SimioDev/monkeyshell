use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};

use crate::app::{App, BroadcastMode, CloseRequest};
use crate::key_input::{parse_modifiers, synthetic_key_input};
use crate::layout::compute_rects;
use monkeyshell_config::KeyAction;

const MAX_UI_WINDOW_SIDE: u32 = 16384;

pub(crate) const UI_CONTROL_ENV: &str = "MONKEYSHELL_UI_CONTROL";
const SYNC_TIMEOUT: Duration = Duration::from_secs(3);
const SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_DRAG_STEPS: u32 = 500;

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "op")]
pub(crate) enum UiOp {
    #[serde(rename = "ui_state")]
    State,
    #[serde(rename = "ui_action")]
    Action {
        name: String,
    },
    #[serde(rename = "ui_key")]
    Key {
        key: String,
        #[serde(default)]
        modifiers: Vec<String>,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        state: Option<String>,
    },
    #[serde(rename = "ui_mouse")]
    Mouse {
        kind: String,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
        #[serde(default)]
        button: Option<String>,
        #[serde(default)]
        dx: Option<f64>,
        #[serde(default)]
        dy: Option<f64>,
        #[serde(default)]
        modifiers: Vec<String>,
        #[serde(default)]
        steps: Option<u32>,
    },
    #[serde(rename = "ui_resize")]
    Resize {
        width: u32,
        height: u32,
    },
    #[serde(rename = "ui_screenshot")]
    Screenshot {
        path: String,
    },
    #[serde(rename = "ui_sync")]
    Sync,
    #[serde(rename = "ui_frame_stats")]
    FrameStats,
    #[serde(rename = "ui_quit")]
    Quit,
}

pub(crate) enum UiWaiterKind {
    Sync,
    Screenshot(PathBuf),
}

pub(crate) struct UiWaiter {
    kind: UiWaiterKind,
    reply: Sender<Value>,
    deadline: Instant,
}

#[cfg(test)]
impl UiWaiter {
    pub(crate) fn for_test(reply: Sender<Value>) -> UiWaiter {
        UiWaiter { kind: UiWaiterKind::Sync, reply, deadline: Instant::now() + Duration::from_secs(60) }
    }
}

pub(crate) fn ui_control_enabled_from_env() -> bool {
    std::env::var(UI_CONTROL_ENV).is_ok_and(|value| value == "1")
}

pub(crate) fn key_action_from_name(name: &str) -> Option<KeyAction> {
    KeyAction::ALL.iter().copied().find(|action| action.config_key() == name)
}

fn error(message: impl Into<String>) -> Value {
    json!({ "ok": false, "error": message.into() })
}

fn ok(result: Value) -> Value {
    json!({ "ok": true, "result": result })
}

fn parse_button(name: Option<&str>) -> Result<MouseButton, String> {
    match name.map(str::to_ascii_lowercase).as_deref() {
        None | Some("left") => Ok(MouseButton::Left),
        Some("right") => Ok(MouseButton::Right),
        Some("middle") => Ok(MouseButton::Middle),
        Some(other) => Err(format!("unknown mouse button: {other}")),
    }
}

fn dummy_device_id() -> DeviceId {
    DeviceId::dummy()
}

fn proc_status_kib(field: &str) -> Option<u64> {
    monkeyshell_platform::process::self_status_kib(field)
}

fn open_fd_count() -> Option<usize> {
    monkeyshell_platform::process::self_open_fd_count()
}

pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

pub(crate) fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in bytes {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = Vec::with_capacity(4 + data.len());
    body.extend_from_slice(kind);
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

pub(crate) fn validate_screenshot_path(raw: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err("screenshot path must be absolute".to_string());
    }
    if path.components().any(|part| matches!(part, std::path::Component::ParentDir)) {
        return Err("screenshot path must not contain '..'".to_string());
    }
    let is_png = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if !is_png {
        return Err("screenshot path must end in .png".to_string());
    }
    Ok(path)
}

fn write_screenshot(path: &std::path::Path, png: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    let mut file = monkeyshell_platform::fs_private::no_follow(options.write(true).create(true).truncate(true)).open(path)?;
    file.write_all(png)
}

pub(crate) fn encode_png_rgb(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
    for row in 0..height as usize {
        raw.push(0);
        let start = row * width as usize * 4;
        let line = rgba.get(start..start + width as usize * 4).unwrap_or(&[]);
        for px in line.as_chunks::<4>().0 {
            raw.extend_from_slice(&px[..3]);
        }
        let missing = width as usize * 3 - (raw.len() - row * (width as usize * 3 + 1) - 1);
        raw.extend(std::iter::repeat_n(0u8, missing));
    }
    let mut zlib = vec![0x78, 0x01];
    let mut chunks = raw.chunks(65535).peekable();
    if chunks.peek().is_none() {
        zlib.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    while let Some(chunk) = chunks.next() {
        zlib.push(u8::from(chunks.peek().is_none()));
        zlib.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(chunk.len() as u16)).to_le_bytes());
        zlib.extend_from_slice(chunk);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    png_chunk(&mut out, b"IHDR", &ihdr);
    png_chunk(&mut out, b"IDAT", &zlib);
    png_chunk(&mut out, b"IEND", &[]);
    out
}

impl App {
    pub(crate) fn handle_ui_request(&mut self, op: UiOp, reply: Sender<Value>) {
        if !self.ui_control_enabled {
            let _ = reply.send(error(format!(
                "ui control is disabled: start MonkeyShell with {UI_CONTROL_ENV}=1 to enable it"
            )));
            return;
        }
        let response = match op {
            UiOp::State => ok(self.ui_state()),
            UiOp::FrameStats => {
                let mut stats = self.latency_probe.snapshot(Instant::now());
                stats["surface_format"] = json!(self.renderer.as_ref().map(|renderer| renderer.surface_format_name()));
                let _ = reply.send(ok(stats));
                return;
            }
            UiOp::Action { name } => self.ui_action(&name),
            UiOp::Key { key, modifiers, text, state } => {
                self.ui_key(&key, &modifiers, text.as_deref(), state.as_deref())
            }
            UiOp::Mouse { kind, x, y, button, dx, dy, modifiers, steps } => {
                self.ui_mouse(&kind, x, y, button.as_deref(), dx, dy, &modifiers, steps)
            }
            UiOp::Resize { width, height } => self.ui_resize(width, height),
            UiOp::Screenshot { path } => {
                let path = match validate_screenshot_path(&path) {
                    Ok(path) => path,
                    Err(message) => {
                        let _ = reply.send(error(message));
                        return;
                    }
                };
                self.ui_waiters.push(UiWaiter {
                    kind: UiWaiterKind::Screenshot(path),
                    reply,
                    deadline: Instant::now() + SCREENSHOT_TIMEOUT,
                });
                self.ui_arm_capture();
                return;
            }
            UiOp::Sync => {
                self.ui_waiters.push(UiWaiter {
                    kind: UiWaiterKind::Sync,
                    reply,
                    deadline: Instant::now() + SYNC_TIMEOUT,
                });
                self.ui_request_redraw();
                return;
            }
            UiOp::Quit => {
                self.quit_requested = true;
                ok(json!({}))
            }
        };
        self.ui_request_redraw();
        let _ = reply.send(response);
    }

    fn ui_request_redraw(&self) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }

    fn ui_arm_capture(&mut self) {
        let armed = self.renderer.as_mut().is_some_and(|renderer| renderer.request_capture());
        if armed {
            self.ui_request_redraw();
        }
    }

    pub(crate) fn finish_ui_waiters(&mut self) {
        if self.ui_waiters.is_empty() {
            return;
        }
        let frame = self.renderer.as_mut().and_then(|renderer| renderer.take_capture());
        let mut frame = frame;
        let mut rearm = false;
        let waiters = std::mem::take(&mut self.ui_waiters);
        for waiter in waiters {
            match &waiter.kind {
                UiWaiterKind::Sync => {
                    let _ = waiter.reply.send(ok(json!({ "redrawn": true })));
                }
                UiWaiterKind::Screenshot(path) => match frame.take() {
                    Some(captured) => {
                        let png = encode_png_rgb(captured.width, captured.height, &captured.rgba);
                        let response = match write_screenshot(path, &png) {
                            Ok(()) => ok(json!({
                                "path": path.display().to_string(),
                                "width": captured.width,
                                "height": captured.height,
                            })),
                            Err(err) => error(format!("could not write screenshot: {err}")),
                        };
                        let _ = waiter.reply.send(response);
                    }
                    None => {
                        rearm = true;
                        self.ui_waiters.push(waiter);
                    }
                },
            }
        }
        if rearm {
            self.ui_arm_capture();
        }
    }

    pub(crate) fn expire_ui_waiters(&mut self, now: Instant) {
        if self.ui_waiters.is_empty() {
            return;
        }
        let waiters = std::mem::take(&mut self.ui_waiters);
        for waiter in waiters {
            if waiter.deadline > now {
                self.ui_waiters.push(waiter);
                continue;
            }
            let response = match waiter.kind {
                UiWaiterKind::Sync => ok(json!({ "redrawn": false })),
                UiWaiterKind::Screenshot(_) => error("screenshot timed out: no frame was presented"),
            };
            let _ = waiter.reply.send(response);
        }
    }

    pub(crate) fn ui_action(&mut self, name: &str) -> Value {
        let Some(action) = key_action_from_name(name) else {
            return error(format!("unknown action: {name}"));
        };
        self.perform_key_action(action);
        ok(json!({ "action": name }))
    }

    fn modal_is_open(&self) -> bool {
        self.palette_open || self.another_modal_is_open()
    }

    fn mark_modals_dirty(&mut self) {
        self.palette_dirty = true;
        self.preferences_dirty = true;
        self.search_dirty = true;
        self.changes_dirty = true;
        self.agents_dirty = true;
        self.assistant_dirty = true;
        self.tab_rename_dirty = true;
        self.pending_close_dirty = true;
        self.mcp.dirty = true;
    }

    pub(crate) fn ui_key(
        &mut self,
        key: &str,
        modifier_names: &[String],
        text: Option<&str>,
        state: Option<&str>,
    ) -> Value {
        self.latency_probe.key_sent(Instant::now());
        let modifiers = parse_modifiers(modifier_names);
        let states: &[ElementState] = match state.map(str::to_ascii_lowercase).as_deref() {
            None | Some("tap") => &[ElementState::Pressed, ElementState::Released],
            Some("press") | Some("pressed") | Some("down") => &[ElementState::Pressed],
            Some("release") | Some("released") | Some("up") => &[ElementState::Released],
            Some(other) => return error(format!("unknown key state: {other}")),
        };
        let saved = self.modifiers;
        self.modifiers = modifiers;
        let mut result = ok(json!({}));
        for &state in states {
            let Some(input) = synthetic_key_input(key, text, modifiers, state) else {
                result = error(format!("unknown key: {key}"));
                break;
            };
            if self.modal_is_open() {
                if state == ElementState::Pressed {
                    if self.assistant_compose_key(&input.logical_key) {
                        self.mark_modals_dirty();
                        continue;
                    }
                    self.inject_modal_key(&input, modifiers);
                }
            } else if state == ElementState::Pressed {
                self.handle_key_input(input);
            } else {
                self.handle_key_release(&input);
            }
        }
        self.modifiers = saved;
        result
    }

    fn inject_modal_key(&mut self, input: &crate::key_input::KeyInput, modifiers: winit::keyboard::ModifiersState) {
        use winit::keyboard::{Key, NamedKey};
        let egui_modifiers = egui::Modifiers {
            alt: modifiers.alt_key(),
            ctrl: modifiers.control_key(),
            shift: modifiers.shift_key(),
            mac_cmd: false,
            command: modifiers.control_key(),
        };
        let mut events = Vec::new();
        let egui_key = match &input.logical_key {
            Key::Named(NamedKey::Enter) => Some(egui::Key::Enter),
            Key::Named(NamedKey::Escape) => Some(egui::Key::Escape),
            Key::Named(NamedKey::Tab) => Some(egui::Key::Tab),
            Key::Named(NamedKey::Backspace) => Some(egui::Key::Backspace),
            Key::Named(NamedKey::Delete) => Some(egui::Key::Delete),
            Key::Named(NamedKey::ArrowUp) => Some(egui::Key::ArrowUp),
            Key::Named(NamedKey::ArrowDown) => Some(egui::Key::ArrowDown),
            Key::Named(NamedKey::ArrowLeft) => Some(egui::Key::ArrowLeft),
            Key::Named(NamedKey::ArrowRight) => Some(egui::Key::ArrowRight),
            Key::Named(NamedKey::Home) => Some(egui::Key::Home),
            Key::Named(NamedKey::End) => Some(egui::Key::End),
            Key::Named(NamedKey::Space) => Some(egui::Key::Space),
            Key::Character(c) => egui::Key::from_name(&c.to_uppercase()),
            _ => None,
        };
        if let Some(key) = egui_key {
            for pressed in [true, false] {
                events.push(egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed,
                    repeat: false,
                    modifiers: egui_modifiers,
                });
            }
        }
        if !modifiers.control_key()
            && !modifiers.alt_key()
            && let Some(text) = input.text.as_ref()
            && text.chars().all(|c| !c.is_control())
            && !text.is_empty()
        {
            events.push(egui::Event::Text(text.to_string()));
        }
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.egui_inject_events(events);
        }
        self.mark_modals_dirty();
    }

    fn ui_cursor_to(&mut self, x: f64, y: f64) {
        self.handle_window_event(WindowEvent::CursorMoved {
            device_id: dummy_device_id(),
            position: PhysicalPosition::new(x, y),
        });
    }

    fn ui_button(&mut self, button: MouseButton, state: ElementState) {
        self.handle_window_event(WindowEvent::MouseInput { device_id: dummy_device_id(), state, button });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn ui_mouse(
        &mut self,
        kind: &str,
        x: Option<f64>,
        y: Option<f64>,
        button: Option<&str>,
        dx: Option<f64>,
        dy: Option<f64>,
        modifier_names: &[String],
        steps: Option<u32>,
    ) -> Value {
        let button = match parse_button(button) {
            Ok(button) => button,
            Err(message) => return error(message),
        };
        let (cur_x, cur_y) = self.mouse_pos;
        let (x, y) = (x.unwrap_or(cur_x), y.unwrap_or(cur_y));
        let (dx, dy) = (dx.filter(|value| value.is_finite()), dy.filter(|value| value.is_finite()));
        if !x.is_finite() || !y.is_finite() {
            return error("non-finite coordinates");
        }
        let saved = self.modifiers;
        self.modifiers = parse_modifiers(modifier_names);
        let result = match kind {
            "move" => {
                self.ui_cursor_to(x, y);
                ok(json!({}))
            }
            "down" => {
                self.ui_cursor_to(x, y);
                self.ui_button(button, ElementState::Pressed);
                ok(json!({}))
            }
            "up" => {
                self.ui_cursor_to(x, y);
                self.ui_button(button, ElementState::Released);
                ok(json!({}))
            }
            "click" | "double_click" => {
                self.ui_cursor_to(x, y);
                let repeats = if kind == "click" { 1 } else { 2 };
                for _ in 0..repeats {
                    self.ui_button(button, ElementState::Pressed);
                    self.ui_button(button, ElementState::Released);
                }
                ok(json!({}))
            }
            "wheel" => {
                self.ui_cursor_to(x, y);
                self.handle_window_event(WindowEvent::MouseWheel {
                    device_id: dummy_device_id(),
                    delta: MouseScrollDelta::LineDelta(dx.unwrap_or(0.0) as f32, dy.unwrap_or(0.0) as f32),
                    phase: TouchPhase::Moved,
                });
                ok(json!({}))
            }
            "drag" => {
                let steps = steps.unwrap_or(10).clamp(1, MAX_DRAG_STEPS);
                let (dx, dy) = (dx.unwrap_or(0.0), dy.unwrap_or(0.0));
                self.ui_cursor_to(x, y);
                self.ui_button(button, ElementState::Pressed);
                for step in 1..=steps {
                    let t = step as f64 / steps as f64;
                    self.ui_cursor_to(x + dx * t, y + dy * t);
                }
                self.ui_button(button, ElementState::Released);
                ok(json!({}))
            }
            other => error(format!("unknown mouse kind: {other}")),
        };
        self.modifiers = saved;
        result
    }

    pub(crate) fn ui_resize(&mut self, width: u32, height: u32) -> Value {
        if width == 0 || height == 0 {
            return error("width and height must be positive");
        }
        if width > MAX_UI_WINDOW_SIDE || height > MAX_UI_WINDOW_SIDE {
            return error("width and height must not exceed 16384");
        }
        let Some(window) = self.window else {
            return error("no window");
        };
        let applied = window.request_inner_size(PhysicalSize::new(width, height));
        let actual = window.inner_size();
        self.handle_resize(actual.width, actual.height);
        ok(json!({ "applied_immediately": applied.is_some(), "width": actual.width, "height": actual.height }))
    }

    pub(crate) fn ui_state(&mut self) -> Value {
        let (width, height) = self
            .window
            .as_ref()
            .map(|window| {
                let size = window.inner_size();
                (size.width, size.height)
            })
            .unwrap_or((0, 0));
        let title_height = self.pane_title_height();
        let window_rect =
            crate::window_rect_below_tab_bar(self.chrome_cell_size.1, width as f32, height as f32);
        let branch_enabled = self.config.features.pane_branch;
        let now = Instant::now();
        let mut tabs_json = Vec::new();
        for (index, tab) in self.tabs.iter().enumerate() {
            let rects = compute_rects(&tab.root, window_rect, tab.zoomed);
            let mut panes_json = Vec::new();
            for pane_id in &tab.panes {
                let Some(pane) = self.panes.get(pane_id) else {
                    continue;
                };
                let rect = rects.get(pane_id).copied();
                let cwd = pane.vt.cwd();
                let drawn_title = crate::pane_titles::pane_title_text(pane);
                let branch =
                    crate::pane_titles::pane_branch_text(&mut self.branch_cache, branch_enabled, cwd, now);
                let scrollbar_terminal = rect.map(|rect| {
                    let terminal = crate::pane_titles::terminal_rect_below_title(rect, title_height);
                    monkeyshell_ui::scrollbar::Rect::new(terminal.x, terminal.y, terminal.width, terminal.height)
                });
                let content = rect.map(|rect| {
                    crate::layout::inset_rect(
                        crate::pane_titles::terminal_rect_below_title(rect, title_height),
                        monkeyshell_renderer::CONTENT_PADDING_PX,
                    )
                });
                panes_json.push(json!({
                    "id": pane_id.raw(),
                    "rect": rect.map(|r| json!({ "x": r.x, "y": r.y, "width": r.width, "height": r.height })),
                    "content_rect": content.map(|r| json!({ "x": r.x, "y": r.y, "width": r.width, "height": r.height })),
                    "visible": rect.is_some(),
                    "rows": pane.rows,
                    "cols": pane.cols,
                    "cell_width": pane.cell_size.0,
                    "cell_height": pane.cell_size.1,
                    "focused": *pane_id == tab.focused,
                    "zoomed": tab.zoomed == Some(*pane_id),
                    "title": drawn_title,
                    "custom_title": pane.custom_title,
                    "agent_status": crate::agent_status_label(pane.agent_status()),
                    "agent": pane.agent().map(|agent| agent.id.as_str()),
                    "agent_status_source": pane.agent_status_source().map(|source| source.label()),
                    "branch": branch,
                    "cwd": cwd,
                    "held": pane.is_held(),
                    "exit_code": pane.exit_code,
                    "broadcast_group_member": pane.broadcast_group_member,
                    "alt_screen": pane.vt.alt_screen_active(),
                    "mouse_reporting": pane.vt.mouse_reporting_active(),
                    "has_selection": pane.vt.has_selection(),
                    "prompt_marks": pane.vt.has_prompt_marks(),
                    "editing_line": pane.vt.editing_line(),
                    "scrollbar": scrollbar_terminal
                        .map_or(Value::Null, |terminal| self.scrollbar_json(*pane_id, terminal, now)),
                }));
            }
            tabs_json.push(json!({
                "index": index,
                "name": tab.name,
                "custom_name": tab.custom_name,
                "active": index == self.active_tab,
                "rect": self.tab_rect_px(index, width as f32).map(|r| json!({ "x": r.x, "y": r.y, "width": r.width, "height": r.height })),
                "focused_pane_id": tab.focused.raw(),
                "zoomed_pane_id": tab.zoomed.map(|id| id.raw()),
                "panes": panes_json,
            }));
        }
        let close_confirm = self.pending_close.map(|request| match request {
            CloseRequest::Tab(index) => json!({ "kind": "tab", "index": index }),
            CloseRequest::Pane(id) => json!({ "kind": "pane", "pane_id": id.raw() }),
            CloseRequest::OtherTabs(keep) => json!({ "kind": "other_tabs", "keep": keep }),
            CloseRequest::Window => json!({ "kind": "window" }),
        });
        let context_menu = self.context_menu.as_ref().map(|menu| {
            json!({
                "x": menu.x,
                "y": menu.y,
                "item_width": menu.item_width,
                "item_height": menu.item_height,
                "hovered": menu.hovered,
                "target_tab": menu.target_tab,
                "link": menu.link,
                "entries": menu.actions.iter().map(|action| menu.label_of(*action)).collect::<Vec<_>>(),
            })
        });
        let broadcast = match self.broadcast_mode {
            BroadcastMode::Off => "off",
            BroadcastMode::All => "all",
            BroadcastMode::Group => "group",
        };
        json!({
            "window": {
                "width": width,
                "height": height,
                "scale_factor": self.scale_factor,
                "focused": self.window_focused,
                "tab_bar_height": crate::tab_bar::tab_bar_height(self.chrome_cell_size.1),
                "toolbar": self.tab_bar_for(width as f32).toolbar.iter().map(|button| json!({
                    "action": format!("{:?}", button.action),
                    "x": button.x,
                    "width": button.width,
                })).collect::<Vec<_>>(),
                "pane_title_height": title_height,
                "chrome_cell": [self.chrome_cell_size.0, self.chrome_cell_size.1],
                "title": self.window_title,
                "has_renderer": self.renderer.is_some(),
                "fullscreen": self.window.as_ref().is_some_and(|window| window.fullscreen().is_some()),
                "maximized": self.window.as_ref().is_some_and(|window| window.is_maximized()),
                "decorated": self.window.as_ref().is_none_or(|window| window.is_decorated()),
                "ime": { "enabled": self.config.terminal.ime, "allowed": self.ime_allowed_applied, "preedit": self.ime.preedit().map(|p| p.text.clone()) },
                "focus_mode": format!("{:?}", self.config.terminal.focus).to_lowercase(),
            },
            "active_tab": self.active_tab,
            "tabs": tabs_json,
            "overlays": {
                "palette": self.palette_open,
                "search": self.search_open,
                "preferences": self.preferences_open,
                "changes": self.changes_open,
                "agents": self.agents_open,
                "claude": self.assistant_open,
                "assistant": self.assistant_open,
                "rename": self.tab_rename_open,
                "close_confirm": close_confirm,
                "mcp_prompt": self.mcp_prompt_state_json(),
                "context_menu": context_menu,
            },
            "drag": {
                "divider_drag": self.divider_drag.is_some(),
                "title_drag": self.title_drag.map(|id| id.raw()),
                "tab_drag": self.dragging_tab,
            },
            "broadcast": broadcast,
            "completion": self.completion_state_json(),
            "toasts": self.toasts.queue.toasts().iter().enumerate().map(|(index, toast)| json!({
                "title": toast.title,
                "body": toast.body,
                "actions": toast.actions.iter().map(|(label, tag)| json!({ "label": label, "tag": tag })).collect::<Vec<_>>(),
                "rect": self.toasts.rects.get(index),
            })).collect::<Vec<_>>(),
            "session": {
                "restore": self.config.session.restore.as_str(),
                "owner": self.session_owner,
                "pending_restore": self.pending_restore.as_ref().map(|session| {
                    let (tabs, panes) = session.counts();
                    json!({ "tabs": tabs, "panes": panes })
                }),
                "path": self.session_path.as_ref().map(|path| path.display().to_string()),
            },
            "mouse_pos": [self.mouse_pos.0, self.mouse_pos.1],
            "quit_requested": self.quit_requested,
            "process": {
                "pid": std::process::id(),
                "threads": proc_status_kib("Threads"),
                "rss_kib": proc_status_kib("VmRSS"),
                "open_fds": open_fd_count(),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[cfg(unix)]
    fn test_app(enabled: bool) -> crate::test_support::TestApp {
        let mut app = crate::test_support::test_app("ui-control");
        app.ui_control_enabled = enabled;
        app
    }

    fn call(app: &mut App, op: UiOp) -> Value {
        let (tx, rx) = mpsc::channel();
        app.handle_ui_request(op, tx);
        rx.try_recv().expect("synchronous reply")
    }

    #[cfg(unix)]
    #[test]
    fn ui_ops_are_refused_with_a_clear_error_unless_enabled() {
        let mut app = test_app(false);
        let response = call(&mut app, UiOp::Action { name: "new_tab".to_string() });
        assert_eq!(response["ok"], false);
        assert!(response["error"].as_str().unwrap().contains(UI_CONTROL_ENV));
        assert_eq!(app.tabs.len(), 1);
    }

    #[test]
    fn crc32_and_adler32_match_the_reference_vectors() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"IEND"), 0xAE42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn png_encoding_has_the_signature_dimensions_and_end_chunk() {
        let rgba = vec![255u8; 3 * 2 * 4];
        let png = encode_png_rgb(3, 2, &rgba);
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&png[16..20], &3u32.to_be_bytes());
        assert_eq!(&png[20..24], &2u32.to_be_bytes());
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }

    #[test]
    fn png_encoding_survives_a_short_pixel_buffer() {
        let png = encode_png_rgb(4, 4, &[1, 2, 3, 4]);
        assert!(png.len() > 40);
    }

    #[cfg(unix)]
    #[test]
    fn state_reports_tabs_panes_overlays_and_process_data() {
        let mut app = test_app(true);
        let response = call(&mut app, UiOp::State);
        assert_eq!(response["ok"], true);
        let state = &response["result"];
        assert_eq!(state["tabs"].as_array().unwrap().len(), 1);
        assert_eq!(state["tabs"][0]["panes"].as_array().unwrap().len(), 1);
        assert_eq!(state["tabs"][0]["panes"][0]["focused"], true);
        assert_eq!(state["overlays"]["palette"], false);
        assert_eq!(state["drag"]["divider_drag"], false);
        assert_eq!(state["broadcast"], "off");
        assert_eq!(state["process"]["pid"], std::process::id());
        assert!(state["process"]["rss_kib"].as_u64().unwrap() > 0);
    }

    #[cfg(unix)]
    #[test]
    fn unknown_actions_are_rejected_and_known_ones_run_the_keyboard_path() {
        let mut app = test_app(true);
        assert_eq!(call(&mut app, UiOp::Action { name: "nope".to_string() })["ok"], false);
        assert_eq!(call(&mut app, UiOp::Action { name: "new_tab".to_string() })["ok"], true);
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(call(&mut app, UiOp::Action { name: "open_palette".to_string() })["ok"], true);
        assert!(app.palette_open);
        let state = call(&mut app, UiOp::State);
        assert_eq!(state["result"]["overlays"]["palette"], true);
    }

    #[test]
    fn every_key_action_is_addressable_by_its_config_key() {
        for action in KeyAction::ALL {
            assert_eq!(key_action_from_name(action.config_key()), Some(action));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_synthetic_key_goes_through_the_real_handler_and_unknown_keys_are_errors() {
        let mut app = test_app(true);
        let bad = app.ui_key("nonsense", &[], None, None);
        assert_eq!(bad["ok"], false);
        let good = app.ui_key("a", &[], None, None);
        assert_eq!(good["ok"], true);
        let bad_state = app.ui_key("a", &[], None, Some("sideways"));
        assert_eq!(bad_state["ok"], false);
    }

    #[cfg(unix)]
    #[test]
    fn a_synthetic_key_combo_triggers_the_bound_action() {
        let mut app = test_app(true);
        let combo = app.config.keybindings.get(KeyAction::NewTab).clone();
        let mut modifiers = Vec::new();
        if combo.ctrl {
            modifiers.push("ctrl".to_string());
        }
        if combo.shift {
            modifiers.push("shift".to_string());
        }
        let key = combo.key.clone();
        let response = app.ui_key(&key, &modifiers, None, Some("press"));
        assert_eq!(response["ok"], true);
        assert_eq!(app.tabs.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn mouse_ops_validate_their_input_and_track_the_pointer() {
        let mut app = test_app(true);
        assert_eq!(app.ui_mouse("teleport", Some(1.0), Some(1.0), None, None, None, &[], None)["ok"], false);
        assert_eq!(app.ui_mouse("move", Some(f64::NAN), Some(1.0), None, None, None, &[], None)["ok"], false);
        assert_eq!(app.ui_mouse("move", Some(40.0), Some(50.0), Some("sideways"), None, None, &[], None)["ok"], false);
        let moved = app.ui_mouse("move", Some(40.0), Some(50.0), None, None, None, &[], None);
        assert_eq!(moved["ok"], true);
        assert_eq!(app.mouse_pos, (40.0, 50.0));
    }

    #[cfg(unix)]
    #[test]
    fn a_drag_always_ends_with_the_button_released_and_no_stuck_drag_state() {
        let mut app = test_app(true);
        let response = app.ui_mouse("drag", Some(100.0), Some(100.0), None, Some(80.0), Some(60.0), &[], Some(5));
        assert_eq!(response["ok"], true);
        assert!(app.divider_drag.is_none());
        assert!(app.title_drag.is_none());
        assert_eq!(app.mouse_pos, (180.0, 160.0));
    }

    #[cfg(unix)]
    #[test]
    fn modifiers_set_for_one_synthetic_event_do_not_leak() {
        let mut app = test_app(true);
        app.ui_mouse("click", Some(10.0), Some(10.0), None, None, None, &["ctrl".to_string()], None);
        assert!(app.modifiers.is_empty());
        app.ui_key("a", &["shift".to_string()], None, None);
        assert!(app.modifiers.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn quit_marks_the_app_for_exit() {
        let mut app = test_app(true);
        assert_eq!(call(&mut app, UiOp::Quit)["ok"], true);
        assert!(app.quit_requested);
    }

    #[cfg(unix)]
    #[test]
    fn resize_without_a_window_is_an_error_and_zero_sizes_are_rejected() {
        let mut app = test_app(true);
        assert_eq!(app.ui_resize(0, 10)["ok"], false);
        assert_eq!(app.ui_resize(800, 600)["ok"], false);
    }

    #[cfg(unix)]
    #[test]
    fn sync_and_screenshot_replies_wait_for_a_redraw_or_expire() {
        let mut app = test_app(true);
        let (tx, rx) = mpsc::channel();
        app.handle_ui_request(UiOp::Sync, tx);
        assert!(rx.try_recv().is_err());
        app.finish_ui_waiters();
        assert_eq!(rx.try_recv().unwrap()["result"]["redrawn"], true);

        let (tx, rx) = mpsc::channel();
        app.handle_ui_request(UiOp::Screenshot { path: "/nonexistent/x.png".to_string() }, tx);
        assert!(rx.try_recv().is_err());
        app.expire_ui_waiters(Instant::now() + Duration::from_secs(60));
        assert_eq!(rx.try_recv().unwrap()["ok"], false);
    }

    #[cfg(unix)]
    #[test]
    fn screenshot_paths_must_be_absolute_png_files_without_parent_components() {
        assert!(validate_screenshot_path("/tmp/shots/a.png").is_ok());
        assert!(validate_screenshot_path("/tmp/shots/A.PNG").is_ok());
        assert!(validate_screenshot_path("a.png").is_err());
        assert!(validate_screenshot_path("/tmp/../etc/a.png").is_err());
        assert!(validate_screenshot_path("/home/user/.bashrc").is_err());
        assert!(validate_screenshot_path("/tmp/shots/").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn screenshots_never_follow_a_symlink_at_the_target() {
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("monkeyshell-shot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let victim = dir.join("victim.txt");
        std::fs::write(&victim, "keep").unwrap();
        let link = dir.join("link.png");
        std::os::unix::fs::symlink(&victim, &link).unwrap();
        assert!(write_screenshot(&link, b"png").is_err());
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        let plain = dir.join("plain.png");
        write_screenshot(&plain, b"png").unwrap();
        assert_eq!(std::fs::read(&plain).unwrap(), b"png");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_screenshot_with_a_bad_path_is_refused_immediately() {
        let mut app = test_app(true);
        let response = call(&mut app, UiOp::Screenshot { path: "../x.txt".to_string() });
        assert_eq!(response["ok"], false);
        assert!(app.ui_waiters.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn oversized_resizes_are_refused() {
        let mut app = test_app(true);
        let response = call(&mut app, UiOp::Resize { width: 100_000, height: 600 });
        assert_eq!(response["ok"], false);
    }

    #[test]
    #[ignore = "needs a real window and GPU; covered by tools/soak.py via tools/msui.py"]
    fn screenshot_of_a_real_frame_is_written_as_png() {}
}
