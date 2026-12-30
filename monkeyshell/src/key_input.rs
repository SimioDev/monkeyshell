use monkeyshell_platform::Os;
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{Key, KeyCode, ModifiersState, NamedKey, NativeKeyCode, PhysicalKey, SmolStr};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct KeyInput {
    pub(crate) logical_key: Key,
    pub(crate) physical_key: PhysicalKey,
    pub(crate) key_without_modifiers: Key,
    pub(crate) text: Option<SmolStr>,
    pub(crate) text_with_all_modifiers: Option<SmolStr>,
    pub(crate) state: ElementState,
    pub(crate) repeat: bool,
}

impl From<&KeyEvent> for KeyInput {
    fn from(event: &KeyEvent) -> KeyInput {
        KeyInput {
            logical_key: event.logical_key.clone(),
            physical_key: event.physical_key,
            key_without_modifiers: event.key_without_modifiers(),
            text: event.text.clone(),
            text_with_all_modifiers: event.text_with_all_modifiers().map(SmolStr::new),
            state: event.state,
            repeat: event.repeat,
        }
    }
}

pub(crate) fn named_key_from_name(name: &str) -> Option<NamedKey> {
    let key = match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => NamedKey::Enter,
        "escape" | "esc" => NamedKey::Escape,
        "tab" => NamedKey::Tab,
        "backspace" => NamedKey::Backspace,
        "delete" | "del" => NamedKey::Delete,
        "insert" => NamedKey::Insert,
        "home" => NamedKey::Home,
        "end" => NamedKey::End,
        "pageup" | "page_up" => NamedKey::PageUp,
        "pagedown" | "page_down" => NamedKey::PageDown,
        "arrowup" | "up" => NamedKey::ArrowUp,
        "arrowdown" | "down" => NamedKey::ArrowDown,
        "arrowleft" | "left" => NamedKey::ArrowLeft,
        "arrowright" | "right" => NamedKey::ArrowRight,
        "space" => return None,
        "f1" => NamedKey::F1,
        "f2" => NamedKey::F2,
        "f3" => NamedKey::F3,
        "f4" => NamedKey::F4,
        "f5" => NamedKey::F5,
        "f6" => NamedKey::F6,
        "f7" => NamedKey::F7,
        "f8" => NamedKey::F8,
        "f9" => NamedKey::F9,
        "f10" => NamedKey::F10,
        "f11" => NamedKey::F11,
        "f12" => NamedKey::F12,
        _ => return None,
    };
    Some(key)
}

pub(crate) fn physical_key_for(key: &Key) -> PhysicalKey {
    let code = match key {
        Key::Character(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => match c.to_ascii_lowercase() {
                    'a' => KeyCode::KeyA,
                    'b' => KeyCode::KeyB,
                    'c' => KeyCode::KeyC,
                    'd' => KeyCode::KeyD,
                    'e' => KeyCode::KeyE,
                    'f' => KeyCode::KeyF,
                    'g' => KeyCode::KeyG,
                    'h' => KeyCode::KeyH,
                    'i' => KeyCode::KeyI,
                    'j' => KeyCode::KeyJ,
                    'k' => KeyCode::KeyK,
                    'l' => KeyCode::KeyL,
                    'm' => KeyCode::KeyM,
                    'n' => KeyCode::KeyN,
                    'o' => KeyCode::KeyO,
                    'p' => KeyCode::KeyP,
                    'q' => KeyCode::KeyQ,
                    'r' => KeyCode::KeyR,
                    's' => KeyCode::KeyS,
                    't' => KeyCode::KeyT,
                    'u' => KeyCode::KeyU,
                    'v' => KeyCode::KeyV,
                    'w' => KeyCode::KeyW,
                    'x' => KeyCode::KeyX,
                    'y' => KeyCode::KeyY,
                    'z' => KeyCode::KeyZ,
                    '0' => KeyCode::Digit0,
                    '1' => KeyCode::Digit1,
                    '2' => KeyCode::Digit2,
                    '3' => KeyCode::Digit3,
                    '4' => KeyCode::Digit4,
                    '5' => KeyCode::Digit5,
                    '6' => KeyCode::Digit6,
                    '7' => KeyCode::Digit7,
                    '8' => KeyCode::Digit8,
                    '9' => KeyCode::Digit9,
                    _ => return PhysicalKey::Unidentified(NativeKeyCode::Unidentified),
                },
                _ => return PhysicalKey::Unidentified(NativeKeyCode::Unidentified),
            }
        }
        Key::Named(NamedKey::Enter) => KeyCode::Enter,
        Key::Named(NamedKey::Escape) => KeyCode::Escape,
        Key::Named(NamedKey::Tab) => KeyCode::Tab,
        Key::Named(NamedKey::Backspace) => KeyCode::Backspace,
        _ => return PhysicalKey::Unidentified(NativeKeyCode::Unidentified),
    };
    PhysicalKey::Code(code)
}

pub(crate) fn is_altgr_text(modifiers: ModifiersState, text: Option<&str>) -> bool {
    modifiers.contains(ModifiersState::CONTROL | ModifiersState::ALT)
        && !modifiers.contains(ModifiersState::SUPER)
        && text.is_some_and(|text| !text.is_empty() && text.chars().all(|c| !c.is_control()))
}

pub(crate) fn without_altgr(modifiers: ModifiersState) -> ModifiersState {
    modifiers - (ModifiersState::CONTROL | ModifiersState::ALT)
}

pub(crate) fn is_option_text(modifiers: ModifiersState, text: Option<&str>) -> bool {
    modifiers.contains(ModifiersState::ALT)
        && !modifiers.intersects(ModifiersState::CONTROL | ModifiersState::SUPER)
        && text.is_some_and(|text| !text.is_empty() && text.chars().all(|c| !c.is_control() && !('\u{f700}'..='\u{f8ff}').contains(&c)))
}

pub(crate) fn effective_modifiers(modifiers: ModifiersState, text: Option<&str>, os: Os) -> ModifiersState {
    match os {
        Os::Windows if is_altgr_text(modifiers, text) => without_altgr(modifiers),
        Os::MacOs if is_option_text(modifiers, text) => modifiers - ModifiersState::ALT,
        _ => modifiers,
    }
}

pub(crate) fn command_key_modifiers(modifiers: ModifiersState, key: &Key, os: Os) -> Option<ModifiersState> {
    (os == Os::MacOs
        && modifiers.contains(ModifiersState::SUPER)
        && !modifiers.intersects(ModifiersState::CONTROL | ModifiersState::ALT)
        && matches!(key, Key::Character(_)))
    .then_some(ModifiersState::CONTROL | ModifiersState::SHIFT)
}

pub(crate) fn parse_modifiers<S: AsRef<str>>(names: &[S]) -> ModifiersState {
    let mut state = ModifiersState::empty();
    for name in names {
        match name.as_ref().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => state |= ModifiersState::CONTROL,
            "shift" => state |= ModifiersState::SHIFT,
            "alt" => state |= ModifiersState::ALT,
            "super" | "meta" | "logo" => state |= ModifiersState::SUPER,
            _ => {}
        }
    }
    state
}

pub(crate) fn synthetic_key_input(
    key: &str,
    text: Option<&str>,
    modifiers: ModifiersState,
    state: ElementState,
) -> Option<KeyInput> {
    let logical_key = if key == " " || key.eq_ignore_ascii_case("space") {
        Key::Named(NamedKey::Space)
    } else if let Some(named) = named_key_from_name(key) {
        Key::Named(named)
    } else if key.chars().count() == 1 {
        Key::Character(SmolStr::new(key))
    } else {
        return None;
    };
    let default_text = match &logical_key {
        Key::Character(c) => Some(c.clone()),
        Key::Named(NamedKey::Space) => Some(SmolStr::new(" ")),
        Key::Named(NamedKey::Enter) => Some(SmolStr::new("\r")),
        Key::Named(NamedKey::Tab) => Some(SmolStr::new("\t")),
        _ => None,
    };
    let text = match text {
        Some(text) if !text.is_empty() => Some(SmolStr::new(text)),
        Some(_) => None,
        None => default_text,
    };
    let text = if modifiers.control_key() && !modifiers.alt_key() {
        text.and_then(|t| ctrl_text(&t))
    } else {
        text
    };
    let base = match &logical_key {
        Key::Character(c) => Key::Character(SmolStr::new(c.to_lowercase())),
        other => other.clone(),
    };
    Some(KeyInput {
        physical_key: physical_key_for(&base),
        key_without_modifiers: base,
        logical_key,
        text: text.clone(),
        text_with_all_modifiers: text,
        state,
        repeat: false,
    })
}

fn ctrl_text(text: &SmolStr) -> Option<SmolStr> {
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return Some(text.clone());
    };
    let lower = c.to_ascii_lowercase();
    if lower.is_ascii_lowercase() {
        let code = (lower as u8 - b'a' + 1) as char;
        return Some(SmolStr::new(code.to_string()));
    }
    Some(text.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn option_that_composes_a_character_is_typed_on_macos_and_stays_alt_elsewhere() {
        let alt = ModifiersState::ALT;
        assert_eq!(effective_modifiers(alt, Some("@"), Os::MacOs), ModifiersState::empty());
        assert_eq!(effective_modifiers(alt | ModifiersState::SHIFT, Some("\\"), Os::MacOs), ModifiersState::SHIFT);
        assert_eq!(effective_modifiers(alt, Some("@"), Os::Linux), alt);
        assert_eq!(effective_modifiers(alt, Some("\u{f702}"), Os::MacOs), alt);
        assert_eq!(effective_modifiers(alt, Some("\r"), Os::MacOs), alt);
        assert_eq!(effective_modifiers(alt, None, Os::MacOs), alt);
        let control_option = alt | ModifiersState::CONTROL;
        assert_eq!(effective_modifiers(control_option, Some("@"), Os::MacOs), control_option);
    }

    #[test]
    fn command_letters_stand_for_ctrl_shift_only_on_macos() {
        let command = ModifiersState::SUPER;
        let copy = Key::Character(SmolStr::new("c"));
        let expected = Some(ModifiersState::CONTROL | ModifiersState::SHIFT);
        assert_eq!(command_key_modifiers(command, &copy, Os::MacOs), expected);
        assert_eq!(command_key_modifiers(command | ModifiersState::SHIFT, &copy, Os::MacOs), expected);
        assert_eq!(command_key_modifiers(command, &copy, Os::Linux), None);
        assert_eq!(command_key_modifiers(command, &copy, Os::Windows), None);
        assert_eq!(command_key_modifiers(ModifiersState::CONTROL, &copy, Os::MacOs), None);
        assert_eq!(command_key_modifiers(command | ModifiersState::ALT, &copy, Os::MacOs), None);
        assert_eq!(command_key_modifiers(command, &Key::Named(NamedKey::Tab), Os::MacOs), None);
    }

    #[test]
    fn modifiers_parse_case_insensitively_and_ignore_unknown_names() {
        let state = parse_modifiers(&["Ctrl", "SHIFT", "bogus"]);
        assert_eq!(state, ModifiersState::CONTROL | ModifiersState::SHIFT);
        assert_eq!(parse_modifiers::<&str>(&[]), ModifiersState::empty());
    }

    #[test]
    fn named_keys_resolve_by_name_and_unknown_names_do_not() {
        assert_eq!(named_key_from_name("Enter"), Some(NamedKey::Enter));
        assert_eq!(named_key_from_name("f5"), Some(NamedKey::F5));
        assert_eq!(named_key_from_name("nope"), None);
    }

    #[test]
    fn a_plain_character_carries_its_text() {
        let input = synthetic_key_input("a", None, ModifiersState::empty(), ElementState::Pressed).unwrap();
        assert_eq!(input.logical_key, Key::Character(SmolStr::new("a")));
        assert_eq!(input.text.as_deref(), Some("a"));
        assert_eq!(input.physical_key, PhysicalKey::Code(KeyCode::KeyA));
    }

    #[test]
    fn control_letters_produce_c0_text() {
        let input = synthetic_key_input("c", None, ModifiersState::CONTROL, ElementState::Pressed).unwrap();
        assert_eq!(input.text.as_deref(), Some("\u{3}"));
        assert_eq!(input.key_without_modifiers, Key::Character(SmolStr::new("c")));
    }

    #[test]
    fn enter_carries_a_carriage_return() {
        let input = synthetic_key_input("Enter", None, ModifiersState::empty(), ElementState::Pressed).unwrap();
        assert_eq!(input.logical_key, Key::Named(NamedKey::Enter));
        assert_eq!(input.text.as_deref(), Some("\r"));
    }

    #[test]
    fn multi_character_unknown_names_are_rejected() {
        assert!(synthetic_key_input("bogus", None, ModifiersState::empty(), ElementState::Pressed).is_none());
    }

    const ALTGR: ModifiersState = ModifiersState::CONTROL.union(ModifiersState::ALT);

    #[test]
    fn altgr_characters_of_spanish_german_and_french_layouts_are_text() {
        for text in ["@", "\\", "{", "}", "[", "]", "|", "~", "\u{20ac}", "#", "\u{b5}", "\u{df}"] {
            assert!(is_altgr_text(ALTGR, Some(text)), "{text}");
        }
    }

    #[test]
    fn a_real_ctrl_alt_shortcut_is_not_altgr_text() {
        assert!(!is_altgr_text(ALTGR, Some("\u{1}")));
        assert!(!is_altgr_text(ALTGR, Some("\u{1b}")));
        assert!(!is_altgr_text(ALTGR, None));
        assert!(!is_altgr_text(ALTGR, Some("")));
    }

    #[test]
    fn altgr_needs_both_control_and_alt_and_no_super() {
        assert!(!is_altgr_text(ModifiersState::CONTROL, Some("@")));
        assert!(!is_altgr_text(ModifiersState::ALT, Some("@")));
        assert!(!is_altgr_text(ModifiersState::empty(), Some("@")));
        assert!(!is_altgr_text(ALTGR | ModifiersState::SUPER, Some("@")));
        assert!(is_altgr_text(ALTGR | ModifiersState::SHIFT, Some("\\")));
    }

    #[test]
    fn effective_modifiers_drop_control_and_alt_only_on_windows() {
        let shifted = ALTGR | ModifiersState::SHIFT;
        assert_eq!(effective_modifiers(shifted, Some("@"), Os::Windows), ModifiersState::SHIFT);
        assert_eq!(effective_modifiers(shifted, Some("@"), Os::Linux), shifted);
        assert_eq!(effective_modifiers(ALTGR, Some("\u{1}"), Os::Windows), ALTGR);
        assert_eq!(effective_modifiers(ModifiersState::CONTROL, Some("c"), Os::Windows), ModifiersState::CONTROL);
    }
}
