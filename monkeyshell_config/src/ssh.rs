use serde::{Deserialize, Serialize};

use crate::terminal::{Lenient, lenient, lenient_int};

pub const MAX_SSH_HOSTS: usize = 256;
pub const MAX_EXTRA_ARGS: usize = 16;
const MAX_FIELD_LEN: usize = 256;
const MAX_HOST_LEN: usize = 253;
const MAX_USER_LEN: usize = 64;
const MAX_PATH_LEN: usize = 1024;
const MAX_JUMPS: usize = 8;

const VALUE_OPTIONS: &str = "BbcDEeFIiJLlmOoPpQRSWw";
const DANGEROUS_OPTION_KEYS: &[&str] = &[
    "proxycommand",
    "localcommand",
    "permitlocalcommand",
    "knownhostscommand",
    "remotecommand",
    "include",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshHost {
    pub name: String,
    pub host: String,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub jump: Option<String>,
    pub identity_file: Option<String>,
    pub extra_args: Vec<String>,
    pub notes: String,
}

impl SshHost {
    pub fn new(name: &str, host: &str) -> SshHost {
        SshHost {
            name: name.to_string(),
            host: host.to_string(),
            user: None,
            port: None,
            jump: None,
            identity_file: None,
            extra_args: Vec::new(),
            notes: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SshSettings {
    pub hosts: Vec<SshHost>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub user: Option<String>,
    pub host: String,
    pub port: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SshIssue {
    EmptyName,
    DuplicateName,
    InvalidHost,
    InvalidUser,
    InvalidPort,
    InvalidJump,
    InvalidIdentity,
    InvalidExtraArgs,
    DangerousExtraArg,
    TooManyHosts,
}

impl SshIssue {
    pub fn key(self) -> &'static str {
        match self {
            SshIssue::EmptyName => "ssh.error.empty_name",
            SshIssue::DuplicateName => "ssh.error.duplicate_name",
            SshIssue::InvalidHost => "ssh.error.invalid_host",
            SshIssue::InvalidUser => "ssh.error.invalid_user",
            SshIssue::InvalidPort => "ssh.error.invalid_port",
            SshIssue::InvalidJump => "ssh.error.invalid_jump",
            SshIssue::InvalidIdentity => "ssh.error.invalid_identity",
            SshIssue::InvalidExtraArgs => "ssh.error.invalid_extra_args",
            SshIssue::DangerousExtraArg => "ssh.error.dangerous_extra_arg",
            SshIssue::TooManyHosts => "ssh.error.too_many_hosts",
        }
    }
}

fn clean_text(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).take(MAX_FIELD_LEN).collect::<String>().trim().to_string()
}

fn hostname_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')
}

pub fn valid_host(host: &str) -> bool {
    if host.is_empty() || host.len() > MAX_HOST_LEN {
        return false;
    }
    if host.contains(':') {
        return host.parse::<std::net::Ipv6Addr>().is_ok();
    }
    !host.starts_with(['-', '.']) && host.chars().all(hostname_char)
}

pub fn valid_user(user: &str) -> bool {
    !user.is_empty()
        && user.len() <= MAX_USER_LEN
        && !user.starts_with('-')
        && user.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
}

pub fn parse_port(text: &str) -> Option<u16> {
    let text = text.trim();
    if text.is_empty() || text.len() > 5 || !text.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse::<u16>().ok().filter(|port| *port != 0)
}

pub fn parse_destination(text: &str) -> Result<Destination, SshIssue> {
    if text.chars().any(|c| c.is_control()) {
        return Err(SshIssue::InvalidHost);
    }
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_HOST_LEN + MAX_USER_LEN + 8 {
        return Err(SshIssue::InvalidHost);
    }
    let (user, rest) = match text.rsplit_once('@') {
        Some((user, rest)) => {
            if !valid_user(user) {
                return Err(SshIssue::InvalidUser);
            }
            (Some(user.to_string()), rest)
        }
        None => (None, text),
    };
    let (host, port) = if let Some(inner) = rest.strip_prefix('[') {
        let (host, after) = inner.split_once(']').ok_or(SshIssue::InvalidHost)?;
        let port = match after {
            "" => None,
            after => Some(parse_port(after.strip_prefix(':').ok_or(SshIssue::InvalidHost)?).ok_or(SshIssue::InvalidPort)?),
        };
        (host, port)
    } else if rest.matches(':').count() >= 2 {
        (rest, None)
    } else if let Some((host, port)) = rest.split_once(':') {
        (host, Some(parse_port(port).ok_or(SshIssue::InvalidPort)?))
    } else {
        (rest, None)
    };
    if !valid_host(host) {
        return Err(SshIssue::InvalidHost);
    }
    Ok(Destination { user, host: host.to_string(), port })
}

pub fn valid_jump(jump: &str) -> bool {
    let parts: Vec<&str> = jump.split(',').collect();
    !parts.is_empty() && parts.len() <= MAX_JUMPS && parts.iter().all(|part| parse_destination(part).is_ok())
}

pub fn valid_identity_path(path: &str) -> bool {
    !path.trim().is_empty() && path.len() <= MAX_PATH_LEN && !path.chars().any(|c| c.is_control())
}

fn option_key(value: &str) -> String {
    value
        .trim_start()
        .split(|c: char| c == '=' || c.is_whitespace())
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn is_dangerous_option_value(value: &str) -> bool {
    DANGEROUS_OPTION_KEYS.contains(&option_key(value).as_str())
}

pub fn dangerous_extra_args(args: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        index += 1;
        let Some(cluster) = arg.strip_prefix('-').filter(|rest| !rest.is_empty() && !rest.starts_with('-')) else {
            continue;
        };
        for (offset, letter) in cluster.char_indices() {
            if !VALUE_OPTIONS.contains(letter) {
                continue;
            }
            let attached = &cluster[offset + letter.len_utf8()..];
            let detached = attached.is_empty();
            let value = if detached {
                let next = args.get(index).cloned().unwrap_or_default();
                index += 1;
                next
            } else {
                attached.to_string()
            };
            if letter == 'F' || (letter == 'o' && is_dangerous_option_value(&value)) {
                found.push(if detached { format!("{arg} {value}") } else { arg.clone() });
            }
            break;
        }
    }
    found
}

pub fn check_extra_args_structure(args: &[String]) -> Result<(), SshIssue> {
    if args.len() > MAX_EXTRA_ARGS {
        return Err(SshIssue::InvalidExtraArgs);
    }
    let mut expecting_value = false;
    for arg in args {
        if arg.is_empty() || arg.len() > MAX_FIELD_LEN || arg.chars().any(|c| c.is_control()) {
            return Err(SshIssue::InvalidExtraArgs);
        }
        if expecting_value {
            expecting_value = false;
            continue;
        }
        let Some(cluster) = arg.strip_prefix('-') else {
            return Err(SshIssue::InvalidExtraArgs);
        };
        if cluster.is_empty() || cluster.starts_with('-') {
            return Err(SshIssue::InvalidExtraArgs);
        }
        for (offset, letter) in cluster.char_indices() {
            if VALUE_OPTIONS.contains(letter) {
                expecting_value = cluster[offset + letter.len_utf8()..].is_empty();
                break;
            }
        }
    }
    if expecting_value { Err(SshIssue::InvalidExtraArgs) } else { Ok(()) }
}

pub fn parse_extra_args_line(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in line.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => current.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                started = true;
            }
            None if c.is_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args
}

pub fn format_extra_args_line(args: &[String]) -> String {
    args.iter()
        .map(|arg| if arg.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'') && !arg.contains('"') {
            format!("\"{arg}\"")
        } else if arg.chars().any(|c| c.is_whitespace()) {
            format!("'{arg}'")
        } else {
            arg.clone()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn validate_host(candidate: &SshHost, others: &[SshHost], inherited_args: &[String]) -> Result<(), SshIssue> {
    if candidate.name.trim().is_empty() {
        return Err(SshIssue::EmptyName);
    }
    if others.iter().any(|other| other.name.eq_ignore_ascii_case(candidate.name.trim())) {
        return Err(SshIssue::DuplicateName);
    }
    if !valid_host(&candidate.host) {
        return Err(SshIssue::InvalidHost);
    }
    if candidate.user.as_deref().is_some_and(|user| !valid_user(user)) {
        return Err(SshIssue::InvalidUser);
    }
    if candidate.port == Some(0) {
        return Err(SshIssue::InvalidPort);
    }
    if candidate.jump.as_deref().is_some_and(|jump| !valid_jump(jump)) {
        return Err(SshIssue::InvalidJump);
    }
    if candidate.identity_file.as_deref().is_some_and(|path| !valid_identity_path(path)) {
        return Err(SshIssue::InvalidIdentity);
    }
    check_extra_args_structure(&candidate.extra_args)?;
    let inherited = dangerous_extra_args(inherited_args);
    if dangerous_extra_args(&candidate.extra_args).iter().any(|arg| !inherited.contains(arg)) {
        return Err(SshIssue::DangerousExtraArg);
    }
    Ok(())
}

pub fn sort_hosts(hosts: &mut [SshHost]) {
    hosts.sort_by_key(|host| host.name.to_lowercase());
}

impl SshSettings {
    pub fn find(&self, name: &str) -> Option<&SshHost> {
        self.hosts.iter().find(|host| host.name == name).or_else(|| self.hosts.iter().find(|host| host.name.eq_ignore_ascii_case(name)))
    }

    pub(crate) fn resolve(raw: Option<RawSsh>) -> SshSettings {
        let Some(raw) = raw else {
            return SshSettings::default();
        };
        let mut hosts: Vec<SshHost> = Vec::new();
        for entry in raw.hosts {
            if hosts.len() >= MAX_SSH_HOSTS {
                break;
            }
            let Some(host) = entry.resolve() else {
                continue;
            };
            if validate_host(&host, &hosts, &host.extra_args).is_err() {
                continue;
            }
            hosts.push(host);
        }
        SshSettings { hosts }
    }

    pub(crate) fn to_raw(&self) -> Option<RawSsh> {
        (!self.hosts.is_empty()).then(|| RawSsh { hosts: self.hosts.iter().map(RawSshHost::from_host).collect() })
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LenientEntry {
    Entry(Box<RawSshHost>),
    Other(serde::de::IgnoredAny),
}

fn lenient_entries<'de, D>(deserializer: D) -> Result<Vec<RawSshHost>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match Lenient::<Vec<LenientEntry>>::deserialize(deserializer)? {
        Lenient::Value(entries) => entries
            .into_iter()
            .filter_map(|entry| match entry {
                LenientEntry::Entry(host) => Some(*host),
                LenientEntry::Other(_) => None,
            })
            .collect(),
        Lenient::Other(_) => Vec::new(),
    })
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawSshHost {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    host: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    user: Option<String>,
    #[serde(default, deserialize_with = "lenient_int", skip_serializing_if = "Option::is_none")]
    port: Option<i64>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    jump: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    identity_file: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    extra_args: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
}

impl RawSshHost {
    fn resolve(self) -> Option<SshHost> {
        let host = clean_text(&self.host?);
        let name = self.name.map(|name| clean_text(&name)).filter(|name| !name.is_empty()).unwrap_or_else(|| host.clone());
        let port = match self.port {
            Some(port) => Some(u16::try_from(port).ok().filter(|port| *port != 0)?),
            None => None,
        };
        Some(SshHost {
            name,
            host,
            user: self.user.map(|user| clean_text(&user)).filter(|user| !user.is_empty()),
            port,
            jump: self.jump.map(|jump| clean_text(&jump)).filter(|jump| !jump.is_empty()),
            identity_file: self.identity_file.map(|path| clean_text(&path)).filter(|path| !path.is_empty()),
            extra_args: self.extra_args.unwrap_or_default(),
            notes: self.notes.map(|notes| clean_text(&notes)).unwrap_or_default(),
        })
    }

    fn from_host(host: &SshHost) -> RawSshHost {
        RawSshHost {
            name: Some(host.name.clone()),
            host: Some(host.host.clone()),
            user: host.user.clone(),
            port: host.port.map(i64::from),
            jump: host.jump.clone(),
            identity_file: host.identity_file.clone(),
            extra_args: (!host.extra_args.is_empty()).then(|| host.extra_args.clone()),
            notes: (!host.notes.is_empty()).then(|| host.notes.clone()),
        }
    }
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawSsh {
    #[serde(default, deserialize_with = "lenient_entries", skip_serializing_if = "Vec::is_empty")]
    hosts: Vec<RawSshHost>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn load(tag: &str, body: &str) -> Config {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_ssh_{tag}_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(&path, body).unwrap();
        let config = Config::load_or_default(&path);
        std::fs::remove_dir_all(&dir).ok();
        config
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn a_full_host_entry_loads_every_field() {
        let config = load(
            "full",
            r#"
[[ssh.hosts]]
name = "prod"
host = "10.0.0.5"
user = "deploy"
port = 2222
jump = "bastion,ops@jump2:2200"
identity_file = "~/.ssh/id_work"
extra_args = ["-o", "ServerAliveInterval=30"]
notes = "customer A"
"#,
        );
        assert_eq!(config.ssh.hosts.len(), 1);
        let host = &config.ssh.hosts[0];
        assert_eq!(host.name, "prod");
        assert_eq!(host.host, "10.0.0.5");
        assert_eq!(host.user.as_deref(), Some("deploy"));
        assert_eq!(host.port, Some(2222));
        assert_eq!(host.jump.as_deref(), Some("bastion,ops@jump2:2200"));
        assert_eq!(host.identity_file.as_deref(), Some("~/.ssh/id_work"));
        assert_eq!(host.extra_args, strings(&["-o", "ServerAliveInterval=30"]));
        assert_eq!(host.notes, "customer A");
    }

    #[test]
    fn the_name_defaults_to_the_host() {
        let config = load("name", "[[ssh.hosts]]\nhost = \"example.com\"\n");
        assert_eq!(config.ssh.hosts[0].name, "example.com");
    }

    #[test]
    fn broken_entries_are_dropped_and_the_rest_survive() {
        let config = load(
            "broken",
            r#"
[[ssh.hosts]]
name = "ok"
host = "a.example"

[[ssh.hosts]]
name = "spaces"
host = "a b"

[[ssh.hosts]]
name = "injection"
host = "x;rm -rf /"

[[ssh.hosts]]
name = "dash"
host = "-oProxyCommand=evil"

[[ssh.hosts]]
name = "port"
host = "b.example"
port = 70000

[[ssh.hosts]]
name = "user"
host = "c.example"
user = "-x"

[[ssh.hosts]]
name = "positional"
host = "d.example"
extra_args = ["-v", "evil"]

[[ssh.hosts]]
name = "ok"
host = "dup.example"

[[ssh.hosts]]
name = 5
host = 7
"#,
        );
        let names: Vec<&str> = config.ssh.hosts.iter().map(|host| host.name.as_str()).collect();
        assert_eq!(names, ["ok"]);
        assert_eq!(config.ssh.hosts[0].host, "a.example");
    }

    #[test]
    fn a_wrong_typed_ssh_section_never_panics() {
        for body in ["ssh = 5\n", "ssh = \"x\"\n", "[ssh]\nhosts = 3\n", "[ssh]\nhosts = [1, \"a\"]\n"] {
            assert!(load("wrongtype", body).ssh.hosts.is_empty(), "{body}");
        }
    }

    #[test]
    fn a_dangerous_extra_arg_written_in_the_config_is_kept() {
        let config = load(
            "trusted",
            "[[ssh.hosts]]\nname = \"p\"\nhost = \"h.example\"\nextra_args = [\"-o\", \"ProxyCommand=nc %h %p\"]\n",
        );
        assert_eq!(config.ssh.hosts.len(), 1);
    }

    #[test]
    fn hosts_round_trip_through_save_and_load() {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_ssh_rt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        let mut config = Config::default();
        let mut host = SshHost::new("web", "web.example");
        host.user = Some("root".into());
        host.port = Some(2200);
        host.jump = Some("gw".into());
        host.identity_file = Some("/home/me/.ssh/key".into());
        host.extra_args = strings(&["-A", "-o", "ForwardX11=no"]);
        host.notes = "n".into();
        config.ssh.hosts = vec![host, SshHost::new("db", "10.1.1.1")];
        config.save(&path).unwrap();
        let reloaded = Config::load_or_default(&path);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(reloaded.ssh, config.ssh);
    }

    #[test]
    fn the_saved_file_matches_the_golden_text() {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_ssh_golden_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        let mut config = Config::default();
        let mut host = SshHost::new("web", "web.example");
        host.user = Some("root".into());
        host.port = Some(2200);
        config.ssh.hosts = vec![host];
        config.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert!(
            text.contains("[[ssh.hosts]]\nname = \"web\"\nhost = \"web.example\"\nuser = \"root\"\nport = 2200\n"),
            "{text}"
        );
    }

    #[test]
    fn an_empty_list_writes_no_ssh_section() {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_ssh_empty_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        Config::default().save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert!(!text.contains("ssh"));
    }

    #[test]
    fn destinations_parse_user_host_and_port() {
        let parsed = parse_destination("deploy@web.example:2222").unwrap();
        assert_eq!(parsed.user.as_deref(), Some("deploy"));
        assert_eq!(parsed.host, "web.example");
        assert_eq!(parsed.port, Some(2222));
        let parsed = parse_destination("[::1]:22").unwrap();
        assert_eq!((parsed.host.as_str(), parsed.port), ("::1", Some(22)));
        let parsed = parse_destination("fe80::1").unwrap();
        assert_eq!((parsed.host.as_str(), parsed.port), ("fe80::1", None));
        assert_eq!(parse_destination("host").unwrap().user, None);
    }

    #[test]
    fn destinations_reject_anything_that_could_be_an_option_or_shell_syntax() {
        for bad in [
            "",
            " ",
            "-oProxyCommand=x",
            "a b",
            "a;b",
            "a$(id)",
            "a`id`",
            "a\nb",
            "host:0",
            "host:99999",
            "host:x",
            "-x@host",
            "u@",
            "@host",
            "[::1",
            "[::1]x",
            "ho|st",
            "host&",
            "h\u{e9}st",
            "..",
            ".hidden",
        ] {
            assert!(parse_destination(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn extra_args_structure_blocks_positional_injection() {
        assert!(check_extra_args_structure(&strings(&["-v", "-A"])).is_ok());
        assert!(check_extra_args_structure(&strings(&["-o", "A=b", "-p", "22"])).is_ok());
        assert!(check_extra_args_structure(&strings(&["-oA=b", "-vi", "key"])).is_ok());
        assert!(check_extra_args_structure(&strings(&["-v", "evil"])).is_err());
        assert!(check_extra_args_structure(&strings(&["-o"])).is_err());
        assert!(check_extra_args_structure(&strings(&["--", "x"])).is_err());
        assert!(check_extra_args_structure(&strings(&["-"])).is_err());
        assert!(check_extra_args_structure(&strings(&["-v\n"])).is_err());
        assert!(check_extra_args_structure(&strings(&[""])).is_err());
    }

    #[test]
    fn dangerous_options_are_found_in_every_spelling() {
        for args in [
            &["-o", "ProxyCommand=x"][..],
            &["-oProxyCommand=x"],
            &["-o", "proxycommand x"],
            &["-o", "LocalCommand=x"],
            &["-F", "/tmp/cfg"],
            &["-F/tmp/cfg"],
            &["-vo", "KnownHostsCommand=x"],
            &["-o", "RemoteCommand=x"],
        ] {
            assert_eq!(dangerous_extra_args(&strings(args)).len(), 1, "{args:?}");
        }
        assert!(dangerous_extra_args(&strings(&["-o", "ServerAliveInterval=5", "-A"])).is_empty());
    }

    #[test]
    fn validation_rejects_dangerous_args_unless_the_user_already_had_them() {
        let mut host = SshHost::new("p", "h.example");
        host.extra_args = strings(&["-o", "ProxyCommand=x"]);
        assert_eq!(validate_host(&host, &[], &[]), Err(SshIssue::DangerousExtraArg));
        assert_eq!(validate_host(&host, &[], &host.extra_args), Ok(()));
    }

    #[test]
    fn validation_flags_duplicates_case_insensitively() {
        let existing = vec![SshHost::new("Prod", "a.example")];
        assert_eq!(validate_host(&SshHost::new("prod", "b.example"), &existing, &[]), Err(SshIssue::DuplicateName));
        assert_eq!(validate_host(&SshHost::new("  ", "b.example"), &existing, &[]), Err(SshIssue::EmptyName));
    }

    #[test]
    fn extra_args_lines_split_and_join_with_quotes() {
        assert_eq!(parse_extra_args_line("-o 'A B=c' -v"), strings(&["-o", "A B=c", "-v"]));
        assert_eq!(parse_extra_args_line("  "), Vec::<String>::new());
        let args = strings(&["-o", "A B=c"]);
        assert_eq!(parse_extra_args_line(&format_extra_args_line(&args)), args);
    }

    #[test]
    fn hosts_sort_case_insensitively_and_stably() {
        let mut hosts = vec![SshHost::new("b", "1.example"), SshHost::new("A", "2.example"), SshHost::new("a2", "3.example")];
        sort_hosts(&mut hosts);
        let names: Vec<&str> = hosts.iter().map(|host| host.name.as_str()).collect();
        assert_eq!(names, ["A", "a2", "b"]);
    }

    #[test]
    fn the_host_list_is_capped() {
        let mut body = String::new();
        for index in 0..(MAX_SSH_HOSTS + 20) {
            body.push_str(&format!("[[ssh.hosts]]\nname = \"h{index}\"\nhost = \"h{index}.example\"\n"));
        }
        assert_eq!(load("cap", &body).ssh.hosts.len(), MAX_SSH_HOSTS);
    }
}
