use super::*;
use monkeyshell_ui::toast::ToastKind;
use monkeyshell_ui::{tr, tr_args};

const AUTOSCROLL_LINES_PER_SEC: f64 = 20.0;

pub(crate) const CLAUDE_NOT_FOUND_MESSAGE: &str =
    "Claude CLI not found. Install Claude Code, or turn off Ask Claude in Preferences.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ClaudeStatus {
    Running,
    Done,
    Failed(String),
}

pub(crate) const CLAUDE_NOTHING_TO_EXPLAIN: &str = "Nothing to explain yet: run a command first.";

pub(crate) struct ClaudeCompose {
    pub(crate) question: String,
    pub(crate) text: String,
    pub(crate) exit_code: Option<i32>,
    pub(crate) request_focus: bool,
    pub(crate) include_last: bool,
}

impl ClaudeCompose {
    pub(crate) fn block_included(&self) -> bool {
        self.include_last && !self.text.trim().is_empty()
    }

    pub(crate) fn can_send(&self) -> bool {
        self.block_included() || monkeyshell_panel::sanitize_question(&self.question).is_some()
    }
}

pub(crate) fn claude_preview(text: &str, exit_code: Option<i32>, question: &str, include_last: bool) -> String {
    let included = include_last && !text.trim().is_empty();
    let has_question = monkeyshell_panel::sanitize_question(question).is_some();
    if included || !has_question {
        format!(
            "{}\n\n{}",
            monkeyshell_panel::block_body(text),
            monkeyshell_panel::exit_status_sentence(exit_code)
        )
    } else {
        tr("ask.nothing_sent").to_string()
    }
}

pub(crate) fn claude_context_for(pane: &Pane) -> Option<(String, Option<i32>)> {
    if let Some(selection) = pane.vt.selected_text().filter(|text| !text.trim().is_empty()) {
        return Some((selection, None));
    }
    if let Some(block) = pane.vt.blocks().iter().rev().find(|block| block.end_line.is_some()) {
        if !pane.vt.block_has_command_or_output(block.start_line) {
            return None;
        }
        return pane
            .vt
            .block_text(block.start_line)
            .filter(|text| !text.trim().is_empty())
            .map(|text| (text, block.exit_code));
    }
    let recent = pane.vt.recent_text(Some(60));
    (!recent.trim().is_empty()).then_some((recent, None))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CloseRequest {
    Tab(usize),
    Pane(PaneId),
    OtherTabs(usize),
    Window,
}

pub(crate) fn broadcast_title_suffix(mode: BroadcastMode) -> &'static str {
    match mode {
        BroadcastMode::Off => "",
        BroadcastMode::All => tr("broadcast.suffix_all"),
        BroadcastMode::Group => tr("broadcast.suffix_group"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum BroadcastMode {
    #[default]
    Off,
    All,
    Group,
}

impl BroadcastMode {
    pub(crate) fn next(self) -> BroadcastMode {
        match self {
            BroadcastMode::Off => BroadcastMode::All,
            BroadcastMode::All => BroadcastMode::Group,
            BroadcastMode::Group => BroadcastMode::Off,
        }
    }
}

pub(crate) struct App {
    pub(crate) config: Config,
    pub(crate) config_path: PathBuf,
    pub(crate) profiles_dir: PathBuf,
    pub(crate) profile_new_name: String,
    pub(crate) profile_rename_target: Option<String>,
    pub(crate) profile_rename_name: String,
    pub(crate) window: Option<&'static Window>,
    pub(crate) renderer: Option<Renderer<'static>>,
    pub(crate) tabs: Vec<Tab>,
    pub(crate) active_tab: usize,
    pub(crate) dragging_tab: Option<usize>,
    pub(crate) divider_drag: Option<pane_arrange::DividerDrag>,
    pub(crate) title_drag: Option<PaneId>,
    pub(crate) layout_signature: Option<layout_sync::LayoutSignature>,
    pub(crate) divider_hover: Option<layout::Orientation>,
    pub(crate) last_tab_bar_click: Option<(Instant, f64, f64, u8)>,
    pub(crate) tab_rename_open: bool,
    pub(crate) tab_rename_index: Option<usize>,
    pub(crate) tab_rename_pane: Option<PaneId>,
    pub(crate) last_title_click: Option<(PaneId, std::time::Instant)>,
    pub(crate) tab_rename_text: String,
    pub(crate) tab_rename_request_focus: bool,
    pub(crate) tab_rename_dirty: bool,
    pub(crate) panes: HashMap<PaneId, Pane>,
    pub(crate) next_pane_id: u64,
    pub(crate) next_tab_number: u64,
    pub(crate) broadcast_mode: BroadcastMode,
    pub(crate) cell_size: (f32, f32),
    pub(crate) chrome_cell_size: (f32, f32),
    pub(crate) chrome_font_size: f32,
    pub(crate) window_focused: bool,
    pub(crate) toasts: crate::ui_panels::ToastState,
    pub(crate) bell_limiter: crate::bell::BellLimiter,
    pub(crate) resize_dirty: bool,
    pub(crate) scroll_dirty: bool,
    pub(crate) selection_dirty: bool,
    pub(crate) layout_dirty: bool,
    pub(crate) modifiers: ModifiersState,
    pub(crate) scale_factor: f64,
    pub(crate) mouse_pos: (f64, f64),
    pub(crate) hovered_url: Option<(PaneId, u16, u16, u16)>,
    pub(crate) context_menu: Option<ContextMenu>,
    pub(crate) context_menu_dirty: bool,
    pub(crate) tab_hover: monkeyshell_renderer::TabHover,
    pub(crate) title_hover: Option<crate::pane_titles::TitleHit>,
    pub(crate) preferences_open: bool,
    pub(crate) preferences_dirty: bool,
    pub(crate) preferences_section: PreferencesSection,
    pub(crate) search_open: bool,
    pub(crate) search_dirty: bool,
    pub(crate) search_query: String,
    pub(crate) search_request_focus: bool,
    pub(crate) palette_open: bool,
    pub(crate) palette_dirty: bool,
    pub(crate) palette_query: String,
    pub(crate) palette_selected: usize,
    pub(crate) palette_request_focus: bool,
    pub(crate) palette_entries: Vec<PaletteEntry>,
    pub(crate) palette_pending_action: Option<KeyAction>,
    pub(crate) keybinding_capture: Option<KeyAction>,
    pub(crate) keybinding_last_swap: Option<(KeyAction, KeyAction)>,
    pub(crate) layout_name_input: String,
    pub(crate) agent_branch_input: String,
    pub(crate) agent_task_input: String,
    pub(crate) agent_worktree_error: Option<String>,
    pub(crate) about_icon_texture: Option<egui::TextureHandle>,
    pub(crate) clipboard: Option<arboard::Clipboard>,
    pub(crate) window_title: String,
    pub(crate) control_socket: Option<ControlSocketServer>,
    pub(crate) control_subscriptions: Vec<ControlSubscription>,
    pub(crate) activity_log: VecDeque<ActivityLogEntry>,
    pub(crate) config_notice: Option<monkeyshell_config::LoadIssue>,
    pub(crate) touch_tracker: TouchTracker,
    pub(crate) touch_pressed: bool,
    pub(crate) touch_scrolling: bool,
    pub(crate) claude_run: Option<monkeyshell_panel::ClaudeRun>,
    pub(crate) claude_text: String,
    pub(crate) claude_status: Option<ClaudeStatus>,
    pub(crate) claude_open: bool,
    pub(crate) claude_compose: Option<ClaudeCompose>,
    pub(crate) branch_cache: crate::branch_cache::BranchCache,
    pub(crate) agents_open: bool,
    pub(crate) agents_dirty: bool,
    pub(crate) agents_selected: Option<PaneId>,
    pub(crate) agents_last_refresh: Option<Instant>,
    pub(crate) changes_open: bool,
    pub(crate) changes_dirty: bool,
    pub(crate) changes: crate::git_changes::ChangesState,
    pub(crate) claude_dirty: bool,
    pub(crate) claude_title: String,
    pub(crate) claude_model: Option<String>,
    pub(crate) claude_usage: Option<monkeyshell_panel::ClaudeUsage>,
    pub(crate) claude_started: Option<Instant>,
    pub(crate) claude_finished_ms: Option<u64>,
    pub(crate) plugin_store: monkeyshell_plugin::Store,
    pub(crate) plugin_pending: Option<monkeyshell_plugin::Manifest>,
    pub(crate) plugin_message: Option<String>,
    pub(crate) plugin_target: Option<(monkeyshell_plugin::Output, PaneId)>,
    pub(crate) plugin_import_path: String,
    pub(crate) plugin_export_path: String,
    pub(crate) claude_binary: String,
    pub(crate) pending_close: Option<CloseRequest>,
    pub(crate) pending_close_dirty: bool,
pub(crate) close_dont_ask_again: bool,
    pub(crate) quit_requested: bool,
    pub(crate) touch_pinch_accumulator: f64,
    pub(crate) touch_device_id: Option<winit::event::DeviceId>,
    pub(crate) cursor_blink: crate::appearance::CursorBlink,
    pub(crate) palette_preset_selected: usize,
    pub(crate) ui_control_enabled: bool,
    pub(crate) ui_waiters: Vec<crate::ui_control::UiWaiter>,
}

type TitleRenderData = (PixelRect, String, Option<String>, bool, bool, Option<AgentStatus>, PaneId);

impl App {
    pub(crate) fn new(config: Config, config_path: PathBuf) -> App {
        let profiles_dir = monkeyshell_config::profiles_dir(&config_path);
        let cell_size = Renderer::measure_cell_size(&config.font_family, config.font_size);
        let chrome_font_size = config.font_size;
        let control_socket_enabled = config.features.control_socket;
        let plugin_store = monkeyshell_plugin::Store::new(plugins_dir_for(&config_path));

        // Default starting grid before we have a real window size; the
        // first Resized event (always delivered before first draw on
        // winit/Wayland) corrects this to the window's actual size.
        let (rows, cols) = (24u16, 80u16);
        let pane_id = PaneId::new(0);
        let pane = Pane::spawn(rows, cols, &config).expect("failed to spawn shell in pty");
        let mut panes = HashMap::new();
        panes.insert(pane_id, pane);
        let tab = Tab::single_pane("1", pane_id);

        App {
            config,
            config_path,
            profiles_dir,
            profile_new_name: String::new(),
            profile_rename_target: None,
            profile_rename_name: String::new(),
            window: None,
            renderer: None,
            tabs: vec![tab],
            active_tab: 0,
            dragging_tab: None,
            divider_drag: None,
            title_drag: None,
            layout_signature: None,
            divider_hover: None,
            last_tab_bar_click: None,
            tab_rename_open: false,
            tab_rename_index: None,
            tab_rename_pane: None,
            last_title_click: None,
            tab_rename_text: String::new(),
            tab_rename_request_focus: false,
            tab_rename_dirty: false,
            panes,
            next_pane_id: 0,
            next_tab_number: 1,
            broadcast_mode: BroadcastMode::Off,
            cell_size,
            chrome_cell_size: cell_size,
            chrome_font_size,
            window_focused: true,
            toasts: crate::ui_panels::ToastState::new(),
            bell_limiter: crate::bell::BellLimiter::default(),
            resize_dirty: false,
            scroll_dirty: false,
            selection_dirty: false,
            layout_dirty: false,
            modifiers: ModifiersState::empty(),
            scale_factor: 1.0,
            mouse_pos: (0.0, 0.0),
            hovered_url: None,
            context_menu: None,
            context_menu_dirty: false,
            tab_hover: monkeyshell_renderer::TabHover::None,
            title_hover: None,
            preferences_open: false,
            preferences_dirty: false,
            preferences_section: PreferencesSection::default(),
            search_open: false,
            search_dirty: false,
            search_query: String::new(),
            search_request_focus: false,
            palette_open: false,
            palette_dirty: false,
            palette_query: String::new(),
            palette_selected: 0,
            palette_request_focus: false,
            palette_entries: Vec::new(),
            palette_pending_action: None,
            keybinding_capture: None,
            keybinding_last_swap: None,
            layout_name_input: String::new(),
            agent_branch_input: String::new(),
            agent_task_input: String::new(),
            agent_worktree_error: None,
            about_icon_texture: None,
            clipboard: None,
            window_title: DEFAULT_WINDOW_TITLE.to_string(),
            control_socket: control_socket_enabled.then(ControlSocketServer::spawn).and_then(|result| {
                result
                    .inspect_err(|err| eprintln!("monkeyshell: control socket disabled: {err}"))
                    .ok()
            }),
            control_subscriptions: Vec::new(),
            activity_log: VecDeque::new(),
            config_notice: None,
            touch_tracker: TouchTracker::default(),
            touch_pressed: false,
            touch_scrolling: false,
            claude_run: None,
            claude_text: String::new(),
            claude_status: None,
            claude_open: false,
            claude_compose: None,
            branch_cache: crate::branch_cache::BranchCache::default(),
            agents_open: false,
            agents_dirty: false,
            agents_selected: None,
            agents_last_refresh: None,
            changes_open: false,
            changes_dirty: false,
            changes: crate::git_changes::ChangesState::default(),
            claude_dirty: false,
            claude_title: "Claude".to_string(),
            claude_model: None,
            claude_usage: None,
            claude_started: None,
            claude_finished_ms: None,
            plugin_store,
            plugin_pending: None,
            plugin_message: None,
            plugin_target: None,
            plugin_import_path: String::new(),
            plugin_export_path: String::new(),
            claude_binary: std::env::var("MONKEYSHELL_CLAUDE_BIN").unwrap_or_else(|_| "claude".to_string()),
            pending_close: None,
            pending_close_dirty: false,
close_dont_ask_again: false,
            quit_requested: false,
            touch_pinch_accumulator: 0.0,
            touch_device_id: None,
            cursor_blink: crate::appearance::CursorBlink::new(Instant::now()),
            palette_preset_selected: 0,
            ui_control_enabled: crate::ui_control::ui_control_enabled_from_env(),
            ui_waiters: Vec::new(),
        }
    }

    pub(crate) fn toolbar_actions(&self) -> Vec<crate::tab_bar::ToolbarAction> {
        use crate::tab_bar::ToolbarAction;
        if !self.config.ui.show_toolbar_icons {
            return Vec::new();
        }
        let mut actions = vec![ToolbarAction::Agents, ToolbarAction::Changes];
        if self.config.claude.enabled {
            actions.push(ToolbarAction::AskClaude);
        }
        actions.push(ToolbarAction::Preferences);
        actions
    }

    pub(crate) fn tab_bar_for(&self, width: f32) -> crate::tab_bar::TabBar {
        build_tab_bar_with_status(
            &self.tabs,
            &self.panes,
            width,
            self.chrome_cell_size.0,
            self.chrome_cell_size.1,
            self.config.features.agent_status_indicator,
            &self.toolbar_actions(),
        )
    }

    pub(crate) fn run_toolbar_action(&mut self, action: crate::tab_bar::ToolbarAction) {
        use crate::tab_bar::ToolbarAction;
        let key = match action {
            ToolbarAction::Agents => KeyAction::ShowAgents,
            ToolbarAction::Changes => KeyAction::ShowChanges,
            ToolbarAction::AskClaude => KeyAction::AskClaude,
            ToolbarAction::Preferences => KeyAction::OpenPreferences,
        };
        self.perform_key_action_without_loop(key);
    }

    pub(crate) fn agents_needing_attention(&self) -> u32 {
        self.panes.values().filter(|pane| pane.agent_status() == AgentStatus::Blocked).count() as u32
    }

    pub(crate) fn update_chrome_hover(&mut self, x: f64, y: f64) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let size = window.inner_size();
        let hover = if self.context_menu.is_some() || self.palette_open || self.another_modal_is_open() {
            monkeyshell_renderer::TabHover::None
        } else {
            crate::tab_bar::tab_bar_hover(&self.tab_bar_for(size.width as f32), x, y)
        };
        let title_hover = if self.context_menu.is_some() || hover != monkeyshell_renderer::TabHover::None {
            None
        } else {
            self.pane_title_hit_with_size(x, y, size.width as f32, size.height as f32)
        };
        if hover != self.tab_hover || title_hover != self.title_hover {
            self.tab_hover = hover;
            self.title_hover = title_hover;
            self.context_menu_dirty = true;
        }
    }

    pub(crate) fn handle_context_menu_click(&mut self, x: f64, y: f64) {
        let Some(menu) = self.context_menu.take() else {
            return;
        };
        self.context_menu_dirty = true;
        let Some(action) = resolve_context_menu_action(&menu, x, y) else {
            return;
        };
        match action {
            MenuAction::SplitHorizontal => {
                self.split_focused(layout::Orientation::Horizontal);
                return;
            }
            MenuAction::SplitVertical => {
                self.split_focused(layout::Orientation::Vertical);
                return;
            }
            MenuAction::ClosePane => {
                self.request_close_focused_pane();
                return;
            }
            MenuAction::NewTab => {
                self.new_tab();
                return;
            }
            MenuAction::NewAgentWorktree => {
                self.open_agent_worktrees();
                return;
            }
            MenuAction::AskClaude => {
                self.ask_claude();
                return;
            }
            MenuAction::Preferences => {
                self.open_preferences();
                return;
            }
            MenuAction::ToggleBroadcastGroupMember => {
                if let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) {
                    self.toggle_broadcast_group_member(pane_id);
                }
                return;
            }
            MenuAction::OpenLink => {
                if let Some(link) = menu.link.as_deref() {
                    open_url_in_browser(link);
                }
                return;
            }
            MenuAction::CopyLink => {
                if let Some(link) = menu.link.as_deref() {
                    copy_to_clipboard(&mut self.clipboard, link);
                }
                return;
            }
            MenuAction::PluginAction(index) => {
                if let Some(entry) = menu.plugin_entries.get(index).cloned() {
                    self.run_plugin_action(&entry.plugin_id, &entry.action_id);
                }
                return;
            }
            MenuAction::RenameTab => {
                if let Some(index) = menu.target_tab {
                    self.open_tab_rename(index);
                }
                return;
            }
            MenuAction::CloseOtherTabs => {
                if let Some(index) = menu.target_tab {
                    self.request_close_other_tabs(index);
                }
                return;
            }
            MenuAction::DuplicateTab => {
                if let Some(index) = menu.target_tab {
                    self.duplicate_tab(index);
                }
                return;
            }
            MenuAction::CloseTab => {
                if let Some(index) = menu.target_tab {
                    self.request_close_tab(index);
                }
                return;
            }
            MenuAction::Copy | MenuAction::Paste | MenuAction::SelectAll | MenuAction::ClearScrollback => {}
        }
        let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return;
        };
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return;
        };
        match action {
            MenuAction::Copy => {
                if let Some(text) = pane.vt.selected_text().filter(|t| !t.is_empty()) {
                    copy_to_clipboard(&mut self.clipboard, &text);
                }
            }
            MenuAction::Paste => {
                if let Some(text) = read_clipboard(&mut self.clipboard) {
                    if pane.vt.has_selection() {
                        pane.vt.clear_selection();
                        self.selection_dirty = true;
                    }
                    if pane.vt.is_scrolled_back() {
                        pane.vt.scroll(Scroll::Bottom);
                        self.scroll_dirty = true;
                    }
                    let payload = paste_payload(pane.vt.bracketed_paste_active(), &text);
                    pane.queue_write(&payload);
                }
            }
            MenuAction::SelectAll => {
                pane.vt.select_all();
                self.selection_dirty = true;
            }
            MenuAction::ClearScrollback => {
                pane.vt.clear_scrollback();
                self.scroll_dirty = true;
            }
            MenuAction::SplitHorizontal
            | MenuAction::SplitVertical
            | MenuAction::ClosePane
            | MenuAction::NewTab
            | MenuAction::NewAgentWorktree
            | MenuAction::AskClaude
            | MenuAction::Preferences
            | MenuAction::ToggleBroadcastGroupMember
            | MenuAction::RenameTab
            | MenuAction::DuplicateTab
            | MenuAction::CloseOtherTabs
            | MenuAction::OpenLink
            | MenuAction::CopyLink
            | MenuAction::PluginAction(_)
            | MenuAction::CloseTab => unreachable!(),
        }
    }

    pub(crate) fn open_preferences(&mut self) {
        self.context_menu = None;
        self.context_menu_dirty = true;
        self.preferences_open = true;
        self.preferences_dirty = true;
    }

    pub(crate) fn close_preferences(&mut self) {
        self.preferences_open = false;
        self.preferences_dirty = true;
        self.keybinding_capture = None;
        self.keybinding_last_swap = None;
        let _ = self.config.save(&self.config_path);
    }

    pub(crate) fn open_tab_context_menu_at_with_size(
        &mut self,
        x: f64,
        y: f64,
        window_width: f32,
        window_height: f32,
    ) -> bool {
        let bar = self.tab_bar_for(window_width);
        let Some(index) = tab_bar_tab_hit_test(&bar, x, y) else {
            return false;
        };
        let tab_left = crate::tab_bar::tab_rect(&bar, index).map_or(x as f32, |rect| rect.x);
        self.context_menu = Some(build_tab_context_menu(
            tab_left as f64,
            (bar.height + 4.0) as f64,
            index,
            self.chrome_cell_size.0,
            self.chrome_cell_size.1,
            window_width,
            window_height,
        ));
        self.context_menu_dirty = true;
        true
    }

    pub(crate) fn open_tab_context_menu_at(&mut self, x: f64, y: f64) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let size = window.inner_size();
        self.open_tab_context_menu_at_with_size(x, y, size.width as f32, size.height as f32);
    }

    pub(crate) fn apply_pinch(&mut self, pinch_px: f64, midpoint: (f64, f64)) -> bool {
        self.touch_pinch_accumulator += pinch_px;
        let steps = (self.touch_pinch_accumulator / touch::PINCH_PX_PER_ZOOM_STEP).trunc();
        if steps == 0.0 {
            return false;
        }
        self.touch_pinch_accumulator -= steps * touch::PINCH_PX_PER_ZOOM_STEP;
        let Some(pane_id) = self.pane_id_under_or_focused(midpoint.0, midpoint.1) else {
            return false;
        };
        self.zoom_pane_font_with_wheel(pane_id, MouseScrollDelta::LineDelta(0.0, steps as f32))
    }

    pub(crate) fn link_at_with_size(&self, x: f64, y: f64, width: f32, height: f32) -> Option<String> {
        if !self.config.features.clickable_urls {
            return None;
        }
        let pane_id = self.tabs.get(self.active_tab).map(|tab| tab.focused)?;
        let (origin_x, origin_y) = self.pane_content_origin(pane_id, width, height)?;
        let pane = self.panes.get(&pane_id)?;
        let (row, col, _) = pixel_to_cell(x - origin_x, y - origin_y, pane.cell_size, pane.rows, pane.cols);
        pane.vt.url_at(row, col).filter(|url| is_openable_url(url))
    }

    pub(crate) fn link_at(&self, x: f64, y: f64) -> Option<String> {
        let size = self.window.as_ref()?.inner_size();
        self.link_at_with_size(x, y, size.width as f32, size.height as f32)
    }

    pub(crate) fn paste_primary_into_focused(&mut self) {
        let Some(text) = read_primary(&mut self.clipboard).filter(|t| !t.is_empty()) else {
            return;
        };
        let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return;
        };
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return;
        };
        if pane.vt.is_scrolled_back() {
            pane.vt.scroll(Scroll::Bottom);
            self.scroll_dirty = true;
        }
        let payload = paste_payload(pane.vt.bracketed_paste_active(), &text);
        pane.queue_write(&payload);
    }

    pub(crate) fn close_tab_at_with_width(&mut self, x: f64, y: f64, width: f32) {
        let bar =
            self.tab_bar_for(width);
        if let Some(index) = tab_bar_tab_hit_test(&bar, x, y) {
            self.request_close_tab(index);
        }
    }

    pub(crate) fn close_tab_at(&mut self, x: f64, y: f64) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let width = window.inner_size().width as f32;
        self.close_tab_at_with_width(x, y, width);
    }

    pub(crate) fn switch_to_tab_number(&mut self, number: usize) {
        if number == 0 || number > self.tabs.len() || self.active_tab == number - 1 {
            return;
        }
        self.active_tab = number - 1;
        self.layout_dirty = true;
    }

    pub(crate) fn move_active_tab(&mut self, delta: isize) {
        let count = self.tabs.len();
        if count < 2 {
            return;
        }
        let target = self.active_tab as isize + delta;
        if target < 0 || target >= count as isize {
            return;
        }
        self.tabs.swap(self.active_tab, target as usize);
        self.active_tab = target as usize;
        self.layout_dirty = true;
    }

    pub(crate) fn duplicate_tab(&mut self, index: usize) {
        let cwd = self
            .tabs
            .get(index)
            .and_then(|tab| self.panes.get(&tab.focused))
            .and_then(|pane| pane.vt.cwd())
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        self.open_pane_for_worktree(cwd, "");
    }

    pub(crate) fn clear_focused_scrollback(&mut self) {
        if let Some(pane) = self.tabs.get(self.active_tab).and_then(|tab| self.panes.get_mut(&tab.focused)) {
            pane.vt.clear_scrollback();
            self.scroll_dirty = true;
        }
    }

    pub(crate) fn select_all_in_focused(&mut self) {
        if let Some(pane) = self.tabs.get(self.active_tab).and_then(|tab| self.panes.get_mut(&tab.focused)) {
            pane.vt.select_all();
            self.selection_dirty = true;
        }
    }

    pub(crate) fn jump_to_prompt(&mut self, direction: monkeyshell_vt::PromptDirection) {
        if let Some(pane) = self.tabs.get(self.active_tab).and_then(|tab| self.panes.get_mut(&tab.focused))
            && pane.vt.scroll_to_prompt(direction)
        {
            self.scroll_dirty = true;
        }
    }

    pub(crate) fn last_output_of_focused(&self) -> Option<String> {
        let pane = self.tabs.get(self.active_tab).and_then(|tab| self.panes.get(&tab.focused))?;
        let start = pane.vt.last_output_block_start()?;
        pane.vt.block_output(start).filter(|text| !text.is_empty())
    }

    pub(crate) fn copy_last_output(&mut self) {
        if let Some(text) = self.last_output_of_focused() {
            copy_to_clipboard(&mut self.clipboard, &text);
        }
    }

    pub(crate) fn select_last_output(&mut self) {
        if let Some(pane) = self.tabs.get(self.active_tab).and_then(|tab| self.panes.get_mut(&tab.focused))
            && let Some(start) = pane.vt.last_output_block_start()
            && pane.vt.select_block_output(start)
        {
            pane.vt.scroll_to_line(start);
            self.selection_dirty = true;
            self.scroll_dirty = true;
        }
    }

    pub(crate) fn rename_active_tab(&mut self) {
        self.open_tab_rename(self.active_tab);
    }

    pub(crate) fn switch_tab_relative(&mut self, delta: isize) {
        let count = self.tabs.len();
        if count < 2 {
            return;
        }
        let next = (self.active_tab as isize + delta).rem_euclid(count as isize) as usize;
        self.active_tab = next;
        self.layout_dirty = true;
    }

    pub(crate) fn open_tab_rename(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        self.context_menu = None;
        self.context_menu_dirty = true;
        self.tab_rename_open = true;
        self.tab_rename_index = Some(index);
        self.tab_rename_pane = None;
        self.tab_rename_text = tab.name.clone();
        self.tab_rename_request_focus = true;
        self.tab_rename_dirty = true;
    }

    pub(crate) fn close_tab_rename(&mut self) {
        self.tab_rename_open = false;
        self.tab_rename_index = None;
        self.tab_rename_pane = None;
        self.tab_rename_dirty = true;
    }

    pub(crate) fn commit_tab_rename(&mut self) {
        let trimmed = self.tab_rename_text.trim();
        if let Some(pane_id) = self.tab_rename_pane {
            if let Some(pane) = self.panes.get_mut(&pane_id) {
                pane.custom_title = (!trimmed.is_empty()).then(|| trimmed.to_string());
            }
            self.close_tab_rename();
            return;
        }
        if let Some(index) = self.tab_rename_index
            && !trimmed.is_empty()
            && let Some(tab) = self.tabs.get_mut(index)
        {
            tab.name = trimmed.to_string();
            tab.custom_name = true;
        }
        self.close_tab_rename();
    }

    pub(crate) fn open_search(&mut self) {
        self.context_menu = None;
        self.context_menu_dirty = true;
        self.search_open = true;
        self.search_request_focus = true;
        self.search_dirty = true;
        if !self.search_query.is_empty()
            && let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused)
            && let Some(pane) = self.panes.get_mut(&pane_id)
        {
            let query = self.search_query.clone();
            if let Some(m) = pane.vt.set_search_query(&query) {
                pane.vt.reveal_absolute_line(m.absolute_line);
                self.scroll_dirty = true;
            }
        }
    }

    pub(crate) fn close_search(&mut self) {
        self.search_open = false;
        self.search_dirty = true;
        if let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused)
            && let Some(pane) = self.panes.get_mut(&pane_id)
        {
            pane.vt.clear_search();
        }
    }

    pub(crate) fn search_next(&mut self) {
        if let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused)
            && let Some(pane) = self.panes.get_mut(&pane_id)
            && let Some(m) = pane.vt.search_next_match()
        {
            pane.vt.reveal_absolute_line(m.absolute_line);
            self.scroll_dirty = true;
        }
        self.search_dirty = true;
    }

    pub(crate) fn search_prev(&mut self) {
        if let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused)
            && let Some(pane) = self.panes.get_mut(&pane_id)
            && let Some(m) = pane.vt.search_prev_match()
        {
            pane.vt.reveal_absolute_line(m.absolute_line);
            self.scroll_dirty = true;
        }
        self.search_dirty = true;
    }

    pub(crate) fn update_preferences_panel(&mut self) -> Option<egui::FullOutput> {
        if !self.preferences_open {
            return None;
        }
        let window = self.window?;
        let renderer = self.renderer.as_mut()?;

        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();

        let mut keybindings_draft = self.config.keybindings.clone();
        let mut keybinding_capture = self.keybinding_capture;
        let mut keybinding_last_swap = self.keybinding_last_swap;
        let was_capturing_keybinding = keybinding_capture.is_some();

        let mut font_size = self.config.font_size;
        let mut opacity = self.config.colors.background_opacity;
        let mut foreground = [
            self.config.colors.foreground.r,
            self.config.colors.foreground.g,
            self.config.colors.foreground.b,
        ];
        let mut background = [
            self.config.colors.background.r,
            self.config.colors.background.g,
            self.config.colors.background.b,
        ];
        let mut divider = [
            self.config.colors.divider_color.r,
            self.config.colors.divider_color.g,
            self.config.colors.divider_color.b,
        ];
        let mut focus_border = [
            self.config.colors.focus_border_color.r,
            self.config.colors.focus_border_color.g,
            self.config.colors.focus_border_color.b,
        ];
        let mut selection_enabled = self.config.colors.selection_background.is_some();
        let fallback_selection = self.config.colors.selection_background.unwrap_or(self.config.colors.foreground);
        let mut selection = [fallback_selection.r, fallback_selection.g, fallback_selection.b];
        let config_notice = self.config_notice.as_ref().map(crate::config_issue_text);
        let mut features = self.config.features;
        let mut terminal = self.config.terminal.clone();
        let mut appearance = self.config.appearance;
        let mut palette_preset_selected = self.palette_preset_selected;
        let terminal_issues = crate::terminal_prefs::validate(&terminal);
        let mut claude_model_text = self.config.claude.model.clone().unwrap_or_default();
        let mut claude_show_usage = self.config.claude.show_usage;
        let mut claude_enabled = self.config.claude.enabled;
        let mut claude_confirm = self.config.claude.confirm_before_send;
        let mut claude_reply_language = self.config.claude.reply_language.clone();
        let mut should_close = false;
        let mut ui_language = self.config.ui.language;
        let mut section = self.preferences_section;
        let plugins_list = self.plugin_store.list();
        let plugin_shortcuts = crate::plugins::resolve_shortcuts(&plugins_list, &self.config.keybindings);
        let plugin_pending = self.plugin_pending.clone();
        let plugin_message = self.plugin_message.clone();
        let mut plugin_import_path = self.plugin_import_path.clone();
        let mut plugin_export_path = self.plugin_export_path.clone();
        let mut plugin_toggle: Option<(String, bool)> = None;
        let mut plugin_remove: Option<String> = None;
        let mut plugin_export: Option<String> = None;
        let mut plugin_import_requested = false;
        let mut plugin_confirm = false;
        let mut plugin_cancel = false;
        let mut layout_name_input = self.layout_name_input.clone();
        let layouts_dir = layouts_dir_for(&self.config_path);
        let saved_layout_names = saved_layouts::list_layout_names(&layouts_dir);
        let mut save_layout_requested = false;
        let mut load_layout_requested: Option<String> = None;

        let mut agent_branch_input = self.agent_branch_input.clone();
        let mut agent_task_input = self.agent_task_input.clone();
        let agent_worktree_error = self.agent_worktree_error.clone();
        let focused_pane_cwd_for_agents = self
            .tabs
            .get(self.active_tab)
            .map(|tab| tab.focused)
            .and_then(|id| self.panes.get(&id))
            .and_then(|pane| pane.vt.cwd())
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let agent_repo_root = (section == PreferencesSection::Agents)
            .then(|| agent_worktree::repo_toplevel(&focused_pane_cwd_for_agents))
            .flatten();
        let agent_worktrees = agent_repo_root
            .as_deref()
            .map(agent_worktree::list_agent_worktrees)
            .unwrap_or_default();
        let mut agent_create_requested = false;
        let mut agent_open_requested: Option<PathBuf> = None;

        let profiles = monkeyshell_config::list_profiles(&self.profiles_dir);
        let active_profile = self.config.active_profile.clone();
        let mut profile_new_name = self.profile_new_name.clone();
        let mut profile_rename_target = self.profile_rename_target.clone();
        let mut profile_rename_name = self.profile_rename_name.clone();
        let mut profile_action: Option<ProfileAction> = None;

        let about_icon_texture = self.about_icon_texture.get_or_insert_with(|| {
            ctx.load_texture(
                "monkeyshell-about-icon",
                egui::ColorImage::from_rgba_unmultiplied([32, 32], APP_ICON_RGBA),
                egui::TextureOptions::default(),
            )
        });
        let about_icon_id = about_icon_texture.id();
        let about_icon_size = about_icon_texture.size_vec2();

        let full_output = ctx.run_pass(raw_input, |ctx| {
            egui::Window::new(tr("prefs.preferences"))
                .id(egui::Id::unique("preferences_window"))
                .max_height((ctx.content_rect().height() - 24.0).max(240.0))
                .collapsible(false)
                .resizable(false)
                .default_size([560.0, (ctx.content_rect().height() - 48.0).clamp(300.0, 560.0)])
                .show(ctx, |ui| {
                    egui::Panel::left("preferences_nav")
                        .resizable(false)
                        .exact_size(140.0)
                        .show(ui, |ui| {
                            for candidate in PreferencesSection::ALL {
                                ui.selectable_value(&mut section, candidate, candidate.label());
                            }
                        });
                    egui::CentralPanel::default().show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("preferences_page").auto_shrink([false, false]).max_height((ui.available_height() - 52.0).max(160.0)).show(ui, |ui| {
                        match section {
                            PreferencesSection::Global => {
                                ui.scope(|ui| {
                                    ui.heading(tr("prefs.global"));
                                    if let Some(notice) = config_notice.as_ref() {
                                        ui.colored_label(
                                            ui.visuals().warn_fg_color,
                                            tr_args("prefs.config_problem", &[("notice", notice)]),
                                        );
                                        ui.add_space(4.0);
                                    }
                                    ui.label(tr("prefs.font_transparency_and_the_colors_monkeyshell"));
                                    ui.add_space(8.0);

                                    ui.label(egui::RichText::new(tr("prefs.language")).strong());
                                    egui::ComboBox::from_id_salt("ui_language")
                                        .selected_text(crate::labels::language_text(ui_language))
                                        .show_ui(ui, |ui| {
                                            for candidate in monkeyshell_config::UiLanguage::ALL {
                                                ui.selectable_value(&mut ui_language, candidate, crate::labels::language_text(candidate));
                                            }
                                        });
                                    ui.label(tr("prefs.language_note"));
                                    ui.add_space(8.0);
                                    ui.separator();
                                    ui.add_space(6.0);

                                    ui.label(egui::RichText::new(tr("prefs.font")).strong());
                                    ui.add(
                                        egui::Slider::new(
                                            &mut font_size,
                                            monkeyshell_config::MIN_FONT_SIZE
                                                ..=monkeyshell_config::MAX_FONT_SIZE,
                                        )
                                        .text(tr("prefs.font_size")),
                                    );
                                    ui.add(
                                        egui::Slider::new(&mut opacity, 0.0..=1.0)
                                            .text(tr("prefs.background_opacity")),
                                    );

                                    ui.add_space(10.0);
                                    ui.separator();
                                    ui.add_space(6.0);
                                    ui.label(egui::RichText::new(tr("prefs.colors")).strong());
                                    ui.horizontal(|ui| {
                                        ui.label(tr("prefs.foreground"));
                                        ui.color_edit_button_srgb(&mut foreground);
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(tr("prefs.background"));
                                        ui.color_edit_button_srgb(&mut background);
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(tr("prefs.divider"));
                                        ui.color_edit_button_srgb(&mut divider);
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(tr("prefs.focus_border"));
                                        ui.color_edit_button_srgb(&mut focus_border);
                                    });
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut selection_enabled, tr("prefs.custom_selection_color"));
                                        if selection_enabled {
                                            ui.color_edit_button_srgb(&mut selection);
                                        }
                                    });
                                });
                            }
                            PreferencesSection::Appearance => {
                                crate::appearance_prefs::show(ui, &mut appearance, &mut palette_preset_selected);
                            }
                            PreferencesSection::Terminal => {
                                ui.scope(|ui| {
                                    ui.heading(tr("prefs.terminal"));
                                    ui.label(tr("prefs.shell_startup_and_behaviour_changes_to"));
                                    ui.add_space(8.0);
                                    ui.label(egui::RichText::new(tr("prefs.shell_and_command")).strong());
                                    ui.horizontal(|ui| {
                                        ui.label(tr("prefs.shell"));
                                        ui.add(
                                            egui::TextEdit::singleline(&mut terminal.shell)
                                                .hint_text(tr("prefs.empty_shell_then_bin_sh"))
                                                .desired_width(260.0),
                                        );
                                    });
                                    ui.checkbox(&mut terminal.login_shell, tr("prefs.run_the_shell_as_a_login"));
                                    ui.horizontal(|ui| {
                                        ui.label(tr("prefs.command"));
                                        ui.add(
                                            egui::TextEdit::singleline(&mut terminal.command)
                                                .hint_text(tr("prefs.empty_interactive_shell"))
                                                .desired_width(260.0),
                                        );
                                    });
                                    ui.label(tr("prefs.a_command_runs_as_shell_c"));
                                    ui.horizontal(|ui| {
                                        ui.label(tr("prefs.start_folder"));
                                        ui.add(
                                            egui::TextEdit::singleline(&mut terminal.working_directory)
                                                .hint_text(tr("prefs.empty_same_folder_as_the_focused"))
                                                .desired_width(260.0),
                                        );
                                    });
                                    ui.add_space(8.0);
                                    ui.separator();
                                    ui.label(egui::RichText::new(tr("prefs.scrollback")).strong());
                                    ui.horizontal(|ui| {
                                        ui.label(tr("prefs.history_lines"));
                                        ui.add(
                                            egui::DragValue::new(&mut terminal.scrollback_lines)
                                                .range(0..=monkeyshell_config::MAX_SCROLLBACK_LINES)
                                                .speed(100.0),
                                        );
                                        ui.label(tr_args("prefs.history_hint", &[("max", &monkeyshell_config::MAX_SCROLLBACK_LINES.to_string())]));
                                    });
                                    ui.checkbox(&mut terminal.scroll_on_output, tr("prefs.scroll_to_the_bottom_on_new"));
                                    ui.checkbox(&mut terminal.scroll_on_keystroke, tr("prefs.scroll_to_the_bottom_on_keystroke"));
                                    ui.add_space(8.0);
                                    ui.separator();
                                    ui.label(egui::RichText::new(tr("prefs.when_the_shell_exits")).strong());
                                    egui::ComboBox::from_id_salt("terminal_exit_action")
                                        .selected_text(crate::labels::exit_action_text(terminal.exit_action))
                                        .show_ui(ui, |ui| {
                                            for action in monkeyshell_config::ExitAction::ALL {
                                                ui.selectable_value(&mut terminal.exit_action, action, crate::labels::exit_action_text(action));
                                            }
                                        });
                                    ui.label(
                                        tr("prefs.keep_open_shows_the_exit_code"),
                                    );
                                    ui.add_space(8.0);
                                    ui.separator();
                                    ui.label(egui::RichText::new(tr("prefs.bell")).strong());
                                    ui.checkbox(&mut terminal.bell.visual, tr("prefs.visual_flash"));
                                    ui.checkbox(&mut terminal.bell.audible, tr("prefs.play_the_system_bell_sound"));
                                    ui.checkbox(&mut terminal.bell.urgent, tr("prefs.flag_the_window_as_urgent_while"));
                                    ui.add_space(8.0);
                                    ui.separator();
                                    ui.label(egui::RichText::new(tr("prefs.copy_and_paste")).strong());
                                    ui.checkbox(&mut terminal.copy_on_selection, tr("prefs.copy_to_the_clipboard_when_a"));
                                    ui.label(tr("prefs.the_selection_is_always_copied_to"));
                                    ui.checkbox(&mut terminal.smart_copy, tr("prefs.ctrl_c_copies_the_selection_when"));
                                    ui.checkbox(&mut terminal.disable_mouse_paste, tr("prefs.disable_middle_click_paste"));
                                    ui.add_space(8.0);
                                    ui.separator();
                                    ui.label(egui::RichText::new(tr("prefs.closing")).strong());
                                    ui.checkbox(
                                        &mut terminal.confirm_close_running,
                                        tr("prefs.ask_before_closing_a_pane_or"),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.label(tr("prefs.word_characters"));
                                        ui.add(
                                            egui::TextEdit::singleline(&mut terminal.word_chars)
                                                .hint_text(tr("prefs.kept_inside_a_word_on_double"))
                                                .desired_width(200.0),
                                        );
                                        if ui.button(tr("prefs.reset")).clicked() {
                                            terminal.word_chars = monkeyshell_config::DEFAULT_WORD_CHARS.to_string();
                                        }
                                    });
                                    for issue in &terminal_issues {
                                        ui.colored_label(ui.visuals().warn_fg_color, issue);
                                    }
                                });
                            }
                            PreferencesSection::Features => {
                                ui.heading(tr("prefs.features"));
                                ui.checkbox(
                                    &mut features.agent_status_indicator,
                                    tr("prefs.agent_status_indicator"),
                                );
                                ui.checkbox(&mut features.external_input_flash, tr("prefs.external_input_flash"));
                                ui.checkbox(
                                    &mut features.agent_notifications,
                                    tr("prefs.desktop_notifications_on_agent_status_change"),
                                );
                                ui.horizontal(|ui| {
                                    ui.checkbox(
                                        &mut features.long_command_notifications,
                                        tr("prefs.notify_when_a_command_longer_than"),
                                    );
                                    ui.add_enabled(
                                        features.long_command_notifications,
                                        egui::DragValue::new(&mut features.long_command_seconds)
                                            .range(
                                                monkeyshell_config::MIN_LONG_COMMAND_SECONDS
                                                    ..=monkeyshell_config::MAX_LONG_COMMAND_SECONDS,
                                            )
                                            .suffix(" s"),
                                    );
                                    ui.label(tr("prefs.finishes_in_the_background"));
                                });
                                ui.checkbox(&mut features.clickable_urls, tr("prefs.clickable_urls_ctrl_click"));
                                ui.checkbox(&mut features.pane_titlebar, tr("prefs.title_bar_on_every_pane"));
                                ui.checkbox(&mut features.pane_branch, tr("prefs.git_branch_in_the_pane_title"));
                                ui.add_space(8.0);
                                ui.separator();
                                ui.checkbox(&mut features.control_socket, tr("prefs.control_socket"));
                                ui.label(
                                    tr("prefs.lets_other_processes_running_as_you"),
                                );
                                ui.add_space(8.0);
                                ui.separator();
                                ui.label(tr("prefs.ask_claude"));
                                ui.checkbox(&mut claude_enabled, tr("prefs.enable_ask_claude"));
                                ui.checkbox(&mut claude_confirm, tr("prefs.review_and_edit_the_question_before"));
                                ui.small(tr("prefs.sends_the_last_command_and_its"));
                                ui.horizontal(|ui| {
                                    ui.label(tr("prefs.model"));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut claude_model_text)
                                            .hint_text(tr("prefs.cli_default")),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label(tr("prefs.reply_language"));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut claude_reply_language)
                                            .char_limit(40)
                                            .hint_text(tr("prefs.e_g_spanish_empty_automatic")),
                                    );
                                });
                                ui.checkbox(&mut claude_show_usage, tr("prefs.show_model_tokens_cost_and_context"));
                            }
                            PreferencesSection::Profiles => {
                                ui.heading(tr("prefs.profiles"));
                                ui.label(
                                    tr("prefs.save_the_current_font_color_setup"),
                                );
                                ui.add_space(8.0);

                                if profiles.is_empty() {
                                    ui.label(tr("prefs.no_saved_profiles_yet"));
                                }
                                for name in &profiles {
                                    let is_active = active_profile.as_deref() == Some(name.as_str());
                                    let is_renaming = profile_rename_target.as_deref() == Some(name.as_str());
                                    ui.horizontal(|ui| {
                                        if is_renaming {
                                            ui.text_edit_singleline(&mut profile_rename_name);
                                            if ui.button(tr("prefs.save")).clicked() {
                                                profile_action = Some(ProfileAction::Rename {
                                                    from: name.clone(),
                                                    to: profile_rename_name.clone(),
                                                });
                                                profile_rename_target = None;
                                            }
                                            if ui.button(tr("prefs.cancel")).clicked() {
                                                profile_rename_target = None;
                                            }
                                        } else {
                                            let label = if is_active {
                                                tr_args("prefs.profile_active", &[("name", name)])
                                            } else {
                                                name.clone()
                                            };
                                            ui.label(label);
                                            if !is_active && ui.button(tr("prefs.activate")).clicked() {
                                                profile_action = Some(ProfileAction::Activate(name.clone()));
                                            }
                                            if ui.button(tr("prefs.rename")).clicked() {
                                                profile_rename_target = Some(name.clone());
                                                profile_rename_name = name.clone();
                                            }
                                            if ui.button(tr("prefs.delete")).clicked() {
                                                profile_action = Some(ProfileAction::Delete(name.clone()));
                                            }
                                        }
                                    });
                                }

                                ui.add_space(8.0);
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.text_edit_singleline(&mut profile_new_name);
                                    let can_create = !profile_new_name.trim().is_empty();
                                    if ui.add_enabled(can_create, egui::Button::new(tr("prefs.save_as_new_profile"))).clicked()
                                    {
                                        profile_action = Some(ProfileAction::Create(profile_new_name.clone()));
                                        profile_new_name.clear();
                                    }
                                });
                            }
                            PreferencesSection::Layouts => {
                                ui.heading(tr("prefs.layouts"));
                                ui.label(
                                    tr("prefs.saves_the_structure_of_your_tabs"),
                                );
                                ui.horizontal(|ui| {
                                    ui.label(tr("prefs.name"));
                                    ui.text_edit_singleline(&mut layout_name_input);
                                    let can_save = !layout_name_input.trim().is_empty();
                                    if ui
                                        .add_enabled(can_save, egui::Button::new(tr("prefs.save_current_layout")))
                                        .clicked()
                                    {
                                        save_layout_requested = true;
                                    }
                                });
                                ui.separator();
                                if saved_layout_names.is_empty() {
                                    ui.label(tr("prefs.no_saved_layouts_yet"));
                                } else {
                                    for name in &saved_layout_names {
                                        ui.horizontal(|ui| {
                                            ui.label(name);
                                            if ui.button(tr("prefs.load")).clicked() {
                                                load_layout_requested = Some(name.clone());
                                            }
                                        });
                                    }
                                }
                            }
                            PreferencesSection::Agents => {
                                ui.heading(tr("prefs.agents"));
                                ui.label(
                                    tr("prefs.creates_a_git_worktree_for_a"),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(tr("prefs.branch"));
                                    ui.text_edit_singleline(&mut agent_branch_input);
                                });
                                ui.horizontal(|ui| {
                                    ui.label(tr("prefs.task_optional"));
                                    ui.text_edit_singleline(&mut agent_task_input);
                                });
                                let can_create = !agent_branch_input.trim().is_empty();
                                if ui
                                    .add_enabled(can_create, egui::Button::new(tr("prefs.create_worktree_pane")))
                                    .clicked()
                                {
                                    agent_create_requested = true;
                                }
                                if let Some(err) = &agent_worktree_error {
                                    ui.label(tr_args("prefs.error_prefix", &[("error", err)]));
                                }
                                ui.separator();
                                if agent_repo_root.is_none() {
                                    ui.label(tr("prefs.the_focused_pane_is_not_inside"));
                                } else if agent_worktrees.is_empty() {
                                    ui.label(tr("prefs.no_agent_worktrees_created_yet"));
                                } else {
                                    for entry in &agent_worktrees {
                                        ui.horizontal(|ui| {
                                            let label = match &entry.branch {
                                                Some(branch) => format!("{branch} - {}", entry.path.display()),
                                                None => entry.path.display().to_string(),
                                            };
                                            ui.label(label);
                                            if ui.button(tr("prefs.open_pane_here")).clicked() {
                                                agent_open_requested = Some(entry.path.clone());
                                            }
                                        });
                                    }
                                }
                            }
                            PreferencesSection::Keybindings => {
                                ui.heading(tr("prefs.keybindings"));
                                ui.label(
                                    tr("prefs.click_a_shortcut_then_press_the"),
                                );
                                ui.add_space(4.0);
                                egui::Grid::new("keybindings_grid")
                                    .num_columns(2)
                                    .striped(true)
                                    .show(ui, |ui| {
                                        for action in KeyAction::ALL {
                                            ui.label(crate::palette::action_label(action));
                                            let is_capturing = keybinding_capture == Some(action);
                                            let button_label = if is_capturing {
                                                tr("prefs.press_a_key").to_string()
                                            } else {
                                                keybindings_draft.get(action).format()
                                            };
                                            if ui.button(button_label).clicked() {
                                                keybinding_last_swap = None;
                                                keybinding_capture =
                                                    if is_capturing { None } else { Some(action) };
                                            }
                                            ui.end_row();
                                        }
                                    });
                                if let Some(action) = keybinding_capture {
                                    ui.add_space(4.0);
                                    ui.label(tr_args("prefs.waiting_shortcut", &[("action", &crate::palette::action_label(action))]));
                                    let events = ctx.input(|input| input.events.clone());
                                    for event in &events {
                                        if let egui::Event::Key {
                                            key: egui::Key::Escape,
                                            pressed: true,
                                            ..
                                        } = event
                                        {
                                            keybinding_capture = None;
                                            break;
                                        }
                                        if let egui::Event::Key {
                                            key,
                                            pressed: true,
                                            repeat: false,
                                            modifiers,
                                            ..
                                        } = event
                                            && let Some(combo) =
                                                key_combo_from_egui_key(*key, *modifiers)
                                        {
                                            let displaced = keybindings_draft.set(action, combo);
                                            keybinding_last_swap =
                                                displaced.map(|other| (action, other));
                                            keybinding_capture = None;
                                            break;
                                        }
                                    }
                                } else if let Some((remapped, displaced)) = keybinding_last_swap {
                                    ui.add_space(4.0);
                                    ui.label(tr_args(
                                        "prefs.swapped_shortcuts",
                                        &[("first", &crate::palette::action_label(remapped)), ("second", &crate::palette::action_label(displaced))],
                                    ));
                                }
                            }
                            PreferencesSection::Plugins => {
                                ui.heading(tr("prefs.plugins"));
                                ui.label(
                                    tr("prefs.a_plugin_adds_actions_to_the"),
                                );
                                ui.add_space(6.0);
                                if let Some(pending) = &plugin_pending {
                                    ui.group(|ui| {
                                        ui.strong(tr_args("prefs.review_before_enabling", &[("name", &pending.name), ("version", &pending.version)]));
                                        if !pending.author.is_empty() {
                                            ui.label(tr_args("prefs.by_author", &[("author", &pending.author)]));
                                        }
                                        if !pending.description.is_empty() {
                                            ui.label(&pending.description);
                                        }
                                        ui.add_space(4.0);
                                        ui.label(tr("prefs.it_asks_to"));
                                        if pending.permissions.is_empty() {
                                            ui.label(tr("prefs.nothing_beyond_running_its_own_commands"));
                                        }
                                        for permission in &pending.permissions {
                                            ui.label(format!("  - {}", crate::labels::permission_text(*permission)));
                                        }
                                        ui.add_space(4.0);
                                        ui.label(tr("prefs.commands_it_can_run"));
                                        for action in &pending.actions {
                                            ui.label(format!("  - {}: {}", action.label, action.command.join(" ")));
                                        }
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            if ui.button(tr("prefs.trust_and_enable")).clicked() {
                                                plugin_confirm = true;
                                            }
                                            if ui.button(tr("prefs.cancel_and_remove")).clicked() {
                                                plugin_cancel = true;
                                            }
                                        });
                                    });
                                    ui.add_space(6.0);
                                }
                                if let Some(message) = &plugin_message {
                                    ui.label(message);
                                    ui.add_space(4.0);
                                }
                                ui.horizontal(|ui| {
                                    ui.label(tr("prefs.import"));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut plugin_import_path)
                                            .hint_text(tr("prefs.path_to_a_mcplugin_file_or"))
                                            .desired_width(340.0),
                                    );
                                    if ui.button(tr("prefs.import_2")).clicked() {
                                        plugin_import_requested = true;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(tr("prefs.export_to"));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut plugin_export_path)
                                            .hint_text(tr("prefs.file_path_empty_means_your_home"))
                                            .desired_width(340.0),
                                    );
                                });
                                ui.separator();
                                if plugins_list.is_empty() {
                                    ui.label(tr("prefs.no_plugins_installed"));
                                }
                                for plugin in &plugins_list {
                                    ui.group(|ui| {
                                        ui.horizontal(|ui| {
                                            let mut enabled = plugin.enabled;
                                            if ui.checkbox(&mut enabled, "").changed() {
                                                plugin_toggle = Some((plugin.manifest.id.clone(), enabled));
                                            }
                                            ui.strong(format!("{} {}", plugin.manifest.name, plugin.manifest.version));
                                            if !plugin.confirmed {
                                                ui.colored_label(ui.visuals().warn_fg_color, tr("prefs.needs_review"));
                                            }
                                        });
                                        if !plugin.manifest.description.is_empty() {
                                            ui.label(&plugin.manifest.description);
                                        }
                                        for action in &plugin.manifest.actions {
                                            match crate::plugins::shortcut_status_line(&plugin_shortcuts, plugin, action) {
                                                Some(status) => ui.label(format!("  {} - {status}", action.label)),
                                                None => ui.label(format!("  {}", action.label)),
                                            };
                                        }
                                        ui.horizontal(|ui| {
                                            if ui.button(tr("prefs.export")).clicked() {
                                                plugin_export = Some(plugin.manifest.id.clone());
                                            }
                                            if ui.button(tr("prefs.remove")).clicked() {
                                                plugin_remove = Some(plugin.manifest.id.clone());
                                            }
                                        });
                                    });
                                }
                            }
                            PreferencesSection::About => {
                                ui.horizontal(|ui| {
                                    ui.image((about_icon_id, about_icon_size));
                                    ui.vertical(|ui| {
                                        ui.heading(tr("prefs.monkeyshell"));
                                        ui.label(about_version_label());
                                    });
                                });
                                ui.separator();
                                ui.label(
                                    tr("prefs.gpu_accelerated_terminal_emulator_for_linux"),
                                );
                                ui.add_space(8.0);
                                ui.label(tr_args("prefs.repository", &[("url", ABOUT_REPOSITORY)]));
                            }
                        }
                        });
                        ui.separator();
                        if ui.button(tr("prefs.close")).clicked() {
                            should_close = true;
                        }
                    });
                });
            if !was_capturing_keybinding && ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
                should_close = true;
            }
        });

        self.preferences_section = section;
        self.profile_new_name = profile_new_name;
        self.profile_rename_target = profile_rename_target;
        self.profile_rename_name = profile_rename_name;
        self.keybinding_capture = keybinding_capture;
        self.keybinding_last_swap = keybinding_last_swap;
        if keybindings_draft != self.config.keybindings {
            self.config.keybindings = keybindings_draft;
        }
        if features != self.config.features {
            self.config.features = features;
        }
        let new_model = Some(claude_model_text).filter(|m| !m.trim().is_empty());
        if new_model != self.config.claude.model {
            self.config.claude.model = new_model;
        }
        if claude_show_usage != self.config.claude.show_usage {
            self.config.claude.show_usage = claude_show_usage;
        }
        if claude_confirm != self.config.claude.confirm_before_send {
            self.config.claude.confirm_before_send = claude_confirm;
        }
        if claude_enabled != self.config.claude.enabled {
            self.config.claude.enabled = claude_enabled;
        }
        if claude_reply_language != self.config.claude.reply_language {
            self.config.claude.reply_language = claude_reply_language;
        }
        self.layout_name_input = layout_name_input;
        self.agent_branch_input = agent_branch_input;
        self.agent_task_input = agent_task_input;

        self.plugin_import_path = plugin_import_path;
        self.plugin_export_path = plugin_export_path.clone();
        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());

        if plugin_confirm {
            self.confirm_pending_plugin();
        }
        if plugin_cancel {
            self.cancel_pending_plugin();
        }
        if let Some((id, enabled)) = plugin_toggle {
            self.set_plugin_enabled(&id, enabled);
        }
        if let Some(id) = plugin_remove {
            self.remove_plugin(&id);
        }
        if let Some(id) = plugin_export {
            self.export_plugin(&id, &plugin_export_path);
        }
        if plugin_import_requested {
            let path = PathBuf::from(self.plugin_import_path.trim());
            self.plugin_import_path.clear();
            self.import_plugin(&path);
        }
        if save_layout_requested {
            let name = self.layout_name_input.trim().to_string();
            if !name.is_empty() {
                self.save_current_layout_as(name);
            }
        }
        if let Some(name) = load_layout_requested {
            self.load_saved_layout(&name);
        }
        if agent_create_requested {
            let branch = self.agent_branch_input.trim().to_string();
            let task = self.agent_task_input.trim().to_string();
            self.request_agent_worktree(&branch, &task);
        }
        if let Some(path) = agent_open_requested {
            self.open_pane_for_worktree(path, "");
        }

        self.palette_preset_selected = palette_preset_selected;
        appearance.inactive_pane_dim = monkeyshell_config::clamp_inactive_pane_dim(appearance.inactive_pane_dim);
        appearance.cursor.blink_interval_ms =
            monkeyshell_config::clamp_blink_interval_ms(appearance.cursor.blink_interval_ms as i64);
        if appearance != self.config.appearance {
            self.config.appearance = appearance;
            self.apply_appearance_change();
        }

        if terminal != self.config.terminal {
            self.config.terminal = terminal.sanitized();
            self.config.features.bell_flash = self.config.terminal.bell.visual;
            self.apply_terminal_change();
        }
        let new_font_size = monkeyshell_config::clamp_font_size(font_size);
        if new_font_size != self.config.font_size {
            self.apply_font_size_change(new_font_size);
        }

        let new_opacity = monkeyshell_config::clamp_opacity(opacity);
        let new_foreground =
            monkeyshell_vt::Rgb { r: foreground[0], g: foreground[1], b: foreground[2] };
        let new_background =
            monkeyshell_vt::Rgb { r: background[0], g: background[1], b: background[2] };
        let new_divider = monkeyshell_vt::Rgb { r: divider[0], g: divider[1], b: divider[2] };
        let new_focus_border =
            monkeyshell_vt::Rgb { r: focus_border[0], g: focus_border[1], b: focus_border[2] };
        let new_selection = selection_enabled
            .then(|| monkeyshell_vt::Rgb { r: selection[0], g: selection[1], b: selection[2] });

        let colors_changed = new_opacity != self.config.colors.background_opacity
            || new_foreground != self.config.colors.foreground
            || new_background != self.config.colors.background
            || new_divider != self.config.colors.divider_color
            || new_focus_border != self.config.colors.focus_border_color
            || new_selection != self.config.colors.selection_background;
        if colors_changed {
            self.config.colors.background_opacity = new_opacity;
            self.config.colors.foreground = new_foreground;
            self.config.colors.background = new_background;
            self.config.colors.divider_color = new_divider;
            self.config.colors.focus_border_color = new_focus_border;
            self.config.colors.selection_background = new_selection;
            self.apply_colors_change();
        }

        if let Some(action) = profile_action {
            self.handle_profile_action(action);
        }
        if ui_language != self.config.ui.language {
            self.set_ui_language(ui_language);
        }

        if should_close {
            self.close_preferences();
        } else {
            self.preferences_dirty = true;
        }

        Some(full_output)
    }

    pub(crate) fn apply_font_size_change(&mut self, new_size: f32) {
        self.config.font_size = new_size;
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.set_font_size(new_size);
        }
        self.cell_size = Renderer::measure_cell_size(
            &self.config.font_family,
            Renderer::physical_font_size(self.config.font_size, self.scale_factor),
        );
        for pane in self.panes.values_mut() {
            pane.font_size = new_size;
            pane.cell_size = self.cell_size;
            pane.font_zoom_accumulator = 0.0;
        }
        if let Some(window) = self.window.as_ref() {
            let size = window.inner_size();
            self.handle_resize(size.width, size.height);
        }
    }

    pub(crate) fn zoom_pane_font_with_wheel(&mut self, pane_id: PaneId, delta: MouseScrollDelta) -> bool {
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return false;
        };
        let points = accumulate_font_zoom_points(&mut pane.font_zoom_accumulator, delta, pane.cell_size.1);
        if points == 0 {
            return false;
        }
        let new_size = monkeyshell_config::clamp_font_size(pane.font_size + points as f32);
        self.set_pane_font_size(pane_id, new_size)
    }

    pub(crate) fn zoom_focused_pane_by(&mut self, points: f32) -> bool {
        let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return false;
        };
        let Some(current) = self.panes.get(&pane_id).map(|pane| pane.font_size) else {
            return false;
        };
        self.set_pane_font_size(pane_id, monkeyshell_config::clamp_font_size(current + points))
    }

    pub(crate) fn reset_focused_pane_zoom(&mut self) -> bool {
        let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return false;
        };
        self.set_pane_font_size(pane_id, self.config.font_size)
    }

    fn set_pane_font_size(&mut self, pane_id: PaneId, new_size: f32) -> bool {
        let scale_factor = self.scale_factor;
        let font_family = self.config.font_family.clone();
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return false;
        };
        if new_size == pane.font_size {
            return false;
        }
        pane.font_size = new_size;
        pane.cell_size =
            Renderer::measure_cell_size(&font_family, Renderer::physical_font_size(new_size, scale_factor));

        if let Some(window) = self.window.as_ref() {
            let size = window.inner_size();
            let rects = self.pane_rects_for_active_tab(size.width as f32, size.height as f32);
            let title_height = self.pane_title_height();
            if let Some(&rect) = rects.get(&pane_id)
                && let Some(pane) = self.panes.get_mut(&pane_id)
            {
                Self::relayout_pane_rect(pane, rect, title_height);
            }
        }
        self.layout_dirty = true;
        true
    }

    pub(crate) fn apply_terminal_change(&mut self) {
        let scrollback = self.config.terminal.scrollback_lines as usize;
        for pane in self.panes.values_mut() {
            pane.vt.set_scrollback_lines(scrollback);
            pane.vt.set_word_chars(&self.config.terminal.word_chars);
        }
    }

    pub(crate) fn spawn_cwd(&self) -> Option<PathBuf> {
        crate::session::configured_working_directory(&self.config.terminal).or_else(|| {
            self.tabs
                .get(self.active_tab)
                .and_then(|tab| self.panes.get(&tab.focused))
                .and_then(|pane| pane.vt.cwd())
                .map(PathBuf::from)
        })
    }

    pub(crate) fn focused_cursor_blinks(&self) -> bool {
        let Some(pane) = self.tabs.get(self.active_tab).and_then(|tab| self.panes.get(&tab.focused)) else {
            return false;
        };
        crate::appearance::blink_active(pane.vt.cursor_blinking(), pane.vt.cursor_visible(), self.window_focused)
    }

    pub(crate) fn set_ui_language(&mut self, setting: monkeyshell_config::UiLanguage) {
        self.config.ui.language = setting;
        monkeyshell_ui::i18n::set_language(monkeyshell_ui::i18n::system_language(setting));
        self.context_menu = None;
        self.context_menu_dirty = true;
        self.preferences_dirty = true;
        self.layout_dirty = true;
        self.search_dirty = true;
        self.agents_dirty = true;
        self.claude_dirty = true;
        self.changes_dirty = true;
        let _ = self.config.save(&self.config_path);
    }

    pub(crate) fn apply_appearance_change(&mut self) {
        for pane in self.panes.values_mut() {
            crate::appearance::apply_to_vt(&mut pane.vt, &self.config.appearance);
        }
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.set_title_colors(monkeyshell_renderer::TitleColors::from_appearance(&self.config.appearance));
            renderer.set_ui_theme(&self.config);
        }
        self.cursor_blink.reset(Instant::now());
        self.preferences_dirty = true;
    }

    pub(crate) fn apply_colors_change(&mut self) {
        for pane in self.panes.values_mut() {
            pane.vt
                .set_default_colors(self.config.colors.foreground, self.config.colors.background);
        }
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.set_colors(
                self.config.colors.foreground,
                self.config.colors.background,
                self.config.colors.background_opacity,
                self.config.colors.divider_color,
                self.config.colors.focus_border_color,
            );
            renderer.set_ui_theme(&self.config);
        }
    }

    pub(crate) fn handle_profile_action(&mut self, action: ProfileAction) {
        match action {
            ProfileAction::Create(name) => self.create_profile(name),
            ProfileAction::Activate(name) => self.activate_profile(&name),
            ProfileAction::Rename { from, to } => self.rename_profile(&from, &to),
            ProfileAction::Delete(name) => self.delete_profile(&name),
        }
    }

    pub(crate) fn create_profile(&mut self, name: String) {
        let Some(trimmed) = monkeyshell_config::sanitize_profile_name(&name) else {
            return;
        };
        let mut snapshot = self.config.clone();
        snapshot.active_profile = None;
        if monkeyshell_config::save_profile(&self.profiles_dir, &trimmed, &snapshot).is_ok() {
            self.config.active_profile = Some(trimmed);
        }
    }

    pub(crate) fn activate_profile(&mut self, name: &str) {
        let Some(profile) = monkeyshell_config::load_profile(&self.profiles_dir, name) else {
            return;
        };
        self.config.font_family = profile.font_family;
        let new_font_size = monkeyshell_config::clamp_font_size(profile.font_size);
        self.apply_font_size_change(new_font_size);
        self.config.colors = profile.colors;
        self.config.appearance = profile.appearance;
        self.apply_colors_change();
        self.apply_appearance_change();
        self.config.active_profile = Some(name.to_string());
    }

    pub(crate) fn rename_profile(&mut self, from: &str, to: &str) {
        let Some(to) = monkeyshell_config::sanitize_profile_name(to) else {
            return;
        };
        if to == from {
            return;
        }
        if monkeyshell_config::rename_profile(&self.profiles_dir, from, &to).is_ok()
            && self.config.active_profile.as_deref() == Some(from)
        {
            self.config.active_profile = Some(to);
        }
    }

    pub(crate) fn delete_profile(&mut self, name: &str) {
        let _ = monkeyshell_config::delete_profile(&self.profiles_dir, name);
        if self.config.active_profile.as_deref() == Some(name) {
            self.config.active_profile = None;
        }
        if self.profile_rename_target.as_deref() == Some(name) {
            self.profile_rename_target = None;
        }
    }

    pub(crate) fn alloc_pane_id(&mut self) -> PaneId {
        self.next_pane_id += 1;
        PaneId::new(self.next_pane_id)
    }

    pub(crate) fn next_tab_label(&mut self) -> String {
        self.next_tab_number += 1;
        self.next_tab_number.to_string()
    }

    pub(crate) fn pane_rects_for_active_tab(&self, width: f32, height: f32) -> HashMap<PaneId, PixelRect> {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return HashMap::new();
        };
        let window_rect = window_rect_below_tab_bar(self.chrome_cell_size.1, width, height);
        compute_rects(&tab.root, window_rect, tab.zoomed)
    }

    pub(crate) fn pane_content_rect(&self, pane_id: PaneId, width: f32, height: f32) -> Option<PixelRect> {
        let rects = self.pane_rects_for_active_tab(width, height);
        let rect = rects.get(&pane_id)?;
        let terminal = pane_titles::terminal_rect_below_title(*rect, self.pane_title_height());
        Some(inset_rect(terminal, monkeyshell_renderer::CONTENT_PADDING_PX))
    }

    pub(crate) fn pane_content_origin(
        &self,
        pane_id: PaneId,
        width: f32,
        height: f32,
    ) -> Option<(f64, f64)> {
        let content_rect = self.pane_content_rect(pane_id, width, height)?;
        Some((content_rect.x as f64, content_rect.y as f64))
    }

    pub(crate) fn send_mouse_button_report(
        &mut self,
        pane_id: PaneId,
        button_code: u16,
        pressed: bool,
    ) -> bool {
        let (x, y) = self.mouse_pos;
        let Some(window_size) = self.window.as_ref().map(|w| w.inner_size()) else {
            return false;
        };
        let Some((origin_x, origin_y)) =
            self.pane_content_origin(pane_id, window_size.width as f32, window_size.height as f32)
        else {
            return false;
        };
        let cell_size = self.cell_size;
        let modifiers = self.modifiers;
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return false;
        };
        let eligible = if pressed {
            pane.vt.mouse_reporting_active()
        } else {
            pane.reporting_mouse_button == Some(button_code)
        };
        if !eligible {
            return false;
        }
        let (row, col, _) = pixel_to_cell(x - origin_x, y - origin_y, cell_size, pane.rows, pane.cols);
        let kind = if pressed { MouseReportKind::Press } else { MouseReportKind::Release };
        if let Some(bytes) =
            mouse_report_bytes(pane.vt.sgr_mouse_mode_active(), button_code, kind, col, row, modifiers)
        {
            pane.queue_write(&bytes);
        }
        if pressed {
            pane.reporting_mouse_button = Some(button_code);
            pane.last_reported_mouse_cell = Some((row, col));
        } else {
            pane.reporting_mouse_button = None;
            pane.last_reported_mouse_cell = None;
        }
        true
    }

    pub(crate) fn focused_pane_content_rect(&self, width: f32, height: f32) -> Option<PixelRect> {
        let pane_id = self.tabs.get(self.active_tab).map(|tab| tab.focused)?;
        self.pane_content_rect(pane_id, width, height)
    }

    pub(crate) fn focused_pane_content_origin(&self, width: f32, height: f32) -> Option<(f64, f64)> {
        let content_rect = self.focused_pane_content_rect(width, height)?;
        Some((content_rect.x as f64, content_rect.y as f64))
    }

    pub(crate) fn tick_selection_autoscroll_with_size(&mut self, width: f32, height: f32) -> bool {
        let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return false;
        };
        let Some(content_rect) = self.focused_pane_content_rect(width, height) else {
            return false;
        };
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return false;
        };
        if !pane.mouse_button_down || pane.vt.alt_screen_active() {
            pane.autoscroll_accumulator = 0.0;
            return false;
        }

        let (_, mouse_y) = self.mouse_pos;
        let direction = if mouse_y < content_rect.y as f64 {
            1
        } else if mouse_y > (content_rect.y + content_rect.height) as f64 && pane.vt.is_scrolled_back() {
            -1
        } else {
            pane.autoscroll_accumulator = 0.0;
            return false;
        };

        pane.autoscroll_accumulator += AUTOSCROLL_LINES_PER_SEC * (WAIT_MS as f64 / 1000.0);
        let mut scrolled = false;
        while pane.autoscroll_accumulator >= 1.0 {
            pane.autoscroll_accumulator -= 1.0;
            pane.vt.scroll(Scroll::Delta(direction));
            scrolled = true;
        }
        if !scrolled {
            return false;
        }

        let (mouse_x, mouse_y) = self.mouse_pos;
        let (row, col, edge) = pixel_to_cell(
            mouse_x - content_rect.x as f64,
            mouse_y - content_rect.y as f64,
            self.cell_size,
            pane.rows,
            pane.cols,
        );
        pane.vt.update_selection(row, col, edge);
        true
    }

    pub(crate) fn tick_selection_autoscroll(&mut self) -> bool {
        let Some(window) = self.window.as_ref() else {
            return false;
        };
        let size = window.inner_size();
        self.tick_selection_autoscroll_with_size(size.width as f32, size.height as f32)
    }

    pub(crate) fn compute_hovered_url_span(&self, x: f64, y: f64) -> Option<(PaneId, u16, u16, u16)> {
        if !self.modifiers.control_key() || !self.config.features.clickable_urls {
            return None;
        }
        let window = self.window.as_ref()?;
        let size = window.inner_size();
        let (origin_x, origin_y) = self.focused_pane_content_origin(size.width as f32, size.height as f32)?;
        let pane_id = self.tabs.get(self.active_tab).map(|tab| tab.focused)?;
        let pane = self.panes.get(&pane_id)?;
        let (row, col, _) = pixel_to_cell(x - origin_x, y - origin_y, self.cell_size, pane.rows, pane.cols);
        let (start, end) = pane.vt.url_span_at(row, col)?;
        Some((pane_id, row, start, end))
    }

    pub(crate) fn update_hovered_url(&mut self, x: f64, y: f64) {
        let new_hover = self.compute_hovered_url_span(x, y);
        if new_hover != self.hovered_url {
            if let Some(window) = self.window.as_ref() {
                let icon = if new_hover.is_some() {
                    winit::window::CursorIcon::Pointer
                } else {
                    winit::window::CursorIcon::Default
                };
                window.set_cursor(icon);
            }
            self.hovered_url = new_hover;
        }
    }

            if status != pane.last_notified_agent_status {
                pane.agent_status_since = Instant::now();
            }
    pub(crate) fn pane_id_at(&self, x: f64, y: f64, width: f32, height: f32) -> Option<PaneId> {
        let rects = self.pane_rects_for_active_tab(width, height);
        layout::hit_test_pane(&rects, x as f32, y as f32)
            .or_else(|| self.tabs.get(self.active_tab).map(|tab| tab.focused))
    }

    pub(crate) fn pane_with_mouse_button_held(&self, button_code: u16) -> Option<PaneId> {
        let tab = self.tabs.get(self.active_tab)?;
        tab.panes
            .iter()
            .copied()
            .find(|id| self.panes.get(id).is_some_and(|pane| pane.reporting_mouse_button == Some(button_code)))
    }

    pub(crate) fn pane_with_local_selection_held(&self) -> Option<PaneId> {
        let tab = self.tabs.get(self.active_tab)?;
        tab.panes.iter().copied().find(|id| self.panes.get(id).is_some_and(|pane| pane.mouse_button_down))
    }

    pub(crate) fn pane_id_under_or_focused(&self, x: f64, y: f64) -> Option<PaneId> {
        let Some(window) = self.window.as_ref() else {
            return self.tabs.get(self.active_tab).map(|tab| tab.focused);
        };
        let size = window.inner_size();
        self.pane_id_at(x, y, size.width as f32, size.height as f32)
    }

    pub(crate) fn focus_pane_at_with_size(&mut self, x: f64, y: f64, width: f32, height: f32) {
        let rects = self.pane_rects_for_active_tab(width, height);
        let Some(hit_pane) = layout::hit_test_pane(&rects, x as f32, y as f32) else {
            return;
        };
        if let Some(tab) = self.tabs.get_mut(self.active_tab)
            && tab.focused != hit_pane
        {
            tab.focused = hit_pane;
            self.layout_dirty = true;
        }
    }

    pub(crate) fn focus_pane_at(&mut self, x: f64, y: f64) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let size = window.inner_size();
        self.focus_pane_at_with_size(x, y, size.width as f32, size.height as f32);
    }

    pub(crate) fn handle_tab_bar_click_with_width(&mut self, x: f64, y: f64, width: f32) {
        let bar =
            self.tab_bar_for(width);
        if let Some(index) = crate::tab_bar::tab_bar_toolbar_hit_test(&bar, x, y) {
            let action = bar.toolbar[index].action;
            self.run_toolbar_action(action);
            return;
        }
        if tab_bar_new_tab_button_hit_test(&bar, x, y) {
            self.new_tab();
            return;
        }
        if let Some(index) = tab_bar_close_button_hit_test(&bar, x, y) {
            self.request_close_tab(index);
            return;
        }
        if let Some(index) = tab_bar_tab_hit_test(&bar, x, y) {
            let now = Instant::now();
            let count = next_click_count(self.last_tab_bar_click, now, x, y);
            self.last_tab_bar_click = Some((now, x, y, count));
            if count >= 2 {
                self.open_tab_rename(index);
                return;
            }
            if index != self.active_tab {
                self.active_tab = index;
                self.layout_dirty = true;
            }
            self.dragging_tab = Some(index);
        }
    }

    pub(crate) fn handle_tab_drag_with_width(&mut self, dragging_index: usize, x: f64, y: f64, width: f32) {
        let bar =
            self.tab_bar_for(width);
        let Some(target_index) = tab_bar_tab_hit_test(&bar, x, y) else {
            return;
        };
        if target_index == dragging_index {
            return;
        }
        self.tabs.swap(dragging_index, target_index);
        if self.active_tab == dragging_index {
            self.active_tab = target_index;
        } else if self.active_tab == target_index {
            self.active_tab = dragging_index;
        }
        self.dragging_tab = Some(target_index);
        self.layout_dirty = true;
    }

    pub(crate) fn handle_tab_drag(&mut self, dragging_index: usize, x: f64, y: f64) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let size = window.inner_size();
        self.handle_tab_drag_with_width(dragging_index, x, y, size.width as f32);
    }

    pub(crate) fn close_tab(&mut self, tab_index: usize) {
        let Some(tab) = self.tabs.get(tab_index) else {
            return;
        };
        for pane_id in tab.panes.clone() {
            self.panes.remove(&pane_id);
        }
        self.tabs.remove(tab_index);
        if !self.tabs.is_empty() {
            self.active_tab = self.active_tab.min(self.tabs.len() - 1);
        }
        self.layout_dirty = true;
    }

    pub(crate) fn handle_tab_bar_click(&mut self, x: f64, y: f64) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let size = window.inner_size();
        self.handle_tab_bar_click_with_width(x, y, size.width as f32);
    }

    fn relayout_pane_rect(pane: &mut Pane, rect: PixelRect, title_height: f32) {
        let terminal = pane_titles::terminal_rect_below_title(rect, title_height);
        let content_rect = inset_rect(terminal, monkeyshell_renderer::CONTENT_PADDING_PX);
        let (rows, cols) =
            size_to_grid(content_rect.width as u32, content_rect.height as u32, pane.cell_size);
        if (rows, cols) != (pane.rows, pane.cols) {
            pane.rows = rows;
            pane.cols = cols;
            pane.vt.resize(rows, cols);
            pane.pty.resize(rows, cols);
        }
    }

    pub(crate) fn relayout_active_tab(&mut self, width: f32, height: f32) {
        let rects = self.pane_rects_for_active_tab(width, height);
        let title_height = self.pane_title_height();
        for (pane_id, rect) in rects {
            if let Some(pane) = self.panes.get_mut(&pane_id) {
                Self::relayout_pane_rect(pane, rect, title_height);
            }
        }
    }

    pub(crate) fn relayout_active_tab_to_window(&mut self) {
        if let Some(window) = self.window.as_ref() {
            let size = window.inner_size();
            self.relayout_active_tab(size.width as f32, size.height as f32);
        }
    }

    pub(crate) fn split_focused(&mut self, orientation: layout::Orientation) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let focused = tab.focused;
        let (rows, cols) = self
            .panes
            .get(&focused)
            .map(|pane| (pane.rows, pane.cols))
            .unwrap_or((24, 80));
        let cwd = self.spawn_cwd();
        let Ok(mut new_pane) = Pane::spawn_in(rows, cols, &self.config, cwd.as_deref()) else {
            return;
        };
        new_pane.font_size = self.config.font_size;
        new_pane.cell_size = self.cell_size;
        let new_id = self.alloc_pane_id();
        self.panes.insert(new_id, new_pane);
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            self.panes.remove(&new_id);
            return;
        };
        if !tab.root.split(focused, orientation, new_id) {
            self.panes.remove(&new_id);
            return;
        }
        tab.panes = tab.root.panes();
        tab.focused = new_id;
        tab.zoomed = None;
        self.layout_dirty = true;
        self.relayout_active_tab_to_window();
    }

    pub(crate) fn tab_has_foreground_job(&self, index: usize) -> bool {
        self.tabs
            .get(index)
            .is_some_and(|tab| tab.panes.iter().any(|id| self.panes.get(id).is_some_and(|p| p.pty.has_foreground_job())))
    }

    fn open_close_confirm(&mut self, request: CloseRequest) {
        self.pending_close = Some(request);
        self.close_dont_ask_again = false;
        self.pending_close_dirty = true;
    }

    pub(crate) fn request_close_tab(&mut self, index: usize) {
        if self.config.terminal.confirm_close_running && self.tab_has_foreground_job(index) {
            self.open_close_confirm(CloseRequest::Tab(index));
        } else {
            self.close_tab(index);
        }
    }

    pub(crate) fn any_tab_has_foreground_job(&self) -> bool {
        (0..self.tabs.len()).any(|index| self.tab_has_foreground_job(index))
    }

    pub(crate) fn close_other_tabs(&mut self, keep: usize) {
        if keep >= self.tabs.len() {
            return;
        }
        for index in (0..self.tabs.len()).rev() {
            if index != keep {
                self.close_tab(index);
            }
        }
        self.active_tab = 0;
        self.layout_dirty = true;
    }

    pub(crate) fn request_close_other_tabs(&mut self, keep: usize) {
        let busy = self.config.terminal.confirm_close_running
            && (0..self.tabs.len()).any(|index| index != keep && self.tab_has_foreground_job(index));
        if busy {
            self.open_close_confirm(CloseRequest::OtherTabs(keep));
        } else {
            self.close_other_tabs(keep);
        }
    }

    pub(crate) fn perform_key_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::ClosePane => self.request_close_focused_pane(),
            other => self.perform_key_action_without_loop(other),
        }
    }

    pub(crate) fn perform_key_action_without_loop(&mut self, action: KeyAction) {
        let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return;
        };
        if !self.panes.contains_key(&pane_id) {
            return;
        }
        match action {
            KeyAction::CopySelection => {
                if let Some(pane) = self.panes.get(&pane_id)
                    && let Some(text) = pane.vt.selected_text().filter(|t| !t.is_empty())
                {
                    copy_to_clipboard(&mut self.clipboard, &text);
                }
            }
            KeyAction::PasteClipboard => {
                if let Some(text) = read_clipboard(&mut self.clipboard)
                    && let Some(pane) = self.panes.get_mut(&pane_id)
                {
                    if pane.vt.has_selection() {
                        pane.vt.clear_selection();
                        self.selection_dirty = true;
                    }
                    if pane.vt.is_scrolled_back() {
                        pane.vt.scroll(Scroll::Bottom);
                        self.scroll_dirty = true;
                    }
                    let payload = paste_payload(pane.vt.bracketed_paste_active(), &text);
                    pane.queue_write(&payload);
                }
            }
            KeyAction::ClosePane => {}
            KeyAction::OpenPreferences => self.open_preferences(),
            KeyAction::SplitVertical => self.split_focused(layout::Orientation::Vertical),
            KeyAction::SplitHorizontal => self.split_focused(layout::Orientation::Horizontal),
            KeyAction::ToggleZoom => self.toggle_zoom_focused(),
            KeyAction::NewTab => self.new_tab(),
            KeyAction::ToggleBroadcast => self.cycle_broadcast_mode(),
            KeyAction::ToggleBroadcastGroupMember => self.toggle_broadcast_group_member(pane_id),
            KeyAction::OpenSearch => self.open_search(),
            KeyAction::NextTab => self.switch_tab_relative(1),
            KeyAction::PrevTab => self.switch_tab_relative(-1),
            KeyAction::RenameTab => self.rename_active_tab(),
            KeyAction::MoveTabLeft => self.move_active_tab(-1),
            KeyAction::MoveTabRight => self.move_active_tab(1),
            KeyAction::ClearScrollback => self.clear_focused_scrollback(),
            KeyAction::SelectAll => self.select_all_in_focused(),
            KeyAction::ZoomIn => {
                self.zoom_focused_pane_by(1.0);
            }
            KeyAction::ZoomOut => {
                self.zoom_focused_pane_by(-1.0);
            }
            KeyAction::ZoomReset => {
                self.reset_focused_pane_zoom();
            }
            KeyAction::AskClaude => self.ask_claude(),
            KeyAction::OpenPalette => self.open_palette(),
            KeyAction::ShowChanges => self.open_changes(),
            KeyAction::PrevPrompt => self.jump_to_prompt(monkeyshell_vt::PromptDirection::Previous),
            KeyAction::NextPrompt => self.jump_to_prompt(monkeyshell_vt::PromptDirection::Next),
            KeyAction::CopyLastOutput => self.copy_last_output(),
            KeyAction::SelectLastOutput => self.select_last_output(),
            KeyAction::ShowAgents => self.open_agents(),
        }
    }

    pub(crate) fn ask_claude(&mut self) {
        if !self.config.claude.enabled {
            return;
        }
        let Some(pane) = self.tabs.get(self.active_tab).and_then(|tab| self.panes.get(&tab.focused)) else {
            return;
        };
        self.context_menu = None;
        self.context_menu_dirty = true;
        self.claude_open = true;
        self.claude_dirty = true;
        self.claude_text.clear();
        self.claude_title = "Claude".to_string();
        self.claude_model = None;
        self.claude_usage = None;
        self.claude_started = None;
        self.claude_finished_ms = None;
        self.plugin_target = None;
        self.claude_compose = None;
        if let Some(run) = self.claude_run.take() {
            run.cancel();
        }
        if !monkeyshell_panel::binary_is_available(&self.claude_binary) {
            self.claude_status = Some(ClaudeStatus::Failed(CLAUDE_NOT_FOUND_MESSAGE.to_string()));
            return;
        }
        match claude_context_for(pane) {
            Some((text, exit_code)) => {
                if self.config.claude.confirm_before_send {
                    self.claude_compose = Some(ClaudeCompose {
                        question: String::new(),
                        text,
                        exit_code,
                        request_focus: true,
                        include_last: true,
                    });
                } else {
                    self.start_claude_run(&text, exit_code, "", true);
                }
            }
            None if self.config.claude.confirm_before_send => {
                self.claude_compose = Some(ClaudeCompose {
                    question: String::new(),
                    text: String::new(),
                    exit_code: None,
                    request_focus: true,
                    include_last: true,
                });
            }
            None => {
                self.claude_status = Some(ClaudeStatus::Failed(CLAUDE_NOTHING_TO_EXPLAIN.to_string()));
            }
        }
    }

    fn start_claude_run(&mut self, text: &str, exit_code: Option<i32>, question: &str, include_block: bool) {
        let prompt = monkeyshell_panel::build_prompt(
            text,
            exit_code,
            &self.config.claude.reply_language,
            question,
            include_block,
        );
        self.claude_run = Some(monkeyshell_panel::ClaudeRun::start(
            &self.claude_binary,
            &prompt,
            self.config.claude.effective_model(),
        ));
        self.claude_started = Some(Instant::now());
        self.claude_status = Some(ClaudeStatus::Running);
    }

    pub(crate) fn send_claude_compose(&mut self) {
        if !self.claude_compose.as_ref().is_some_and(ClaudeCompose::can_send) {
            return;
        }
        let Some(compose) = self.claude_compose.take() else {
            return;
        };
        self.start_claude_run(&compose.text, compose.exit_code, &compose.question, compose.include_last);
        self.claude_dirty = true;
    }

    pub(crate) fn claude_compose_key(&mut self, key: &Key) -> bool {
        if self.claude_compose.is_none() {
            return false;
        }
        match key {
            Key::Named(NamedKey::Enter) if !self.modifiers.shift_key() => {
                self.send_claude_compose();
                true
            }
            Key::Named(NamedKey::Escape) => {
                self.close_claude_panel();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn claude_elapsed_ms(&self) -> Option<u64> {
        self.claude_finished_ms
            .or_else(|| self.claude_started.map(|started| started.elapsed().as_millis() as u64))
    }

    pub(crate) fn freeze_claude_timer(&mut self) {
        if self.claude_finished_ms.is_none() {
            self.claude_finished_ms = self.claude_started.map(|started| started.elapsed().as_millis() as u64);
        }
    }

    pub(crate) fn reset_claude_stats(&mut self) {
        self.claude_model = None;
        self.claude_usage = None;
        self.claude_started = None;
        self.claude_finished_ms = None;
    }

    pub(crate) fn close_claude_panel(&mut self) {
        if let Some(run) = self.claude_run.take() {
            run.cancel();
        }
        self.claude_open = false;
        self.claude_compose = None;
        self.claude_status = None;
        self.claude_dirty = true;
    }

    pub(crate) fn poll_claude(&mut self) -> bool {
        let Some(run) = self.claude_run.as_ref() else {
            return false;
        };
        let events = run.poll();
        if events.is_empty() {
            return false;
        }
        for event in events {
            match event {
                monkeyshell_panel::ClaudeEvent::Chunk(text) => self.claude_text.push_str(&text),
                monkeyshell_panel::ClaudeEvent::Model(name) => self.claude_model = Some(name),
                monkeyshell_panel::ClaudeEvent::Usage(usage) => self.claude_usage = Some(usage),
                monkeyshell_panel::ClaudeEvent::Finished { success } => {
                    let from_plugin = self.plugin_target.is_some();
                    self.claude_status = Some(if success {
                        ClaudeStatus::Done
                    } else if from_plugin {
                        ClaudeStatus::Failed(tr("ask.failed_plugin").to_string())
                    } else {
                        ClaudeStatus::Failed(tr("ask.failed_claude").to_string())
                    });
                    if success {
                        self.deliver_plugin_output();
                    } else if from_plugin {
                        self.plugin_target = None;
                        self.claude_open = true;
                    }
                    self.freeze_claude_timer();
                    self.claude_run = None;
                }
                monkeyshell_panel::ClaudeEvent::Failed(message) => {
                    self.claude_status = Some(ClaudeStatus::Failed(message));
                    if self.plugin_target.take().is_some() {
                        self.claude_open = true;
                    }
                    self.freeze_claude_timer();
                    self.claude_run = None;
                }
            }
            if self.claude_run.is_none() {
                break;
            }
        }
        self.claude_dirty = true;
        true
    }

    pub(crate) fn request_quit(&mut self) {
        if self.config.terminal.confirm_close_running && self.any_tab_has_foreground_job() {
            self.open_close_confirm(CloseRequest::Window);
        } else {
            self.quit_requested = true;
        }
    }

    pub(crate) fn request_close_focused_pane(&mut self) {
        let Some(focused) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return;
        };
        if self.config.terminal.confirm_close_running
            && self.panes.get(&focused).is_some_and(|pane| pane.pty.has_foreground_job())
        {
            self.open_close_confirm(CloseRequest::Pane(focused));
        } else {
            self.close_focused_pane();
        }
    }

    pub(crate) fn confirm_pending_close(&mut self) {
        let Some(request) = self.pending_close.take() else {
            return;
        };
        self.pending_close_dirty = true;
        if std::mem::take(&mut self.close_dont_ask_again) {
            self.config.terminal.confirm_close_running = false;
            let _ = self.config.save(&self.config_path);
        }
        match request {
            CloseRequest::Tab(index) => self.close_tab(index),
            CloseRequest::OtherTabs(keep) => self.close_other_tabs(keep),
            CloseRequest::Window => self.quit_requested = true,
            CloseRequest::Pane(pane_id) => {
                self.close_pane(pane_id);
                if !self.tabs.is_empty() {
                    self.layout_dirty = true;
                    self.relayout_active_tab_to_window();
                }
            }
        }
    }

    pub(crate) fn cancel_pending_close(&mut self) {
        self.pending_close = None;
        self.close_dont_ask_again = false;
        self.pending_close_dirty = true;
    }

    pub(crate) fn close_focused_pane(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let focused = tab.focused;
        self.close_pane(focused);
        if self.tabs.is_empty() {
            self.quit_requested = true;
            return;
        }
        self.layout_dirty = true;
        self.relayout_active_tab_to_window();
    }

    pub(crate) fn toggle_zoom_focused(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let focused = tab.focused;
        tab.zoomed = layout::toggle_zoom(tab.zoomed, focused);
        self.layout_dirty = true;
        self.relayout_active_tab_to_window();
    }

    pub(crate) fn navigate_focus_with_size(&mut self, direction: layout::Direction, width: f32, height: f32) {
        let rects = self.pane_rects_for_active_tab(width, height);
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let focused = tab.focused;
        let Some(next) = layout::navigate(&rects, focused, direction) else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        tab.focused = next;
        self.layout_dirty = true;
    }

    pub(crate) fn navigate_focus(&mut self, direction: layout::Direction) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let size = window.inner_size();
        self.navigate_focus_with_size(direction, size.width as f32, size.height as f32);
    }

    pub(crate) fn new_tab(&mut self) {
        let current_pane = self.tabs.get(self.active_tab).map(|tab| tab.focused);
        let (rows, cols) = current_pane
            .and_then(|id| self.panes.get(&id))
            .map(|pane| (pane.rows, pane.cols))
            .unwrap_or((24, 80));
        let cwd = self.spawn_cwd();
        let Ok(mut new_pane) = Pane::spawn_in(rows, cols, &self.config, cwd.as_deref()) else {
            return;
        };
        new_pane.font_size = self.config.font_size;
        new_pane.cell_size = self.cell_size;
        let pane_id = self.alloc_pane_id();
        self.panes.insert(pane_id, new_pane);
        let name = self.next_tab_label();
        self.tabs.push(Tab::single_pane(name, pane_id));
        self.active_tab = self.tabs.len() - 1;
        self.layout_dirty = true;
        self.relayout_active_tab_to_window();
    }

    pub(crate) fn layouts_dir(&self) -> PathBuf {
        layouts_dir_for(&self.config_path)
    }

    pub(crate) fn save_current_layout_as(&mut self, name: String) {
        let layout = saved_layouts::capture_layout(name, &self.tabs, &|id| {
            self.panes.get(&id).and_then(|pane| pane.vt.cwd()).map(str::to_string)
        });
        let _ = saved_layouts::save_layout(&self.layouts_dir(), &layout);
    }

    pub(crate) fn load_saved_layout(&mut self, name: &str) {
        let dir = self.layouts_dir();
        let Ok(saved) = saved_layouts::load_layout(&dir, name) else {
            return;
        };
        let (rows, cols) = self
            .tabs
            .get(self.active_tab)
            .map(|tab| tab.focused)
            .and_then(|id| self.panes.get(&id))
            .map(|pane| (pane.rows, pane.cols))
            .unwrap_or((24, 80));
        let pre_existing_pane_ids: std::collections::HashSet<PaneId> = self.panes.keys().copied().collect();
        let first_new_index = self.tabs.len();
        for saved_tab in &saved.tabs {
            let Ok(tab) = saved_layouts::spawn_tab(
                saved_tab,
                rows,
                cols,
                &self.config,
                &mut self.next_pane_id,
                &mut self.panes,
            ) else {
                break;
            };
            self.tabs.push(tab);
        }
        let default_font_size = self.config.font_size;
        let default_cell_size = self.cell_size;
        for (id, pane) in self.panes.iter_mut() {
            if !pre_existing_pane_ids.contains(id) {
                pane.font_size = default_font_size;
                pane.cell_size = default_cell_size;
            }
        }
        if self.tabs.len() > first_new_index {
            self.active_tab = first_new_index;
            self.layout_dirty = true;
            self.relayout_active_tab_to_window();
        }
    }

    pub(crate) fn open_agent_worktrees(&mut self) {
        self.preferences_section = PreferencesSection::Agents;
        self.open_preferences();
    }

    pub(crate) fn focused_pane_cwd(&self) -> PathBuf {
        self.tabs
            .get(self.active_tab)
            .map(|tab| tab.focused)
            .and_then(|id| self.panes.get(&id))
            .and_then(|pane| pane.vt.cwd())
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub(crate) fn request_agent_worktree(&mut self, branch: &str, task_description: &str) {
        self.agent_worktree_error = None;
        let start_dir = self.focused_pane_cwd();
        match agent_worktree::create_agent_worktree(&start_dir, branch) {
            Ok(entry) => {
                self.open_pane_for_worktree(entry.path, task_description);
                self.agent_branch_input.clear();
                self.agent_task_input.clear();
            }
            Err(err) => {
                self.agent_worktree_error = Some(err.to_string());
            }
        }
    }

    pub(crate) fn open_pane_for_worktree(&mut self, worktree_path: PathBuf, task_description: &str) {
        let (rows, cols) = self
            .tabs
            .get(self.active_tab)
            .map(|tab| tab.focused)
            .and_then(|id| self.panes.get(&id))
            .map(|pane| (pane.rows, pane.cols))
            .unwrap_or((24, 80));
        let Ok(mut new_pane) = Pane::spawn_in(rows, cols, &self.config, Some(worktree_path.as_path())) else {
            self.agent_worktree_error =
                Some(tr_args("agents.open_pane_failed", &[("path", &worktree_path.display().to_string())]));
            return;
        };
        new_pane.font_size = self.config.font_size;
        new_pane.cell_size = self.cell_size;
        if !task_description.is_empty() {
            let keystrokes = agent_worktree::claude_launch_keystrokes(task_description);
            new_pane.queue_write(&keystrokes);
        }
        let pane_id = self.alloc_pane_id();
        self.panes.insert(pane_id, new_pane);
        let name = self.next_tab_label();
        self.tabs.push(Tab::single_pane(name, pane_id));
        self.active_tab = self.tabs.len() - 1;
        self.layout_dirty = true;
        self.relayout_active_tab_to_window();
    }

    pub(crate) fn cycle_broadcast_mode(&mut self) {
        self.broadcast_mode = self.broadcast_mode.next();
        self.layout_dirty = true;
    }

    pub(crate) fn toggle_broadcast_group_member(&mut self, pane_id: PaneId) {
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return;
        };
        pane.broadcast_group_member = !pane.broadcast_group_member;
        self.layout_dirty = true;
    }

    pub(crate) fn write_to_tab_panes(&mut self, bytes: &[u8]) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let focused = tab.focused;
        let pane_ids: Vec<PaneId> = match self.broadcast_mode {
            BroadcastMode::Off => return,
            BroadcastMode::All => tab.panes.clone(),
            BroadcastMode::Group => {
                if !self.panes.get(&focused).is_some_and(|pane| pane.broadcast_group_member) {
                    return;
                }
                tab.panes
                    .iter()
                    .copied()
                    .filter(|id| self.panes.get(id).is_some_and(|pane| pane.broadcast_group_member))
                    .collect()
            }
        };
        for id in pane_ids {
            if let Some(pane) = self.panes.get_mut(&id) {
                pane.queue_write(bytes);
            }
        }
    }

    pub(crate) fn pump_pty(&mut self) -> bool {
        let mut dirty = false;
        let mut osc52_clipboard_copy: Option<String> = None;
        let mut bell_rung = false;
        let focused_pane = self.tabs.get(self.active_tab).map(|tab| tab.focused);
        let mut long_command_notices: Vec<crate::long_command::LongCommandNotice> = Vec::new();
        let mut agent_notices: Vec<(Option<String>, AgentStatus)> = Vec::new();
        let detect_now = Instant::now();
        for (pane_id, pane) in self.panes.iter_mut() {
            pane.refresh_agent(&self.config.agents, detect_now);
            pane.flush_pending_write();
            let mut buf = [0u8; PTY_READ_CHUNK_SIZE];
            for _ in 0..MAX_PTY_READS_PER_TICK {
                match pane.pty.read(&mut buf) {
                    Ok(0) => break, // child exited; nothing more to read right now
                    Ok(n) => {
                        pane.vt.feed(&buf[..n]);
                        crate::terminal_behavior::scroll_for_output(&mut pane.vt, &self.config.terminal);
                        if pane.vt.bell_rung() {
                            bell_rung = true;
                            if self.config.terminal.bell.visual {
                                pane.bell_flash_started = Some(Instant::now());
                            }
                        }
                        let pending_writes = pane.vt.take_pending_writes();
                        if !pending_writes.is_empty() {
                            pane.queue_write(&pending_writes);
                        }
                        if let Some(text) = pane.vt.take_osc52_clipboard_copy() {
                            osc52_clipboard_copy = Some(text);
                        }
                        if !pane.vt.sync_update_held() {
                            dirty = true;
                        }
                    }
                    Err(_) => break, // WouldBlock (no data yet) or a real I/O error either way
                }
            }
            let held_now = pane.vt.sync_update_held();
            if pane.sync_update_was_held && !held_now {
                dirty = true;
            }
            pane.sync_update_was_held = held_now;
            let status = pane.agent_status();
            if should_fire_agent_status_notification(
                self.config.features.agent_notifications,
                pane.last_notified_agent_status,
                status,
            ) {
                agent_notices.push((pane.vt.title().map(str::to_string), status));
            }
            pane.last_notified_agent_status = status;
            for block in pane.vt.take_finished_blocks() {
                let features = &self.config.features;
                if crate::long_command::should_notify_long_command(
                    features.long_command_notifications,
                    features.long_command_seconds,
                    block.duration(),
                    self.window_focused,
                    focused_pane == Some(*pane_id),
                ) && let Some(duration) = block.duration()
                {
                    let command = pane.vt.block_command(block.start_line);
                    long_command_notices.push(crate::long_command::build_notice(
                        command.as_deref(),
                        block.exit_code,
                        duration,
                    ));
                }
            }
        }
        if bell_rung {
            let actions = self.bell_limiter.decide(self.config.terminal.bell, self.window_focused, Instant::now());
            if actions.audible {
                crate::bell::play_system_bell();
            }
            if actions.urgent
                && let Some(window) = self.window
            {
                window.request_user_attention(Some(winit::window::UserAttentionType::Informational));
            }
        }
        for (title, status) in agent_notices {
            let name = title.clone().unwrap_or_else(|| monkeyshell_ui::tr("agent.pane_fallback").to_string());
            let body = monkeyshell_ui::tr_args("agent.notice.body", &[("name", &name), ("status", agent_status_text(status))]);
            let kind = match status {
                AgentStatus::Blocked => ToastKind::Warning,
                AgentStatus::Error => ToastKind::Error,
                AgentStatus::Done => ToastKind::Success,
                _ => ToastKind::Info,
            };
            self.notify(kind, monkeyshell_ui::tr("agent.notice.title"), &body, || notify_agent_status_change(title.as_deref(), status));
        }
        for notice in &long_command_notices {
            let kind = if notice.failed { ToastKind::Error } else { ToastKind::Success };
            self.notify(kind, &notice.title, &notice.body, || crate::long_command::send_notice(notice));
        }
        if let Some(text) = osc52_clipboard_copy {
            copy_to_clipboard(&mut self.clipboard, &text);
        }
        dirty
    }

    /// Reaps panes whose child process has already exited: drops their
    /// `Pty`/`Vt`, removes them from their tab's split tree (collapsing the
    /// tree the same way an explicit `Ctrl+Shift+W` close would), and closes
    /// the tab when its last pane is gone. Closing the last tab leaves
    /// `self.tabs` empty, which the caller takes as "exit the app" — same
    /// end-to-end behavior as today's single pty/vt exiting.
    pub(crate) fn reap_exited_panes(&mut self) {
        let exited: Vec<(PaneId, i32)> = self
            .panes
            .iter_mut()
            .filter_map(|(id, pane)| {
                pane.pty.try_wait().map(|status| (*id, crate::terminal_behavior::exit_code_of(status)))
            })
            .collect();
        for (pane_id, code) in exited {
            let outcome = self
                .panes
                .get_mut(&pane_id)
                .map_or(crate::session::PaneExit::Close, |pane| pane.handle_exit(code, &self.config));
            match outcome {
                crate::session::PaneExit::Close => self.close_pane(pane_id),
                crate::session::PaneExit::Held | crate::session::PaneExit::Restarted => {
                    self.selection_dirty = true;
                }
            }
        }
    }

    pub(crate) fn close_pane(&mut self, pane_id: PaneId) {
        self.panes.remove(&pane_id);
        let Some(tab_index) = self.tabs.iter().position(|tab| tab.panes.contains(&pane_id)) else {
            return;
        };
        let tab = self.tabs.remove(tab_index);
        let before = tab.root.panes();
        if let Some(root) = tab.root.close(pane_id) {
            let panes = root.panes();
            let focused = if tab.focused == pane_id {
                let position = before.iter().position(|id| *id == pane_id).unwrap_or(0);
                let neighbour = if position > 0 { before[position - 1] } else { before.get(1).copied().unwrap_or(pane_id) };
                if panes.contains(&neighbour) { neighbour } else { panes.first().copied().unwrap_or(pane_id) }
            } else {
                tab.focused
            };
            let zoomed = tab.zoomed.filter(|zoomed_id| root.contains(*zoomed_id));
            self.tabs.insert(
                tab_index,
                Tab {
                    name: tab.name,
                    custom_name: tab.custom_name,
                    root,
                    panes,
                    focused,
                    zoomed,
                },
            );
        }
        if !self.tabs.is_empty() {
            self.active_tab = self.active_tab.min(self.tabs.len() - 1);
        }
    }

    pub(crate) fn find_pane(&self, pane_id: u64) -> Option<&Pane> {
        self.panes.get(&PaneId::new(pane_id))
    }

    pub(crate) fn find_pane_mut(&mut self, pane_id: u64) -> Option<&mut Pane> {
        self.panes.get_mut(&PaneId::new(pane_id))
    }

    pub(crate) fn control_list_tabs(&self) -> Value {
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(tab_id, tab)| {
                json!({
                    "tab_id": tab_id,
                    "name": tab.name,
                    "focused_pane_id": tab.focused.raw(),
                })
            })
            .collect();
        json!({ "ok": true, "result": { "tabs": tabs } })
    }

    pub(crate) fn control_list_panes(&self, tab_id: usize) -> Value {
        let Some(tab) = self.tabs.get(tab_id) else {
            return json!({ "ok": false, "error": "tab not found" });
        };
        let panes: Vec<Value> = tab
            .panes
            .iter()
            .filter_map(|pane_id| self.panes.get(pane_id).map(|pane| (pane_id, pane)))
            .map(|(pane_id, pane)| {
                json!({
                    "pane_id": pane_id.raw(),
                    "title": pane.vt.title(),
                    "agent_status": agent_status_label(pane.agent_status()),
                    "agent": pane.agent().map(|agent| agent.id.as_str()),
                    "agent_status_source": pane.agent_status_source().map(|source| source.label()),
                })
            })
            .collect();
        json!({ "ok": true, "result": { "panes": panes } })
    }

    pub(crate) fn control_read_pane(&self, pane_id: u64, lines: Option<usize>) -> Value {
        let Some(pane) = self.find_pane(pane_id) else {
            return json!({ "ok": false, "error": "pane not found" });
        };
        json!({ "ok": true, "result": { "text": pane.vt.recent_text(lines) } })
    }

    pub(crate) fn control_read_block(&self, pane_id: u64, block_id: i64) -> Value {
        let Some(pane) = self.find_pane(pane_id) else {
            return json!({ "ok": false, "error": "pane not found" });
        };
        let Some(block) = pane.vt.blocks().iter().find(|block| block.start_line == block_id).copied()
        else {
            return json!({ "ok": false, "error": "block not found" });
        };
        let text = pane.vt.block_text(block_id).unwrap_or_default();
        json!({ "ok": true, "result": {
            "text": text,
            "exit_code": block.exit_code,
            "in_progress": block.in_progress,
        } })
    }

    pub(crate) fn control_send_input(&mut self, pane_id: u64, bytes: &[u8]) -> Value {
        let external_input_flash_enabled = self.config.features.external_input_flash;
        let Some(pane) = self.find_pane_mut(pane_id) else {
            return json!({ "ok": false, "error": "pane not found" });
        };
        pane.queue_write(bytes);
        if external_input_flash_enabled {
            pane.external_input_flash_started = Some(Instant::now());
        }
        self.record_external_input_activity(pane_id, bytes.len());
        json!({ "ok": true, "result": {} })
    }

    pub(crate) fn record_external_input_activity(&mut self, pane_id: u64, byte_count: usize) {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        self.activity_log.push_back(ActivityLogEntry { timestamp_ms, pane_id, byte_count });
        if self.activity_log.len() > ACTIVITY_LOG_LIMIT {
            self.activity_log.pop_front();
        }
    }

    pub(crate) fn control_activity_log(&self) -> Value {
        let entries: Vec<Value> = self
            .activity_log
            .iter()
            .map(|entry| {
                json!({
                    "timestamp_ms": entry.timestamp_ms,
                    "pane_id": entry.pane_id,
                    "byte_count": entry.byte_count,
                })
            })
            .collect();
        json!({ "ok": true, "result": { "entries": entries } })
    }

    pub(crate) fn control_subscribe(&mut self, pane_id: u64, events: Sender<Value>) -> Value {
        let Some(pane) = self.find_pane(pane_id) else {
            return json!({ "ok": false, "error": "pane not found" });
        };
        let last_finished_block_count = finished_block_count(pane.vt.blocks());
        let last_status = pane.agent_status();
        self.control_subscriptions.push(ControlSubscription {
            pane_id: PaneId::new(pane_id),
            events,
            last_status,
            last_finished_block_count,
        });
        json!({ "ok": true, "result": {} })
    }

    pub(crate) fn handle_control_request(&mut self, request: ControlRequest) {
        match request {
            ControlRequest::ListTabs { reply } => {
                let _ = reply.send(self.control_list_tabs());
            }
            ControlRequest::ListPanes { tab_id, reply } => {
                let _ = reply.send(self.control_list_panes(tab_id));
            }
            ControlRequest::ReadPane { pane_id, lines, reply } => {
                let _ = reply.send(self.control_read_pane(pane_id, lines));
            }
            ControlRequest::ReadBlock { pane_id, block_id, reply } => {
                let _ = reply.send(self.control_read_block(pane_id, block_id));
            }
            ControlRequest::SendInput { pane_id, bytes, reply } => {
                let _ = reply.send(self.control_send_input(pane_id, &bytes));
            }
            ControlRequest::Subscribe { pane_id, ack, events } => {
                let response = self.control_subscribe(pane_id, events);
                let _ = ack.send(response);
            }
            ControlRequest::ActivityLog { reply } => {
                let _ = reply.send(self.control_activity_log());
            }
            ControlRequest::Ui { op, reply } => self.handle_ui_request(op, reply),
        }
    }

    pub(crate) fn drain_control_requests(&mut self) {
        let Some(server) = self.control_socket.as_ref() else {
            return;
        };
        let mut pending = Vec::new();
        while let Ok(request) = server.requests.try_recv() {
            pending.push(request);
        }
        for request in pending {
            self.handle_control_request(request);
        }
    }

    pub(crate) fn broadcast_control_events(&mut self) {
        if self.control_subscriptions.is_empty() {
            return;
        }
        let panes = &self.panes;
        self.control_subscriptions.retain_mut(|subscription| {
            let Some(pane) = panes.get(&subscription.pane_id) else {
                let _ = subscription.events.send(json!({
                    "event": "pane_closed",
                    "pane_id": subscription.pane_id.raw(),
                }));
                return false;
            };
            let status = pane.agent_status();
            if status != subscription.last_status {
                subscription.last_status = status;
                let sent = subscription.events.send(json!({
                    "event": "agent_status_changed",
                    "pane_id": subscription.pane_id.raw(),
                    "status": agent_status_label(status),
                }));
                if sent.is_err() {
                    return false;
                }
            }
            let blocks = pane.vt.blocks();
            let finished_count = finished_block_count(blocks);
            if finished_count > subscription.last_finished_block_count {
                for block in &blocks[subscription.last_finished_block_count..finished_count] {
                    let sent = subscription.events.send(json!({
                        "event": "block_finished",
                        "pane_id": subscription.pane_id.raw(),
                        "block_id": block.start_line,
                        "exit_code": block.exit_code,
                    }));
                    if sent.is_err() {
                        return false;
                    }
                }
                subscription.last_finished_block_count = finished_count;
            }
            true
        });
    }

    pub(crate) fn desired_window_title(&self) -> String {
        let base = self
            .tabs
            .get(self.active_tab)
            .and_then(|tab| self.panes.get(&tab.focused))
            .and_then(|pane| pane.vt.title())
            .unwrap_or(DEFAULT_WINDOW_TITLE);
        format!("{base}{}", broadcast_title_suffix(self.broadcast_mode))
    }

    pub(crate) fn sync_window_title(&mut self) {
        let desired = self.desired_window_title();
        if desired == self.window_title {
            return;
        }
        if let Some(window) = self.window.as_ref() {
            window.set_title(&desired);
        }
        self.window_title = desired;
    }

    pub(crate) fn redraw(&mut self) {
        self.redraw_frame();
        self.finish_ui_waiters();
    }

    fn redraw_frame(&mut self) {
        self.pump_pty();
        self.ensure_layout_current();
        self.sync_window_title();

        self.tick_toasts();
        let egui_output = if self.preferences_open {
            self.update_preferences_panel()
        } else if self.search_open {
            self.update_search_panel()
        } else if self.changes_open {
            self.update_changes_panel()
        } else if self.agents_open {
            self.update_agents_panel()
        } else if self.palette_open {
            self.update_palette_panel()
        } else if self.tab_rename_open {
            self.update_tab_rename_panel()
        } else if self.pending_close.is_some() {
            self.update_close_confirm_panel()
        } else if self.claude_open {
            self.update_claude_panel()
        } else {
            self.update_toast_panel()
        };

        let title_height = self.pane_title_height();
        let bar_width = self.window.as_ref().map_or(0.0, |window| window.inner_size().width as f32);
        let tab_bar = self.tab_bar_for(bar_width);
        let attention = if self.config.features.agent_status_indicator { self.agents_needing_attention() } else { 0 };
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };

        let size = window.inner_size();
        let window_rect = window_rect_below_tab_bar(self.chrome_cell_size.1, size.width as f32, size.height as f32);
        let rects = compute_rects(&tab.root, window_rect, tab.zoomed);
        let focused_pane_id = tab.focused;
        let mut pane_ids: Vec<PaneId> = rects.keys().copied().collect();
        pane_ids.sort();

        let selection_background = self.config.colors.selection_background;
        let clickable_urls_enabled = self.config.features.clickable_urls;
        let mut panel_cells: Vec<PanelRenderData> = Vec::with_capacity(pane_ids.len());
        let mut title_data: Vec<TitleRenderData> = Vec::new();
        let pane_branch_enabled = self.config.features.pane_branch;
        let blink_interval = Duration::from_millis(self.config.appearance.cursor.blink_interval_ms as u64);
        let cursor_color = self.config.appearance.cursor.color;
        let branch_now = Instant::now();
        for pane_id in &pane_ids {
            let Some(rect) = rects.get(pane_id).copied() else {
                continue;
            };
            let Some(pane) = self.panes.get_mut(pane_id) else {
                continue;
            };

            let damage = pane.vt.damaged_lines();
            let cursor_pos = if pane.vt.cursor_visible() {
                pane.vt.cursor_position()
            } else {
                None
            };
            let is_focused_pane = *pane_id == focused_pane_id;
            let cursor_settings = self.config.appearance.cursor;
            let blink_visible = crate::appearance::cursor_visible_for_pane(
                pane.vt.cursor_blinking(),
                is_focused_pane,
                self.window_focused,
                self.cursor_blink.visible(Instant::now(), blink_interval),
            );
            let cursor = cursor_pos.and_then(|(row, col)| {
                crate::appearance::unfocused_cursor_shape(
                    pane.vt.cursor_shape(),
                    is_focused_pane,
                    self.window_focused,
                    cursor_settings.unfocused,
                )
                .filter(|_| blink_visible)
                .map(|shape| (row, col, shape))
            });
            let in_broadcast = crate::appearance::pane_in_broadcast(self.broadcast_mode, pane.broadcast_group_member);
            let dim = crate::appearance::pane_dim(
                self.config.appearance.inactive_pane_dim,
                is_focused_pane,
                in_broadcast,
                pane_ids.len(),
            );

            let now = Instant::now();
            let bell_flash = match pane.bell_flash_started {
                Some(started) if bell_flash_active(started, now) => true,
                Some(_) => {
                    pane.bell_flash_started = None;
                    false
                }
                None => false,
            };
            let external_input_flash = match pane.external_input_flash_started {
                Some(started) if external_input_flash_active(started, now) => true,
                Some(_) => {
                    pane.external_input_flash_started = None;
                    false
                }
                None => false,
            };

            let mut cells: Vec<Cell> = Vec::with_capacity(pane.rows as usize * pane.cols as usize);
            for row in 0..pane.rows {
                let row_url_spans =
                    if clickable_urls_enabled { pane.vt.url_spans_in_row(row) } else { Vec::new() };
                for col in 0..pane.cols {
                    let mut cell = pane.vt.cell(row, col);
                    let is_cursor_cell = cursor_pos == Some((row, col));
                    if cell.selected
                        && !is_cursor_cell
                        && let Some(sel_bg) = selection_background
                    {
                        cell.bg = sel_bg;
                        cell.selected = false;
                    } else if cell.search_match && !is_cursor_cell {
                        cell.bg = if cell.search_active_match {
                            SEARCH_ACTIVE_MATCH_BACKGROUND
                        } else {
                            SEARCH_MATCH_BACKGROUND
                        };
                    }
                    if col_in_any_span(col, &row_url_spans) {
                        cell.underline = true;
                    }
                    cells.push(cell);
                }
            }
            let focused = pane_should_show_focus_border(
                *pane_id == focused_pane_id,
                self.broadcast_mode,
                pane.broadcast_group_member,
            );
            let agent_status =
                agent_status_for_panel(self.config.features.agent_status_indicator, pane.agent_status());
            if title_height > 0.0 {
                title_data.push((
                    PixelRect { x: rect.x, y: rect.y, width: rect.width, height: title_height.min(rect.height) },
                    pane_titles::pane_title_text(pane),
                    pane_titles::pane_branch_text(
                        &mut self.branch_cache,
                        pane_branch_enabled,
                        pane.vt.cwd(),
                        branch_now,
                    ),
                    focused,
                    in_broadcast,
                    agent_status,
                    *pane_id,
                ));
            }
            panel_cells.push((
                pane_id.raw(),
                pane_titles::terminal_rect_below_title(rect, title_height),
                cells,
                pane.rows,
                pane.cols,
                cursor,
                damage,
                bell_flash,
                external_input_flash,
                focused,
                if title_height > 0.0 { None } else { agent_status },
                pane.font_size,
                dim,
            ));
            pane.vt.reset_damage();
        }

        let panels: Vec<PanelView<'_>> = panel_cells
            .iter()
            .map(
                |(
                    pane_id_raw,
                    rect,
                    cells,
                    rows,
                    cols,
                    cursor,
                    damage,
                    bell_flash,
                    external_input_flash,
                    focused,
                    agent_status,
                    font_size,
                    dim,
                )| {
                    PanelView {
                        pane_id: *pane_id_raw,
                        x: rect.x,
                        y: rect.y,
                        width: rect.width,
                        height: rect.height,
                        cells: cells.as_slice(),
                        rows: *rows,
                        cols: *cols,
                        cursor: *cursor,
                        damage: damage.clone(),
                        bell_flash: *bell_flash,
                        font_size: *font_size,
                        external_input_flash: *external_input_flash,
                        focused: *focused,
                        agent_status: *agent_status,
                        cursor_color,
                        dim: *dim,
                    }
                },
            )
            .collect();

        let tab_label_refs: Vec<&str> = tab_bar.labels.iter().map(|label| label.as_str()).collect();
        let keybindings = &self.config.keybindings;
        let shortcut_for = |action: KeyAction| -> Option<String> {
            crate::context_menu::display_shortcut(&keybindings.get(action).format())
        };
        let toolbar_shortcuts: Vec<Option<String>> = tab_bar
            .toolbar
            .iter()
            .map(|button| {
                shortcut_for(match button.action {
                    crate::tab_bar::ToolbarAction::Agents => KeyAction::ShowAgents,
                    crate::tab_bar::ToolbarAction::Changes => KeyAction::ShowChanges,
                    crate::tab_bar::ToolbarAction::AskClaude => KeyAction::AskClaude,
                    crate::tab_bar::ToolbarAction::Preferences => KeyAction::OpenPreferences,
                })
            })
            .collect();
        let toolbar_views: Vec<monkeyshell_renderer::ToolbarIconView<'_>> = tab_bar
            .toolbar
            .iter()
            .zip(&toolbar_shortcuts)
            .map(|(button, shortcut)| {
                use crate::tab_bar::ToolbarAction;
                let (icon, tooltip) = match button.action {
                    ToolbarAction::Agents => (monkeyshell_ui::icons::Icon::Pulse, tr("toolbar.agents")),
                    ToolbarAction::Changes => (monkeyshell_ui::icons::Icon::File, tr("toolbar.changes")),
                    ToolbarAction::AskClaude => (monkeyshell_ui::icons::Icon::Sparkle, tr("toolbar.ask_claude")),
                    ToolbarAction::Preferences => (monkeyshell_ui::icons::Icon::Sliders, tr("toolbar.preferences")),
                };
                monkeyshell_renderer::ToolbarIconView {
                    icon,
                    x: button.x,
                    width: button.width,
                    badge: (button.action == ToolbarAction::Agents && attention > 0).then_some(attention),
                    tooltip,
                    shortcut: shortcut.as_deref(),
                }
            })
            .collect();
        let tab_bar_view = TabBarView {
            x: tab_bar.x,
            y: tab_bar.y,
            width: tab_bar.width,
            height: tab_bar.height,
            lead: tab_bar.lead,
            new_tab_button_width: tab_bar.new_tab_button_width,
            close_button_width: tab_bar.close_width,
            labels: &tab_label_refs,
            widths: &tab_bar.widths,
            statuses: &tab_bar.statuses,
            active: self.active_tab,
            hover: self.tab_hover,
            toolbar: &toolbar_views,
        };

        let menu_shortcuts: Vec<Option<String>> = self
            .context_menu
            .as_ref()
            .map(|menu| {
                menu.actions
                    .iter()
                    .map(|action| match action.key_action() {
                        Some(key) => shortcut_for(key),
                        None => menu.shortcut_of(*action).and_then(crate::context_menu::display_shortcut),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let menu_items: Vec<monkeyshell_renderer::MenuItemView<'_>> = self
            .context_menu
            .as_ref()
            .map(|menu| {
                menu.actions
                    .iter()
                    .zip(&menu_shortcuts)
                    .map(|(action, shortcut)| monkeyshell_renderer::MenuItemView {
                        label: menu.label_of(*action),
                        icon: action.icon(),
                        shortcut: shortcut.as_deref(),
                        disabled: false,
                        danger: action.is_danger(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let menu_separators: Vec<usize> =
            self.context_menu.as_ref().map(|menu| context_menu_separators(&menu.actions)).unwrap_or_default();
        let context_menu_view = self.context_menu.as_ref().map(|menu| monkeyshell_renderer::ContextMenuView {
            x: menu.x,
            y: menu.y,
            width: menu.item_width,
            item_height: menu.item_height,
            items: &menu_items,
            highlighted: menu.hovered,
            separators: &menu_separators,
        });

        let title_hover = self.title_hover;
        let title_views: Vec<monkeyshell_renderer::PaneTitleView<'_>> = title_data
            .iter()
            .map(|(rect, text, branch, focused, broadcast, status, pane_id)| monkeyshell_renderer::PaneTitleView {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
                text: text.as_str(),
                branch: branch.as_deref(),
                focused: *focused,
                broadcast: *broadcast,
                status: *status,
                hovered: title_hover.is_some_and(|hit| hit.pane == *pane_id),
                close_hovered: title_hover.is_some_and(|hit| hit.pane == *pane_id && hit.on_close),
            })
            .collect();
        let needs_retry = renderer.render(&panels, Some(tab_bar_view), &title_views, context_menu_view, egui_output);
        if needs_retry {
            window.request_redraw();
        }
    }

    pub(crate) fn handle_resized_event(&mut self, event_size: winit::dpi::PhysicalSize<u32>) {
        let size = effective_resize(self.window.as_ref().map(|window| window.inner_size()), event_size);
        self.handle_resize(size.width, size.height);
    }

    pub(crate) fn handle_resize(&mut self, width: u32, height: u32) {
        // Must happen on every resize regardless of whether the row/col
        // count changed below — the GPU surface tracks pixels, not cells,
        // and skipping this is what causes the maximize-distorts-the-font
        // bug (surface keeps presenting at the old pixel size).
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.resize(width, height);
        }
        self.resize_dirty = true;
        self.relayout_active_tab(width as f32, height as f32);
    }

    pub(crate) fn handle_key_release(&mut self, event: &crate::key_input::KeyInput) {
        if self.context_menu.is_some() {
            return;
        }
        let Some(pane_id) = self.tabs.get(self.active_tab).map(|tab| tab.focused) else {
            return;
        };
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return;
        };
        let kitty_flags = pane.vt.kitty_flags();
        if kitty_flags & KITTY_FLAG_REPORT_EVENT_TYPES == 0 {
            return;
        }
        let Some(bytes) =
            kitty_key_event_to_bytes(event, self.modifiers, kitty_flags, KittyEventType::Release)
        else {
            return;
        };
        if self.broadcast_mode != BroadcastMode::Off {
            self.write_to_tab_panes(&bytes);
        } else {
            pane.queue_write(&bytes);
        }
    }
}

fn effective_resize(
    window_size: Option<winit::dpi::PhysicalSize<u32>>,
    event_size: winit::dpi::PhysicalSize<u32>,
) -> winit::dpi::PhysicalSize<u32> {
    window_size.unwrap_or(event_size)
}

#[cfg(test)]
mod resize_tests {
    use super::*;
    use winit::dpi::PhysicalSize;

    #[test]
    fn the_live_window_size_wins_over_a_stale_resized_event() {
        let stale = PhysicalSize::new(800, 600);
        let live = PhysicalSize::new(1280, 720);
        assert_eq!(effective_resize(Some(live), stale), live);
    }

    #[test]
    fn without_a_window_the_event_size_is_used() {
        let event = PhysicalSize::new(800, 600);
        assert_eq!(effective_resize(None, event), event);
    }

    #[test]
    fn a_resized_event_relays_out_with_the_event_size_when_there_is_no_window() {
        let mut app = crate::test_support::test_app("resize");
        app.handle_resized_event(PhysicalSize::new(900, 500));
        assert!(app.resize_dirty);
    }
}


pub(crate) const ABOUT_REPOSITORY: &str = "github.com/SimioDev/monkeyshell";

pub(crate) fn about_version_label() -> String {
    monkeyshell_ui::tr_args("prefs.version", &[("version", env!("CARGO_PKG_VERSION"))])
}

#[cfg(test)]
mod about_tests {
    use super::*;

    #[test]
    fn about_shows_the_version_this_binary_was_built_from() {
        let label = about_version_label();
        assert_eq!(label, format!("Version {}", env!("CARGO_PKG_VERSION")));
        let manifest = include_str!("../Cargo.toml");
        assert!(manifest.contains(&format!("version = \"{}\"", env!("CARGO_PKG_VERSION"))));
        assert!(label.chars().any(|c| c.is_ascii_digit()));
    }

    #[test]
    fn about_points_to_the_published_repository() {
        assert!(ABOUT_REPOSITORY.contains("SimioDev/monkeyshell"));
    }
}
