use std::ffi::OsString;
use std::path::PathBuf;

#[cfg(unix)]
pub fn run(socket: PathBuf, rows: u16, cols: u16, cwd: Option<PathBuf>, env: Vec<String>, argv: Vec<OsString>) -> i32 {
    let Some(program) = argv.first().cloned() else {
        return 2;
    };
    let env_pairs: Vec<(OsString, OsString)> = env
        .iter()
        .filter_map(|pair| pair.split_once('=').map(|(key, value)| (OsString::from(key), OsString::from(value))))
        .collect();
    let spawn = monkeyshell_pty::SpawnSpec::new(program, argv).with_cwd(cwd).with_env(env_pairs);
    let spec = monkeyshell_host::HostSpec {
        socket,
        rows: rows.max(1),
        cols: cols.max(2),
        spawn,
        abandoned_after: monkeyshell_host::DEFAULT_ABANDONED_AFTER,
    };
    match monkeyshell_host::run(spec) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

#[cfg(not(unix))]
pub fn run(_socket: PathBuf, _rows: u16, _cols: u16, _cwd: Option<PathBuf>, _env: Vec<String>, _argv: Vec<OsString>) -> i32 {
    2
}
