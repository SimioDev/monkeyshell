use monkeyshell_vt::Rgb;
use serde::{Deserialize, Serialize};

use crate::terminal::{Lenient, lenient};
use crate::{parse_hex_color, rgb_to_hex};

const MAX_FIELD_LEN: usize = 256;
const MAX_LIST_LEN: usize = 32;
const MAX_KNOWN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProfile {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    pub processes: Vec<String>,
    pub cmdline_contains: Vec<String>,
    pub color: Option<Rgb>,
    pub icon: Option<String>,
    pub launch: Vec<String>,
    pub initial_prompt: bool,
    pub title_working: String,
    pub title_idle: String,
    pub title_blocked: String,
    pub approve_keys: String,
    pub deny_keys: String,
    pub confirm_keys: bool,
}

impl AgentProfile {
    fn builtin(
        id: &str,
        label: &str,
        processes: &[&str],
        cmdline_contains: &[&str],
        color: (u8, u8, u8),
        launch: &[&str],
        initial_prompt: bool,
    ) -> AgentProfile {
        AgentProfile {
            id: id.to_string(),
            label: label.to_string(),
            enabled: true,
            processes: processes.iter().map(|value| value.to_string()).collect(),
            cmdline_contains: cmdline_contains.iter().map(|value| value.to_string()).collect(),
            color: Some(Rgb { r: color.0, g: color.1, b: color.2 }),
            icon: None,
            launch: launch.iter().map(|value| value.to_string()).collect(),
            initial_prompt,
            title_working: String::new(),
            title_idle: String::new(),
            title_blocked: String::new(),
            approve_keys: String::new(),
            deny_keys: String::new(),
            confirm_keys: true,
        }
    }

    fn blank(id: String) -> AgentProfile {
        AgentProfile {
            label: id.clone(),
            id,
            enabled: true,
            processes: Vec::new(),
            cmdline_contains: Vec::new(),
            color: None,
            icon: None,
            launch: Vec::new(),
            initial_prompt: false,
            title_working: String::new(),
            title_idle: String::new(),
            title_blocked: String::new(),
            approve_keys: String::new(),
            deny_keys: String::new(),
            confirm_keys: true,
        }
    }

    fn merge(&mut self, entry: RawAgentProfile) {
        if let Some(label) = entry.label.map(clean_text).filter(|value| !value.is_empty()) {
            self.label = label;
        }
        if let Some(enabled) = entry.enabled {
            self.enabled = enabled;
        }
        if let Some(processes) = entry.processes.map(clean_list).filter(|list| !list.is_empty()) {
            self.processes = processes;
        }
        if let Some(contains) = entry.cmdline_contains.map(clean_list).filter(|list| !list.is_empty()) {
            self.cmdline_contains = contains;
        }
        if let Some(color) = entry.color.as_deref().and_then(|value| parse_hex_color(value).ok()) {
            self.color = Some(color);
        }
        if let Some(icon) = entry.icon.map(clean_text).filter(|value| !value.is_empty()) {
            self.icon = Some(icon);
        }
        if let Some(launch) = entry.launch.map(clean_list).filter(|list| !list.is_empty()) {
            self.launch = launch;
        }
        if let Some(initial_prompt) = entry.initial_prompt {
            self.initial_prompt = initial_prompt;
        }
        if let Some(value) = entry.title_working.map(clean_text).filter(|value| !value.is_empty()) {
            self.title_working = value;
        }
        if let Some(value) = entry.title_idle.map(clean_text).filter(|value| !value.is_empty()) {
            self.title_idle = value;
        }
        if let Some(value) = entry.title_blocked.map(clean_text).filter(|value| !value.is_empty()) {
            self.title_blocked = value;
        }
        if let Some(value) = entry.approve_keys.map(clean_keys) {
            self.approve_keys = value;
        }
        if let Some(value) = entry.deny_keys.map(clean_keys) {
            self.deny_keys = value;
        }
        if let Some(value) = entry.confirm_keys {
            self.confirm_keys = value;
        }
    }

    fn to_raw(&self) -> RawAgentProfile {
        RawAgentProfile {
            id: Some(self.id.clone()),
            label: Some(self.label.clone()),
            enabled: Some(self.enabled),
            processes: Some(self.processes.clone()),
            cmdline_contains: Some(self.cmdline_contains.clone()),
            color: self.color.map(rgb_to_hex),
            icon: self.icon.clone(),
            launch: Some(self.launch.clone()),
            initial_prompt: Some(self.initial_prompt),
            title_working: Some(self.title_working.clone()),
            title_idle: Some(self.title_idle.clone()),
            title_blocked: Some(self.title_blocked.clone()),
            approve_keys: Some(self.approve_keys.clone()),
            deny_keys: Some(self.deny_keys.clone()),
            confirm_keys: Some(self.confirm_keys),
        }
    }
}

fn clean_text(value: String) -> String {
    value.chars().filter(|c| !c.is_control()).take(MAX_FIELD_LEN).collect::<String>().trim().to_string()
}

pub const MAX_AGENT_KEYS_LEN: usize = 32;

pub fn sanitize_agent_keys(value: &str) -> String {
    value
        .chars()
        .filter(|c| matches!(c, '\r' | '\n' | '\t') || !c.is_control())
        .take(MAX_AGENT_KEYS_LEN)
        .collect()
}

fn clean_keys(value: String) -> String {
    sanitize_agent_keys(&value)
}

fn clean_list(values: Vec<String>) -> Vec<String> {
    values
        .into_iter()
        .map(clean_text)
        .filter(|value| !value.is_empty())
        .take(MAX_LIST_LEN)
        .collect()
}

pub fn default_known_agents() -> Vec<AgentProfile> {
    vec![
        AgentProfile::builtin(
            "claude",
            "Claude Code",
            &["claude"],
            &["/@anthropic-ai/claude-code/"],
            (0xd9, 0x77, 0x57),
            &["claude", "{prompt}"],
            true,
        ),
        AgentProfile::builtin(
            "codex",
            "Codex",
            &["codex"],
            &["/@openai/codex/"],
            (0x10, 0xa3, 0x7f),
            &["codex", "{prompt}"],
            true,
        ),
        AgentProfile::builtin(
            "gemini",
            "Gemini CLI",
            &["gemini"],
            &["/@google/gemini-cli/"],
            (0x42, 0x85, 0xf4),
            &["gemini", "-i", "{prompt}"],
            true,
        ),
        AgentProfile::builtin(
            "antigravity",
            "Antigravity",
            &["agy"],
            &["antigravity"],
            (0x8e, 0x6c, 0xf0),
            &["agy", "{prompt}"],
            true,
        ),
        AgentProfile::builtin(
            "opencode",
            "OpenCode",
            &["opencode", "opencode-native"],
            &["/opencode-ai/"],
            (0x3b, 0x82, 0xf6),
            &["opencode", "--prompt", "{prompt}"],
            true,
        ),
        AgentProfile::builtin("amp", "Amp", &["amp"], &["/@sourcegraph/amp/"], (0xf3, 0x4e, 0x3f), &["amp"], false),
        AgentProfile::builtin("aider", "Aider", &["aider"], &["aider"], (0x14, 0xb8, 0xa6), &["aider"], false),
        AgentProfile::builtin("goose", "Goose", &["goose"], &[], (0xf5, 0x9e, 0x0b), &["goose"], false),
        AgentProfile::builtin(
            "cursor",
            "Cursor CLI",
            &["cursor-agent"],
            &["cursor-agent"],
            (0xa3, 0xa3, 0xa3),
            &["cursor-agent"],
            false,
        ),
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentsSettings {
    pub detect: bool,
    pub heuristics: bool,
    pub heuristics_output: bool,
    pub launcher: String,
    pub known: Vec<AgentProfile>,
}

impl Default for AgentsSettings {
    fn default() -> Self {
        AgentsSettings {
            detect: true,
            heuristics: true,
            heuristics_output: true,
            launcher: "claude".to_string(),
            known: default_known_agents(),
        }
    }
}

impl AgentsSettings {
    pub fn profile(&self, id: &str) -> Option<&AgentProfile> {
        self.known.iter().find(|profile| profile.id == id)
    }

    pub fn launcher_profile(&self) -> Option<&AgentProfile> {
        self.profile(&self.launcher)
    }

    pub(crate) fn resolve(raw: Option<RawAgents>) -> AgentsSettings {
        let defaults = AgentsSettings::default();
        let Some(raw) = raw else {
            return defaults;
        };
        let mut known = defaults.known.clone();
        for entry in raw.known {
            let Some(id) = entry.id.clone().map(clean_text).filter(|id| !id.is_empty()) else {
                continue;
            };
            let position = match known.iter().position(|profile| profile.id == id) {
                Some(position) => position,
                None if known.len() < MAX_KNOWN => {
                    known.push(AgentProfile::blank(id));
                    known.len() - 1
                }
                None => continue,
            };
            known[position].merge(entry);
        }
        AgentsSettings {
            detect: raw.detect.unwrap_or(defaults.detect),
            heuristics: raw.heuristics.unwrap_or(defaults.heuristics),
            heuristics_output: raw.heuristics_output.unwrap_or(defaults.heuristics_output),
            launcher: raw
                .launcher
                .map(clean_text)
                .filter(|value| !value.is_empty())
                .unwrap_or(defaults.launcher),
            known,
        }
    }

    pub(crate) fn to_raw(&self) -> Option<RawAgents> {
        if *self == AgentsSettings::default() {
            return None;
        }
        let defaults = default_known_agents();
        Some(RawAgents {
            detect: Some(self.detect),
            heuristics: Some(self.heuristics),
            heuristics_output: Some(self.heuristics_output),
            launcher: Some(self.launcher.clone()),
            known: self
                .known
                .iter()
                .filter(|profile| defaults.iter().find(|default| default.id == profile.id) != Some(*profile))
                .map(AgentProfile::to_raw)
                .collect(),
        })
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LenientEntry {
    Entry(Box<RawAgentProfile>),
    Other(serde::de::IgnoredAny),
}

fn lenient_entries<'de, D>(deserializer: D) -> Result<Vec<RawAgentProfile>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(match Lenient::<Vec<LenientEntry>>::deserialize(deserializer)? {
        Lenient::Value(entries) => entries
            .into_iter()
            .filter_map(|entry| match entry {
                LenientEntry::Entry(profile) => Some(*profile),
                LenientEntry::Other(_) => None,
            })
            .collect(),
        Lenient::Other(_) => Vec::new(),
    })
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawAgentProfile {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    processes: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    cmdline_contains: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    launch: Option<Vec<String>>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    initial_prompt: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    title_working: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    title_idle: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    title_blocked: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    approve_keys: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    deny_keys: Option<String>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    confirm_keys: Option<bool>,
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawAgents {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    detect: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    heuristics: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    heuristics_output: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    launcher: Option<String>,
    #[serde(default, deserialize_with = "lenient_entries", skip_serializing_if = "Vec::is_empty")]
    known: Vec<RawAgentProfile>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn load(body: &str) -> Config {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_agents_{}_{}", std::process::id(), { static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0); SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        std::fs::write(&path, body).unwrap();
        let config = Config::load_or_default(&path);
        std::fs::remove_dir_all(&dir).ok();
        config
    }

    #[test]
    fn defaults_cover_every_supported_agent_including_native_opencode() {
        let known = default_known_agents();
        let ids: Vec<&str> = known.iter().map(|profile| profile.id.as_str()).collect();
        assert_eq!(
            ids,
            ["claude", "codex", "gemini", "antigravity", "opencode", "amp", "aider", "goose", "cursor"]
        );
        let opencode = known.iter().find(|profile| profile.id == "opencode").unwrap();
        assert!(opencode.processes.iter().any(|name| name == "opencode"));
        assert!(opencode.processes.iter().any(|name| name == "opencode-native"));
        let antigravity = known.iter().find(|profile| profile.id == "antigravity").unwrap();
        assert_eq!(antigravity.processes, ["agy"]);
        assert!(known.iter().any(|profile| profile.processes.iter().any(|name| name == "cursor-agent")));
        assert!(known.iter().all(|profile| profile.enabled && profile.color.is_some()));
    }

    #[test]
    fn an_empty_file_gives_the_default_settings() {
        assert_eq!(load("").agents, AgentsSettings::default());
        assert_eq!(Config::default().agents, AgentsSettings::default());
    }

    #[test]
    fn user_entries_merge_by_id_field_by_field() {
        let config = load("[agents]\ndetect = false\n[[agents.known]]\nid = \"codex\"\nlabel = \"My Codex\"\ncolor = \"#ff0000\"\n");
        assert!(!config.agents.detect);
        assert!(config.agents.heuristics);
        let codex = config.agents.profile("codex").unwrap();
        assert_eq!(codex.label, "My Codex");
        assert_eq!(codex.color, Some(Rgb { r: 255, g: 0, b: 0 }));
        assert_eq!(codex.processes, ["codex"]);
        assert_eq!(codex.cmdline_contains, ["/@openai/codex/"]);
        assert_eq!(config.agents.known.len(), 9);
    }

    #[test]
    fn a_new_id_adds_an_agent_and_an_empty_known_list_keeps_the_defaults() {
        let config = load("[[agents.known]]\nid = \"mine\"\nprocesses = [\"mine-agent\"]\n");
        assert_eq!(config.agents.known.len(), 10);
        let mine = config.agents.profile("mine").unwrap();
        assert_eq!(mine.label, "mine");
        assert_eq!(mine.processes, ["mine-agent"]);
        assert!(load("[agents]\nknown = []\n").agents.known.len() == 9);
    }

    #[test]
    fn enabled_false_hides_a_default_agent_without_removing_it() {
        let config = load("[[agents.known]]\nid = \"goose\"\nenabled = false\n");
        assert!(!config.agents.profile("goose").unwrap().enabled);
        assert!(config.agents.profile("claude").unwrap().enabled);
    }

    #[test]
    fn duplicate_ids_merge_in_order_and_nameless_entries_are_skipped() {
        let config = load(
            "[[agents.known]]\nid = \"amp\"\nlabel = \"A\"\n[[agents.known]]\nid = \"amp\"\nlabel = \"B\"\n[[agents.known]]\nlabel = \"orphan\"\n[[agents.known]]\nid = \"  \"\n",
        );
        assert_eq!(config.agents.profile("amp").unwrap().label, "B");
        assert_eq!(config.agents.known.len(), 9);
    }

    #[test]
    fn broken_values_fall_back_to_defaults_without_dropping_the_config() {
        let config = load(
            "font_size = 17.0\n[agents]\ndetect = \"maybe\"\nheuristics = 3\nlauncher = 5\n[[agents.known]]\nid = \"codex\"\nlabel = 7\nprocesses = \"codex\"\ncolor = \"red\"\nenabled = \"no\"\n",
        );
        assert_eq!(config.font_size, 17.0);
        assert_eq!(config.agents, AgentsSettings::default());
    }

    #[test]
    fn a_non_table_agents_value_and_non_table_entries_are_ignored() {
        assert_eq!(load("agents = 5\n").agents, AgentsSettings::default());
        assert_eq!(load("[agents]\nknown = [1, \"x\"]\n").agents, AgentsSettings::default());
        assert_eq!(load("[agents]\nknown = 7\n").agents, AgentsSettings::default());
    }

    #[test]
    fn changed_settings_round_trip_through_save_and_load() {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_agents_rt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        let mut config = Config::default();
        config.agents.heuristics = false;
        config.agents.launcher = "codex".to_string();
        config.agents.known[1].label = "Custom".to_string();
        config.agents.known[3].enabled = false;
        let mut extra = AgentProfile::blank("mine".to_string());
        extra.processes = vec!["mine".to_string()];
        extra.color = Some(Rgb { r: 1, g: 2, b: 3 });
        config.agents.known.push(extra);
        config.save(&path).unwrap();
        assert_eq!(Config::load_or_default(&path), config);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn launch_defaults_follow_the_spec_and_only_prompt_capable_agents_take_a_prompt() {
        let known = default_known_agents();
        let launch = |id: &str| known.iter().find(|profile| profile.id == id).unwrap().launch.clone();
        assert_eq!(launch("claude"), ["claude", "{prompt}"]);
        assert_eq!(launch("codex"), ["codex", "{prompt}"]);
        assert_eq!(launch("gemini"), ["gemini", "-i", "{prompt}"]);
        assert_eq!(launch("antigravity"), ["agy", "{prompt}"]);
        assert_eq!(launch("opencode"), ["opencode", "--prompt", "{prompt}"]);
        assert_eq!(launch("cursor"), ["cursor-agent"]);
        for profile in &known {
            let has_marker = profile.launch.iter().any(|token| token.contains("{prompt}"));
            assert_eq!(profile.initial_prompt, has_marker, "{}", profile.id);
            assert!(!profile.launch.is_empty(), "{}", profile.id);
        }
        for id in ["amp", "aider", "goose", "cursor"] {
            assert!(!known.iter().find(|profile| profile.id == id).unwrap().initial_prompt, "{id}");
        }
    }

    #[test]
    fn launch_and_initial_prompt_merge_sanitize_and_ignore_broken_values() {
        let config = load(
            "[[agents.known]]\nid = \"codex\"\nlaunch = [\"codex\", \"--flag\", \"{prompt}\"]\ninitial_prompt = false\n[[agents.known]]\nid = \"gemini\"\nlaunch = \"gemini\"\ninitial_prompt = \"yes\"\n[[agents.known]]\nid = \"amp\"\nlaunch = []\n",
        );
        let codex = config.agents.profile("codex").unwrap();
        assert_eq!(codex.launch, ["codex", "--flag", "{prompt}"]);
        assert!(!codex.initial_prompt);
        let gemini = config.agents.profile("gemini").unwrap();
        assert_eq!(gemini.launch, ["gemini", "-i", "{prompt}"]);
        assert!(gemini.initial_prompt);
        assert_eq!(config.agents.profile("amp").unwrap().launch, ["amp"]);
    }

    #[test]
    fn launch_settings_and_the_launcher_round_trip_through_save_and_load() {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_agents_launch_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        let mut config = Config::default();
        config.agents.launcher = "mine".to_string();
        config.agents.known[1].launch = vec!["codex".to_string(), "--auto".to_string(), "{prompt}".to_string()];
        config.agents.known[5].initial_prompt = true;
        let mut extra = AgentProfile::blank("mine".to_string());
        extra.launch = vec!["mine".to_string(), "{prompt}".to_string()];
        extra.initial_prompt = true;
        config.agents.known.push(extra);
        config.save(&path).unwrap();
        let loaded = Config::load_or_default(&path);
        assert_eq!(loaded, config);
        assert_eq!(loaded.agents.launcher_profile().unwrap().id, "mine");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn approve_and_deny_keys_are_empty_by_default_for_every_builtin() {
        for profile in default_known_agents() {
            assert!(profile.approve_keys.is_empty() && profile.deny_keys.is_empty(), "{}", profile.id);
            assert!(profile.confirm_keys, "{}", profile.id);
        }
    }

    #[test]
    fn keys_strip_escape_and_control_bytes_but_keep_cr_lf_and_tab() {
        assert_eq!(sanitize_agent_keys("y"), "y");
        assert_eq!(sanitize_agent_keys("1\r"), "1\r");
        assert_eq!(sanitize_agent_keys("a\u{1b}[31mb\u{7}\u{0}\u{7f}\u{9b}c\t\n"), "a[31mbc\t\n");
        assert_eq!(sanitize_agent_keys(&"x".repeat(500)).len(), MAX_AGENT_KEYS_LEN);
    }

    #[test]
    fn profile_keys_load_sanitized_and_broken_values_are_ignored() {
        let config = load(
            "[[agents.known]]\nid = \"claude\"\napprove_keys = \"1\\r\"\ndeny_keys = \"\\u001bn\"\nconfirm_keys = false\n[[agents.known]]\nid = \"codex\"\napprove_keys = 5\nconfirm_keys = \"no\"\n",
        );
        let claude = config.agents.profile("claude").unwrap();
        assert_eq!(claude.approve_keys, "1\r");
        assert_eq!(claude.deny_keys, "n");
        assert!(!claude.confirm_keys);
        let codex = config.agents.profile("codex").unwrap();
        assert!(codex.approve_keys.is_empty());
        assert!(codex.confirm_keys);
    }

    #[test]
    fn profile_keys_round_trip_through_save_and_load() {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_agents_keys_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        let mut config = Config::default();
        config.agents.known[0].approve_keys = "1\r".to_string();
        config.agents.known[0].deny_keys = "n".to_string();
        config.agents.known[0].confirm_keys = false;
        config.save(&path).unwrap();
        assert_eq!(Config::load_or_default(&path), config);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn default_settings_do_not_write_an_agents_table() {
        let dir = std::env::temp_dir().join(format!("monkeyshell_config_agents_def_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("monkeyshell.toml");
        Config::default().save(&path).unwrap();
        assert!(!std::fs::read_to_string(&path).unwrap().contains("[agents"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
