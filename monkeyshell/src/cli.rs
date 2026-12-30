use std::ffi::OsString;
use std::path::Path;

use clap::{CommandFactory, Parser, Subcommand};
use serde::{Deserialize, Serialize};

const MIN_COLS: u16 = 2;
const MAX_COLS: u16 = 1000;
const MIN_ROWS: u16 = 1;
const MAX_ROWS: u16 = 500;
const MAX_PIXELS: u32 = 16384;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Geometry {
    Cells { cols: u16, rows: u16, position: Option<(i32, i32)> },
    Pixels { width: u32, height: u32 },
}

pub fn parse_geometry(text: &str) -> Result<Geometry, String> {
    let invalid = || monkeyshell_ui::tr_args("cli.geometry_invalid", &[("value", text)]);
    let text = text.trim();
    if let Some(pixels) = text.strip_suffix("px") {
        let (width, height) = pixels.split_once('x').ok_or_else(invalid)?;
        let width: u32 = width.parse().map_err(|_| invalid())?;
        let height: u32 = height.parse().map_err(|_| invalid())?;
        if !(1..=MAX_PIXELS).contains(&width) || !(1..=MAX_PIXELS).contains(&height) {
            return Err(invalid());
        }
        return Ok(Geometry::Pixels { width, height });
    }
    let split = text.find(['+', '-']).unwrap_or(text.len());
    let (size, offset) = text.split_at(split);
    let (cols, rows) = size.split_once('x').ok_or_else(invalid)?;
    let cols: u16 = cols.parse().map_err(|_| invalid())?;
    let rows: u16 = rows.parse().map_err(|_| invalid())?;
    if !(MIN_COLS..=MAX_COLS).contains(&cols) || !(MIN_ROWS..=MAX_ROWS).contains(&rows) {
        return Err(invalid());
    }
    let position = if offset.is_empty() { None } else { Some(parse_offset(offset).ok_or_else(invalid)?) };
    Ok(Geometry::Cells { cols, rows, position })
}

fn parse_offset(text: &str) -> Option<(i32, i32)> {
    let second = text[1..].find(['+', '-'])? + 1;
    let x: i32 = text[..second].parse().ok()?;
    let y: i32 = text[second..].parse().ok()?;
    Some((x, y))
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LaunchRequest {
    pub cwd: Option<OsString>,
    pub command: Option<Vec<OsString>>,
    pub shell_command: Option<String>,
    pub title: Option<String>,
    pub layout: Option<String>,
    pub profile: Option<String>,
    pub hold: bool,
    pub new_tab: bool,
    pub maximize: bool,
    pub fullscreen: bool,
    pub borderless: bool,
    pub geometry: Option<Geometry>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(
        name = "agent-status",
        about = "Report an agent status to the hosting terminal",
        disable_help_flag = true,
        disable_version_flag = true,
        override_usage = "monkeyshell agent-status <idle|working|done|blocked|error|clear> [--kind permission|question|auth] [--app ID] [--msg TEXT] [--json-ok] [--tty PATH]"
    )]
    AgentStatus {
        #[arg(num_args = 0.., allow_hyphen_values = true, trailing_var_arg = true, hide = true)]
        args: Vec<String>,
    },
    #[command(name = "plugin", about = "Validate, install, list and remove plugins without opening a window")]
    Plugin {
        #[command(subcommand)]
        action: PluginCommand,
    },
    #[command(name = "config", about = "Inspect the configuration file without opening a window")]
    Config {
        #[command(subcommand)]
        action: ConfigCommand,
    },
    #[command(
        name = "ssh",
        about = "Open an SSH session in a new tab of the running window",
        after_help = "HOST is a name from ~/.ssh/config, a saved host or user@host[:port]. The real ssh runs inside the tab; no password or key is read or stored."
    )]
    Ssh {
        #[arg(long, help = "List the hosts from ~/.ssh/config and the saved hosts, then exit")]
        list: bool,
        #[arg(value_name = "HOST", required_unless_present = "list", help = "Host name or user@host[:port]")]
        target: Option<String>,
    },
    #[command(
        name = "mcp",
        about = "Run the MonkeyShell MCP server over stdio so AI agents can use the terminal",
        after_help = "Started by an agent, not by hand: claude mcp add monkeyshell -- monkeyshell mcp. It talks to the running MonkeyShell of the pane it was launched from and asks you before running commands or reading other panes."
    )]
    Mcp,
    #[command(name = "session", about = "Show or remove the saved session without opening a window")]
    Session {
        #[command(subcommand)]
        action: SessionCommand,
    },
    #[command(name = "host", hide = true, about = "Keep one shell alive in the background for a MonkeyShell window")]
    Host {
        #[arg(long)]
        socket: std::path::PathBuf,
        #[arg(long, default_value_t = 24)]
        rows: u16,
        #[arg(long, default_value_t = 80)]
        cols: u16,
        #[arg(long)]
        cwd: Option<std::path::PathBuf>,
        #[arg(long = "env", value_name = "KEY=VALUE")]
        env: Vec<String>,
        #[arg(long = "arg", required = true, allow_hyphen_values = true, value_name = "ARG")]
        argv: Vec<std::ffi::OsString>,
    },
    #[command(name = "update", about = "Check for a newer release and install it")]
    Update {
        #[arg(long, help = "Only report whether a newer release exists; download nothing")]
        check: bool,
        #[arg(short = 'y', long, help = "Install without asking")]
        yes: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum SessionCommand {
    #[command(about = "Print the saved session: its tabs, panes and folders")]
    Show {
        #[arg(long, help = "Print the saved file as it is")]
        json: bool,
    },
    #[command(about = "Remove the saved session")]
    Clear,
    #[command(about = "List the background sessions kept alive by \"Keep programs running\"")]
    Hosts,
    #[command(
        name = "stop-hosts",
        about = "End every background session and the programs running in them",
        after_help = "Use it when no MonkeyShell window is open: a window that is open loses its panes."
    )]
    StopHosts,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    #[command(about = "Validate the configuration file; exits 0 when clean, 1 with warnings and 2 with errors")]
    Check {
        #[arg(value_name = "PATH", help = "File to check; defaults to the active configuration file")]
        path: Option<std::path::PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
pub enum PluginCommand {
    #[command(about = "Check a plugin folder or .mcplugin archive without installing it")]
    Validate {
        #[arg(value_name = "PATH")]
        path: std::path::PathBuf,
    },
    #[command(about = "Install a plugin folder or .mcplugin archive after you review its permissions")]
    Install {
        #[arg(value_name = "SOURCE")]
        source: std::path::PathBuf,
        #[arg(short = 'y', long, help = "Trust and enable the plugin without asking")]
        yes: bool,
    },
    #[command(about = "List the installed plugins")]
    List,
    #[command(about = "Remove an installed plugin by id or name")]
    Remove {
        #[arg(value_name = "NAME")]
        name: String,
    },
}

#[derive(Debug, Parser)]
#[command(
    name = "monkeyshell",
    version,
    about = "GPU-accelerated terminal emulator for Linux, Windows and macOS",
    after_help = "Window options apply to a new window. On Wayland the window position of --geometry COLSxROWS+X+Y is ignored, and always-on-top and moving the window are not possible.\n\nConfiguration: ~/.config/monkeyshell/monkeyshell.toml",
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    #[arg(
        short = 'e',
        visible_short_alias = 'x',
        long = "execute",
        num_args = 1..,
        value_name = "COMMAND",
        help = "Run COMMAND with its ARGS (everything after it) without a shell; `--` works too"
    )]
    pub execute: Option<Vec<OsString>>,

    #[arg(skip)]
    pub command_line: Option<Vec<OsString>>,

    #[arg(short = 'c', long = "shell-command", value_name = "STRING", conflicts_with = "execute", help = "Run STRING with $SHELL -c")]
    pub shell_command: Option<String>,

    #[arg(long, help = "Keep the pane open when the command exits")]
    pub hold: bool,

    #[arg(long = "working-directory", visible_alias = "cwd", value_name = "DIR", help = "Initial directory of the new pane")]
    pub working_directory: Option<OsString>,

    #[arg(short = 'l', long, value_name = "NAME", help = "Open a saved layout")]
    pub layout: Option<String>,

    #[arg(short = 'p', long, value_name = "NAME", help = "Use a profile; a profile other than the running one starts a new instance")]
    pub profile: Option<String>,

    #[arg(short = 'T', long, value_name = "TEXT", help = "Name of the new tab")]
    pub title: Option<String>,

    #[arg(long = "new-tab", help = "Open a new tab in the running instance (the default)")]
    pub new_tab: bool,

    #[arg(long = "new-instance", visible_alias = "no-single-instance", help = "Start a separate process instead of using the running one")]
    pub new_instance: bool,

    #[arg(short = 'm', long, help = "Maximize the window")]
    pub maximize: bool,

    #[arg(short = 'f', long, help = "Start full screen")]
    pub fullscreen: bool,

    #[arg(short = 'b', long, help = "Start without window decorations")]
    pub borderless: bool,

    #[arg(long, value_name = "GEOMETRY", value_parser = parse_geometry, help = "Initial size, COLSxROWS[+X+Y] or WIDTHxHEIGHTpx; the position is ignored on Wayland")]
    pub geometry: Option<Geometry>,

    #[arg(long = "list-profiles", help = "Print the profile names and exit")]
    pub list_profiles: bool,

    #[arg(long = "list-layouts", help = "Print the saved layout names and exit")]
    pub list_layouts: bool,
}

const SHELL_METACHARACTERS: &[char] = &[';', '&', '|', '<', '>', '$', '`', '"', '\'', '*', '?', '(', ')', '{', '}', '\\'];

fn needs_shell(token: &OsString) -> bool {
    let Some(text) = token.to_str() else {
        return false;
    };
    if Path::new(text).exists() {
        return false;
    }
    text.chars().any(|c| c.is_whitespace() || SHELL_METACHARACTERS.contains(&c))
}

impl LaunchRequest {
    pub fn is_plain(&self) -> bool {
        self.cwd.is_none()
            && self.command.is_none()
            && self.shell_command.is_none()
            && self.title.is_none()
            && self.layout.is_none()
            && self.profile.is_none()
            && !self.hold
            && !self.new_tab
    }
}

impl Cli {
    pub fn into_launch(self) -> LaunchRequest {
        let command = self.command_line.or(self.execute);
        let shell_command = self.shell_command;
        LaunchRequest {
            cwd: self.working_directory,
            command,
            shell_command,
            title: self.title,
            layout: self.layout,
            profile: self.profile,
            hold: self.hold,
            new_tab: self.new_tab,
            maximize: self.maximize,
            fullscreen: self.fullscreen,
            borderless: self.borderless,
            geometry: self.geometry,
        }
    }
}

const VALUE_OPTIONS: &[&str] = &["-c", "-l", "-p", "-T", "--shell-command", "--working-directory", "--cwd", "--layout", "--profile", "--title", "--geometry"];

fn split_command_line(args: &[OsString]) -> (Vec<OsString>, Option<Vec<OsString>>, bool) {
    let mut index = 1;
    while index < args.len() {
        let Some(text) = args[index].to_str() else {
            index += 1;
            continue;
        };
        match text {
            "--" => return (args[..index].to_vec(), Some(args[index + 1..].to_vec()), false),
            "-e" | "-x" | "--execute" => return (args[..index].to_vec(), Some(args[index + 1..].to_vec()), true),
            "agent-status" | "plugin" | "config" | "ssh" | "session" => break,
            option if VALUE_OPTIONS.contains(&option) => index += 2,
            _ => index += 1,
        }
    }
    (args.to_vec(), None, false)
}

pub fn parse_from<I, T>(args: I) -> Result<Cli, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let (head, command, explicit) = split_command_line(&args);
    let Some(tokens) = command else {
        return Cli::try_parse_from(head);
    };
    if let Some(first) = tokens.first()
        && needs_shell(first)
    {
        let mut rest = head;
        rest.extend(tokens[1..].iter().cloned());
        let mut cli = parse_from(rest)?;
        if cli.shell_command.is_some() || cli.command_line.is_some() || cli.execute.is_some() {
            return Err(Cli::command().error(
                clap::error::ErrorKind::ArgumentConflict,
                "a command string after -e cannot be combined with another command",
            ));
        }
        cli.shell_command = first.to_str().map(str::to_string);
        return Ok(cli);
    }
    if explicit && tokens.is_empty() {
        return Err(Cli::command().error(
            clap::error::ErrorKind::MissingRequiredArgument,
            "a command is required after -e/-x/--execute",
        ));
    }
    let mut cli = Cli::try_parse_from(head)?;
    if cli.shell_command.is_some() && !tokens.is_empty() {
        return Err(Cli::command().error(
            clap::error::ErrorKind::ArgumentConflict,
            "the argument '--shell-command' cannot be used with a command after -e or --",
        ));
    }
    if !tokens.is_empty() {
        cli.command_line = Some(tokens);
    }
    Ok(cli)
}

pub fn exit_code_for_clap_error(error: &clap::Error) -> i32 {
    error.exit_code()
}

pub fn list_output(names: &[String]) -> String {
    names.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        parse_from(std::iter::once("monkeyshell").chain(args.iter().copied()))
    }

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn session_subcommands_parse_and_are_not_taken_for_a_command_to_run() {
        let cli = parse(&["session", "show", "--json"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Session { action: SessionCommand::Show { json: true } })));
        let cli = parse(&["session", "clear"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Session { action: SessionCommand::Clear })));
        let cli = Cli::try_parse_from(["monkeyshell", "session", "hosts"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Session { action: SessionCommand::Hosts })));
        let cli = Cli::try_parse_from(["monkeyshell", "session", "stop-hosts"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Session { action: SessionCommand::StopHosts })));
        let cli = Cli::try_parse_from([
            "monkeyshell", "host", "--socket", "/tmp/x.sock", "--rows", "30", "--cols", "100", "--env", "A=b",
            "--arg", "sh", "--arg", "-c", "--arg", "echo hi",
        ])
        .unwrap();
        let Some(Command::Host { rows, cols, env, argv, .. }) = cli.command else { panic!("host expected") };
        assert_eq!((rows, cols), (30, 100));
        assert_eq!(env, vec!["A=b".to_string()]);
        assert_eq!(argv.len(), 3);
        assert!(Cli::try_parse_from(["monkeyshell", "host", "--socket", "/tmp/x.sock"]).is_err());
        assert!(parse(&["session"]).is_err());
        assert!(parse(&["session", "bogus"]).is_err());
        assert_eq!(command_of(&["-T", "session"]), None);
    }

    #[test]
    fn only_a_launch_without_content_arguments_is_plain() {
        assert!(parse(&[]).unwrap().into_launch().is_plain());
        assert!(parse(&["-m", "--geometry", "100x30"]).unwrap().into_launch().is_plain());
        assert!(parse(&["--new-instance"]).unwrap().into_launch().is_plain());
        for args in [
            &["-e", "htop"][..],
            &["-c", "ls"],
            &["--working-directory", "/tmp"],
            &["-l", "dev"],
            &["-T", "x"],
            &["-p", "work"],
            &["--hold"],
            &["--new-tab"],
        ] {
            assert!(!parse(args).unwrap().into_launch().is_plain(), "{args:?}");
        }
    }

    fn command_of(args: &[&str]) -> Option<Vec<OsString>> {
        parse(args).unwrap().into_launch().command
    }

    #[test]
    fn execute_takes_the_command_and_every_argument_after_it() {
        assert_eq!(command_of(&["-e", "vim", "a.txt"]), Some(os(&["vim", "a.txt"])));
        assert_eq!(command_of(&["-e", "ls", "-la"]), Some(os(&["ls", "-la"])));
        assert_eq!(command_of(&["--execute", "ls", "-la"]), Some(os(&["ls", "-la"])));
    }

    #[test]
    fn x_is_an_alias_of_execute() {
        assert_eq!(command_of(&["-x", "sh", "-c", "echo hi"]), Some(os(&["sh", "-c", "echo hi"])));
    }

    #[cfg(unix)]
    #[test]
    fn options_after_the_command_belong_to_the_command() {
        let launch = parse(&["--cwd", "/tmp", "-e", "ls", "--cwd", "x"]).unwrap().into_launch();
        assert_eq!(launch.command, Some(os(&["ls", "--cwd", "x"])));
        assert_eq!(launch.cwd, Some(OsString::from("/tmp")));
        let launch = parse(&["-T", "t", "-e", "htop", "-p", "x"]).unwrap().into_launch();
        assert_eq!(launch.command, Some(os(&["htop", "-p", "x"])));
        assert_eq!(launch.title.as_deref(), Some("t"));
        assert_eq!(launch.profile, None);
    }

    #[test]
    fn a_double_dash_starts_the_command() {
        assert_eq!(command_of(&["--", "vim"]), Some(os(&["vim"])));
        assert_eq!(command_of(&["-T", "a", "--", "vim", "-u", "x"]), Some(os(&["vim", "-u", "x"])));
    }

    #[test]
    fn execute_without_a_command_is_a_usage_error() {
        let error = parse(&["-e"]).unwrap_err();
        assert_eq!(exit_code_for_clap_error(&error), 2);
    }

    #[test]
    fn execute_swallows_version_and_help_flags() {
        let launch = parse(&["-e", "--version"]).unwrap().into_launch();
        assert_eq!(launch.command, Some(os(&["--version"])));
    }

    #[test]
    fn shell_command_and_execute_are_incompatible() {
        let error = parse(&["-c", "a; b", "-e", "x"]).unwrap_err();
        assert_eq!(exit_code_for_clap_error(&error), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_command_string_with_spaces_or_metacharacters_runs_through_the_shell() {
        let launch = parse(&["-e", "echo hola; sleep 1"]).unwrap().into_launch();
        assert_eq!(launch.command, None);
        assert_eq!(launch.shell_command.as_deref(), Some("echo hola; sleep 1"));
        let launch = parse(&["-e", "ls -la"]).unwrap().into_launch();
        assert_eq!(launch.shell_command.as_deref(), Some("ls -la"));
        let launch = parse(&["--", "ls -la"]).unwrap().into_launch();
        assert_eq!(launch.shell_command.as_deref(), Some("ls -la"));
    }

    #[cfg(unix)]
    #[test]
    fn the_options_after_a_command_string_are_launcher_options() {
        let launch = parse(&["-e", "echo hola; sleep 1", "--working-directory", "/tmp", "-T", "x"]).unwrap().into_launch();
        assert_eq!(launch.shell_command.as_deref(), Some("echo hola; sleep 1"));
        assert_eq!(launch.cwd, Some(OsString::from("/tmp")));
        assert_eq!(launch.title.as_deref(), Some("x"));
        assert_eq!(launch.command, None);
    }

    #[test]
    fn a_command_string_followed_by_anything_but_options_is_a_usage_error() {
        for args in [&["-e", "ls -la", "foo"][..], &["-e", "a b", "-e", "c"], &["-c", "x", "-e", "a b"]] {
            let error = parse(args).unwrap_err();
            assert_eq!(exit_code_for_clap_error(&error), 2, "{args:?}");
        }
    }

    #[test]
    fn a_plain_single_word_or_several_tokens_run_directly() {
        let launch = parse(&["-e", "htop"]).unwrap().into_launch();
        assert_eq!(launch.command, Some(os(&["htop"])));
        assert_eq!(launch.shell_command, None);
        let launch = parse(&["-e", "sh", "-c", "echo hi; exit 1"]).unwrap().into_launch();
        assert_eq!(launch.command, Some(os(&["sh", "-c", "echo hi; exit 1"])));
        assert_eq!(launch.shell_command, None);
    }

    #[cfg(unix)]
    #[test]
    fn a_single_existing_path_with_spaces_is_not_sent_through_the_shell() {
        let launch = parse(&["-e", "/tmp"]).unwrap().into_launch();
        assert_eq!(launch.command, Some(os(&["/tmp"])));
        let dir = monkeyshell_platform::dirs::short_temp_dir().join(format!("ms cli path {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = dir.to_string_lossy().into_owned();
        let launch = parse(&["-e", &text]).unwrap().into_launch();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(launch.command, Some(vec![OsString::from(text)]));
        assert_eq!(launch.shell_command, None);
    }

    #[test]
    fn the_regular_options_fill_the_request() {
        let launch = parse(&[
            "--working-directory=/srv",
            "-l",
            "dev",
            "-p",
            "work",
            "-T",
            "build",
            "--new-tab",
            "--hold",
            "-m",
            "-f",
            "-b",
            "--geometry",
            "80x24",
        ])
        .unwrap()
        .into_launch();
        assert_eq!(launch.cwd, Some(OsString::from("/srv")));
        assert_eq!(launch.layout.as_deref(), Some("dev"));
        assert_eq!(launch.profile.as_deref(), Some("work"));
        assert_eq!(launch.title.as_deref(), Some("build"));
        assert!(launch.new_tab && launch.hold && launch.maximize && launch.fullscreen && launch.borderless);
        assert_eq!(launch.geometry, Some(Geometry::Cells { cols: 80, rows: 24, position: None }));
    }

    #[test]
    fn cwd_is_an_alias_of_working_directory() {
        assert_eq!(parse(&["--cwd", "/x"]).unwrap().into_launch().cwd, Some(OsString::from("/x")));
    }

    #[test]
    fn new_instance_has_the_no_single_instance_alias() {
        assert!(parse(&["--new-instance"]).unwrap().new_instance);
        assert!(parse(&["--no-single-instance"]).unwrap().new_instance);
        assert!(!parse(&[]).unwrap().new_instance);
    }

    #[test]
    fn list_flags_are_parsed() {
        assert!(parse(&["--list-profiles"]).unwrap().list_profiles);
        assert!(parse(&["--list-layouts"]).unwrap().list_layouts);
    }

    #[test]
    fn geometry_accepts_cells_pixels_and_an_ignored_position() {
        assert_eq!(parse_geometry("80x24"), Ok(Geometry::Cells { cols: 80, rows: 24, position: None }));
        assert_eq!(parse_geometry("1200x800px"), Ok(Geometry::Pixels { width: 1200, height: 800 }));
        assert_eq!(
            parse_geometry("80x24+10+10"),
            Ok(Geometry::Cells { cols: 80, rows: 24, position: Some((10, 10)) })
        );
        assert_eq!(
            parse_geometry("80x24-5+3"),
            Ok(Geometry::Cells { cols: 80, rows: 24, position: Some((-5, 3)) })
        );
    }

    #[test]
    fn geometry_rejects_out_of_range_and_malformed_values_without_panicking() {
        for bad in ["0x0", "5000x5000", "1x24", "80x0", "80", "x", "axb", "80x24+1", "80x24+", "0x0px", "99999x10px", "", "-1x-1", "80x24+a+b"] {
            assert!(parse_geometry(bad).is_err(), "{bad}");
        }
        assert_eq!(exit_code_for_clap_error(&parse(&["--geometry", "0x0"]).unwrap_err()), 2);
    }

    #[test]
    fn version_and_help_are_display_errors_with_exit_code_zero() {
        for (flag, kind) in [("--version", ErrorKind::DisplayVersion), ("-V", ErrorKind::DisplayVersion), ("--help", ErrorKind::DisplayHelp), ("-h", ErrorKind::DisplayHelp)] {
            let error = parse(&[flag]).unwrap_err();
            assert_eq!(error.kind(), kind);
            assert_eq!(exit_code_for_clap_error(&error), 0);
        }
    }

    #[test]
    fn version_prints_the_crate_version() {
        let error = parse(&["--version"]).unwrap_err();
        assert_eq!(error.to_string().trim(), format!("monkeyshell {}", env!("CARGO_PKG_VERSION")));
    }

    #[test]
    fn help_lists_the_options_and_the_agent_status_subcommand() {
        let help = parse(&["--help"]).unwrap_err().to_string();
        for needle in ["Usage: monkeyshell", "--version", "agent-status", "--execute", "--working-directory", "--new-instance", "ignored on Wayland"] {
            assert!(help.contains(needle), "{needle}\n{help}");
        }
    }

    #[test]
    fn unknown_arguments_are_usage_errors() {
        assert_eq!(exit_code_for_clap_error(&parse(&["--whatever"]).unwrap_err()), 2);
        assert_eq!(exit_code_for_clap_error(&parse(&["file:///tmp/x"]).unwrap_err()), 2);
    }

    #[test]
    fn config_check_takes_an_optional_path() {
        assert!(matches!(
            parse(&["config", "check"]).unwrap().command,
            Some(Command::Config { action: ConfigCommand::Check { path: None } })
        ));
        let cli = parse(&["config", "check", "./x.toml"]).unwrap();
        let Some(Command::Config { action: ConfigCommand::Check { path } }) = cli.command else {
            panic!("expected config check");
        };
        assert_eq!(path, Some(std::path::PathBuf::from("./x.toml")));
        for args in [&["config"][..], &["config", "bogus"], &["config", "check", "a", "b"]] {
            assert_eq!(exit_code_for_clap_error(&parse(args).unwrap_err()), 2, "{args:?}");
        }
        assert!(parse(&["--help"]).unwrap_err().to_string().contains("config"));
    }

    #[test]
    fn update_takes_check_and_yes() {
        assert!(matches!(parse(&["update"]).unwrap().command, Some(Command::Update { check: false, yes: false })));
        assert!(matches!(parse(&["update", "--check"]).unwrap().command, Some(Command::Update { check: true, yes: false })));
        assert!(matches!(parse(&["update", "-y"]).unwrap().command, Some(Command::Update { check: false, yes: true })));
    }

    #[test]
    fn agent_status_passes_every_argument_through_untouched() {
        for args in [
            vec!["agent-status", "idle"],
            vec!["agent-status", "--help"],
            vec!["agent-status", "bogus"],
            vec!["agent-status", "blocked", "--kind", "permission", "--msg", "hi", "--json-ok"],
            vec!["agent-status", "-V"],
        ] {
            let cli = parse(&args).unwrap();
            let Some(Command::AgentStatus { args: rest }) = cli.command else {
                panic!("not parsed as agent-status: {args:?}");
            };
            assert_eq!(rest, args[1..].iter().map(|s| s.to_string()).collect::<Vec<_>>());
        }
    }

    #[test]
    fn agent_status_after_a_double_dash_or_execute_is_just_a_command() {
        assert_eq!(command_of(&["--", "agent-status"]), Some(os(&["agent-status"])));
        assert_eq!(command_of(&["-e", "agent-status", "idle"]), Some(os(&["agent-status", "idle"])));
        assert!(parse(&["-e", "agent-status"]).unwrap().command.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_request_round_trips_through_json_including_non_utf8_paths() {
        #[cfg(unix)]
        #[cfg(unix)]
        use std::os::unix::ffi::OsStringExt;
        let request = LaunchRequest {
            cwd: Some(OsString::from_vec(vec![b'/', b't', 0xff, b'x'])),
            command: Some(os(&["a", "b"])),
            geometry: Some(Geometry::Pixels { width: 1, height: 2 }),
            ..LaunchRequest::default()
        };
        let text = serde_json::to_string(&request).unwrap();
        assert_eq!(serde_json::from_str::<LaunchRequest>(&text).unwrap(), request);
    }

    #[test]
    fn plugin_subcommands_parse_with_their_arguments() {
        let cli = parse(&["plugin", "install", "./x y.mcplugin", "--yes"]).unwrap();
        let Some(Command::Plugin { action: PluginCommand::Install { source, yes } }) = cli.command else {
            panic!("not parsed");
        };
        assert_eq!(source, std::path::PathBuf::from("./x y.mcplugin"));
        assert!(yes);
        assert!(matches!(
            parse(&["plugin", "validate", "d"]).unwrap().command,
            Some(Command::Plugin { action: PluginCommand::Validate { .. } })
        ));
        assert!(matches!(parse(&["plugin", "list"]).unwrap().command, Some(Command::Plugin { action: PluginCommand::List })));
        assert!(matches!(
            parse(&["--hold", "plugin", "remove", "demo"]).unwrap().command,
            Some(Command::Plugin { action: PluginCommand::Remove { .. } })
        ));
    }

    #[test]
    fn plugin_usage_errors_exit_with_two_and_a_plugin_word_elsewhere_is_not_a_subcommand() {
        for args in [&["plugin"][..], &["plugin", "install"], &["plugin", "bogus"], &["plugin", "remove"]] {
            assert_eq!(exit_code_for_clap_error(&parse(args).unwrap_err()), 2, "{args:?}");
        }
        assert_eq!(command_of(&["-e", "plugin", "list"]), Some(os(&["plugin", "list"])));
        assert_eq!(parse(&["-T", "plugin"]).unwrap().into_launch().title.as_deref(), Some("plugin"));
        assert!(parse(&["--", "plugin"]).unwrap().command.is_none());
    }

    #[test]
    fn help_mentions_the_plugin_subcommand() {
        assert!(parse(&["--help"]).unwrap_err().to_string().contains("plugin"));
        let help = parse(&["plugin", "--help"]).unwrap_err().to_string();
        for needle in ["validate", "install", "list", "remove"] {
            assert!(help.contains(needle), "{needle}\n{help}");
        }
    }

    #[test]
    fn list_output_is_one_name_per_line() {
        assert_eq!(list_output(&["a".to_string(), "b".to_string()]), "a\nb");
        assert_eq!(list_output(&[]), "");
    }

    #[test]
    fn ssh_takes_a_host_or_list() {
        let cli = parse(&["ssh", "prod"]).unwrap();
        assert!(matches!(cli.command, Some(Command::Ssh { list: false, target: Some(ref host) }) if host == "prod"));
        assert!(matches!(parse(&["ssh", "--list"]).unwrap().command, Some(Command::Ssh { list: true, target: None })));
        assert!(parse(&["ssh"]).is_err());
        assert!(parse(&["--help"]).unwrap_err().to_string().contains("ssh"));
    }

    #[test]
    fn ssh_does_not_swallow_the_execute_form() {
        assert_eq!(command_of(&["-e", "ssh", "host"]), Some(os(&["ssh", "host"])));
        let cli = parse(&["-T", "ssh", "-e", "vim"]).unwrap().into_launch();
        assert_eq!(cli.title.as_deref(), Some("ssh"));
        assert_eq!(cli.command, Some(os(&["vim"])));
    }
}
