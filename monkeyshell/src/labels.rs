use monkeyshell_config::{CursorShapeSetting, ExitAction, FocusMode, UnfocusedCursor};
use monkeyshell_ui::tr;

pub(crate) fn exit_action_text(action: ExitAction) -> &'static str {
    tr(match action {
        ExitAction::Close => "exit_action.close",
        ExitAction::Hold => "exit_action.hold",
        ExitAction::Restart => "exit_action.restart",
    })
}

pub(crate) fn focus_mode_text(mode: FocusMode) -> &'static str {
    tr(match mode {
        FocusMode::Click => "focus_mode.click",
        FocusMode::Sloppy => "focus_mode.sloppy",
    })
}

pub(crate) fn paste_images_text(mode: monkeyshell_config::PasteImages) -> &'static str {
    tr(match mode {
        monkeyshell_config::PasteImages::Path => "prefs.paste_images_path",
        monkeyshell_config::PasteImages::Off => "prefs.paste_images_off",
    })
}

pub(crate) fn scrollbar_mode_text(mode: monkeyshell_config::ScrollbarMode) -> &'static str {
    tr(match mode {
        monkeyshell_config::ScrollbarMode::Auto => "prefs.scrollbar_auto",
        monkeyshell_config::ScrollbarMode::Always => "prefs.scrollbar_always",
        monkeyshell_config::ScrollbarMode::Never => "prefs.scrollbar_never",
    })
}

pub(crate) fn completion_mode_text(mode: monkeyshell_config::CompletionMode) -> &'static str {
    tr(match mode {
        monkeyshell_config::CompletionMode::Off => "prefs.completion_mode_off",
        monkeyshell_config::CompletionMode::OnDemand => "prefs.completion_mode_on_demand",
        monkeyshell_config::CompletionMode::Auto => "prefs.completion_mode_auto",
    })
}

pub(crate) fn restore_mode_text(mode: monkeyshell_config::RestoreMode) -> &'static str {
    tr(match mode {
        monkeyshell_config::RestoreMode::Off => "prefs.session_restore_off",
        monkeyshell_config::RestoreMode::Ask => "prefs.session_restore_ask",
        monkeyshell_config::RestoreMode::On => "prefs.session_restore_on",
    })
}

pub(crate) fn cursor_shape_text(shape: CursorShapeSetting) -> &'static str {
    tr(match shape {
        CursorShapeSetting::Block => "cursor_shape.block",
        CursorShapeSetting::Underline => "cursor_shape.underline",
        CursorShapeSetting::Beam => "cursor_shape.beam",
    })
}

pub(crate) fn unfocused_cursor_text(mode: UnfocusedCursor) -> &'static str {
    tr(match mode {
        UnfocusedCursor::Hollow => "unfocused_cursor.hollow",
        UnfocusedCursor::None => "unfocused_cursor.none",
        UnfocusedCursor::Same => "unfocused_cursor.same",
    })
}

pub(crate) fn language_text(setting: monkeyshell_config::UiLanguage) -> &'static str {
    use monkeyshell_config::UiLanguage;
    match setting {
        UiLanguage::Auto => tr("prefs.language_auto"),
        UiLanguage::En => monkeyshell_ui::i18n::Lang::En.native_name(),
        UiLanguage::Es => monkeyshell_ui::i18n::Lang::Es.native_name(),
        UiLanguage::Fr => monkeyshell_ui::i18n::Lang::Fr.native_name(),
        UiLanguage::De => monkeyshell_ui::i18n::Lang::De.native_name(),
        UiLanguage::Pt => monkeyshell_ui::i18n::Lang::Pt.native_name(),
        UiLanguage::It => monkeyshell_ui::i18n::Lang::It.native_name(),
    }
}

pub(crate) fn permission_text(permission: monkeyshell_plugin::Permission) -> &'static str {
    use monkeyshell_plugin::Permission;
    tr(match permission {
        Permission::ReadSelection => "permission.read_selection",
        Permission::ReadLastBlock => "permission.read_last_block",
        Permission::ReadScreen => "permission.read_screen",
        Permission::WriteClipboard => "permission.write_clipboard",
        Permission::PasteToPane => "permission.paste_to_pane",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use monkeyshell_ui::i18n::{Lang, catalog};

    #[test]
    fn enum_labels_match_the_english_labels_of_the_config_crate() {
        for action in ExitAction::ALL {
            assert_eq!(exit_action_text(action), action.label());
        }
        for mode in FocusMode::ALL {
            assert_eq!(focus_mode_text(mode), mode.label());
        }
        for mode in monkeyshell_config::PasteImages::ALL {
            assert_eq!(paste_images_text(mode), mode.label());
        }
        for mode in monkeyshell_config::ScrollbarMode::ALL {
            assert_eq!(scrollbar_mode_text(mode), mode.label());
        }
        for shape in CursorShapeSetting::ALL {
            assert_eq!(cursor_shape_text(shape), shape.label());
        }
        for mode in UnfocusedCursor::ALL {
            assert_eq!(unfocused_cursor_text(mode), mode.label());
        }
    }

    #[cfg(unix)]
    #[test]
    fn switching_the_language_updates_the_config_clears_the_menu_and_persists() {
        let mut app = crate::test_support::test_app("lang-switch");
        app.config.ui.language = monkeyshell_config::UiLanguage::Es;
        app.config_path = monkeyshell_platform::dirs::short_temp_dir().join(format!("ms_lang_switch_{}.toml", std::process::id()));
        app.context_menu = Some(crate::context_menu::build_tab_context_menu(5.0, 5.0, 0, 9.0, 18.0, 800.0, 600.0));
        app.set_ui_language(monkeyshell_config::UiLanguage::En);
        assert_eq!(app.config.ui.language, monkeyshell_config::UiLanguage::En);
        assert!(app.context_menu.is_none());
        assert!(app.preferences_dirty && app.layout_dirty);
        let saved = std::fs::read_to_string(&app.config_path).unwrap();
        assert!(saved.contains("language = \"en\""), "{saved}");
        app.set_ui_language(monkeyshell_config::UiLanguage::En);
        std::fs::remove_file(&app.config_path).ok();
    }

    #[test]
    fn the_language_selector_names_each_language_in_its_own_language() {
        assert_eq!(language_text(monkeyshell_config::UiLanguage::En), "English");
        assert_eq!(language_text(monkeyshell_config::UiLanguage::Es), "Español");
        assert_eq!(language_text(monkeyshell_config::UiLanguage::Auto), "Automatic (system)");
        assert_eq!(monkeyshell_ui::i18n::tr_in(monkeyshell_ui::i18n::Lang::Es, "prefs.language_auto"), "Automático (sistema)");
    }

    #[test]
    fn permission_texts_match_the_plugin_crate_in_english() {
        use monkeyshell_plugin::Permission::*;
        for permission in [ReadSelection, ReadLastBlock, ReadScreen, WriteClipboard, PasteToPane] {
            assert_eq!(permission_text(permission), permission.describe());
        }
        assert!(catalog(Lang::Es)["permission.read_screen"] != catalog(Lang::En)["permission.read_screen"]);
    }
}
