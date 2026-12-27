use std::io::Read;
use std::path::Path;

use crate::agent_detect::{ForegroundProc, find_group_member};

const FULL_CMDLINE_CAP: usize = 16 * 1024;
const MAX_DUPLICATE_ARGS: usize = 64;
const MAX_ARG_LEN: usize = 1024;
const SSH_VALUE_OPTIONS: &str = "BbcDEeFIiJLlmOoPpQRSWw";
const MOSH_VALUE_OPTIONS: &str = "p";
const MOSH_LONG_VALUE: &[&str] = &["--ssh", "--port", "--predict", "--server", "--client", "--bind-server", "--family"];
const DOCKER_VALUE_OPTIONS: &str = "euwvphlmac";
const DOCKER_LONG_VALUE: &[&str] = &[
    "--env", "--user", "--workdir", "--volume", "--publish", "--name", "--network", "--net", "--hostname", "--entrypoint",
    "--label", "--env-file", "--detach-keys", "--memory", "--cpus", "--mount", "--platform", "--restart", "--add-host",
    "--device", "--cap-add", "--cap-drop", "--group-add", "--security-opt", "--pull", "--log-driver", "--shm-size",
    "--tmpfs", "--ulimit", "--attach", "--cpu-shares", "--host", "--context", "--config", "--log-level",
];
const DOCKER_GLOBAL_SHORT: &str = "Hcl";
const KUBECTL_VALUE_OPTIONS: &str = "cfnsl";
const KUBECTL_LONG_VALUE: &[&str] = &[
    "--namespace", "--container", "--context", "--kubeconfig", "--filename", "--cluster", "--user", "--server",
    "--token", "--pod-running-timeout", "--selector", "--as", "--request-timeout",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RemoteKind {
    Ssh,
    Mosh,
    Docker,
    Podman,
    Kubectl,
    Devcontainer,
}

impl RemoteKind {
    fn name(self) -> &'static str {
        match self {
            RemoteKind::Ssh => "ssh",
            RemoteKind::Mosh => "mosh",
            RemoteKind::Docker => "docker",
            RemoteKind::Podman => "podman",
            RemoteKind::Kubectl => "kubectl",
            RemoteKind::Devcontainer => "devcontainer",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteSession {
    pub(crate) kind: RemoteKind,
    pub(crate) target: String,
}

impl RemoteSession {
    pub(crate) fn label(&self) -> String {
        if self.target.is_empty() {
            self.kind.name().to_string()
        } else {
            format!("{} \u{b7} {}", self.kind.name(), self.target)
        }
    }
}

fn basename(value: &str) -> String {
    let name = Path::new(value).file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    name.trim_end_matches(".exe").to_ascii_lowercase()
}

struct Scan<'a> {
    flags: Vec<&'a str>,
    positionals: Vec<&'a str>,
    values: Vec<(String, &'a str)>,
}

fn scan<'a>(args: &'a [String], short_value: &str, long_value: &[&str]) -> Scan<'a> {
    let mut result = Scan { flags: Vec::new(), positionals: Vec::new(), values: Vec::new() };
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        index += 1;
        if arg == "--" {
            result.positionals.extend(args[index..].iter().map(String::as_str));
            break;
        }
        if let Some(long) = arg.strip_prefix("--") {
            match long.split_once('=') {
                Some((name, value)) => result.values.push((format!("--{name}"), value)),
                None if long_value.contains(&arg) => {
                    if let Some(next) = args.get(index) {
                        result.values.push((arg.to_string(), next.as_str()));
                        index += 1;
                    }
                }
                None => result.flags.push(arg),
            }
            continue;
        }
        if let Some(cluster) = arg.strip_prefix('-').filter(|rest| !rest.is_empty()) {
            for (offset, letter) in cluster.char_indices() {
                if short_value.contains(letter) {
                    let attached = &cluster[offset + letter.len_utf8()..];
                    if attached.is_empty() {
                        if let Some(next) = args.get(index) {
                            result.values.push((format!("-{letter}"), next.as_str()));
                            index += 1;
                        }
                    } else {
                        result.values.push((format!("-{letter}"), attached));
                    }
                    break;
                }
                result.flags.push(&arg[..1 + offset + letter.len_utf8()]);
            }
            continue;
        }
        result.positionals.push(arg);
    }
    result
}

fn has_flag(scan: &Scan<'_>, short: &[char], long: &[&str]) -> bool {
    scan.flags.iter().any(|flag| {
        flag.strip_prefix("--").map_or_else(
            || flag.chars().last().is_some_and(|letter| short.contains(&letter)),
            |_| long.contains(flag),
        )
    })
}

fn value_of<'a>(scan: &Scan<'a>, names: &[&str]) -> Option<&'a str> {
    scan.values.iter().find(|(name, _)| names.contains(&name.as_str())).map(|(_, value)| *value)
}

fn clean_target(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(80).collect()
}

fn program_of(proc: &ForegroundProc) -> (String, usize) {
    let comm = proc.comm.to_ascii_lowercase();
    let argv0 = proc.argv.first().map(|arg| basename(arg)).unwrap_or_default();
    let name = if matches!(comm.as_str(), "node" | "nodejs") || matches!(argv0.as_str(), "node" | "nodejs") {
        proc.argv
            .get(1)
            .map(|arg| basename(arg).trim_end_matches(".js").trim_end_matches(".mjs").to_string())
            .unwrap_or(argv0)
    } else if argv0.is_empty() {
        comm
    } else {
        argv0
    };
    let skip = if proc.argv.first().is_some_and(|arg| matches!(basename(arg).as_str(), "node" | "nodejs")) { 2 } else { 1 };
    (name, skip)
}

pub(crate) fn detect_remote(proc: &ForegroundProc) -> Option<RemoteSession> {
    let (program, skip) = program_of(proc);
    let args = proc.argv.get(skip..).unwrap_or(&[]);
    match program.as_str() {
        "ssh" => {
            let found = scan(args, SSH_VALUE_OPTIONS, &[]);
            let target = found.positionals.first().map(|target| clean_target(target)).unwrap_or_default();
            Some(RemoteSession { kind: RemoteKind::Ssh, target })
        }
        "mosh" | "mosh-client" => {
            let found = scan(args, MOSH_VALUE_OPTIONS, MOSH_LONG_VALUE);
            let target = found.positionals.first().map(|target| clean_target(target)).unwrap_or_default();
            Some(RemoteSession { kind: RemoteKind::Mosh, target })
        }
        "docker" | "podman" => {
            let kind = if program == "docker" { RemoteKind::Docker } else { RemoteKind::Podman };
            let globals = scan(args, DOCKER_GLOBAL_SHORT, &["--host", "--context", "--config", "--log-level"]);
            let mut positionals = globals.positionals.iter().copied();
            let mut verb = positionals.next()?;
            if verb == "container" {
                verb = positionals.next()?;
            }
            if verb != "exec" && verb != "run" {
                return None;
            }
            let verb_at = args.iter().position(|arg| arg == verb)?;
            let rest = &args[verb_at + 1..];
            let found = scan(rest, DOCKER_VALUE_OPTIONS, DOCKER_LONG_VALUE);
            if !has_flag(&found, &['i', 't'], &["--interactive", "--tty"]) {
                return None;
            }
            let target = found.positionals.first().map(|target| clean_target(target)).unwrap_or_default();
            Some(RemoteSession { kind, target })
        }
        "kubectl" | "oc" => {
            let exec_at = args.iter().position(|arg| arg == "exec")?;
            let rest = &args[exec_at + 1..];
            let found = scan(rest, KUBECTL_VALUE_OPTIONS, KUBECTL_LONG_VALUE);
            if !has_flag(&found, &['i', 't'], &["--stdin", "--tty"]) {
                return None;
            }
            let pod = found.positionals.first().map(|target| clean_target(target)).unwrap_or_default();
            let namespace = value_of(&found, &["-n", "--namespace"]).map(clean_target).filter(|ns| !ns.is_empty());
            let target = match namespace {
                Some(namespace) if !pod.is_empty() => format!("{namespace}/{pod}"),
                _ => pod,
            };
            Some(RemoteSession { kind: RemoteKind::Kubectl, target })
        }
        "devcontainer" => {
            let found = scan(args, "", &["--workspace-folder", "--container-id", "--config"]);
            let target = value_of(&found, &["--workspace-folder"])
                .map(|folder| clean_target(folder.trim_end_matches('/').rsplit('/').next().unwrap_or(folder)))
                .unwrap_or_default();
            Some(RemoteSession { kind: RemoteKind::Devcontainer, target })
        }
        _ => None,
    }
}

pub(crate) fn foreground_cmdline(proc_root: &Path, pid: i32) -> Option<Vec<String>> {
    let mut bytes = Vec::new();
    std::fs::File::open(proc_root.join(pid.to_string()).join("cmdline"))
        .ok()?
        .take(FULL_CMDLINE_CAP as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() >= FULL_CMDLINE_CAP {
        return None;
    }
    let args: Vec<String> = bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect();
    (!args.is_empty()).then_some(args)
}

pub(crate) fn sanitize_ssh_line(argv: &[String]) -> Option<Vec<String>> {
    let first = argv.first()?;
    if basename(first) != "ssh" || argv.len() > MAX_DUPLICATE_ARGS {
        return None;
    }
    if argv.iter().any(|arg| arg.len() > MAX_ARG_LEN || arg.chars().any(|c| c.is_control() || c == '\u{fffd}')) {
        return None;
    }
    let program = if Path::new(first).is_absolute() { first.clone() } else { "ssh".to_string() };
    let mut line = vec![program];
    line.extend(argv[1..].iter().cloned());
    let target = scan(&line[1..], SSH_VALUE_OPTIONS, &[]).positionals.first().copied().is_some();
    target.then_some(line)
}

pub(crate) fn ssh_line_of_group(proc_root: &Path, pgid: i32) -> Option<Vec<String>> {
    if pgid <= 0 {
        return None;
    }
    let argv = foreground_cmdline(proc_root, pgid).or_else(|| foreground_cmdline(proc_root, find_group_member(proc_root, pgid)?))?;
    sanitize_ssh_line(&argv)
}

pub(crate) fn shell_quote(arg: &str) -> String {
    if !arg.is_empty() && arg.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '@' | '=' | ',' | '+' | '%')) {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

pub(crate) fn display_line(argv: &[String]) -> String {
    argv.iter().map(|arg| shell_quote(arg)).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    fn proc(comm: &str, argv: &[&str]) -> ForegroundProc {
        ForegroundProc { comm: comm.to_string(), argv: argv.iter().map(|arg| arg.to_string()).collect() }
    }

    fn detect(comm: &str, argv: &[&str]) -> Option<String> {
        detect_remote(&proc(comm, argv)).map(|session| session.label())
    }

    #[cfg(unix)]
    #[test]
    fn ssh_shows_its_destination_skipping_options_and_their_values() {
        assert_eq!(detect("ssh", &["ssh", "prod"]).as_deref(), Some("ssh \u{b7} prod"));
        assert_eq!(detect("ssh", &["ssh", "-p", "2222", "-i", "/k", "-o", "A=b", "root@web"]).as_deref(), Some("ssh \u{b7} root@web"));
        assert_eq!(detect("ssh", &["/usr/bin/ssh", "-vvv", "-J", "gw", "web.example"]).as_deref(), Some("ssh \u{b7} web.example"));
        assert_eq!(detect("ssh", &["ssh", "-p2222", "--", "h"]).as_deref(), Some("ssh \u{b7} h"));
        assert_eq!(detect("ssh", &["ssh"]).as_deref(), Some("ssh"));
    }

    #[test]
    fn mosh_and_its_client_are_remote_sessions() {
        assert_eq!(detect("mosh", &["mosh", "--ssh=ssh -p 22", "user@box"]).as_deref(), Some("mosh \u{b7} user@box"));
        assert_eq!(detect("mosh-client", &["mosh-client", "-# user@box", "1.2.3.4", "60001"]).map(|label| label.starts_with("mosh")), Some(true));
    }

    #[test]
    fn docker_exec_and_run_need_an_interactive_flag() {
        assert_eq!(detect("docker", &["docker", "exec", "-it", "web", "bash"]).as_deref(), Some("docker \u{b7} web"));
        assert_eq!(detect("docker", &["docker", "exec", "-i", "-t", "-u", "root", "web", "sh"]).as_deref(), Some("docker \u{b7} web"));
        assert_eq!(detect("docker", &["docker", "run", "--rm", "-it", "-v", "/a:/b", "ubuntu:24.04", "bash"]).as_deref(), Some("docker \u{b7} ubuntu:24.04"));
        assert_eq!(detect("docker", &["docker", "container", "exec", "--interactive", "--tty", "db", "psql"]).as_deref(), Some("docker \u{b7} db"));
        assert_eq!(detect("docker", &["docker", "exec", "web", "ls"]), None);
        assert_eq!(detect("docker", &["docker", "ps"]), None);
        assert_eq!(detect("docker", &["docker", "build", "-t", "x", "."]), None);
    }

    #[test]
    fn podman_kubectl_and_devcontainer_are_recognised() {
        assert_eq!(detect("podman", &["podman", "exec", "-it", "box", "sh"]).as_deref(), Some("podman \u{b7} box"));
        assert_eq!(
            detect("kubectl", &["kubectl", "exec", "-it", "-n", "prod", "api-0", "-c", "app", "--", "sh"]).as_deref(),
            Some("kubectl \u{b7} prod/api-0")
        );
        assert_eq!(detect("kubectl", &["kubectl", "exec", "api-0", "--", "ls"]), None);
        assert_eq!(detect("kubectl", &["kubectl", "get", "pods"]), None);
        assert_eq!(
            detect("node", &["node", "/usr/lib/node_modules/@devcontainers/cli/devcontainer.js", "exec", "--workspace-folder", "/home/u/proj", "bash"]).as_deref(),
            Some("devcontainer \u{b7} proj")
        );
        assert_eq!(detect("devcontainer", &["devcontainer", "exec", "--workspace-folder", "/home/u/proj/", "bash"]).as_deref(), Some("devcontainer \u{b7} proj"));
    }

    #[test]
    fn ordinary_programs_are_not_remote_sessions() {
        assert_eq!(detect("vim", &["vim", "ssh"]), None);
        assert_eq!(detect("bash", &["bash"]), None);
        assert_eq!(detect("ssh-agent", &["ssh-agent"]), None);
        assert_eq!(detect("", &[]), None);
    }

    #[test]
    fn hostile_targets_are_stripped_of_control_characters_and_capped() {
        let long = "h".repeat(500);
        let session = detect_remote(&proc("ssh", &["ssh", &long])).unwrap();
        assert_eq!(session.target.len(), 80);
        let session = detect_remote(&proc("ssh", &["ssh", "a\u{1b}[31mb"])).unwrap();
        assert!(!session.target.contains('\u{1b}'));
    }

    fn fake_proc(dir: &Path, pid: i32, pgrp: i32, argv: &[&str]) {
        let entry = dir.join(pid.to_string());
        std::fs::create_dir_all(&entry).unwrap();
        let mut cmdline = Vec::new();
        for arg in argv {
            cmdline.extend_from_slice(arg.as_bytes());
            cmdline.push(0);
        }
        std::fs::write(entry.join("cmdline"), cmdline).unwrap();
        std::fs::write(entry.join("comm"), "ssh\n").unwrap();
        std::fs::write(entry.join("stat"), format!("{pid} (ssh) S 1 {pgrp} {pgrp} 0 -1 4194304")).unwrap();
    }

    #[test]
    fn the_session_line_of_the_foreground_group_is_read_from_proc() {
        let dir = TestDir::new("sshdup");
        fake_proc(dir.path(), 500, 500, &["ssh", "-p", "2222", "-J", "gw", "root@web"]);
        assert_eq!(
            ssh_line_of_group(dir.path(), 500).unwrap(),
            ["ssh", "-p", "2222", "-J", "gw", "root@web"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_group_member_is_used_when_the_leader_is_gone() {
        let dir = TestDir::new("sshdup2");
        fake_proc(dir.path(), 601, 600, &["/usr/bin/ssh", "web"]);
        assert_eq!(ssh_line_of_group(dir.path(), 600).unwrap(), ["/usr/bin/ssh", "web"]);
    }

    #[test]
    fn only_clean_ssh_lines_can_be_duplicated() {
        let dir = TestDir::new("sshdup3");
        fake_proc(dir.path(), 700, 700, &["vim", "x"]);
        fake_proc(dir.path(), 701, 701, &["ssh", "host\u{7}"]);
        fake_proc(dir.path(), 702, 702, &["ssh", "-v"]);
        assert_eq!(ssh_line_of_group(dir.path(), 700), None);
        assert_eq!(ssh_line_of_group(dir.path(), 701), None);
        assert_eq!(ssh_line_of_group(dir.path(), 702), None);
        assert_eq!(ssh_line_of_group(dir.path(), 0), None);
        assert_eq!(ssh_line_of_group(dir.path(), 9999), None);
    }

    #[test]
    fn a_truncated_cmdline_is_refused_instead_of_duplicated_wrongly() {
        let dir = TestDir::new("sshdup4");
        let huge = "x".repeat(FULL_CMDLINE_CAP);
        fake_proc(dir.path(), 800, 800, &["ssh", &huge]);
        assert_eq!(ssh_line_of_group(dir.path(), 800), None);
    }

    #[test]
    fn a_relative_ssh_path_is_normalised_to_plain_ssh() {
        let line = sanitize_ssh_line(&["./ssh".to_string(), "h".to_string()]).unwrap();
        assert_eq!(line[0], "ssh");
        assert!(sanitize_ssh_line(&["mosh".to_string(), "h".to_string()]).is_none());
    }

    #[test]
    fn shell_quoting_neutralises_metacharacters() {
        assert_eq!(shell_quote("plain-1.2"), "plain-1.2");
        assert_eq!(shell_quote("a b"), "'a b'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
        assert_eq!(shell_quote("$(id)"), "'$(id)'");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(display_line(&["ssh".into(), "-o".into(), "A=b c".into(), "h".into()]), "ssh -o 'A=b c' h");
    }
}
