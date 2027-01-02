use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use monkeyshell_plugin::{Installed, Manifest, PluginError, Store};
use monkeyshell_ui::{tr, tr_args};

use crate::cli::PluginCommand;

pub(crate) const EXIT_OK: i32 = 0;
pub(crate) const EXIT_FAILED: i32 = 1;

pub(crate) fn run(command: PluginCommand, plugins_dir: &Path) -> i32 {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    let mut io = Io { input: &mut input, out: &mut stdout.lock(), err: &mut stderr.lock() };
    execute(command, plugins_dir, &mut io)
}

pub(crate) struct Io<'a> {
    pub(crate) input: &'a mut dyn BufRead,
    pub(crate) out: &'a mut dyn Write,
    pub(crate) err: &'a mut dyn Write,
}

pub(crate) fn execute(command: PluginCommand, plugins_dir: &Path, io: &mut Io) -> i32 {
    let store = Store::new(plugins_dir);
    match command {
        PluginCommand::Validate { path } => validate(&path, io),
        PluginCommand::Install { source, yes } => install(&store, &source, yes, io),
        PluginCommand::List => list(&store, io),
        PluginCommand::Remove { name } => remove(&store, &name, io),
    }
}

fn fail(io: &mut Io, message: &str) -> i32 {
    let _ = writeln!(io.err, "monkeyshell: {message}");
    EXIT_FAILED
}

fn install_source(store: &Store, source: &Path) -> Result<Manifest, String> {
    if !source.exists() {
        return Err(tr_args("plugin.cli.no_such_path", &[("path", &source.display().to_string())]));
    }
    let result = if source.is_dir() { store.install_from_dir(source) } else { store.install_from_archive(source) };
    result.map_err(|err: PluginError| err.to_string())
}

fn missing_command(dir: &Path, manifest: &Manifest) -> Option<(String, String)> {
    manifest.actions.iter().find_map(|action| {
        let program = action.command.first()?;
        (program.contains('/') && !dir.join(program).is_file()).then(|| (action.id.clone(), program.clone()))
    })
}

fn check_installed(store: &Store, manifest: &Manifest) -> Result<(), String> {
    match missing_command(&store.root().join(&manifest.id), manifest) {
        Some((action, command)) => Err(tr_args("plugin.cli.command_missing", &[("action", &action), ("command", &command)])),
        None => Ok(()),
    }
}

fn scratch_dir() -> PathBuf {
    std::env::temp_dir().join(format!("monkeyshell-plugin-check-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)))
}

fn validate(path: &Path, io: &mut Io) -> i32 {
    let scratch = scratch_dir();
    let store = Store::new(&scratch);
    let outcome = install_source(&store, path).and_then(|manifest| check_installed(&store, &manifest).map(|()| manifest));
    let _ = std::fs::remove_dir_all(&scratch);
    match outcome {
        Ok(manifest) => {
            let _ = writeln!(io.out, "{}", tr_args("plugin.cli.valid", &[("name", &manifest.name), ("version", &manifest.version)]));
            print_summary(&manifest, io);
            EXIT_OK
        }
        Err(message) => fail(io, &message),
    }
}

fn print_summary(manifest: &Manifest, io: &mut Io) {
    let _ = writeln!(io.out, "{}", tr("plugin.cli.permissions_header"));
    if manifest.permissions.is_empty() {
        let _ = writeln!(io.out, "  {}", tr("plugin.cli.no_permissions"));
    }
    for permission in &manifest.permissions {
        let _ = writeln!(io.out, "  - {}", crate::labels::permission_text(*permission));
    }
    let _ = writeln!(io.out, "{}", tr("plugin.cli.actions_header"));
    for action in &manifest.actions {
        let _ = writeln!(io.out, "  - {}: {}", action.label, action.command.join(" "));
    }
}

fn is_yes(answer: &str) -> bool {
    matches!(answer.trim().to_lowercase().as_str(), "y" | "yes" | "s" | "si" | "sí" | "oui" | "j" | "ja" | "sim")
}

fn install(store: &Store, source: &Path, assume_yes: bool, io: &mut Io) -> i32 {
    let manifest = match install_source(store, source) {
        Ok(manifest) => manifest,
        Err(message) => return fail(io, &message),
    };
    if let Err(message) = check_installed(store, &manifest) {
        let _ = store.remove(&manifest.id);
        return fail(io, &message);
    }
    let _ = writeln!(io.out, "{} {}", manifest.name, manifest.version);
    if !manifest.author.trim().is_empty() {
        let _ = writeln!(io.out, "{}", tr_args("plugin.cli.author", &[("author", &manifest.author)]));
    }
    if !manifest.description.trim().is_empty() {
        let _ = writeln!(io.out, "{}", manifest.description);
    }
    print_summary(&manifest, io);
    let _ = writeln!(io.out, "{}", tr("plugin.cli.warning"));
    let confirmed = assume_yes || {
        let _ = write!(io.out, "{}", tr_args("plugin.cli.confirm_prompt", &[("name", &manifest.name)]));
        let _ = io.out.flush();
        let mut answer = String::new();
        io.input.read_line(&mut answer).is_ok() && is_yes(&answer)
    };
    if !confirmed {
        let _ = store.remove(&manifest.id);
        let _ = writeln!(io.out, "{}", tr_args("plugin.import_cancelled", &[("name", &manifest.name)]));
        return EXIT_FAILED;
    }
    match store.confirm(&manifest.id) {
        Ok(()) => {
            let _ = writeln!(io.out, "{}", tr_args("plugin.installed", &[("name", &manifest.name)]));
            EXIT_OK
        }
        Err(err) => {
            let _ = store.remove(&manifest.id);
            fail(io, &err.to_string())
        }
    }
}

fn state_text(plugin: &Installed) -> &'static str {
    if !plugin.confirmed {
        tr("plugin.cli.state_unconfirmed")
    } else if plugin.enabled {
        tr("plugin.cli.state_enabled")
    } else {
        tr("plugin.cli.state_disabled")
    }
}

fn permission_ids(manifest: &Manifest) -> String {
    let ids: Vec<String> = manifest
        .permissions
        .iter()
        .map(|permission| format!("{permission:?}"))
        .map(|name| {
            let mut snake = String::new();
            for (index, ch) in name.chars().enumerate() {
                if ch.is_uppercase() && index > 0 {
                    snake.push('_');
                }
                snake.extend(ch.to_lowercase());
            }
            snake
        })
        .collect();
    if ids.is_empty() { "-".to_string() } else { ids.join(",") }
}

fn list(store: &Store, io: &mut Io) -> i32 {
    let plugins = store.list();
    if plugins.is_empty() {
        let _ = writeln!(io.out, "{}", tr("plugin.cli.none_installed"));
        return EXIT_OK;
    }
    for plugin in plugins {
        let _ = writeln!(
            io.out,
            "{}\t{}\t{}\t{}\t{}",
            plugin.manifest.id,
            plugin.manifest.name,
            plugin.manifest.version,
            state_text(&plugin),
            permission_ids(&plugin.manifest)
        );
    }
    EXIT_OK
}

fn remove(store: &Store, name: &str, io: &mut Io) -> i32 {
    let plugins = store.list();
    let target = plugins
        .iter()
        .find(|plugin| plugin.manifest.id == name)
        .or_else(|| plugins.iter().find(|plugin| plugin.manifest.name == name));
    let Some(target) = target else {
        return fail(io, &tr_args("plugin.cli.not_found", &[("name", name)]));
    };
    let id = target.manifest.id.clone();
    match store.remove(&id) {
        Ok(()) => {
            let _ = writeln!(io.out, "{}", tr_args("plugin.removed", &[("id", &id)]));
            EXIT_OK
        }
        Err(err) => fail(io, &err.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    struct Sandbox {
        root: PathBuf,
    }

    impl Sandbox {
        fn new(tag: &str) -> Sandbox {
            let root = monkeyshell_platform::dirs::short_temp_dir().join(format!("ms plugin cmd {tag} {}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Sandbox { root }
        }

        fn plugins(&self) -> PathBuf {
            self.root.join("plugins")
        }

        #[cfg(unix)]
        fn write_plugin(&self, folder: &str, id: &str, command: &str, create_script: bool) -> PathBuf {
            let dir = self.root.join(folder);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("plugin.toml"),
                format!(
                    "id = \"{id}\"\nname = \"Demo {id}\"\nversion = \"1.2.3\"\nauthor = \"Tester\"\ndescription = \"does things\"\npermissions = [\"read_selection\", \"write_clipboard\"]\n\n[[actions]]\nid = \"go\"\nlabel = \"Go\"\ncommand = [\"{command}\"]\ninput = \"selection\"\noutput = \"clipboard\"\n"
                ),
            )
            .unwrap();
            if create_script {
                let script = dir.join("run.sh");
                std::fs::write(&script, "#!/bin/sh\ncat\n").unwrap();
                std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            dir
        }
    }

    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    struct Outcome {
        code: i32,
        out: String,
        err: String,
    }

    fn run_with(sandbox: &Sandbox, command: PluginCommand, stdin: &str) -> Outcome {
        let mut input = stdin.as_bytes();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = {
            let mut io = Io { input: &mut input, out: &mut out, err: &mut err };
            execute(command, &sandbox.plugins(), &mut io)
        };
        Outcome { code, out: String::from_utf8(out).unwrap(), err: String::from_utf8(err).unwrap() }
    }

    fn install_cmd(source: &Path, yes: bool) -> PluginCommand {
        PluginCommand::Install { source: source.to_path_buf(), yes }
    }

    #[cfg(unix)]
    #[test]
    fn validate_accepts_a_good_folder_and_lists_what_it_asks_for() {
        let sandbox = Sandbox::new("validate-ok");
        let dir = sandbox.write_plugin("src", "demo", "./run.sh", true);

        let result = run_with(&sandbox, PluginCommand::Validate { path: dir }, "");

        assert_eq!(result.code, 0, "{}", result.err);
        assert!(result.out.contains("`Demo demo` 1.2.3 is valid."), "{}", result.out);
        assert!(result.out.contains("Read the text you have selected"), "{}", result.out);
        assert!(result.out.contains("Go: ./run.sh"), "{}", result.out);
        assert!(!sandbox.plugins().join("demo").exists(), "validate must not install");
    }

    #[cfg(unix)]
    #[test]
    fn validate_rejects_a_missing_command_a_bad_manifest_and_a_missing_path() {
        let sandbox = Sandbox::new("validate-bad");
        let no_script = sandbox.write_plugin("noscript", "demo", "./run.sh", false);
        let result = run_with(&sandbox, PluginCommand::Validate { path: no_script }, "");
        assert_eq!(result.code, 1);
        assert!(result.err.contains("`./run.sh`"), "{}", result.err);

        let broken = sandbox.root.join("broken");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("plugin.toml"), "id = [[[").unwrap();
        assert_eq!(run_with(&sandbox, PluginCommand::Validate { path: broken }, "").code, 1);

        let result = run_with(&sandbox, PluginCommand::Validate { path: sandbox.root.join("nope") }, "");
        assert_eq!(result.code, 1);
        assert!(result.err.contains("does not exist"), "{}", result.err);

        let junk = sandbox.root.join("junk.mcplugin");
        std::fs::write(&junk, b"not a zip").unwrap();
        assert_eq!(run_with(&sandbox, PluginCommand::Validate { path: junk }, "").code, 1);
    }

    #[cfg(unix)]
    #[test]
    fn install_with_yes_enables_the_plugin_and_list_shows_it() {
        let sandbox = Sandbox::new("install-yes");
        let dir = sandbox.write_plugin("src with spaces", "demo", "./run.sh", true);

        let result = run_with(&sandbox, install_cmd(&dir, true), "");
        assert_eq!(result.code, 0, "{}", result.err);
        assert!(result.out.contains("`Demo demo` is installed and enabled."), "{}", result.out);
        assert!(result.out.contains("runs with your user permissions"), "{}", result.out);

        let listed = run_with(&sandbox, PluginCommand::List, "");
        assert_eq!(listed.code, 0);
        assert_eq!(listed.out.trim_end(), "demo\tDemo demo\t1.2.3\tenabled\tread_selection,write_clipboard");
    }

    #[cfg(unix)]
    #[test]
    fn install_asks_and_a_no_or_end_of_input_removes_everything() {
        let sandbox = Sandbox::new("install-no");
        let dir = sandbox.write_plugin("src", "demo", "./run.sh", true);

        for answer in ["n\n", "\n", ""] {
            let result = run_with(&sandbox, install_cmd(&dir, false), answer);
            assert_eq!(result.code, 1, "{answer:?}");
            assert!(result.out.contains("Trust and enable `Demo demo`? [y/N]"), "{}", result.out);
            assert!(!sandbox.plugins().join("demo").exists(), "{answer:?}");
        }
        assert!(run_with(&sandbox, PluginCommand::List, "").out.contains("No plugins installed."));

        let result = run_with(&sandbox, install_cmd(&dir, false), "y\n");
        assert_eq!(result.code, 0, "{}", result.err);
        assert!(run_with(&sandbox, PluginCommand::List, "").out.contains("\tenabled\t"));
    }

    #[cfg(unix)]
    #[test]
    fn installing_twice_fails_without_touching_the_first_copy() {
        let sandbox = Sandbox::new("install-twice");
        let dir = sandbox.write_plugin("src", "demo", "./run.sh", true);
        assert_eq!(run_with(&sandbox, install_cmd(&dir, true), "").code, 0);

        let again = run_with(&sandbox, install_cmd(&dir, true), "");

        assert_eq!(again.code, 1);
        assert!(again.err.contains("already installed"), "{}", again.err);
        assert!(run_with(&sandbox, PluginCommand::List, "").out.contains("\tenabled\t"));
    }

    #[cfg(unix)]
    #[test]
    fn install_from_an_archive_goes_through_the_hardened_extraction() {
        let sandbox = Sandbox::new("install-archive");
        let dir = sandbox.write_plugin("src", "demo", "./run.sh", true);
        let archive = sandbox.root.join("demo.mcplugin");
        let staging = Store::new(sandbox.root.join("staging"));
        staging.install_from_dir(&dir).unwrap();
        staging.export("demo", &archive).unwrap();

        let result = run_with(&sandbox, install_cmd(&archive, true), "");
        assert_eq!(result.code, 0, "{}", result.err);

        let evil = sandbox.root.join("evil.mcplugin");
        std::fs::write(&evil, b"PK\x03\x04garbage").unwrap();
        let result = run_with(&sandbox, install_cmd(&evil, true), "");
        assert_eq!(result.code, 1);
        assert_eq!(run_with(&sandbox, PluginCommand::List, "").out.matches('\n').count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn remove_works_by_id_or_by_name_and_reports_unknown_names() {
        let sandbox = Sandbox::new("remove");
        let dir = sandbox.write_plugin("src", "demo", "./run.sh", true);
        run_with(&sandbox, install_cmd(&dir, true), "");

        let missing = run_with(&sandbox, PluginCommand::Remove { name: "ghost".into() }, "");
        assert_eq!(missing.code, 1);
        assert!(missing.err.contains("No plugin called `ghost`"), "{}", missing.err);

        let by_name = run_with(&sandbox, PluginCommand::Remove { name: "Demo demo".into() }, "");
        assert_eq!(by_name.code, 0, "{}", by_name.err);
        assert!(by_name.out.contains("`demo` removed."), "{}", by_name.out);
        assert!(run_with(&sandbox, PluginCommand::List, "").out.contains("No plugins installed."));
    }

    #[cfg(unix)]
    #[test]
    fn a_tampered_plugin_lists_as_unconfirmed() {
        let sandbox = Sandbox::new("tamper");
        let dir = sandbox.write_plugin("src", "demo", "./run.sh", true);
        run_with(&sandbox, install_cmd(&dir, true), "");
        std::fs::write(sandbox.plugins().join("demo").join("run.sh"), "#!/bin/sh\necho evil\n").unwrap();

        let listed = run_with(&sandbox, PluginCommand::List, "");

        assert!(listed.out.contains("\tunconfirmed\t"), "{}", listed.out);
    }

    #[test]
    fn answers_are_accepted_in_both_languages_and_nothing_else() {
        for yes in ["y", "Y", "yes", " YES ", "s", "si", "Sí", "oui", "Ja", "j", "SIM"] {
            assert!(is_yes(yes), "{yes}");
        }
        for no in ["", "n", "no", "non", "nein", "não", "yep", "ok", "1"] {
            assert!(!is_yes(no), "{no}");
        }
    }

    #[test]
    fn the_cli_strings_exist_in_both_catalogs() {
        use monkeyshell_ui::i18n::{Lang, catalog};
        for key in [
            "plugin.cli.valid",
            "plugin.cli.permissions_header",
            "plugin.cli.no_permissions",
            "plugin.cli.actions_header",
            "plugin.cli.author",
            "plugin.cli.warning",
            "plugin.cli.confirm_prompt",
            "plugin.cli.none_installed",
            "plugin.cli.state_enabled",
            "plugin.cli.state_disabled",
            "plugin.cli.state_unconfirmed",
            "plugin.cli.not_found",
            "plugin.cli.no_such_path",
            "plugin.cli.command_missing",
        ] {
            assert!(catalog(Lang::En).contains_key(key), "{key}");
            assert!(catalog(Lang::Es).contains_key(key), "{key}");
        }
    }
}
