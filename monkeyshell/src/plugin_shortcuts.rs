use std::collections::HashMap;

use monkeyshell_config::KeyCombo;

const NAMED_KEYS: [&str; 6] = ["pageup", "pagedown", "home", "end", "space", "insert"];

const RESERVED: [(&str, &str); 4] = [
    ("arrowup", "Resize pane"),
    ("arrowdown", "Resize pane"),
    ("arrowleft", "Resize pane"),
    ("arrowright", "Resize pane"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShortcutCandidate {
    pub(crate) plugin_id: String,
    pub(crate) action_id: String,
    pub(crate) shortcut: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShortcutNote {
    Invalid(String),
    Conflict(String),
}

impl ShortcutNote {
    pub(crate) fn describe(&self) -> String {
        match self {
            ShortcutNote::Invalid(reason) => monkeyshell_ui::tr_args("plugin.shortcut_invalid", &[("reason", reason)]),
            ShortcutNote::Conflict(owner) => monkeyshell_ui::tr_args("plugin.shortcut_conflict", &[("owner", owner)]),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ShortcutResolution {
    pub(crate) bindings: HashMap<KeyCombo, (String, String)>,
    pub(crate) notes: HashMap<(String, String), ShortcutNote>,
}

impl ShortcutResolution {
    pub(crate) fn shortcut_of(&self, plugin_id: &str, action_id: &str) -> Option<String> {
        self.bindings
            .iter()
            .find(|(_, (plugin, action))| plugin == plugin_id && action == action_id)
            .map(|(combo, _)| combo.format())
    }

    pub(crate) fn note_of(&self, plugin_id: &str, action_id: &str) -> Option<&ShortcutNote> {
        self.notes.get(&(plugin_id.to_string(), action_id.to_string()))
    }
}

pub(crate) fn parse_plugin_shortcut(raw: &str) -> Result<KeyCombo, String> {
    let combo = KeyCombo::parse(raw).ok_or_else(|| monkeyshell_ui::tr_args("plugin.err.invalid", &[("raw", raw)]))?;
    if !combo.ctrl || !combo.shift {
        return Err(monkeyshell_ui::tr_args("plugin.err.ctrl_shift", &[("raw", raw)]));
    }
    let key = combo.key.as_str();
    let single = key.chars().count() == 1 && key.chars().all(|c| c.is_alphanumeric());
    let function_key = key
        .strip_prefix('f')
        .and_then(|digits| digits.parse::<u8>().ok())
        .is_some_and(|number| (1..=12).contains(&number));
    if !(single || function_key || NAMED_KEYS.contains(&key) || RESERVED.iter().any(|(name, _)| *name == key)) {
        return Err(monkeyshell_ui::tr_args("plugin.err.unbindable", &[("raw", raw)]));
    }
    Ok(combo)
}

fn reserved_owner(combo: &KeyCombo) -> Option<&'static str> {
    if !(combo.ctrl && combo.shift) {
        return None;
    }
    RESERVED.iter().find(|(name, _)| *name == combo.key).map(|_| monkeyshell_ui::tr("plugin.reserved_resize"))
}

pub(crate) fn resolve_plugin_shortcuts(
    candidates: &[ShortcutCandidate],
    app_combos: &[(String, KeyCombo)],
) -> ShortcutResolution {
    let mut resolution = ShortcutResolution::default();
    let mut owners: HashMap<KeyCombo, String> = HashMap::new();
    let mut ordered: Vec<&ShortcutCandidate> = candidates.iter().collect();
    ordered.sort_by(|a, b| (&a.plugin_id, &a.action_id).cmp(&(&b.plugin_id, &b.action_id)));
    for candidate in ordered {
        let Some(raw) = candidate.shortcut.as_deref() else {
            continue;
        };
        let key = (candidate.plugin_id.clone(), candidate.action_id.clone());
        let combo = match parse_plugin_shortcut(raw) {
            Ok(combo) => combo,
            Err(reason) => {
                resolution.notes.insert(key, ShortcutNote::Invalid(reason));
                continue;
            }
        };
        if let Some(owner) = reserved_owner(&combo) {
            resolution.notes.insert(key, ShortcutNote::Conflict(owner.to_string()));
            continue;
        }
        if let Some((name, _)) = app_combos.iter().find(|(_, app_combo)| *app_combo == combo) {
            resolution.notes.insert(key, ShortcutNote::Conflict(name.clone()));
            continue;
        }
        if let Some(owner) = owners.get(&combo) {
            resolution.notes.insert(key, ShortcutNote::Conflict(owner.clone()));
            continue;
        }
        owners.insert(combo.clone(), format!("{} / {}", candidate.plugin_id, candidate.action_id));
        resolution.bindings.insert(combo, key);
    }
    resolution
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(plugin: &str, action: &str, shortcut: Option<&str>) -> ShortcutCandidate {
        ShortcutCandidate {
            plugin_id: plugin.to_string(),
            action_id: action.to_string(),
            shortcut: shortcut.map(str::to_string),
        }
    }

    fn app_combos() -> Vec<(String, KeyCombo)> {
        vec![
            ("New tab".to_string(), KeyCombo::new(true, true, "t")),
            ("Next tab".to_string(), KeyCombo::new(true, false, "pagedown")),
        ]
    }

    #[test]
    fn valid_shortcuts_parse_to_the_same_combo_the_app_uses() {
        assert_eq!(parse_plugin_shortcut("ctrl+shift+e"), Ok(KeyCombo::new(true, true, "e")));
        assert_eq!(parse_plugin_shortcut("Ctrl+Shift+M"), Ok(KeyCombo::new(true, true, "m")));
        assert_eq!(parse_plugin_shortcut("ctrl+shift+pagedown"), Ok(KeyCombo::new(true, true, "pagedown")));
        assert_eq!(parse_plugin_shortcut("ctrl+shift+space"), Ok(KeyCombo::new(true, true, "space")));
        assert_eq!(parse_plugin_shortcut("ctrl+shift+f5"), Ok(KeyCombo::new(true, true, "f5")));
        assert_eq!(parse_plugin_shortcut("shift+ctrl+7"), Ok(KeyCombo::new(true, true, "7")));
    }

    #[test]
    fn invalid_shortcuts_are_rejected_without_panicking() {
        for bad in [
            "", "+", "ctrl+", "ctrl+shift", "e", "ctrl+e", "shift+e", "ctrl+shift+e+f", "ctrl+shift+banana",
            "ctrl+shift+f13", "ctrl+shift+f0", "ctrl+shift+é\u{0}", "ctrl+shift+ ", "ctrl+shift+!", "ctrl++shift+e",
        ] {
            assert!(parse_plugin_shortcut(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn a_plain_valid_shortcut_is_bound_to_its_action() {
        let resolution = resolve_plugin_shortcuts(&[candidate("a", "go", Some("ctrl+shift+m"))], &app_combos());
        assert_eq!(
            resolution.bindings.get(&KeyCombo::new(true, true, "m")),
            Some(&("a".to_string(), "go".to_string()))
        );
        assert_eq!(resolution.shortcut_of("a", "go").as_deref(), Some("ctrl+shift+m"));
        assert!(resolution.notes.is_empty());
    }

    #[test]
    fn an_invalid_shortcut_is_noted_and_the_action_stays_without_one() {
        let resolution = resolve_plugin_shortcuts(&[candidate("a", "go", Some("nonsense"))], &app_combos());
        assert!(resolution.bindings.is_empty());
        assert!(matches!(resolution.note_of("a", "go"), Some(ShortcutNote::Invalid(_))));
        assert!(resolution.note_of("a", "go").unwrap().describe().starts_with("shortcut ignored:"));
    }

    #[test]
    fn the_application_always_wins_over_a_plugin() {
        let resolution = resolve_plugin_shortcuts(&[candidate("a", "go", Some("ctrl+shift+t"))], &app_combos());
        assert!(resolution.bindings.is_empty());
        assert_eq!(resolution.note_of("a", "go"), Some(&ShortcutNote::Conflict("New tab".to_string())));
        assert_eq!(resolution.note_of("a", "go").unwrap().describe(), "shortcut ignored: used by New tab");
    }

    #[test]
    fn fixed_application_shortcuts_are_reserved() {
        for key in ["arrowup", "arrowdown", "arrowleft", "arrowright"] {
            let shortcut = format!("ctrl+shift+{key}");
            let resolution = resolve_plugin_shortcuts(&[candidate("a", "go", Some(&shortcut))], &[]);
            assert!(resolution.bindings.is_empty(), "{shortcut}");
            assert!(matches!(resolution.note_of("a", "go"), Some(ShortcutNote::Conflict(_))), "{shortcut}");
        }
    }

    #[test]
    fn between_plugins_the_first_id_wins_and_the_other_loses_its_shortcut() {
        let candidates = [
            candidate("zeta", "go", Some("ctrl+shift+m")),
            candidate("alpha", "run", Some("ctrl+shift+m")),
        ];
        let resolution = resolve_plugin_shortcuts(&candidates, &app_combos());
        assert_eq!(
            resolution.bindings.get(&KeyCombo::new(true, true, "m")),
            Some(&("alpha".to_string(), "run".to_string()))
        );
        assert_eq!(
            resolution.note_of("zeta", "go"),
            Some(&ShortcutNote::Conflict("alpha / run".to_string()))
        );
        assert!(resolution.note_of("alpha", "run").is_none());
    }

    #[test]
    fn actions_without_a_shortcut_produce_nothing() {
        let resolution = resolve_plugin_shortcuts(&[candidate("a", "go", None)], &app_combos());
        assert_eq!(resolution, ShortcutResolution::default());
    }

    #[test]
    fn every_shortcut_in_the_bundled_examples_is_valid_and_free() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/plugins");
        let defaults = monkeyshell_config::Keybindings::default();
        let mut seen = 0;
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let text = std::fs::read_to_string(entry.path().join("plugin.toml")).unwrap();
            let manifest = monkeyshell_plugin::parse_manifest(&text).unwrap();
            for action in &manifest.actions {
                let Some(raw) = &action.shortcut else { continue };
                let combo = parse_plugin_shortcut(raw).unwrap();
                assert!(defaults.action_for(&combo).is_none(), "{raw} collides with an app default");
                seen += 1;
            }
        }
        assert!(seen >= 1);
    }
}
