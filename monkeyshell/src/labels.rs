use monkeyshell_config::{CursorShapeSetting, ExitAction, UnfocusedCursor};
use monkeyshell_ui::tr;

pub(crate) fn exit_action_text(action: ExitAction) -> &'static str {
    tr(match action {
        ExitAction::Close => "exit_action.close",
        ExitAction::Hold => "exit_action.hold",
        ExitAction::Restart => "exit_action.restart",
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
        for shape in CursorShapeSetting::ALL {
            assert_eq!(cursor_shape_text(shape), shape.label());
        }
        for mode in UnfocusedCursor::ALL {
            assert_eq!(unfocused_cursor_text(mode), mode.label());
        }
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
