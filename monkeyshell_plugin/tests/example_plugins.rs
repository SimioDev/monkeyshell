use std::fs;
use std::path::PathBuf;

use monkeyshell_plugin::store::Store;
use tempfile::tempdir;

fn examples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/plugins")
}

#[test]
fn every_example_plugin_installs_from_a_folder_and_from_an_exported_archive() {
    let mut found = 0;
    for entry in fs::read_dir(examples_dir()).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        found += 1;
        let tmp = tempdir().unwrap();
        let store = Store::new(tmp.path().join("store"));
        let manifest = store.install_from_dir(&dir).unwrap();

        let archive = tmp.path().join("out.mcplugin");
        store.export(&manifest.id, &archive).unwrap();
        let other = Store::new(tmp.path().join("other"));
        let imported = other.install_from_archive(&archive).unwrap();
        assert_eq!(imported.id, manifest.id);
    }
    assert!(found >= 6);
}

#[cfg(unix)]
#[test]
fn every_example_command_exists_and_is_executable_inside_its_folder() {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    for entry in fs::read_dir(examples_dir()).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        let text = fs::read_to_string(dir.join("plugin.toml")).unwrap();
        let manifest = monkeyshell_plugin::parse_manifest(&text).unwrap();
        for action in &manifest.actions {
            let program = &action.command[0];
            if program.contains('/') {
                let path = dir.join(program);
                let mode = fs::metadata(&path).unwrap_or_else(|_| panic!("{} is missing", path.display())).permissions().mode();
                assert!(mode & 0o111 != 0, "{} is not executable", path.display());
            }
            assert!(action.timeout_secs_or_default() <= 300);
        }
        assert!(dir.join("README.md").is_file(), "{} has no README", dir.display());
    }
}

#[test]
fn the_official_plugins_declare_only_the_permissions_they_need() {
    let expected = [
        ("explain-error", vec!["read_last_block"]),
        ("redact-secrets", vec!["read_selection", "read_last_block", "write_clipboard"]),
        ("agent-cost", vec![]),
        ("prompt-pack", vec!["paste_to_pane"]),
    ];
    for (id, permissions) in expected {
        let text = fs::read_to_string(examples_dir().join(id).join("plugin.toml")).unwrap();
        let manifest = monkeyshell_plugin::parse_manifest(&text).unwrap();
        let declared: Vec<String> = manifest.permissions.iter().map(|p| format!("{p:?}")).collect();
        let wanted: Vec<String> = permissions
            .iter()
            .map(|name| name.split('_').map(|w| w[..1].to_uppercase() + &w[1..]).collect::<String>())
            .collect();
        assert_eq!(declared, wanted, "{id}");
    }
}

#[cfg(unix)]
#[test]
fn the_python_checks_of_the_official_plugins_pass() {
    let tests = examples_dir().join("../plugin-tests");
    let Ok(output) = std::process::Command::new("python3")
        .args(["-I", "-m", "unittest", "discover", "-s"])
        .arg(&tests)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .output()
    else {
        return;
    };
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}
