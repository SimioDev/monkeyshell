use serde::{Deserialize, Serialize};

use crate::terminal::{lenient, lenient_int};

pub const MIN_COMPLETION_RESULTS: u32 = 8;
pub const MAX_COMPLETION_RESULTS: u32 = 50;
pub const DEFAULT_COMPLETION_RESULTS: u32 = 12;

pub fn clamp_completion_results(value: i64) -> u32 {
    value.clamp(MIN_COMPLETION_RESULTS as i64, MAX_COMPLETION_RESULTS as i64) as u32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompletionMode {
    Off,
    #[default]
    OnDemand,
    Auto,
}

impl CompletionMode {
    pub const ALL: [CompletionMode; 3] = [CompletionMode::Off, CompletionMode::OnDemand, CompletionMode::Auto];

    pub fn as_str(self) -> &'static str {
        match self {
            CompletionMode::Off => "off",
            CompletionMode::OnDemand => "on-demand",
            CompletionMode::Auto => "auto",
        }
    }

    pub fn parse(text: &str) -> CompletionMode {
        match text.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "off" => CompletionMode::Off,
            "auto" => CompletionMode::Auto,
            _ => CompletionMode::OnDemand,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompletionSources {
    pub git: bool,
    pub npm: bool,
    pub make: bool,
    pub cargo: bool,
    pub ssh: bool,
    pub kube: bool,
    pub paths: bool,
}

impl Default for CompletionSources {
    fn default() -> Self {
        CompletionSources { git: true, npm: true, make: true, cargo: true, ssh: true, kube: true, paths: true }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompletionSettings {
    pub mode: CompletionMode,
    pub max_results: u32,
    pub sources: CompletionSources,
}

impl Default for CompletionSettings {
    fn default() -> Self {
        CompletionSettings {
            mode: CompletionMode::default(),
            max_results: DEFAULT_COMPLETION_RESULTS,
            sources: CompletionSources::default(),
        }
    }
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawCompletionSources {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    git: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    npm: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    make: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    cargo: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    ssh: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    kube: Option<bool>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    paths: Option<bool>,
}

#[derive(Deserialize, Serialize, Default)]
pub(crate) struct RawCompletion {
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    mode: Option<String>,
    #[serde(default, deserialize_with = "lenient_int", skip_serializing_if = "Option::is_none")]
    max_results: Option<i64>,
    #[serde(default, deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    sources: Option<RawCompletionSources>,
}

impl CompletionSettings {
    pub(crate) fn resolve(raw: Option<RawCompletion>) -> CompletionSettings {
        let defaults = CompletionSettings::default();
        let Some(raw) = raw else { return defaults };
        let sources = raw.sources.unwrap_or_default();
        let base = defaults.sources;
        CompletionSettings {
            mode: raw.mode.as_deref().map(CompletionMode::parse).unwrap_or(defaults.mode),
            max_results: raw.max_results.map(clamp_completion_results).unwrap_or(defaults.max_results),
            sources: CompletionSources {
                git: sources.git.unwrap_or(base.git),
                npm: sources.npm.unwrap_or(base.npm),
                make: sources.make.unwrap_or(base.make),
                cargo: sources.cargo.unwrap_or(base.cargo),
                ssh: sources.ssh.unwrap_or(base.ssh),
                kube: sources.kube.unwrap_or(base.kube),
                paths: sources.paths.unwrap_or(base.paths),
            },
        }
    }

    pub(crate) fn raw_form(&self) -> Option<RawCompletion> {
        if *self == CompletionSettings::default() {
            return None;
        }
        let defaults = CompletionSources::default();
        let off = |current: bool, default: bool| (current != default).then_some(current);
        let sources = RawCompletionSources {
            git: off(self.sources.git, defaults.git),
            npm: off(self.sources.npm, defaults.npm),
            make: off(self.sources.make, defaults.make),
            cargo: off(self.sources.cargo, defaults.cargo),
            ssh: off(self.sources.ssh, defaults.ssh),
            kube: off(self.sources.kube, defaults.kube),
            paths: off(self.sources.paths, defaults.paths),
        };
        let any_source = sources.git.is_some()
            || sources.npm.is_some()
            || sources.make.is_some()
            || sources.cargo.is_some()
            || sources.ssh.is_some()
            || sources.kube.is_some()
            || sources.paths.is_some();
        Some(RawCompletion {
            mode: (self.mode != CompletionMode::default()).then(|| self.mode.as_str().to_string()),
            max_results: (self.max_results != DEFAULT_COMPLETION_RESULTS).then_some(self.max_results as i64),
            sources: any_source.then_some(sources),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn load(body: &str) -> Config {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let sequence = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("ms_completion_{}_{}.toml", std::process::id(), sequence));
        std::fs::write(&path, body).unwrap();
        let config = Config::load_or_default(&path);
        std::fs::remove_file(&path).ok();
        config
    }

    #[test]
    fn a_file_without_a_completion_table_gets_on_demand_with_every_source() {
        let config = load("font_size = 14\n");
        assert_eq!(config.completion, CompletionSettings::default());
        assert_eq!(config.completion.mode, CompletionMode::OnDemand);
        assert_eq!(config.completion.max_results, DEFAULT_COMPLETION_RESULTS);
        assert!(config.completion.sources.git && config.completion.sources.paths);
    }

    #[test]
    fn the_completion_table_is_read() {
        let config = load("[completion]\nmode = \"auto\"\nmax_results = 30\n[completion.sources]\ngit = false\nssh = false\n");
        assert_eq!(config.completion.mode, CompletionMode::Auto);
        assert_eq!(config.completion.max_results, 30);
        assert!(!config.completion.sources.git);
        assert!(!config.completion.sources.ssh);
        assert!(config.completion.sources.npm);
    }

    #[test]
    fn mode_accepts_the_three_names_and_degrades_to_on_demand() {
        assert_eq!(load("[completion]\nmode = \"off\"\n").completion.mode, CompletionMode::Off);
        assert_eq!(load("[completion]\nmode = \"AUTO\"\n").completion.mode, CompletionMode::Auto);
        assert_eq!(load("[completion]\nmode = \"on_demand\"\n").completion.mode, CompletionMode::OnDemand);
        assert_eq!(load("[completion]\nmode = \"always\"\n").completion.mode, CompletionMode::OnDemand);
        assert_eq!(load("[completion]\nmode = 4\n").completion.mode, CompletionMode::OnDemand);
    }

    #[test]
    fn max_results_is_clamped_between_8_and_50() {
        assert_eq!(load("[completion]\nmax_results = 1\n").completion.max_results, 8);
        assert_eq!(load("[completion]\nmax_results = 9999\n").completion.max_results, 50);
        assert_eq!(load("[completion]\nmax_results = -3\n").completion.max_results, 8);
        assert_eq!(load("[completion]\nmax_results = 20.7\n").completion.max_results, 20);
        assert_eq!(load("[completion]\nmax_results = \"many\"\n").completion.max_results, DEFAULT_COMPLETION_RESULTS);
    }

    #[test]
    fn malformed_completion_values_never_discard_the_rest_of_the_file() {
        let config = load("font_size = 17\n[completion]\nmode = [1]\nmax_results = true\nsources = 3\n");
        assert_eq!(config.font_size, 17.0);
        assert_eq!(config.completion, CompletionSettings::default());
        let config = load("font_size = 18\ncompletion = \"nope\"\n");
        assert_eq!(config.font_size, 18.0);
        assert_eq!(config.completion, CompletionSettings::default());
        let config = load("[completion.sources]\ngit = \"yes\"\nnpm = false\n");
        assert!(config.completion.sources.git);
        assert!(!config.completion.sources.npm);
    }

    #[test]
    fn defaults_are_not_written_and_custom_settings_round_trip() {
        assert!(CompletionSettings::default().raw_form().is_none());
        let path = std::env::temp_dir().join(format!("ms_completion_rt_{}.toml", std::process::id()));
        let config = Config {
            completion: CompletionSettings {
                mode: CompletionMode::Auto,
                max_results: 25,
                sources: CompletionSources { kube: false, paths: false, ..CompletionSources::default() },
            },
            ..Config::default()
        };
        config.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[completion]"));
        assert!(text.contains("[completion.sources]"));
        assert!(!text.contains("git ="));
        assert_eq!(Config::load_or_default(&path), config);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn mode_only_changes_write_no_sources_table() {
        let settings = CompletionSettings { mode: CompletionMode::Off, ..CompletionSettings::default() };
        let raw = settings.raw_form().unwrap();
        assert!(raw.sources.is_none());
    }
}
