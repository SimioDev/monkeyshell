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
    assert!(found >= 2);
}
