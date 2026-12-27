use egui::Id;
use monkeyshell_config::{
    SshHost, SshIssue, format_extra_args_line, parse_extra_args_line, parse_port, sort_hosts, validate_host,
};
use monkeyshell_ui::prefs;
use monkeyshell_ui::widgets::{self, ButtonKind};
use monkeyshell_ui::{tr, tr_args};

use crate::ssh_hosts::{HostOrigin, SshEntry, ssh_dir};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SshForm {
    pub(crate) original: Option<String>,
    pub(crate) name: String,
    pub(crate) host: String,
    pub(crate) user: String,
    pub(crate) port: String,
    pub(crate) jump: String,
    pub(crate) identity_file: String,
    pub(crate) extra_args: String,
    pub(crate) notes: String,
}

impl SshForm {
    pub(crate) fn from_host(host: &SshHost) -> SshForm {
        SshForm {
            original: Some(host.name.clone()),
            name: host.name.clone(),
            host: host.host.clone(),
            user: host.user.clone().unwrap_or_default(),
            port: host.port.map(|port| port.to_string()).unwrap_or_default(),
            jump: host.jump.clone().unwrap_or_default(),
            identity_file: host.identity_file.clone().unwrap_or_default(),
            extra_args: format_extra_args_line(&host.extra_args),
            notes: host.notes.clone(),
        }
    }

    pub(crate) fn is_blank(&self) -> bool {
        *self == SshForm { original: self.original.clone(), ..SshForm::default() }
    }

    pub(crate) fn to_host(&self, saved: &[SshHost]) -> Result<SshHost, SshIssue> {
        let optional = |text: &str| Some(text.trim().to_string()).filter(|text| !text.is_empty());
        let port = match self.port.trim() {
            "" => None,
            text => Some(parse_port(text).ok_or(SshIssue::InvalidPort)?),
        };
        let candidate = SshHost {
            name: self.name.trim().to_string(),
            host: self.host.trim().to_string(),
            user: optional(&self.user),
            port,
            jump: optional(&self.jump),
            identity_file: optional(&self.identity_file),
            extra_args: parse_extra_args_line(&self.extra_args),
            notes: self.notes.trim().to_string(),
        };
        let previous = self.original.as_deref().and_then(|name| saved.iter().find(|host| host.name == name));
        let others: Vec<SshHost> =
            saved.iter().filter(|host| Some(host.name.as_str()) != self.original.as_deref()).cloned().collect();
        let inherited: &[String] = previous.map(|host| host.extra_args.as_slice()).unwrap_or(&[]);
        validate_host(&candidate, &others, inherited)?;
        if saved.len() >= monkeyshell_config::MAX_SSH_HOSTS && previous.is_none() {
            return Err(SshIssue::TooManyHosts);
        }
        Ok(candidate)
    }
}

pub(crate) fn commit(saved: &mut Vec<SshHost>, form: &SshForm) -> Result<(), SshIssue> {
    let host = form.to_host(saved)?;
    match form.original.as_deref().and_then(|name| saved.iter().position(|existing| existing.name == name)) {
        Some(index) => saved[index] = host,
        None => saved.push(host),
    }
    sort_hosts(saved);
    Ok(())
}

pub(crate) fn matches_filter(entry: &SshEntry, filter: &str) -> bool {
    let needle = filter.trim().to_lowercase();
    needle.is_empty() || entry.search_text().to_lowercase().contains(&needle)
}

#[derive(Clone, Default)]
struct PageState {
    filter: String,
    form: Option<SshForm>,
    config_hosts: Vec<SshEntry>,
    loaded: bool,
}

fn load_config_hosts() -> Vec<SshEntry> {
    crate::ssh_hosts::load_entries(ssh_dir().as_deref(), &[])
}

pub(crate) fn show(ui: &mut egui::Ui, saved: &mut Vec<SshHost>) {
    let state_id = Id::NULL.with("ms-prefs-ssh-state");
    let mut state: PageState = ui.data(|data| data.get_temp(state_id)).unwrap_or_default();
    if !state.loaded {
        state.config_hosts = load_config_hosts();
        state.loaded = true;
    }
    let mut delete: Option<String> = None;
    let mut edit: Option<SshForm> = None;
    let mut commit_requested = false;
    let mut cancel_requested = false;
    let mut reload = false;

    prefs::group(ui, Some(tr("prefs.ssh_saved")), |ui| {
        if saved.is_empty() {
            prefs::row(ui, tr("prefs.ssh_saved_empty"), Some(tr("prefs.ssh_saved_empty_hint")), 24.0, |_| {});
        }
        for host in saved.iter() {
            let destination = SshEntry {
                name: host.name.clone(),
                origin: HostOrigin::Saved,
                host: host.host.clone(),
                user: host.user.clone(),
                port: host.port,
                jump: host.jump.clone(),
                identity_file: None,
                proxy_command: None,
                extra_args: Vec::new(),
                notes: String::new(),
            }
            .destination();
            let desc = if host.notes.is_empty() { destination } else { format!("{destination}  \u{b7}  {}", host.notes) };
            prefs::row(ui, &host.name, Some(&desc), 150.0, |ui| {
                if widgets::button(ui, ButtonKind::Ghost, tr("prefs.delete")).clicked() {
                    delete = Some(host.name.clone());
                }
                if widgets::button(ui, ButtonKind::Secondary, tr("prefs.ssh_edit")).clicked() {
                    edit = Some(SshForm::from_host(host));
                }
            });
        }
    });
    if state.form.is_none() {
        ui.add_space(monkeyshell_ui::metrics::SPACE_2);
        if widgets::button(ui, ButtonKind::Primary, tr("prefs.ssh_add")).clicked() {
            edit = Some(SshForm::default());
        }
    }
    if let Some(form) = state.form.as_mut() {
        let title = if form.original.is_some() { tr("prefs.ssh_edit_host") } else { tr("prefs.ssh_new_host") };
        prefs::group(ui, Some(title), |ui| {
            prefs::text_row(ui, tr("prefs.ssh_name"), Some(tr("prefs.ssh_name_desc")), &mut form.name, "prod-web", 230.0);
            prefs::text_row(ui, tr("prefs.ssh_host"), Some(tr("prefs.ssh_host_desc")), &mut form.host, "web.example.com", 230.0);
            prefs::text_row(ui, tr("prefs.ssh_user"), Some(tr("prefs.ssh_user_desc")), &mut form.user, "deploy", 230.0);
            prefs::text_row(ui, tr("prefs.ssh_port"), Some(tr("prefs.ssh_port_desc")), &mut form.port, "22", 110.0);
            prefs::text_row(ui, tr("prefs.ssh_jump"), Some(tr("prefs.ssh_jump_desc")), &mut form.jump, "bastion.example.com", 230.0);
            prefs::text_row(
                ui,
                tr("prefs.ssh_identity"),
                Some(tr("prefs.ssh_identity_desc")),
                &mut form.identity_file,
                "~/.ssh/id_ed25519",
                230.0,
            );
            prefs::text_row(ui, tr("prefs.ssh_extra_args"), Some(tr("prefs.ssh_extra_args_desc")), &mut form.extra_args, "-o ServerAliveInterval=30", 230.0);
            prefs::text_row(ui, tr("prefs.ssh_notes"), Some(tr("prefs.ssh_notes_desc")), &mut form.notes, "", 230.0);
        });
        let verdict = if form.is_blank() { None } else { Some(form.to_host(saved)) };
        if let Some(Err(issue)) = &verdict {
            prefs::warn_banner(ui, &tr_dyn(issue.key()));
        }
        ui.add_space(monkeyshell_ui::metrics::SPACE_3);
        ui.horizontal(|ui| {
            let can_save = matches!(verdict, Some(Ok(_)));
            if ui.add_enabled_ui(can_save, |ui| widgets::button(ui, ButtonKind::Primary, tr("prefs.save")).clicked()).inner {
                commit_requested = true;
            }
            if widgets::button(ui, ButtonKind::Secondary, tr("prefs.cancel")).clicked() {
                cancel_requested = true;
            }
        });
    }

    prefs::group(ui, Some(tr("prefs.ssh_config_hosts")), |ui| {
        prefs::text_row(ui, tr("prefs.ssh_filter"), None, &mut state.filter, tr("prefs.ssh_filter_hint"), 230.0);
        let shown: Vec<&SshEntry> = state
            .config_hosts
            .iter()
            .filter(|entry| entry.origin == HostOrigin::Config && matches_filter(entry, &state.filter))
            .collect();
        if state.config_hosts.is_empty() {
            let path = ssh_dir().map(|dir| dir.join("config").display().to_string()).unwrap_or_default();
            prefs::row(ui, tr("prefs.ssh_config_empty"), Some(&tr_args("prefs.ssh_config_empty_hint", &[("path", &path)])), 24.0, |_| {});
        } else if shown.is_empty() {
            prefs::row(ui, tr("prefs.ssh_filter_none"), None, 24.0, |_| {});
        }
        for entry in shown {
            let mut desc = entry.destination();
            if let Some(jump) = &entry.jump {
                desc.push_str(&format!("  \u{b7}  {} {jump}", tr("prefs.ssh_via")));
            }
            if entry.proxy_command.is_some() {
                desc.push_str(&format!("  \u{b7}  {}", tr("prefs.ssh_proxy_command")));
            }
            prefs::row(ui, &entry.name, Some(&desc), 24.0, |_| {});
        }
        prefs::row(ui, tr("prefs.ssh_reload"), Some(tr("prefs.ssh_reload_desc")), 110.0, |ui| {
            if widgets::button(ui, ButtonKind::Secondary, tr("prefs.ssh_reload_button")).clicked() {
                reload = true;
            }
        });
    });
    prefs::note(ui, tr("prefs.ssh_scope_note"));

    if let Some(name) = delete {
        saved.retain(|host| host.name != name);
        if state.form.as_ref().and_then(|form| form.original.as_deref()) == Some(name.as_str()) {
            state.form = None;
        }
    }
    if let Some(form) = edit {
        state.form = Some(form);
    }
    if commit_requested
        && let Some(form) = state.form.as_ref()
        && commit(saved, form).is_ok()
    {
        state.form = None;
    }
    if cancel_requested {
        state.form = None;
    }
    if reload {
        state.config_hosts = load_config_hosts();
    }
    ui.data_mut(|data| data.insert_temp(state_id, state));
}

fn tr_dyn(key: &str) -> String {
    monkeyshell_ui::i18n::tr_dyn(key, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(name: &str, host: &str) -> SshForm {
        SshForm { name: name.into(), host: host.into(), ..SshForm::default() }
    }

    #[test]
    fn a_valid_form_becomes_a_saved_host_with_trimmed_fields() {
        let mut f = form(" web ", " web.example ");
        f.user = " root ".into();
        f.port = "2200".into();
        f.extra_args = "-o 'A B=c' -A".into();
        let host = f.to_host(&[]).unwrap();
        assert_eq!(host.name, "web");
        assert_eq!(host.host, "web.example");
        assert_eq!(host.user.as_deref(), Some("root"));
        assert_eq!(host.port, Some(2200));
        assert_eq!(host.extra_args, ["-o", "A B=c", "-A"]);
    }

    #[test]
    fn each_kind_of_mistake_reports_its_own_issue() {
        assert_eq!(form("", "h.example").to_host(&[]), Err(SshIssue::EmptyName));
        assert_eq!(form("a", "bad host").to_host(&[]), Err(SshIssue::InvalidHost));
        let mut f = form("a", "h.example");
        f.port = "99999".into();
        assert_eq!(f.to_host(&[]), Err(SshIssue::InvalidPort));
        let mut f = form("a", "h.example");
        f.user = "x y".into();
        assert_eq!(f.to_host(&[]), Err(SshIssue::InvalidUser));
        let mut f = form("a", "h.example");
        f.jump = "a;b".into();
        assert_eq!(f.to_host(&[]), Err(SshIssue::InvalidJump));
        let mut f = form("a", "h.example");
        f.extra_args = "-v evil".into();
        assert_eq!(f.to_host(&[]), Err(SshIssue::InvalidExtraArgs));
        let mut f = form("a", "h.example");
        f.extra_args = "-o ProxyCommand=x".into();
        assert_eq!(f.to_host(&[]), Err(SshIssue::DangerousExtraArg));
        let saved = vec![SshHost::new("A", "x.example")];
        assert_eq!(form("a", "y.example").to_host(&saved), Err(SshIssue::DuplicateName));
    }

    #[test]
    fn editing_keeps_the_same_name_and_a_hand_written_dangerous_arg() {
        let mut existing = SshHost::new("p", "h.example");
        existing.extra_args = vec!["-o".into(), "ProxyCommand=nc %h %p".into()];
        let saved = vec![existing.clone()];
        let mut f = SshForm::from_host(&existing);
        f.notes = "edited".into();
        assert!(f.to_host(&saved).is_ok());
        f.extra_args = "-o ProxyCommand=other".into();
        assert_eq!(f.to_host(&saved), Err(SshIssue::DangerousExtraArg));
    }

    #[test]
    fn commit_adds_replaces_and_keeps_the_list_sorted() {
        let mut saved = Vec::new();
        commit(&mut saved, &form("zeta", "z.example")).unwrap();
        commit(&mut saved, &form("Alpha", "a.example")).unwrap();
        assert_eq!(saved.iter().map(|host| host.name.as_str()).collect::<Vec<_>>(), ["Alpha", "zeta"]);
        let mut edit = SshForm::from_host(&saved[0]);
        edit.name = "omega".into();
        edit.host = "o.example".into();
        commit(&mut saved, &edit).unwrap();
        assert_eq!(saved.iter().map(|host| host.name.as_str()).collect::<Vec<_>>(), ["omega", "zeta"]);
        assert!(commit(&mut saved, &form("ZETA", "q.example")).is_err());
        assert_eq!(saved.len(), 2);
    }

    #[test]
    fn a_blank_form_is_not_flagged_while_the_user_has_not_typed() {
        assert!(SshForm::default().is_blank());
        assert!(!form("a", "").is_blank());
    }

    #[test]
    fn the_filter_matches_name_host_and_user_case_insensitively() {
        let entry = crate::ssh_hosts::merge_hosts(&[], &[SshHost { user: Some("Deploy".into()), ..SshHost::new("Prod", "10.0.0.5") }]).remove(0);
        for needle in ["prod", "10.0.0", "deploy", " ", ""] {
            assert!(matches_filter(&entry, needle), "{needle}");
        }
        assert!(!matches_filter(&entry, "staging"));
    }

    #[test]
    fn every_issue_has_a_translation_in_both_languages() {
        use monkeyshell_ui::i18n::{Lang, catalog};
        for issue in [
            SshIssue::EmptyName,
            SshIssue::DuplicateName,
            SshIssue::InvalidHost,
            SshIssue::InvalidUser,
            SshIssue::InvalidPort,
            SshIssue::InvalidJump,
            SshIssue::InvalidIdentity,
            SshIssue::InvalidExtraArgs,
            SshIssue::DangerousExtraArg,
            SshIssue::TooManyHosts,
        ] {
            for lang in Lang::ALL {
                assert!(catalog(lang).contains_key(issue.key()), "{} missing in {}", issue.key(), lang.code());
            }
        }
    }
}
