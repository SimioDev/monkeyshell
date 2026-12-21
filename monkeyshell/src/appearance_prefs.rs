use monkeyshell_config::{
    Appearance, CursorShapeSetting, MAX_BLINK_INTERVAL_MS, MAX_INACTIVE_PANE_DIM, MIN_BLINK_INTERVAL_MS,
    PALETTE_PRESETS, UnfocusedCursor,
};
use monkeyshell_ui::widgets::{self, ButtonKind};
use monkeyshell_ui::{tr, tr_args};
use monkeyshell_vt::Rgb;

const COLOR_NAMES: [&str; 8] =
    ["color.black", "color.red", "color.green", "color.yellow", "color.blue", "color.magenta", "color.cyan", "color.white"];

fn preset_label(index: usize) -> &'static str {
    match PALETTE_PRESETS.get(index) {
        Some(_) if index == 0 => tr("prefs.preset_default"),
        Some(preset) => preset.name,
        None => "",
    }
}

pub(crate) fn rgb_to_array(rgb: Rgb) -> [u8; 3] {
    [rgb.r, rgb.g, rgb.b]
}

pub(crate) fn array_to_rgb(value: [u8; 3]) -> Rgb {
    Rgb { r: value[0], g: value[1], b: value[2] }
}

pub(crate) fn preset_index(appearance: &Appearance) -> Option<usize> {
    PALETTE_PRESETS.iter().position(|preset| preset.colors == appearance.palette)
}

pub(crate) fn apply_preset(appearance: &mut Appearance, index: usize) {
    if let Some(preset) = PALETTE_PRESETS.get(index) {
        appearance.palette = preset.colors;
    }
}

pub(crate) fn reset_palette(appearance: &mut Appearance) {
    appearance.palette = Appearance::default().palette;
}

fn optional_rgb(value: Option<Rgb>) -> Option<[u8; 3]> {
    value.map(rgb_to_array)
}

fn palette_names() -> [&'static str; 8] {
    COLOR_NAMES.map(tr)
}

pub(crate) fn show(ui: &mut egui::Ui, appearance: &mut Appearance, preset_selected: &mut usize) {
    use monkeyshell_ui::prefs;

    prefs::group(ui, Some(tr("prefs.palette")), |ui| {
        let matching = preset_index(appearance);
        let shown = match matching {
            Some(index) if index == *preset_selected => preset_label(index).to_string(),
            Some(index) => tr_args("prefs.palette_matches", &[("name", preset_label(*preset_selected)), ("other", preset_label(index))]),
            None => tr_args("prefs.palette_customised", &[("name", preset_label(*preset_selected))]),
        };
        prefs::row(ui, tr("prefs.preset"), Some(tr("prefs.preset_desc")), 220.0, |ui| {
            let mut picked: Option<usize> = None;
            egui::ComboBox::from_id_salt("appearance_palette_preset")
                .selected_text(shown)
                .width(192.0)
                .show_ui(ui, |ui| {
                    for index in 0..PALETTE_PRESETS.len() {
                        if ui.selectable_label(*preset_selected == index, preset_label(index)).clicked() {
                            picked = Some(index);
                        }
                    }
                });
            if let Some(index) = picked {
                *preset_selected = index;
                apply_preset(appearance, index);
            }
        });
        let mut colors: Vec<[u8; 3]> = appearance.palette.iter().map(|rgb| rgb_to_array(*rgb)).collect();
        let names = palette_names();
        let mut changed = false;
        changed |= prefs::palette_row(ui, tr("prefs.palette_normal"), "normal", &mut colors[0..8], &names);
        changed |= prefs::palette_row(ui, tr("prefs.palette_bright"), "bright", &mut colors[8..16], &names);
        if changed {
            for (slot, value) in colors.iter().enumerate() {
                appearance.palette[slot] = array_to_rgb(*value);
            }
        }
        prefs::row(ui, tr("prefs.reset_palette"), None, 90.0, |ui| {
            if widgets::button(ui, ButtonKind::Secondary, tr("prefs.reset")).clicked() {
                reset_palette(appearance);
                *preset_selected = 0;
            }
        });
    });

    prefs::group(ui, Some(tr("prefs.bold")), |ui| {
        prefs::switch_row(ui, tr("prefs.bold_text_uses_the_bright_colors"), Some(tr("prefs.bold_text_uses_the_bright_colors_desc")), &mut appearance.bold_is_bright);
        prefs::switch_row(ui, tr("prefs.allow_bold_text"), Some(tr("prefs.allow_bold_text_desc")), &mut appearance.allow_bold);
    });

    prefs::group(ui, Some(tr("prefs.cursor")), |ui| {
        let shapes: Vec<(CursorShapeSetting, String)> =
            CursorShapeSetting::ALL.iter().map(|shape| (*shape, crate::labels::cursor_shape_text(*shape).to_string())).collect();
        prefs::select_row(ui, tr("prefs.cursor_shape"), None, "appearance_cursor_shape", &mut appearance.cursor.shape, &shapes, 150.0);
        prefs::switch_row(ui, tr("prefs.blink"), None, &mut appearance.cursor.blink);
        if appearance.cursor.blink {
            let mut interval = appearance.cursor.blink_interval_ms as f32;
            if prefs::slider_row(
                ui,
                tr("prefs.blink_interval_ms"),
                None,
                &mut interval,
                MIN_BLINK_INTERVAL_MS as f32..=MAX_BLINK_INTERVAL_MS as f32,
                0,
                " ms",
            ) {
                appearance.cursor.blink_interval_ms = interval.round() as u32;
            }
        }
        let mut custom = optional_rgb(appearance.cursor.color);
        if prefs::optional_color_row(ui, tr("prefs.custom_cursor_color"), Some(tr("prefs.custom_cursor_color_desc")), "cursor_color", &mut custom, [255, 255, 255]) {
            appearance.cursor.color = custom.map(array_to_rgb);
        }
        let modes: Vec<(UnfocusedCursor, String)> =
            UnfocusedCursor::ALL.iter().map(|mode| (*mode, crate::labels::unfocused_cursor_text(*mode).to_string())).collect();
        prefs::select_row(
            ui,
            tr("prefs.when_the_pane_or_window_has"),
            Some(tr("prefs.when_the_pane_or_window_has_desc")),
            "appearance_cursor_unfocused",
            &mut appearance.cursor.unfocused,
            &modes,
            170.0,
        );
    });

    prefs::group(ui, Some(tr("prefs.panes")), |ui| {
        prefs::slider_row(
            ui,
            tr("prefs.dim_inactive_panes"),
            Some(tr("prefs.panes_receiving_a_broadcast_are_never")),
            &mut appearance.inactive_pane_dim,
            0.0..=MAX_INACTIVE_PANE_DIM,
            2,
            "",
        );
    });

    prefs::group(ui, Some(tr("prefs.pane_title_bars")), |ui| {
        for (label, id, value, fallback) in [
            (tr("prefs.active_title_color"), "title_active", &mut appearance.title_active_color, [0x3a, 0x5a, 0x8c]),
            (tr("prefs.inactive_title_color"), "title_inactive", &mut appearance.title_inactive_color, [0x20, 0x24, 0x2c]),
            (tr("prefs.broadcast_title_color"), "title_broadcast", &mut appearance.title_broadcast_color, [0x9c, 0x4a, 0x1a]),
        ] {
            let mut current = optional_rgb(*value);
            if prefs::optional_color_row(ui, label, None, id, &mut current, fallback) {
                *value = current.map(array_to_rgb);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applying_a_preset_replaces_only_the_palette() {
        let mut appearance = Appearance { bold_is_bright: true, ..Appearance::default() };
        apply_preset(&mut appearance, 2);
        assert_eq!(appearance.palette, PALETTE_PRESETS[2].colors);
        assert!(appearance.bold_is_bright);
        assert_eq!(preset_index(&appearance), Some(2));
    }

    #[test]
    fn an_out_of_range_preset_changes_nothing() {
        let mut appearance = Appearance::default();
        apply_preset(&mut appearance, 99);
        assert_eq!(appearance, Appearance::default());
    }

    #[test]
    fn reset_palette_restores_the_default_and_keeps_other_settings() {
        let mut appearance = Appearance { allow_bold: false, ..Appearance::default() };
        appearance.palette[3] = Rgb { r: 1, g: 2, b: 3 };
        assert_eq!(preset_index(&appearance), None);
        reset_palette(&mut appearance);
        assert_eq!(appearance.palette, Appearance::default().palette);
        assert!(!appearance.allow_bold);
        assert_eq!(preset_index(&appearance), Some(0));
    }

    #[test]
    fn color_conversion_round_trips() {
        let rgb = Rgb { r: 9, g: 99, b: 199 };
        assert_eq!(array_to_rgb(rgb_to_array(rgb)), rgb);
    }
}
