use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily, FontId};

use crate::metrics;

const REGULAR: &[u8] = include_bytes!("../../assets/fonts/UbuntuSans-Regular.ttf");
const MEDIUM: &[u8] = include_bytes!("../../assets/fonts/UbuntuSans-Medium.ttf");
const SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/UbuntuSans-SemiBold.ttf");

pub const REGULAR_NAME: &str = "UbuntuSans-Regular";
pub const MEDIUM_NAME: &str = "UbuntuSans-Medium";
pub const SEMIBOLD_NAME: &str = "UbuntuSans-SemiBold";
pub const MEDIUM_FAMILY: &str = "ui-medium";
pub const SEMIBOLD_FAMILY: &str = "ui-semibold";

pub fn medium_family() -> FontFamily {
    FontFamily::Name(Arc::from(MEDIUM_FAMILY))
}

pub fn semibold_family() -> FontFamily {
    FontFamily::Name(Arc::from(SEMIBOLD_FAMILY))
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, medium_family())
}

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, semibold_family())
}

pub fn body_sized(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn body() -> FontId {
    body_sized(metrics::TEXT_BODY)
}

pub fn definitions() -> FontDefinitions {
    let mut defs = FontDefinitions::default();
    let fallbacks = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (name, bytes) in [
        (REGULAR_NAME, REGULAR),
        (MEDIUM_NAME, MEDIUM),
        (SEMIBOLD_NAME, SEMIBOLD),
    ] {
        defs.font_data
            .insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    }
    let chain = |first: &str| -> Vec<String> {
        let mut list = vec![first.to_string()];
        if first != REGULAR_NAME {
            list.push(REGULAR_NAME.to_string());
        }
        list.extend(fallbacks.iter().cloned());
        list
    };
    defs.families
        .insert(FontFamily::Proportional, chain(REGULAR_NAME));
    defs.families.insert(medium_family(), chain(MEDIUM_NAME));
    defs.families
        .insert(semibold_family(), chain(SEMIBOLD_NAME));
    defs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contains(haystack: &[u8], needle: &str) -> bool {
        let ascii = needle.as_bytes().to_vec();
        let utf16: Vec<u8> = needle.encode_utf16().flat_map(u16::to_be_bytes).collect();
        [ascii, utf16]
            .iter()
            .any(|n| haystack.windows(n.len()).any(|w| w == n.as_slice()))
    }

    #[test]
    fn the_three_weights_are_embedded_with_their_licence_notice() {
        for bytes in [REGULAR, MEDIUM, SEMIBOLD] {
            assert_eq!(&bytes[..4], &[0, 1, 0, 0]);
            assert!(bytes.len() > 100_000);
            assert!(contains(bytes, "Ubuntu Font Licence 1.0"));
            assert!(contains(bytes, "Canonical Ltd"));
        }
    }

    #[test]
    fn proportional_text_starts_with_ubuntu_sans_and_keeps_the_fallbacks() {
        let defs = definitions();
        let proportional = &defs.families[&FontFamily::Proportional];
        assert_eq!(proportional[0], REGULAR_NAME);
        assert!(proportional.len() > 1);
        assert_eq!(defs.families[&semibold_family()][0], SEMIBOLD_NAME);
        assert_eq!(defs.families[&medium_family()][0], MEDIUM_NAME);
        assert!(defs.families[&medium_family()].contains(&REGULAR_NAME.to_string()));
        assert!(defs.families.contains_key(&FontFamily::Monospace));
    }
}
