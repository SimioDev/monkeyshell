use serde_json::json;

use crate::app::App;
use crate::cli::LaunchRequest;
use crate::session::PaneLaunch;
use crate::single_instance::{CODE_NEW_INSTANCE, CODE_REJECTED, error_reply, success_reply};
use monkeyshell_ui::{tr, tr_args};

const MAX_REQUESTS_PER_TICK: usize = 8;

impl App {
    pub(crate) fn drain_single_instance(&mut self) {
        for _ in 0..MAX_REQUESTS_PER_TICK {
            let Some(open) = self.single_instance.as_ref().and_then(|instance| instance.requests.try_recv().ok()) else {
                return;
            };
            let reply = self.handle_open(&open.request);
            let _ = open.reply.send(reply);
        }
    }

    pub(crate) fn handle_open(&mut self, request: &LaunchRequest) -> serde_json::Value {
        if let Some(profile) = request.profile.as_deref()
            && self.config.active_profile.as_deref() != Some(profile)
        {
            let message = tr_args("cli.profile_new_instance", &[("name", profile)]);
            return error_reply(&message, CODE_NEW_INSTANCE);
        }
        let env_shell = monkeyshell_platform::shell::env_shell();
        let plan = match PaneLaunch::from_request(request, &self.config, self.spawn_cwd(), env_shell.as_deref()) {
            Ok(plan) => plan,
            Err(message) => return error_reply(&message, CODE_REJECTED),
        };
        let mut warnings = plan.warnings;
        let layout = match request.layout.as_deref() {
            Some(_) if plan.launch.spec.is_some() => {
                warnings.push(tr("cli.layout_ignored").to_string());
                None
            }
            other => other,
        };
        let tab_index = if let Some(name) = layout {
            match self.open_saved_layout(name) {
                Ok(first) => {
                    if let Some(title) = request.title.as_deref() {
                        self.rename_tab_from_request(first, title);
                    }
                    first
                }
                Err(()) => {
                    return error_reply(&tr_args("cli.layout_missing", &[("name", name)]), CODE_REJECTED);
                }
            }
        } else {
            match self.new_tab_with(&plan.launch, request.title.as_deref()) {
                Ok(index) => index,
                Err(err) => {
                    let message = tr_args(
                        "cli.command_failed",
                        &[("command", &plan.launch.describe()), ("error", &err.to_string())],
                    );
                    return error_reply(&message, CODE_REJECTED);
                }
            }
        };
        self.request_window_attention();
        success_reply(json!({"tab_id": tab_index, "warnings": warnings}))
    }

    fn rename_tab_from_request(&mut self, index: usize, title: &str) {
        let cleaned: String = title.chars().filter(|c| !c.is_control()).take(100).collect();
        let cleaned = cleaned.trim();
        if cleaned.is_empty() {
            return;
        }
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.name = cleaned.to_string();
            tab.custom_name = true;
        }
    }

    pub(crate) fn request_window_attention(&mut self) {
        if let Some(window) = self.window.as_ref() {
            window.set_minimized(false);
            window.request_user_attention(Some(winit::window::UserAttentionType::Informational));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{read_until_contains, test_app, wait_until, test_timeout};

    fn command(tokens: &[&str]) -> LaunchRequest {
        LaunchRequest { command: Some(tokens.iter().map(|token| std::ffi::OsString::from(*token)).collect()), ..LaunchRequest::default() }
    }

    #[cfg(unix)]
    #[test]
    fn a_plain_request_opens_a_new_tab_with_the_default_shell() {
        let mut app = test_app("open");
        let reply = app.handle_open(&LaunchRequest::default());
        assert_eq!(reply["ok"], true);
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, 1);
        assert_eq!(reply["result"]["tab_id"], 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_request_with_a_command_a_title_and_a_directory_opens_that_tab() {
        let mut app = test_app("open");
        let dir = std::fs::canonicalize(monkeyshell_platform::dirs::short_temp_dir()).unwrap();
        let request = LaunchRequest {
            cwd: Some(dir.clone().into_os_string()),
            title: Some("build".into()),
            ..command(&["/bin/sh", "-c", "echo opened-$((20+22))-$(pwd); sleep 30"])
        };
        let reply = app.handle_open(&request);
        assert_eq!(reply["ok"], true, "{reply}");
        assert_eq!(app.tabs[1].name, "build");
        assert!(app.tabs[1].custom_name);
        let pane = app.tabs[1].focused;
        assert!(read_until_contains(&mut app, pane, &format!("opened-42-{}", dir.display())));
    }

    #[cfg(unix)]
    #[test]
    fn a_shell_command_request_runs_through_the_shell() {
        let mut app = test_app("open");
        let request = LaunchRequest { shell_command: Some("echo one; echo two-$((1+1))".into()), ..LaunchRequest::default() };
        assert_eq!(app.handle_open(&request)["ok"], true);
        let pane = app.tabs[1].focused;
        assert!(read_until_contains(&mut app, pane, "two-2"));
    }

    #[cfg(unix)]
    #[test]
    fn a_command_that_does_not_exist_is_rejected_with_code_4_and_opens_nothing() {
        let mut app = test_app("open");
        let reply = app.handle_open(&command(&["/no/such/binary-qq"]));
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["code"], CODE_REJECTED);
        assert!(reply["error"].as_str().unwrap().contains("binary-qq"));
        assert_eq!(app.tabs.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_bad_directory_becomes_a_warning_not_an_error() {
        let mut app = test_app("open");
        let request = LaunchRequest { cwd: Some("/no/such/dir-qq".into()), ..LaunchRequest::default() };
        let reply = app.handle_open(&request);
        assert_eq!(reply["ok"], true);
        assert_eq!(reply["result"]["warnings"].as_array().unwrap().len(), 1);
        assert_eq!(app.tabs.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn an_unknown_layout_is_rejected_with_code_4() {
        let mut app = test_app("open");
        let request = LaunchRequest { layout: Some("nope".into()), ..LaunchRequest::default() };
        let reply = app.handle_open(&request);
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["code"], CODE_REJECTED);
        assert_eq!(app.tabs.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_saved_layout_opens_its_tabs_and_the_title_names_the_first() {
        let mut app = test_app("open");
        app.new_tab();
        app.save_current_layout_as("duo".into());
        let before = app.tabs.len();
        let request = LaunchRequest { layout: Some("duo".into()), title: Some("dev".into()), ..LaunchRequest::default() };
        let reply = app.handle_open(&request);
        assert_eq!(reply["ok"], true, "{reply}");
        assert_eq!(app.tabs.len(), before + 2);
        assert_eq!(app.tabs[before].name, "dev");
        assert_eq!(app.active_tab, before);
    }

    #[cfg(unix)]
    #[test]
    fn a_layout_is_ignored_with_a_warning_when_a_command_is_given() {
        let mut app = test_app("open");
        app.save_current_layout_as("solo".into());
        let request = LaunchRequest { layout: Some("solo".into()), ..command(&["/bin/sh", "-c", "sleep 30"]) };
        let reply = app.handle_open(&request);
        assert_eq!(reply["ok"], true);
        assert_eq!(reply["result"]["warnings"].as_array().unwrap().len(), 1);
        assert_eq!(app.tabs.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_profile_other_than_the_active_one_asks_for_a_new_instance() {
        let mut app = test_app("open");
        let request = LaunchRequest { profile: Some("work".into()), ..LaunchRequest::default() };
        let reply = app.handle_open(&request);
        assert_eq!(reply["ok"], false);
        assert_eq!(reply["code"], CODE_NEW_INSTANCE);
        assert_eq!(app.tabs.len(), 1);
        app.config.active_profile = Some("work".into());
        assert_eq!(app.handle_open(&request)["ok"], true);
        assert_eq!(app.tabs.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_title_made_only_of_control_characters_keeps_the_numbered_name() {
        let mut app = test_app("open");
        let request = LaunchRequest { title: Some("\u{1b}\n".into()), ..LaunchRequest::default() };
        assert_eq!(app.handle_open(&request)["ok"], true);
        assert!(!app.tabs[1].custom_name);
    }

    #[cfg(unix)]
    #[test]
    fn requests_queued_on_the_rendezvous_are_drained_by_the_tick() {
        let dir = crate::test_support::TestDir::new("drain");
        let rv = crate::single_instance::Rendezvous::new(dir.path().join("r"));
        let mut app = test_app("open");
        app.single_instance = Some(rv.claim().unwrap());
        let client = std::thread::spawn(move || rv.try_forward(&LaunchRequest { title: Some("viaipc".into()), ..LaunchRequest::default() }));
        let drained = wait_until(test_timeout(), || {
            app.drain_single_instance();
            app.tabs.len() == 2
        });
        assert!(drained);
        assert_eq!(app.tabs[1].name, "viaipc");
        match client.join().unwrap() {
            crate::single_instance::Forward::Done(value) => assert_eq!(value["ok"], true),
            other => panic!("{other:?}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn with_launch_starts_the_first_tab_with_the_command_and_title() {
        let config = crate::test_support::test_config();
        let dir = crate::test_support::TestDir::new("launch");
        let request = LaunchRequest { title: Some("first".into()), ..command(&["/bin/sh", "-c", "echo first-$((3+4)); sleep 30"]) };
        let (mut app, warnings) = App::with_launch(config, dir.config_path(), &request).unwrap();
        assert!(warnings.is_empty());
        assert_eq!(app.tabs.len(), 1);
        assert_eq!(app.tabs[0].name, "first");
        let pane = app.tabs[0].focused;
        assert!(read_until_contains(&mut app, pane, "first-7"));
    }

    #[test]
    fn with_launch_reports_a_missing_command_without_panicking() {
        let config = crate::test_support::test_config();
        let dir = crate::test_support::TestDir::new("launch");
        let error = App::with_launch(config, dir.config_path(), &command(&["/no/such/binary-qq"])).err().unwrap();
        assert!(error.contains("binary-qq"), "{error}");
    }

    #[test]
    fn with_launch_reports_a_missing_layout() {
        let config = crate::test_support::test_config();
        let dir = crate::test_support::TestDir::new("launch");
        let request = LaunchRequest { layout: Some("ghost".into()), ..LaunchRequest::default() };
        let error = App::with_launch(config, dir.config_path(), &request).err().unwrap();
        assert!(error.contains("ghost"), "{error}");
    }

    #[test]
    fn with_launch_replaces_the_default_tab_with_a_saved_layout() {
        let config = crate::test_support::test_config();
        let dir = crate::test_support::TestDir::new("launch");
        let mut seed = App::new(config.clone(), dir.config_path());
        seed.new_tab();
        seed.save_current_layout_as("pair".into());
        drop(seed);
        let request = LaunchRequest { layout: Some("pair".into()), ..LaunchRequest::default() };
        let (app, _) = App::with_launch(config, dir.config_path(), &request).unwrap();
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, 0);
    }
}
