use monkeyshell_config::KeyAction;
use monkeyshell_renderer::{menu_padding, menu_row_height, place_popup, tab_bar_height, ui_scale};
use monkeyshell_ui::icons::Icon;
use monkeyshell_ui::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuAction {
    Copy,
    Paste,
    SelectAll,
    ClearScrollback,
    SplitHorizontal,
    SplitVertical,
    ClosePane,
    NewTab,
    NewAgentWorktree,
    AskAssistant,
    Preferences,
    ToggleBroadcastGroupMember,
    RenameTab,
    DuplicateTab,
    CloseTab,
    CloseOtherTabs,
    OpenLink,
    CopyLink,
    PluginAction(usize),
    DuplicateSshSession,
    ReconnectSsh,
}

impl MenuAction {
    pub(crate) fn label(self) -> &'static str {
        match self {
            MenuAction::Copy => tr("menu.copy"),
            MenuAction::Paste => tr("menu.paste"),
            MenuAction::SelectAll => tr("menu.select_all"),
            MenuAction::ClearScrollback => tr("menu.clear_scrollback"),
            MenuAction::SplitHorizontal => tr("menu.split_horizontal"),
            MenuAction::SplitVertical => tr("menu.split_vertical"),
            MenuAction::ClosePane => tr("menu.close_pane"),
            MenuAction::NewTab => tr("menu.new_tab"),
            MenuAction::NewAgentWorktree => tr("menu.new_agent_worktree"),
            MenuAction::AskAssistant => tr("menu.ask_claude"),
            MenuAction::Preferences => tr("menu.preferences"),
            MenuAction::ToggleBroadcastGroupMember => tr("menu.broadcast_member"),
            MenuAction::RenameTab => tr("menu.rename_tab"),
            MenuAction::DuplicateTab => tr("menu.duplicate_tab"),
            MenuAction::CloseTab => tr("menu.close_tab"),
            MenuAction::CloseOtherTabs => tr("menu.close_other_tabs"),
            MenuAction::OpenLink => tr("menu.open_link"),
            MenuAction::CopyLink => tr("menu.copy_link"),
            MenuAction::PluginAction(_) => tr("menu.plugin"),
            MenuAction::DuplicateSshSession => tr("menu.duplicate_ssh_session"),
            MenuAction::ReconnectSsh => tr("menu.reconnect_ssh"),
        }
    }

    pub(crate) fn icon(self) -> Option<Icon> {
        Some(match self {
            MenuAction::Copy | MenuAction::CopyLink | MenuAction::DuplicateTab => Icon::Copy,
            MenuAction::Paste => Icon::Paste,
            MenuAction::SelectAll => Icon::Select,
            MenuAction::ClearScrollback => Icon::Trash,
            MenuAction::SplitHorizontal => Icon::SplitHorizontal,
            MenuAction::SplitVertical => Icon::SplitVertical,
            MenuAction::ClosePane | MenuAction::CloseTab | MenuAction::CloseOtherTabs => Icon::X,
            MenuAction::NewTab => Icon::Plus,
            MenuAction::NewAgentWorktree => Icon::Worktree,
            MenuAction::AskAssistant => Icon::Sparkle,
            MenuAction::Preferences => Icon::Sliders,
            MenuAction::ToggleBroadcastGroupMember => Icon::Broadcast,
            MenuAction::RenameTab => Icon::Rename,
            MenuAction::OpenLink => Icon::ArrowUp,
            MenuAction::PluginAction(_) => Icon::Plug,
            MenuAction::DuplicateSshSession | MenuAction::ReconnectSsh => Icon::Server,
        })
    }

    pub(crate) fn key_action(self) -> Option<KeyAction> {
        match self {
            MenuAction::Copy => Some(KeyAction::CopySelection),
            MenuAction::Paste => Some(KeyAction::PasteClipboard),
            MenuAction::SelectAll => Some(KeyAction::SelectAll),
            MenuAction::ClearScrollback => Some(KeyAction::ClearScrollback),
            MenuAction::SplitHorizontal => Some(KeyAction::SplitHorizontal),
            MenuAction::SplitVertical => Some(KeyAction::SplitVertical),
            MenuAction::ClosePane => Some(KeyAction::ClosePane),
            MenuAction::NewTab => Some(KeyAction::NewTab),
            MenuAction::AskAssistant => Some(KeyAction::AskAssistant),
            MenuAction::Preferences => Some(KeyAction::OpenPreferences),
            MenuAction::ToggleBroadcastGroupMember => Some(KeyAction::ToggleBroadcastGroupMember),
            MenuAction::RenameTab => Some(KeyAction::RenameTab),
            _ => None,
        }
    }

    pub(crate) fn is_danger(self) -> bool {
        matches!(self, MenuAction::ClosePane | MenuAction::CloseTab | MenuAction::CloseOtherTabs)
    }

    fn group(self) -> u8 {
        match self {
            MenuAction::OpenLink | MenuAction::CopyLink => 0,
            MenuAction::Copy | MenuAction::Paste | MenuAction::SelectAll | MenuAction::ClearScrollback => 1,
            MenuAction::ToggleBroadcastGroupMember
            | MenuAction::SplitHorizontal
            | MenuAction::SplitVertical
            | MenuAction::ClosePane => 2,
            MenuAction::NewTab
            | MenuAction::NewAgentWorktree
            | MenuAction::AskAssistant
            | MenuAction::PluginAction(_)
            | MenuAction::DuplicateSshSession
            | MenuAction::ReconnectSsh
            | MenuAction::RenameTab
            | MenuAction::DuplicateTab => 3,
            MenuAction::Preferences => 4,
            MenuAction::CloseTab | MenuAction::CloseOtherTabs => 5,
        }
    }
}

pub(crate) fn display_shortcut(raw: &str) -> Option<String> {
    let parts: Vec<String> = raw
        .split('+')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("+"))
}

pub(crate) fn context_menu_actions(has_selection: bool, assistant_enabled: bool) -> Vec<MenuAction> {
    let mut actions = Vec::with_capacity(12);
    if has_selection {
        actions.push(MenuAction::Copy);
    }
    actions.push(MenuAction::Paste);
    actions.push(MenuAction::SelectAll);
    actions.push(MenuAction::ClearScrollback);
    actions.push(MenuAction::ToggleBroadcastGroupMember);
    actions.push(MenuAction::SplitHorizontal);
    actions.push(MenuAction::SplitVertical);
    actions.push(MenuAction::ClosePane);
    actions.push(MenuAction::NewTab);
    actions.push(MenuAction::NewAgentWorktree);
    if assistant_enabled {
        actions.push(MenuAction::AskAssistant);
    }
    actions.push(MenuAction::Preferences);
    actions
}

pub(crate) fn tab_context_menu_actions() -> Vec<MenuAction> {
    vec![
        MenuAction::RenameTab,
        MenuAction::DuplicateTab,
        MenuAction::NewTab,
        MenuAction::CloseTab,
        MenuAction::CloseOtherTabs,
    ]
}

pub(crate) fn context_menu_separators(actions: &[MenuAction]) -> Vec<usize> {
    let mut out = Vec::new();
    for index in 1..actions.len() {
        if actions[index].group() != actions[index - 1].group() {
            out.push(index);
        }
    }
    out
}

const SHORTCUT_COLUMNS: usize = 12;

fn menu_width(cell_width: f32, cell_height: f32, widest_label: usize, shortcut_columns: usize) -> f32 {
    let s = ui_scale(cell_height);
    let shortcut = if shortcut_columns > 0 { shortcut_columns as f32 * cell_width + 24.0 * s } else { 0.0 };
    (10.0 * s + 16.0 * s + 10.0 * s + widest_label as f32 * cell_width + shortcut + 10.0 * s).max(232.0 * s)
}

#[cfg(test)]
pub(crate) fn context_menu_width(cell_width: f32, cell_height: f32, actions: &[MenuAction]) -> f32 {
    let widest = actions.iter().map(|action| action.label().chars().count()).max().unwrap_or(0);
    let columns = if actions.iter().any(|action| action.key_action().is_some()) { SHORTCUT_COLUMNS } else { 0 };
    menu_width(cell_width, cell_height, widest, columns)
}

pub(crate) struct ContextMenu {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) item_width: f32,
    pub(crate) item_height: f32,
    pub(crate) actions: Vec<MenuAction>,
    pub(crate) hovered: Option<usize>,
    pub(crate) target_tab: Option<usize>,
    pub(crate) link: Option<String>,
    pub(crate) plugin_entries: Vec<PluginEntry>,
    pub(crate) anchor: (f32, f32),
    pub(crate) anchored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginEntry {
    pub(crate) label: String,
    pub(crate) shortcut: Option<String>,
    pub(crate) menu_label: String,
    pub(crate) plugin_id: String,
    pub(crate) action_id: String,
}

impl PluginEntry {
    pub(crate) fn new(label: String, shortcut: Option<String>, plugin_id: String, action_id: String) -> PluginEntry {
        let menu_label = label.clone();
        PluginEntry {
            label,
            shortcut,
            menu_label,
            plugin_id,
            action_id,
        }
    }
}

impl ContextMenu {
    pub(crate) fn label_of(&self, action: MenuAction) -> &str {
        match action {
            MenuAction::PluginAction(index) => self.plugin_entries.get(index).map_or(tr("menu.plugin"), |entry| entry.menu_label.as_str()),
            other => other.label(),
        }
    }

    pub(crate) fn shortcut_of(&self, action: MenuAction) -> Option<&str> {
        match action {
            MenuAction::PluginAction(index) => self.plugin_entries.get(index).and_then(|entry| entry.shortcut.as_deref()),
            _ => None,
        }
    }

    fn relayout(&mut self, cell_width: f32, cell_height: f32, window_width: f32, window_height: f32) {
        let widest = self.actions.iter().map(|action| self.label_of(*action).chars().count()).max().unwrap_or(0);
        let mut columns = if self.actions.iter().any(|action| action.key_action().is_some()) { SHORTCUT_COLUMNS } else { 0 };
        for action in &self.actions {
            if let Some(shortcut) = self.shortcut_of(*action).and_then(display_shortcut) {
                columns = columns.max(shortcut.chars().count());
            }
        }
        let pad = menu_padding(cell_height);
        let max_width = (window_width - 16.0 - pad * 2.0).max(0.0);
        self.item_width = menu_width(cell_width, cell_height, widest, columns).min(max_width.max(1.0));
        self.item_height = menu_row_height(cell_height);
        let total_height = self.item_height * self.actions.len() as f32;
        let frame_w = self.item_width + pad * 2.0;
        let frame_h = total_height + pad * 2.0;
        let top_inset = if self.anchored { 0.0 } else { tab_bar_height(cell_height) + 4.0 };
        let (fx, fy) = place_popup(
            self.anchor.0,
            self.anchor.1,
            frame_w,
            frame_h,
            window_width,
            window_height,
            top_inset,
            !self.anchored,
        );
        self.x = fx + pad;
        self.y = fy + pad;
    }
}

fn new_menu(actions: Vec<MenuAction>, anchor: (f32, f32), anchored: bool) -> ContextMenu {
    ContextMenu {
        x: anchor.0,
        y: anchor.1,
        item_width: 0.0,
        item_height: 0.0,
        actions,
        hovered: None,
        target_tab: None,
        link: None,
        plugin_entries: Vec::new(),
        anchor,
        anchored,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_context_menu(
    x: f64,
    y: f64,
    has_selection: bool,
    assistant_enabled: bool,
    cell_width: f32,
    cell_height: f32,
    window_width: f32,
    window_height: f32,
) -> ContextMenu {
    let mut menu = new_menu(context_menu_actions(has_selection, assistant_enabled), (x as f32, y as f32), false);
    menu.relayout(cell_width, cell_height, window_width, window_height);
    menu
}

pub(crate) fn build_tab_context_menu(
    x: f64,
    y: f64,
    tab_index: usize,
    cell_width: f32,
    cell_height: f32,
    window_width: f32,
    window_height: f32,
) -> ContextMenu {
    let mut menu = new_menu(tab_context_menu_actions(), (x as f32, y as f32), true);
    menu.target_tab = Some(tab_index);
    menu.relayout(cell_width, cell_height, window_width, window_height);
    menu
}

pub(crate) fn context_menu_hit_test(
    menu_x: f32,
    menu_y: f32,
    item_width: f32,
    item_height: f32,
    item_count: usize,
    mouse_x: f64,
    mouse_y: f64,
) -> Option<usize> {
    if item_count == 0 || item_width <= 0.0 || item_height <= 0.0 {
        return None;
    }
    let mx = mouse_x as f32;
    let my = mouse_y as f32;
    if !mx.is_finite() || !my.is_finite() {
        return None;
    }
    if mx < menu_x || mx >= menu_x + item_width {
        return None;
    }
    if my < menu_y {
        return None;
    }
    let total_height = item_height * item_count as f32;
    if my >= menu_y + total_height {
        return None;
    }
    let index = ((my - menu_y) / item_height) as usize;
    if index >= item_count { None } else { Some(index) }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn attach_link_to_menu(
    menu: &mut ContextMenu,
    link: String,
    click_x: f64,
    click_y: f64,
    cell_width: f32,
    cell_height: f32,
    window_width: f32,
    window_height: f32,
) {
    menu.actions.insert(0, MenuAction::CopyLink);
    menu.actions.insert(0, MenuAction::OpenLink);
    menu.link = Some(link);
    menu.anchor = (click_x as f32, click_y as f32);
    menu.relayout(cell_width, cell_height, window_width, window_height);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn attach_plugin_actions(
    menu: &mut ContextMenu,
    entries: Vec<PluginEntry>,
    click_x: f64,
    click_y: f64,
    cell_width: f32,
    cell_height: f32,
    window_width: f32,
    window_height: f32,
) {
    if entries.is_empty() {
        return;
    }
    let insert_at = menu
        .actions
        .iter()
        .position(|action| *action == MenuAction::Preferences)
        .unwrap_or(menu.actions.len());
    for index in 0..entries.len() {
        menu.actions.insert(insert_at + index, MenuAction::PluginAction(index));
    }
    menu.plugin_entries = entries;
    menu.anchor = (click_x as f32, click_y as f32);
    menu.relayout(cell_width, cell_height, window_width, window_height);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn attach_ssh_actions(
    menu: &mut ContextMenu,
    actions: Vec<MenuAction>,
    click_x: f64,
    click_y: f64,
    cell_width: f32,
    cell_height: f32,
    window_width: f32,
    window_height: f32,
) {
    if actions.is_empty() {
        return;
    }
    let insert_at = menu
        .actions
        .iter()
        .position(|action| *action == MenuAction::Preferences)
        .unwrap_or(menu.actions.len());
    for (offset, action) in actions.into_iter().enumerate() {
        menu.actions.insert(insert_at + offset, action);
    }
    menu.anchor = (click_x as f32, click_y as f32);
    menu.relayout(cell_width, cell_height, window_width, window_height);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn open_or_reposition_context_menu(
    slot: &mut Option<ContextMenu>,
    x: f64,
    y: f64,
    has_selection: bool,
    assistant_enabled: bool,
    cell_width: f32,
    cell_height: f32,
    window_width: f32,
    window_height: f32,
) {
    *slot = Some(build_context_menu(
        x,
        y,
        has_selection,
        assistant_enabled,
        cell_width,
        cell_height,
        window_width,
        window_height,
    ));
}

pub(crate) fn resolve_context_menu_action(menu: &ContextMenu, mouse_x: f64, mouse_y: f64) -> Option<MenuAction> {
    let index = context_menu_hit_test(
        menu.x,
        menu.y,
        menu.item_width,
        menu.item_height,
        menu.actions.len(),
        mouse_x,
        mouse_y,
    )?;
    menu.actions.get(index).copied()
}

#[cfg(test)]
mod context_menu_tests {
    use super::*;

    #[test]
    fn attaching_a_link_puts_open_and_copy_first_and_remembers_the_url() {
        let mut menu = build_context_menu(10.0, 10.0, false, true, 8.0, 16.0, 800.0, 600.0);
        let before = menu.actions.len();

        attach_link_to_menu(&mut menu, "https://example.com".to_string(), 10.0, 10.0, 8.0, 16.0, 800.0, 600.0);

        assert_eq!(menu.actions[0], MenuAction::OpenLink);
        assert_eq!(menu.actions[1], MenuAction::CopyLink);
        assert_eq!(menu.actions.len(), before + 2);
        assert_eq!(menu.link.as_deref(), Some("https://example.com"));
    }

    fn entry(label: &str) -> PluginEntry {
        PluginEntry::new(label.to_string(), None, "demo".to_string(), "go".to_string())
    }

    #[test]
    fn a_plugin_entry_with_a_shortcut_shows_it_as_a_key_hint_not_in_the_label() {
        let mut menu = build_context_menu(10.0, 10.0, false, true, 8.0, 16.0, 800.0, 600.0);
        let with_shortcut = PluginEntry::new("Shout".into(), Some("ctrl+shift+m".into()), "demo".into(), "go".into());
        attach_plugin_actions(&mut menu, vec![with_shortcut, entry("Plain")], 10.0, 10.0, 8.0, 16.0, 800.0, 600.0);
        assert_eq!(menu.label_of(MenuAction::PluginAction(0)), "Shout");
        assert_eq!(menu.shortcut_of(MenuAction::PluginAction(0)), Some("ctrl+shift+m"));
        assert_eq!(menu.label_of(MenuAction::PluginAction(1)), "Plain");
        assert_eq!(menu.shortcut_of(MenuAction::PluginAction(1)), None);
    }

    #[test]
    fn plugin_actions_slot_in_before_preferences_and_resolve_to_their_labels() {
        let mut menu = build_context_menu(10.0, 10.0, false, true, 8.0, 16.0, 800.0, 600.0);
        let before = menu.actions.len();
        attach_plugin_actions(&mut menu, vec![entry("Explain"), entry("Translate")], 10.0, 10.0, 8.0, 16.0, 800.0, 600.0);

        assert_eq!(menu.actions.len(), before + 2);
        let last = menu.actions.len() - 1;
        assert_eq!(menu.actions[last], MenuAction::Preferences);
        assert_eq!(menu.actions[last - 2], MenuAction::PluginAction(0));
        assert_eq!(menu.actions[last - 1], MenuAction::PluginAction(1));
        assert_eq!(menu.label_of(MenuAction::PluginAction(1)), "Translate");
        assert_eq!(menu.label_of(MenuAction::Paste), "Paste");
    }

    #[test]
    fn a_long_plugin_label_widens_the_menu() {
        let mut menu = build_context_menu(10.0, 10.0, false, true, 8.0, 16.0, 2000.0, 600.0);
        let before = menu.item_width;
        attach_plugin_actions(
            &mut menu,
            vec![entry("A very long plugin action label that exceeds every builtin one")],
            10.0, 10.0, 8.0, 16.0, 2000.0, 600.0,
        );
        assert!(menu.item_width > before);
    }

    #[test]
    fn attaching_no_plugin_actions_changes_nothing() {
        let mut menu = build_context_menu(10.0, 10.0, false, true, 8.0, 16.0, 800.0, 600.0);
        let before = menu.actions.clone();
        attach_plugin_actions(&mut menu, Vec::new(), 10.0, 10.0, 8.0, 16.0, 800.0, 600.0);
        assert_eq!(menu.actions, before);
    }

    #[test]
    fn a_menu_without_a_link_has_none() {
        let menu = build_context_menu(10.0, 10.0, false, true, 8.0, 16.0, 800.0, 600.0);
        assert_eq!(menu.link, None);
    }

    #[test]
    fn tab_context_menu_actions_offer_rename_duplicate_new_and_close() {
        assert_eq!(
            tab_context_menu_actions(),
            vec![
                MenuAction::RenameTab,
                MenuAction::DuplicateTab,
                MenuAction::NewTab,
                MenuAction::CloseTab,
                MenuAction::CloseOtherTabs
            ]
        );
    }

    #[test]
    fn build_tab_context_menu_remembers_which_tab_it_targets() {
        let menu = build_tab_context_menu(10.0, 5.0, 2, 8.0, 16.0, 800.0, 600.0);
        assert_eq!(menu.target_tab, Some(2));
        assert_eq!(menu.actions, tab_context_menu_actions());
    }

    #[test]
    fn build_context_menu_for_a_pane_has_no_target_tab() {
        let menu = build_context_menu(10.0, 5.0, false, true, 8.0, 16.0, 800.0, 600.0);
        assert_eq!(menu.target_tab, None);
        assert!(!menu.anchored);
    }

    #[test]
    fn context_menu_actions_include_copy_only_when_a_selection_is_active() {
        assert!(context_menu_actions(true, true).contains(&MenuAction::Copy));
        assert!(!context_menu_actions(false, true).contains(&MenuAction::Copy));
    }

    #[test]
    fn context_menu_hit_test_finds_the_item_under_the_cursor() {
        let item_count = 3;
        assert_eq!(context_menu_hit_test(10.0, 20.0, 100.0, 10.0, item_count, 50.0, 25.0), Some(0));
        assert_eq!(context_menu_hit_test(10.0, 20.0, 100.0, 10.0, item_count, 50.0, 35.0), Some(1));
        assert_eq!(context_menu_hit_test(10.0, 20.0, 100.0, 10.0, item_count, 50.0, 45.0), Some(2));
    }

    #[test]
    fn context_menu_hit_test_returns_none_outside_the_menu_bounds() {
        let item_count = 2;
        assert_eq!(context_menu_hit_test(10.0, 20.0, 100.0, 10.0, item_count, 5.0, 25.0), None);
        assert_eq!(context_menu_hit_test(10.0, 20.0, 100.0, 10.0, item_count, 200.0, 25.0), None);
        assert_eq!(context_menu_hit_test(10.0, 20.0, 100.0, 10.0, item_count, 50.0, 5.0), None);
        assert_eq!(context_menu_hit_test(10.0, 20.0, 100.0, 10.0, item_count, 50.0, 100.0), None);
    }

    #[test]
    fn context_menu_hit_test_boundaries_belong_to_the_item_that_starts_there() {
        assert_eq!(context_menu_hit_test(0.0, 0.0, 50.0, 10.0, 2, 0.0, 10.0), Some(1));
        assert_eq!(context_menu_hit_test(0.0, 0.0, 50.0, 10.0, 2, 49.999, 9.999), Some(0));
        assert_eq!(context_menu_hit_test(0.0, 0.0, 50.0, 10.0, 2, 50.0, 9.999), None);
    }

    #[test]
    fn context_menu_hit_test_never_panics_with_zero_items_or_at_window_corners() {
        assert_eq!(context_menu_hit_test(0.0, 0.0, 0.0, 0.0, 0, 0.0, 0.0), None);
        assert_eq!(context_menu_hit_test(0.0, 0.0, 100.0, 10.0, 3, 0.0, 0.0), Some(0));
        assert_eq!(context_menu_hit_test(0.0, 0.0, 100.0, 10.0, 3, f64::MAX, f64::MAX), None);
        assert_eq!(context_menu_hit_test(0.0, 0.0, 100.0, 10.0, 3, f64::NAN, f64::NAN), None);
        assert_eq!(context_menu_hit_test(0.0, 0.0, 100.0, -10.0, 3, 5.0, 5.0), None);
    }

    #[test]
    fn resolve_context_menu_action_maps_the_hit_index_back_to_the_action() {
        let menu = build_context_menu(10.0, 20.0, true, true, 10.0, 10.0, 1000.0, 1000.0);
        assert_eq!(menu.actions[0], MenuAction::Copy);
        let item_y = (menu.y + menu.item_height * 0.5) as f64;
        assert_eq!(
            resolve_context_menu_action(&menu, (menu.x + 1.0) as f64, item_y),
            Some(MenuAction::Copy)
        );
        assert_eq!(resolve_context_menu_action(&menu, 0.0, 0.0), None);
    }

    #[test]
    fn reopening_context_menu_at_a_new_position_replaces_rather_than_stacks() {
        let mut slot: Option<ContextMenu> = None;
        open_or_reposition_context_menu(&mut slot, 10.0, 10.0, false, true, 10.0, 20.0, 1000.0, 1000.0);
        open_or_reposition_context_menu(&mut slot, 80.0, 90.0, false, true, 10.0, 20.0, 1000.0, 1000.0);

        let menu = slot.expect("menu should be open");
        assert_eq!((menu.x, menu.y), (85.0, 95.0));
    }

    #[test]
    fn context_menu_width_has_a_floor_and_grows_with_the_longest_label() {
        let short = context_menu_width(4.0, 16.0, &[MenuAction::Paste]);
        assert_eq!(short, 232.0);
        let wide = context_menu_width(10.0, 16.0, &[MenuAction::ToggleBroadcastGroupMember, MenuAction::Paste]);
        assert!(wide > short);
        let expected = 10.0 + 16.0 + 10.0 + 26.0 * 10.0 + 12.0 * 10.0 + 24.0 + 10.0;
        assert_eq!(wide, expected);
        assert_eq!(context_menu_width(10.0, 32.0, &[MenuAction::Paste]), 464.0);
    }

    #[test]
    fn context_menu_width_never_panics_with_no_actions() {
        assert_eq!(context_menu_width(10.0, 16.0, &[]), 232.0);
        assert_eq!(context_menu_width(0.0, 0.0, &[]), 232.0);
    }

    #[test]
    fn context_menu_actions_includes_the_pane_group_after_the_edit_group() {
        let actions = context_menu_actions(true, true);
        assert_eq!(
            actions,
            vec![
                MenuAction::Copy,
                MenuAction::Paste,
                MenuAction::SelectAll,
                MenuAction::ClearScrollback,
                MenuAction::ToggleBroadcastGroupMember,
                MenuAction::SplitHorizontal,
                MenuAction::SplitVertical,
                MenuAction::ClosePane,
                MenuAction::NewTab,
                MenuAction::NewAgentWorktree,
                MenuAction::AskAssistant,
                MenuAction::Preferences,
            ]
        );

        let actions_without_selection = context_menu_actions(false, true);
        assert_eq!(
            actions_without_selection,
            vec![
                MenuAction::Paste,
                MenuAction::SelectAll,
                MenuAction::ClearScrollback,
                MenuAction::ToggleBroadcastGroupMember,
                MenuAction::SplitHorizontal,
                MenuAction::SplitVertical,
                MenuAction::ClosePane,
                MenuAction::NewTab,
                MenuAction::NewAgentWorktree,
                MenuAction::AskAssistant,
                MenuAction::Preferences,
            ]
        );
    }

    #[test]
    fn ask_claude_is_left_out_of_the_menu_when_disabled() {
        assert!(context_menu_actions(true, true).contains(&MenuAction::AskAssistant));
        assert!(!context_menu_actions(true, false).contains(&MenuAction::AskAssistant));
        assert!(!context_menu_actions(false, false).contains(&MenuAction::AskAssistant));
        let menu = build_context_menu(10.0, 10.0, false, false, 8.0, 16.0, 800.0, 600.0);
        assert!(!menu.actions.contains(&MenuAction::AskAssistant));
    }

    #[test]
    fn separators_split_the_clipboard_pane_workspace_and_preferences_groups() {
        let with_selection = context_menu_actions(true, true);
        assert_eq!(context_menu_separators(&with_selection), vec![4, 8, 11]);
        let without_selection = context_menu_actions(false, true);
        assert_eq!(context_menu_separators(&without_selection), vec![3, 7, 10]);
        assert_eq!(context_menu_separators(&tab_context_menu_actions()), vec![3]);
    }

    #[test]
    fn separators_are_empty_for_short_or_uniform_menus() {
        assert!(context_menu_separators(&[]).is_empty());
        assert!(context_menu_separators(&[MenuAction::Copy]).is_empty());
        assert!(context_menu_separators(&[MenuAction::Copy, MenuAction::Paste]).is_empty());
        let linked = [MenuAction::OpenLink, MenuAction::CopyLink, MenuAction::Paste];
        assert_eq!(context_menu_separators(&linked), vec![2]);
    }

    #[test]
    fn every_action_has_an_icon_and_the_destructive_ones_are_marked_as_danger() {
        for action in [
            MenuAction::Copy, MenuAction::Paste, MenuAction::SelectAll, MenuAction::ClearScrollback,
            MenuAction::SplitHorizontal, MenuAction::SplitVertical, MenuAction::ClosePane, MenuAction::NewTab,
            MenuAction::NewAgentWorktree, MenuAction::AskAssistant, MenuAction::Preferences,
            MenuAction::ToggleBroadcastGroupMember, MenuAction::RenameTab, MenuAction::DuplicateTab,
            MenuAction::CloseTab, MenuAction::CloseOtherTabs, MenuAction::OpenLink, MenuAction::CopyLink,
            MenuAction::PluginAction(0),
        ] {
            assert!(action.icon().is_some(), "{action:?}");
        }
        assert!(MenuAction::ClosePane.is_danger() && MenuAction::CloseTab.is_danger() && MenuAction::CloseOtherTabs.is_danger());
        assert!(!MenuAction::Paste.is_danger() && !MenuAction::NewTab.is_danger());
    }

    #[test]
    fn shortcuts_are_shown_with_capitalized_key_names() {
        assert_eq!(display_shortcut("ctrl+shift+t").as_deref(), Some("Ctrl+Shift+T"));
        assert_eq!(display_shortcut("ctrl+shift+pagedown").as_deref(), Some("Ctrl+Shift+Pagedown"));
        assert_eq!(display_shortcut("").as_deref(), None);
        assert_eq!(display_shortcut("+").as_deref(), None);
    }

    #[test]
    fn a_pointer_menu_never_sits_under_the_tab_bar_and_stays_clear_of_every_edge() {
        for (x, y) in [(5.0, 5.0), (790.0, 5.0), (5.0, 590.0), (790.0, 590.0), (400.0, 300.0), (0.0, 0.0)] {
            let menu = build_context_menu(x, y, true, true, 10.0, 16.0, 800.0, 600.0);
            let pad = 4.0;
            let total = menu.item_height * menu.actions.len() as f32;
            assert!(menu.x - pad >= 8.0 - 0.01, "{x},{y}: left {}", menu.x);
            assert!(menu.x + menu.item_width + pad <= 800.0 - 8.0 + 0.01, "{x},{y}: right");
            assert!(menu.y - pad >= 36.0 - 0.01, "{x},{y}: under the bar {}", menu.y);
            assert!(menu.y + total + pad <= 600.0 - 8.0 + 0.01, "{x},{y}: bottom {}", menu.y + total);
        }
    }

    #[test]
    fn a_tab_menu_opens_below_the_bar_at_the_tab_edge_without_flipping_over_the_bar() {
        let menu = build_tab_context_menu(120.0, 40.0, 1, 10.0, 16.0, 800.0, 600.0);
        assert!(menu.anchored);
        assert_eq!((menu.x - 4.0, menu.y - 4.0), (120.0, 40.0));
        assert!(menu.y > 36.0);
        let near_right = build_tab_context_menu(790.0, 40.0, 1, 10.0, 16.0, 800.0, 600.0);
        assert!(near_right.x + near_right.item_width + 4.0 <= 792.0 + 0.01);
    }

    #[test]
    fn a_menu_in_a_small_window_shrinks_to_fit_instead_of_leaving_it() {
        let menu = build_context_menu(5.0, 100.0, true, true, 10.0, 16.0, 260.0, 600.0);
        assert!(menu.item_width + 8.0 <= 260.0 - 16.0 + 0.01);
        assert!(menu.x >= 8.0);
    }

    #[test]
    fn linked_and_plugin_menus_keep_their_geometry_valid() {
        let mut menu = build_context_menu(790.0, 590.0, true, true, 10.0, 16.0, 800.0, 600.0);
        attach_link_to_menu(&mut menu, "https://example.com".to_string(), 790.0, 590.0, 10.0, 16.0, 800.0, 600.0);
        attach_plugin_actions(&mut menu, vec![entry("Explain")], 790.0, 590.0, 10.0, 16.0, 800.0, 600.0);
        let total = menu.item_height * menu.actions.len() as f32;
        assert!(menu.y + total + 4.0 <= 592.0 + 0.01);
        assert!(menu.x + menu.item_width + 4.0 <= 792.0 + 0.01);
        assert!(menu.y - 4.0 >= 36.0 - 0.01);
    }

    #[test]
    fn build_context_menu_flips_into_the_window_near_an_edge() {
        let menu = build_context_menu(750.0, 10.0, false, true, 10.0, 20.0, 800.0, 600.0);
        assert!(menu.x + menu.item_width <= 800.0 - 8.0);
        assert!(menu.x >= 8.0);
    }
}
