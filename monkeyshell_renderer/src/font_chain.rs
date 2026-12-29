use std::collections::HashSet;
use std::sync::OnceLock;

pub(crate) const WINDOWS_CHAIN: [&str; 5] = ["Cascadia Mono", "Cascadia Code", "Consolas", "Lucida Console", "Courier New"];
pub(crate) const MACOS_CHAIN: [&str; 4] = ["Menlo", "SF Mono", "Monaco", "Courier New"];

pub(crate) fn platform_chain() -> &'static [&'static str] {
    if cfg!(windows) {
        &WINDOWS_CHAIN
    } else if cfg!(target_os = "macos") {
        &MACOS_CHAIN
    } else {
        &[]
    }
}

pub(crate) fn pick<'a>(requested: &'a str, installed: &dyn Fn(&str) -> bool, chain: &[&'a str]) -> &'a str {
    if chain.is_empty() || installed(requested) {
        return requested;
    }
    chain.iter().copied().find(|name| installed(name)).unwrap_or(requested)
}

fn installed_families() -> &'static HashSet<String> {
    static FAMILIES: OnceLock<HashSet<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let mut db = glyphon::fontdb::Database::new();
        db.load_system_fonts();
        db.faces()
            .flat_map(|face| face.families.iter().map(|(name, _)| name.to_lowercase()))
            .collect()
    })
}

pub(crate) fn resolve(requested: &str) -> &str {
    let chain = platform_chain();
    if chain.is_empty() {
        return requested;
    }
    pick(requested, &|name| installed_families().contains(&name.to_lowercase()), chain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn having(names: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |name| names.iter().any(|installed| installed.eq_ignore_ascii_case(name))
    }

    #[test]
    fn an_installed_family_is_kept() {
        let installed = having(&["JetBrainsMono Nerd Font Mono", "Consolas"]);
        assert_eq!(pick("JetBrainsMono Nerd Font Mono", &installed, &WINDOWS_CHAIN), "JetBrainsMono Nerd Font Mono");
    }

    #[test]
    fn a_missing_family_falls_back_along_the_chain_in_order() {
        assert_eq!(pick("JetBrainsMono Nerd Font Mono", &having(&["Consolas", "Lucida Console"]), &WINDOWS_CHAIN), "Consolas");
        assert_eq!(pick("X", &having(&["Cascadia Mono", "Consolas"]), &WINDOWS_CHAIN), "Cascadia Mono");
        assert_eq!(pick("X", &having(&["Lucida Console"]), &WINDOWS_CHAIN), "Lucida Console");
        assert_eq!(pick("X", &having(&["Menlo"]), &MACOS_CHAIN), "Menlo");
    }

    #[test]
    fn when_nothing_is_installed_the_requested_family_is_returned_unchanged() {
        assert_eq!(pick("X", &having(&[]), &WINDOWS_CHAIN), "X");
    }

    #[test]
    fn an_empty_chain_never_changes_the_family() {
        assert_eq!(pick("X", &having(&[]), &[]), "X");
        assert_eq!(pick("X", &having(&["Consolas"]), &[]), "X");
    }

    #[test]
    fn linux_has_no_chain_and_other_systems_do() {
        assert_eq!(platform_chain().is_empty(), !(cfg!(windows) || cfg!(target_os = "macos")));
        assert!(resolve("Anything At All") == "Anything At All" || platform_chain().len() > 1);
    }
}
