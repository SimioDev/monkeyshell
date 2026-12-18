use monkeyshell_config::{
    Appearance, CursorShapeSetting, MAX_BLINK_INTERVAL_MS, MAX_INACTIVE_PANE_DIM, MIN_BLINK_INTERVAL_MS,
    PALETTE_PRESETS, UnfocusedCursor,
};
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

fn optional_color(ui: &mut egui::Ui, label: &str, value: &mut Option<Rgb>, fallback: Rgb) {
    ui.horizontal(|ui| {
        let mut enabled = value.is_some();
        if ui.checkbox(&mut enabled, label).changed() {
            *value = enabled.then_some(fallback);
        }
        if let Some(color) = value {
            let mut array = rgb_to_array(*color);
            if ui.color_edit_button_srgb(&mut array).changed() {
                *color = array_to_rgb(array);
            }
        }
    });
}

pub(crate) fn show(ui: &mut egui::Ui, appearance: &mut Appearance, preset_selected: &mut usize) {
    ui.scope(|ui| {
        ui.heading(tr("prefs.appearance"));
        ui.label(tr("prefs.palette_bold_text_cursor_and_pane"));
        ui.add_space(8.0);

        ui.label(egui::RichText::new(tr("prefs.palette")).strong());
        ui.horizontal(|ui| {
            let matching = preset_index(appearance);
            let selected = PALETTE_PRESETS.get(*preset_selected).map_or(tr("prefs.palette_custom"), |_| preset_label(*preset_selected));
            let shown = match matching {
                Some(index) if index == *preset_selected => selected.to_string(),
                Some(index) => tr_args("prefs.palette_matches", &[("name", selected), ("other", preset_label(index))]),
                None => tr_args("prefs.palette_customised", &[("name", selected)]),
            };
            egui::ComboBox::from_id_salt("appearance_palette_preset").selected_text(shown).show_ui(ui, |ui| {
                for index in 0..PALETTE_PRESETS.len() {
                    ui.selectable_value(preset_selected, index, preset_label(index));
                }
            });
            if ui.button(tr("prefs.apply_preset")).clicked() {
                apply_preset(appearance, *preset_selected);
            }
            if ui.button(tr("prefs.reset_palette")).clicked() {
                reset_palette(appearance);
                *preset_selected = 0;
            }
        });
        for (row, heading) in [(0usize, tr("prefs.palette_normal")), (1, tr("prefs.palette_bright"))] {
            ui.horizontal(|ui| {
                ui.label(format!("{heading:<7}"));
                for (column, name) in COLOR_NAMES.iter().enumerate() {
                    let slot = row * 8 + column;
                    let mut array = rgb_to_array(appearance.palette[slot]);
                    if ui.color_edit_button_srgb(&mut array).on_hover_text(tr(name)).changed() {
                        appearance.palette[slot] = array_to_rgb(array);
                    }
                }
            });
        }

        ui.add_space(8.0);
        ui.separator();
        ui.label(egui::RichText::new(tr("prefs.bold")).strong());
        ui.checkbox(&mut appearance.bold_is_bright, tr("prefs.bold_text_uses_the_bright_colors"));
        ui.checkbox(&mut appearance.allow_bold, tr("prefs.allow_bold_text"));

        ui.add_space(8.0);
        ui.separator();
        ui.label(egui::RichText::new(tr("prefs.cursor")).strong());
        egui::ComboBox::from_id_salt("appearance_cursor_shape")
            .selected_text(crate::labels::cursor_shape_text(appearance.cursor.shape))
            .show_ui(ui, |ui| {
                for shape in CursorShapeSetting::ALL {
                    ui.selectable_value(&mut appearance.cursor.shape, shape, crate::labels::cursor_shape_text(shape));
                }
            });
        ui.checkbox(&mut appearance.cursor.blink, tr("prefs.blink"));
        if appearance.cursor.blink {
            ui.add(
                egui::Slider::new(&mut appearance.cursor.blink_interval_ms, MIN_BLINK_INTERVAL_MS..=MAX_BLINK_INTERVAL_MS)
                    .text(tr("prefs.blink_interval_ms")),
            );
        }
        optional_color(ui, tr("prefs.custom_cursor_color"), &mut appearance.cursor.color, Rgb { r: 255, g: 255, b: 255 });
        ui.label(tr("prefs.when_the_pane_or_window_has"));
        egui::ComboBox::from_id_salt("appearance_cursor_unfocused")
            .selected_text(crate::labels::unfocused_cursor_text(appearance.cursor.unfocused))
            .show_ui(ui, |ui| {
                for mode in UnfocusedCursor::ALL {
                    ui.selectable_value(&mut appearance.cursor.unfocused, mode, crate::labels::unfocused_cursor_text(mode));
                }
            });

        ui.add_space(8.0);
        ui.separator();
        ui.label(egui::RichText::new(tr("prefs.panes")).strong());
        ui.add(
            egui::Slider::new(&mut appearance.inactive_pane_dim, 0.0..=MAX_INACTIVE_PANE_DIM)
                .text(tr("prefs.dim_inactive_panes")),
        );
        ui.label(tr("prefs.panes_receiving_a_broadcast_are_never"));

        ui.add_space(8.0);
        ui.separator();
        ui.label(egui::RichText::new(tr("prefs.pane_title_bars")).strong());
        optional_color(ui, tr("prefs.active_title_color"), &mut appearance.title_active_color, Rgb { r: 0x3a, g: 0x5a, b: 0x8c });
        optional_color(ui, tr("prefs.inactive_title_color"), &mut appearance.title_inactive_color, Rgb { r: 0x20, g: 0x24, b: 0x2c });
        optional_color(ui, tr("prefs.broadcast_title_color"), &mut appearance.title_broadcast_color, Rgb { r: 0x9c, g: 0x4a, b: 0x1a });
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
