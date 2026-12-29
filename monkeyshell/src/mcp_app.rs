use std::collections::{HashSet, VecDeque};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use monkeyshell_ui::surfaces::{McpPromptKind, McpPromptOutcome, McpPromptSpec};
use monkeyshell_ui::toast::ToastKind;
use monkeyshell_ui::{tr, tr_args};

use crate::app::App;
use crate::mcp::McpOp;
use crate::mcp::policy::{Choice, Decision, Policy};
use crate::mcp::sanitize::{one_line, sanitize, tail_chars};
use crate::mcp::tools::{self, ParseError, ToolCall};
use crate::session::PaneLaunch;

pub(crate) const MAX_PENDING_PROMPTS: usize = 8;
pub(crate) const PERMISSION_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_ANSWER_CHARS: usize = 2000;
const ACTIVITY_DETAIL_CHARS: usize = 200;

pub(crate) enum Permission {
    Run { command: String, cwd: Option<String>, title: Option<String> },
    ReadPane { target: u64, call: ToolCall },
    ListAll,
}

pub(crate) enum PromptKind {
    Permission(Permission),
    Ask { question: String, options: Vec<String>, allow_text: bool },
}

pub(crate) struct McpPrompt {
    pub requester: u64,
    pub client: String,
    pub kind: PromptKind,
    pub reply: Sender<Value>,
    pub cancel: Arc<AtomicBool>,
    pub deadline: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PromptChoice {
    Permission(Choice),
    Option(usize),
    Text(String),
}

#[derive(Default)]
pub(crate) struct McpState {
    pub policy: Policy,
    pub prompts: VecDeque<McpPrompt>,
    pub text: String,
    pub dirty: bool,
}

fn last_lines(text: &str, count: usize) -> &str {
    let mut seen = 0;
    for (index, byte) in text.bytes().enumerate().rev() {
        if byte == b'\n' {
            seen += 1;
            if seen == count {
                return &text[index + 1..];
            }
        }
    }
    text
}

fn failure(code: &str, message: String) -> Value {
    json!({"ok": false, "code": code, "error": message})
}

fn success(result: Value) -> Value {
    json!({"ok": true, "result": result})
}

impl App {
    pub(crate) fn mcp_prompt_open(&self) -> bool {
        !self.mcp.prompts.is_empty()
    }

    fn mcp_agent_label(&self, client: &str) -> String {
        if client.is_empty() { tr("mcp.prompt.client_unknown").to_string() } else { client.to_string() }
    }

    fn mcp_pane_title(&self, pane: u64) -> String {
        self.find_pane(pane).and_then(|pane| pane.vt.title()).map(|title| one_line(title, 60)).filter(|t| !t.is_empty()).unwrap_or_else(|| format!("#{pane}"))
    }

    pub(crate) fn handle_mcp_call(&mut self, op: McpOp, cancel: Arc<AtomicBool>, reply: Sender<Value>) {
        if !self.config.mcp.enabled {
            let _ = reply.send(failure("disabled", tr("mcp.err.disabled").to_string()));
            return;
        }
        let requester = op.pane;
        if self.find_pane(requester).is_none() {
            let _ = reply.send(failure("pane_not_found", tr_args("mcp.err.pane_not_found", &[("pane", &requester.to_string())])));
            return;
        }
        let call = match tools::parse_call(&op.tool, &op.arguments) {
            Ok(call) => call,
            Err(ParseError::UnknownTool(name)) => {
                let _ = reply.send(failure("unknown_tool", tr_args("mcp.err.unknown_tool", &[("name", &one_line(&name, 64))])));
                return;
            }
            Err(ParseError::Invalid(message)) => {
                let _ = reply.send(failure("invalid", message));
                return;
            }
        };
        let client = one_line(&op.client, 64);
        let remember = self.config.mcp.allow_remember;
        match call {
            ToolCall::ListPanes { all: false } => {
                let panes = self.mcp.policy.own_panes(requester);
                let _ = reply.send(success(self.mcp_list_json(requester, &panes)));
            }
            ToolCall::ListPanes { all: true } => match self.mcp.policy.read_all_decision(requester, remember) {
                Decision::Allow => {
                    let _ = reply.send(success(self.mcp_list_all_json(requester)));
                }
                Decision::Prompt => {
                    self.queue_mcp_prompt(requester, client, PromptKind::Permission(Permission::ListAll), PERMISSION_TIMEOUT, cancel, reply);
                }
            },
            ToolCall::Read { pane_id, .. } => {
                let target = pane_id.unwrap_or(requester);
                if self.find_pane(target).is_none() {
                    let _ = reply.send(failure("pane_not_found", tr_args("mcp.err.pane_not_found", &[("pane", &target.to_string())])));
                    return;
                }
                match self.mcp.policy.read_decision(requester, target, remember) {
                    Decision::Allow => {
                        let response = self.mcp_read(requester, &client, target, &call);
                        let _ = reply.send(response);
                    }
                    Decision::Prompt => {
                        let kind = PromptKind::Permission(Permission::ReadPane { target, call });
                        self.queue_mcp_prompt(requester, client, kind, PERMISSION_TIMEOUT, cancel, reply);
                    }
                }
            }
            ToolCall::Run { command, cwd, title } => match self.mcp.policy.run_decision(requester, remember) {
                Decision::Allow => {
                    let response = self.mcp_run(requester, &client, &command, cwd.as_deref(), title.as_deref());
                    let _ = reply.send(response);
                }
                Decision::Prompt => {
                    let kind = PromptKind::Permission(Permission::Run { command, cwd, title });
                    self.queue_mcp_prompt(requester, client, kind, PERMISSION_TIMEOUT, cancel, reply);
                }
            },
            ToolCall::Notify { title, message } => {
                if !self.mcp.policy.notify_allowed(requester, Instant::now()) {
                    let _ = reply.send(failure("rate_limited", tr("mcp.err.rate_limited").to_string()));
                    return;
                }
                let heading = title.map(|t| one_line(&t, 100)).filter(|t| !t.is_empty()).unwrap_or_else(|| tr_args("mcp.toast.notify_title", &[("client", &self.mcp_agent_label(&client))]));
                let body = sanitize(&message);
                self.record_mcp_activity(requester, "mcp_notify", &client, &one_line(&body, ACTIVITY_DETAIL_CHARS));
                let desktop_title = heading.clone();
                let desktop_body = body.clone();
                self.notify(ToastKind::Info, &heading, &body, move || {
                    let _ = monkeyshell_platform::notify::notify(&desktop_title, &desktop_body);
                });
                let _ = reply.send(success(json!({})));
            }
            ToolCall::Ask { question, options, allow_text, timeout_secs } => {
                let kind = PromptKind::Ask { question: sanitize(&question), options: options.iter().map(|o| one_line(o, 100)).collect(), allow_text };
                self.queue_mcp_prompt(requester, client, kind, Duration::from_secs(timeout_secs), cancel, reply);
            }
        }
    }

    fn queue_mcp_prompt(
        &mut self,
        requester: u64,
        client: String,
        kind: PromptKind,
        timeout: Duration,
        cancel: Arc<AtomicBool>,
        reply: Sender<Value>,
    ) {
        if self.mcp.prompts.len() >= MAX_PENDING_PROMPTS {
            let _ = reply.send(failure("busy", tr("mcp.err.busy").to_string()));
            return;
        }
        self.mcp.prompts.push_back(McpPrompt { requester, client, kind, reply, cancel, deadline: Instant::now() + timeout });
        self.mcp.text.clear();
        self.mcp.dirty = true;
        self.request_window_attention();
    }

    pub(crate) fn tick_mcp(&mut self, now: Instant) {
        if self.mcp.prompts.is_empty() && self.mcp.policy.grant_count() == 0 {
            return;
        }
        let alive: HashSet<u64> = self.panes.keys().map(|id| id.raw()).collect();
        self.mcp.policy.retain_panes(&alive);
        let mut index = 0;
        while index < self.mcp.prompts.len() {
            let prompt = &self.mcp.prompts[index];
            let verdict = if prompt.cancel.load(Ordering::SeqCst) {
                Some(("cancelled", tr("mcp.err.cancelled").to_string()))
            } else if !alive.contains(&prompt.requester) {
                Some(("pane_not_found", tr_args("mcp.err.pane_not_found", &[("pane", &prompt.requester.to_string())])))
            } else if now >= prompt.deadline {
                Some(("timeout", tr("mcp.err.timeout").to_string()))
            } else {
                None
            };
            match verdict {
                Some((code, message)) => {
                    if let Some(prompt) = self.mcp.prompts.remove(index) {
                        let _ = prompt.reply.send(failure(code, message));
                        if index == 0 {
                            self.mcp.text.clear();
                        }
                    }
                    self.mcp.dirty = true;
                }
                None => index += 1,
            }
        }
    }

    pub(crate) fn resolve_mcp_prompt(&mut self, choice: PromptChoice) {
        let Some(prompt) = self.mcp.prompts.pop_front() else { return };
        self.mcp.text.clear();
        self.mcp.dirty = true;
        let McpPrompt { requester, client, kind, reply, .. } = prompt;
        let response = match kind {
            PromptKind::Ask { options, .. } => match choice {
                PromptChoice::Option(index) if index < options.len() => {
                    self.record_mcp_activity(requester, "mcp_ask", &client, &one_line(&options[index], ACTIVITY_DETAIL_CHARS));
                    success(json!({"answer": options[index], "kind": "option", "index": index}))
                }
                PromptChoice::Text(text) => {
                    let answer = tail_chars(sanitize(&text).trim(), MAX_ANSWER_CHARS).0;
                    self.record_mcp_activity(requester, "mcp_ask", &client, "text");
                    success(json!({"answer": answer, "kind": "text"}))
                }
                _ => failure("cancelled", tr("mcp.err.cancelled").to_string()),
            },
            PromptKind::Permission(permission) => {
                let decision = match choice {
                    PromptChoice::Permission(choice) => choice,
                    _ => Choice::Deny,
                };
                self.apply_mcp_permission(requester, &client, permission, decision)
            }
        };
        let _ = reply.send(response);
    }

    fn apply_mcp_permission(&mut self, requester: u64, client: &str, permission: Permission, choice: Choice) -> Value {
        let (activity, detail) = match &permission {
            Permission::Run { command, .. } => ("mcp_run", one_line(command, ACTIVITY_DETAIL_CHARS)),
            Permission::ReadPane { target, .. } => ("mcp_read", format!("pane {target}")),
            Permission::ListAll => ("mcp_list", String::new()),
        };
        if choice == Choice::Deny {
            self.record_mcp_activity(requester, &format!("{activity}_denied"), client, &detail);
            return failure("denied", tr("mcp.err.denied").to_string());
        }
        if self.find_pane(requester).is_none() {
            return failure("pane_not_found", tr_args("mcp.err.pane_not_found", &[("pane", &requester.to_string())]));
        }
        let remember = choice == Choice::AllowSession && self.config.mcp.allow_remember;
        match permission {
            Permission::Run { command, cwd, title } => {
                if remember {
                    self.mcp.policy.grant_run(requester);
                }
                self.mcp_run(requester, client, &command, cwd.as_deref(), title.as_deref())
            }
            Permission::ReadPane { target, call } => {
                if remember {
                    self.mcp.policy.grant_read_all(requester);
                }
                if self.find_pane(target).is_none() {
                    return failure("pane_not_found", tr_args("mcp.err.pane_not_found", &[("pane", &target.to_string())]));
                }
                self.mcp_read(requester, client, target, &call)
            }
            Permission::ListAll => {
                if remember {
                    self.mcp.policy.grant_read_all(requester);
                }
                self.record_mcp_activity(requester, "mcp_list", client, "");
                success(self.mcp_list_all_json(requester))
            }
        }
    }

    fn mcp_list_all_json(&self, requester: u64) -> Value {
        let mut ids: Vec<u64> = self.panes.keys().map(|id| id.raw()).collect();
        ids.sort_unstable();
        self.mcp_list_json(requester, &ids)
    }

    fn mcp_list_json(&self, requester: u64, ids: &[u64]) -> Value {
        let panes: Vec<Value> = ids
            .iter()
            .filter_map(|id| self.find_pane(*id).map(|pane| (*id, pane)))
            .map(|(id, pane)| {
                json!({
                    "pane_id": id,
                    "title": pane.vt.title().map(|title| one_line(title, 100)),
                    "cwd": pane.vt.cwd().map(|cwd| one_line(cwd, 300)),
                    "agent": pane.agent().map(|agent| agent.id.as_str()),
                    "agent_status": crate::agent_status_label(pane.agent_status()),
                    "is_you": id == requester,
                    "opened_by_you": id != requester && self.mcp.policy.is_own(requester, id),
                })
            })
            .collect();
        json!({"panes": panes})
    }

    fn mcp_read(&mut self, requester: u64, client: &str, target: u64, call: &ToolCall) -> Value {
        let ToolCall::Read { lines, last_block, max_chars, .. } = call else {
            return failure("invalid", tr("mcp.err.unknown_call").to_string());
        };
        let Some(pane) = self.find_pane(target) else {
            return failure("pane_not_found", tr_args("mcp.err.pane_not_found", &[("pane", &target.to_string())]));
        };
        let mut extra = json!({});
        let raw = if *last_block {
            match pane.vt.blocks().last().copied() {
                Some(block) => {
                    extra = json!({"exit_code": block.exit_code, "in_progress": block.in_progress});
                    pane.vt.block_text(block.start_line).unwrap_or_default()
                }
                None => String::new(),
            }
        } else {
            pane.vt.recent_text(Some(lines.saturating_add(pane.rows as usize)))
        };
        let cleaned = sanitize(&raw);
        let trimmed = cleaned.trim_end();
        let wanted = if *last_block { trimmed } else { last_lines(trimmed, *lines) };
        let (text, truncated) = tail_chars(wanted, *max_chars);
        let mut result = json!({"pane_id": target, "text": text, "truncated": truncated});
        if let (Some(result), Some(extra)) = (result.as_object_mut(), extra.as_object()) {
            result.extend(extra.clone());
        }
        if !self.mcp.policy.is_own(requester, target) {
            self.record_mcp_activity(requester, "mcp_read", client, &format!("pane {target}"));
            let title = tr_args("mcp.toast.read_title", &[("client", &self.mcp_agent_label(client)), ("pane", &target.to_string())]);
            self.push_toast(ToastKind::Warning, &title, None, None);
        }
        success(result)
    }

    fn mcp_run(&mut self, requester: u64, client: &str, command: &str, cwd: Option<&str>, title: Option<&str>) -> Value {
        let default_cwd = self
            .find_pane(requester)
            .and_then(|pane| pane.vt.cwd())
            .map(PathBuf::from)
            .filter(|path| path.is_dir())
            .or_else(|| self.spawn_cwd());
        let request = crate::cli::LaunchRequest {
            shell_command: Some(command.to_string()),
            cwd: cwd.filter(|path| PathBuf::from(path).is_dir()).map(OsString::from),
            hold: true,
            ..crate::cli::LaunchRequest::default()
        };
        let env_shell = monkeyshell_platform::shell::env_shell();
        let plan = match PaneLaunch::from_request(&request, &self.config, default_cwd, env_shell.as_deref()) {
            Ok(plan) => plan,
            Err(message) => return failure("run_failed", tr_args("mcp.err.run_failed", &[("error", &message)])),
        };
        let heading = title.map(|t| one_line(t, 100)).filter(|t| !t.is_empty()).unwrap_or_else(|| one_line(command, 24));
        let previous_tab = self.active_tab;
        let index = match self.new_tab_with(&plan.launch, Some(&heading)) {
            Ok(index) => index,
            Err(err) => return failure("run_failed", tr_args("mcp.err.run_failed", &[("error", &sanitize(&err.to_string()))])),
        };
        if previous_tab < index {
            self.active_tab = previous_tab;
            self.layout_dirty = true;
            self.relayout_active_tab_to_window();
        }
        let pane_id = self.tabs[index].focused.raw();
        self.mcp.policy.record_spawn(requester, pane_id);
        self.record_mcp_activity(requester, "mcp_run", client, &one_line(command, ACTIVITY_DETAIL_CHARS));
        let toast_title = tr_args("mcp.toast.run_title", &[("client", &self.mcp_agent_label(client))]);
        self.push_toast(ToastKind::Warning, &toast_title, Some(&one_line(command, 120)), None);
        success(json!({"pane_id": pane_id, "tab_id": index}))
    }

    pub(crate) fn record_mcp_activity(&mut self, pane_id: u64, kind: &str, client: &str, detail: &str) {
        let timestamp_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        self.activity_log.push_back(crate::ActivityLogEntry {
            timestamp_ms,
            pane_id,
            byte_count: 0,
            kind: kind.to_string(),
            client: one_line(client, 64),
            detail: one_line(detail, ACTIVITY_DETAIL_CHARS),
        });
        while self.activity_log.len() > crate::ACTIVITY_LOG_LIMIT {
            self.activity_log.pop_front();
        }
    }

    pub(crate) fn update_mcp_prompt_panel(&mut self) -> Option<egui::FullOutput> {
        let (title, agent, body, detail, options, allow_text, is_permission) = {
            let prompt = self.mcp.prompts.front()?;
            let label = self.mcp_agent_label(&prompt.client);
            let agent = tr_args(
                "mcp.prompt.agent_line",
                &[("client", &label), ("pane", &prompt.requester.to_string()), ("title", &self.mcp_pane_title(prompt.requester))],
            );
            match &prompt.kind {
                PromptKind::Permission(Permission::Run { command, cwd, .. }) => {
                    let mut detail = command.clone();
                    if let Some(cwd) = cwd {
                        detail = format!("{detail}\n\n(cwd: {})", one_line(cwd, 300));
                    }
                    (tr("mcp.prompt.run_title").to_string(), agent, tr("mcp.prompt.run_body").to_string(), Some(sanitize(&detail)), Vec::new(), false, true)
                }
                PromptKind::Permission(Permission::ReadPane { target, .. }) => (
                    tr("mcp.prompt.read_title").to_string(),
                    agent,
                    tr_args("mcp.prompt.read_body", &[("target", &target.to_string()), ("title", &self.mcp_pane_title(*target))]),
                    None,
                    Vec::new(),
                    false,
                    true,
                ),
                PromptKind::Permission(Permission::ListAll) => {
                    (tr("mcp.prompt.list_title").to_string(), agent, tr("mcp.prompt.list_body").to_string(), None, Vec::new(), false, true)
                }
                PromptKind::Ask { question, options, allow_text } => {
                    (tr("mcp.prompt.ask_title").to_string(), agent, question.clone(), None, options.clone(), *allow_text, false)
                }
            }
        };
        let allow_remember = self.config.mcp.allow_remember;
        let window = self.window?;
        let renderer = self.renderer.as_mut()?;
        let raw_input = renderer.egui_take_input(window);
        let ctx = renderer.egui_context();
        let mut text = std::mem::take(&mut self.mcp.text);
        let mut outcome = McpPromptOutcome::Pending;
        let full_output = ctx.run_pass(raw_input, |ctx| {
            let kind = if is_permission {
                McpPromptKind::Permission { allow_remember }
            } else {
                McpPromptKind::Choice { options: &options, allow_text }
            };
            let spec = McpPromptSpec { title: &title, agent: &agent, body: &body, detail: detail.as_deref(), kind };
            outcome = monkeyshell_ui::surfaces::mcp_prompt(ctx, &spec, &mut text);
        });
        renderer.egui_handle_platform_output(window, full_output.platform_output.clone());
        self.mcp.text = text;
        match outcome {
            McpPromptOutcome::Pending => self.mcp.dirty = true,
            McpPromptOutcome::AllowOnce => self.resolve_mcp_prompt(PromptChoice::Permission(Choice::AllowOnce)),
            McpPromptOutcome::AllowSession => self.resolve_mcp_prompt(PromptChoice::Permission(Choice::AllowSession)),
            McpPromptOutcome::Deny => self.resolve_mcp_prompt(PromptChoice::Permission(Choice::Deny)),
            McpPromptOutcome::Option(index) => self.resolve_mcp_prompt(PromptChoice::Option(index)),
            McpPromptOutcome::Text(text) => self.resolve_mcp_prompt(PromptChoice::Text(text)),
        }
        Some(full_output)
    }

    pub(crate) fn mcp_prompt_state_json(&self) -> Value {
        let Some(prompt) = self.mcp.prompts.front() else { return Value::Null };
        let (kind, detail) = match &prompt.kind {
            PromptKind::Permission(Permission::Run { command, cwd, .. }) => ("run", json!({"command": command, "cwd": cwd})),
            PromptKind::Permission(Permission::ReadPane { target, .. }) => ("read_pane", json!({"target": target})),
            PromptKind::Permission(Permission::ListAll) => ("list_all", json!({})),
            PromptKind::Ask { question, options, allow_text } => {
                ("ask", json!({"question": question, "options": options, "allow_text": allow_text}))
            }
        };
        json!({
            "kind": kind,
            "client": prompt.client,
            "requester_pane": prompt.requester,
            "queued": self.mcp.prompts.len(),
            "detail": detail,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::PaneId;
    use crate::test_support::{test_app, test_app_with, test_config};
    use std::sync::mpsc::{self, Receiver};

    fn call(app: &mut App, pane: u64, tool: &str, arguments: Value) -> Receiver<Value> {
        let (tx, rx) = mpsc::channel();
        app.handle_mcp_call(
            McpOp { pane, client: "test-agent".into(), tool: tool.into(), arguments },
            Arc::new(AtomicBool::new(false)),
            tx,
        );
        rx
    }

    fn first_pane(app: &App) -> u64 {
        app.tabs[0].focused.raw()
    }

    fn open_second_pane(app: &mut App) -> u64 {
        app.new_tab();
        let id = app.tabs.last().unwrap().focused.raw();
        app.active_tab = 0;
        id
    }

    fn feed(app: &mut App, pane: u64, text: &str) {
        app.panes.get_mut(&PaneId::new(pane)).unwrap().vt.feed(text.as_bytes());
    }

    fn code(reply: &Value) -> &str {
        reply["code"].as_str().unwrap_or("")
    }

    #[test]
    fn the_server_answers_disabled_when_the_user_turned_it_off() {
        let mut config = test_config();
        config.mcp.enabled = false;
        let mut app = test_app_with("mcp-off", config);
        let pane = first_pane(&app);
        let reply = call(&mut app, pane, "terminal_list_panes", json!({})).try_recv().unwrap();
        assert_eq!(reply["ok"], false);
        assert_eq!(code(&reply), "disabled");
        assert!(reply["error"].as_str().unwrap().contains("disabled by the user"));
    }

    #[test]
    fn an_unknown_or_closed_requesting_pane_is_rejected() {
        let mut app = test_app("mcp-nopane");
        let reply = call(&mut app, 999_999, "terminal_list_panes", json!({})).try_recv().unwrap();
        assert_eq!(code(&reply), "pane_not_found");
    }

    #[test]
    fn listing_shows_only_the_agents_own_pane_by_default() {
        let mut app = test_app("mcp-list-own");
        let first = first_pane(&app);
        let second = open_second_pane(&mut app);
        let reply = call(&mut app, first, "terminal_list_panes", json!({})).try_recv().unwrap();
        let panes = reply["result"]["panes"].as_array().unwrap();
        assert_eq!(panes.len(), 1);
        assert_eq!(panes[0]["pane_id"], first);
        assert_eq!(panes[0]["is_you"], true);
        assert!(!reply.to_string().contains(&format!("\"pane_id\":{second}")));
        assert!(app.mcp.prompts.is_empty());
    }

    #[test]
    fn listing_everything_asks_first_and_denial_reveals_nothing() {
        let mut app = test_app("mcp-list-all");
        let first = first_pane(&app);
        open_second_pane(&mut app);
        let rx = call(&mut app, first, "terminal_list_panes", json!({"all": true}));
        assert!(rx.try_recv().is_err());
        assert_eq!(app.mcp_prompt_state_json()["kind"], "list_all");
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::Deny));
        let reply = rx.try_recv().unwrap();
        assert_eq!(code(&reply), "denied");
        assert!(reply.get("result").is_none());
    }

    #[test]
    fn listing_everything_after_a_session_grant_shows_every_pane() {
        let mut app = test_app("mcp-list-all-grant");
        let first = first_pane(&app);
        let second = open_second_pane(&mut app);
        let rx = call(&mut app, first, "terminal_list_panes", json!({"all": true}));
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::AllowSession));
        let reply = rx.try_recv().unwrap();
        assert_eq!(reply["result"]["panes"].as_array().unwrap().len(), 2);
        let again = call(&mut app, first, "terminal_list_panes", json!({"all": true})).try_recv().unwrap();
        assert!(again["result"]["panes"].as_array().unwrap().iter().any(|pane| pane["pane_id"] == second));
        assert!(app.mcp.prompts.is_empty());
    }

    #[test]
    fn reading_your_own_pane_needs_no_permission_and_strips_control_sequences() {
        let mut app = test_app("mcp-read-own");
        let first = first_pane(&app);
        feed(&mut app, first, "visible \u{1b}[31mred\u{1b}[0m \u{1b}]0;evil\u{7}text\r\n");
        let reply = call(&mut app, first, "terminal_read", json!({"lines": 50})).try_recv().unwrap();
        assert_eq!(reply["ok"], true, "{reply}");
        let text = reply["result"]["text"].as_str().unwrap();
        assert!(text.contains("visible red text"), "{text}");
        assert!(!text.contains('\u{1b}') && !text.contains("evil"));
        assert!(app.mcp.prompts.is_empty());
    }

    #[test]
    fn the_last_n_lines_skip_the_blank_rows_below_the_content() {
        let mut app = test_app("mcp-read-lines");
        let first = first_pane(&app);
        feed(&mut app, first, "one\r\ntwo\r\nthree\r\n");
        let reply = call(&mut app, first, "terminal_read", json!({"lines": 2})).try_recv().unwrap();
        let text = reply["result"]["text"].as_str().unwrap();
        assert!(text.ends_with("two\nthree"), "{text:?}");
        assert!(!text.contains("one"), "{text:?}");
    }

    #[test]
    fn last_lines_handles_short_and_exact_inputs() {
        assert_eq!(last_lines("a\nb\nc", 2), "b\nc");
        assert_eq!(last_lines("a\nb", 5), "a\nb");
        assert_eq!(last_lines("a\nb\nc", 3), "a\nb\nc");
        assert_eq!(last_lines("", 3), "");
        assert_eq!(last_lines("é\nü", 1), "ü");
    }

    #[test]
    fn reads_are_capped_to_max_chars_keeping_the_most_recent_text() {
        let mut app = test_app("mcp-read-cap");
        let first = first_pane(&app);
        feed(&mut app, first, "AAAAAAAAAAAAAAAAAAAA\r\nBBBBB\r\n");
        let reply = call(&mut app, first, "terminal_read", json!({"max_chars": 5})).try_recv().unwrap();
        assert_eq!(reply["result"]["text"], "BBBBB");
        assert_eq!(reply["result"]["truncated"], true);
    }

    #[test]
    fn reading_another_pane_is_denied_by_default_and_the_text_never_leaves() {
        let mut app = test_app("mcp-read-other");
        let first = first_pane(&app);
        let second = open_second_pane(&mut app);
        feed(&mut app, second, "TOP-SECRET-TOKEN\r\n");
        let rx = call(&mut app, first, "terminal_read", json!({"pane_id": second}));
        assert!(rx.try_recv().is_err());
        assert_eq!(app.mcp_prompt_state_json()["kind"], "read_pane");
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::Deny));
        let reply = rx.try_recv().unwrap();
        assert_eq!(code(&reply), "denied");
        assert!(!reply.to_string().contains("TOP-SECRET"));
        assert_eq!(app.activity_log.back().unwrap().kind, "mcp_read_denied");
    }

    #[test]
    fn allow_once_reads_one_time_and_the_next_read_asks_again() {
        let mut app = test_app("mcp-read-once");
        let first = first_pane(&app);
        let second = open_second_pane(&mut app);
        feed(&mut app, second, "payload-one\r\n");
        let rx = call(&mut app, first, "terminal_read", json!({"pane_id": second}));
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::AllowOnce));
        assert!(rx.try_recv().unwrap()["result"]["text"].as_str().unwrap().contains("payload-one"));
        let rx = call(&mut app, first, "terminal_read", json!({"pane_id": second}));
        assert!(rx.try_recv().is_err());
        assert_eq!(app.mcp.prompts.len(), 1);
    }

    #[test]
    fn a_session_grant_lasts_until_the_requesting_pane_closes() {
        let mut app = test_app("mcp-read-session");
        let first = first_pane(&app);
        let second = open_second_pane(&mut app);
        feed(&mut app, second, "payload\r\n");
        let rx = call(&mut app, first, "terminal_read", json!({"pane_id": second}));
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::AllowSession));
        assert_eq!(rx.try_recv().unwrap()["ok"], true);
        let direct = call(&mut app, first, "terminal_read", json!({"pane_id": second})).try_recv().unwrap();
        assert_eq!(direct["ok"], true);
        assert!(app.mcp.prompts.is_empty());
        assert!(app.mcp.policy.grant_count() > 0);
        app.panes.remove(&PaneId::new(first));
        app.tick_mcp(Instant::now());
        assert_eq!(app.mcp.policy.grant_count(), 0);
    }

    #[test]
    fn a_session_grant_is_not_stored_when_remembering_is_disabled() {
        let mut config = test_config();
        config.mcp.allow_remember = false;
        let mut app = test_app_with("mcp-no-remember", config);
        let first = first_pane(&app);
        let second = open_second_pane(&mut app);
        let rx = call(&mut app, first, "terminal_read", json!({"pane_id": second}));
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::AllowSession));
        assert_eq!(rx.try_recv().unwrap()["ok"], true);
        assert_eq!(app.mcp.policy.grant_count(), 0);
        let rx = call(&mut app, first, "terminal_read", json!({"pane_id": second}));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn reading_a_missing_pane_is_a_clear_error_without_a_dialog() {
        let mut app = test_app("mcp-read-missing");
        let first = first_pane(&app);
        let reply = call(&mut app, first, "terminal_read", json!({"pane_id": 424242})).try_recv().unwrap();
        assert_eq!(code(&reply), "pane_not_found");
        assert!(app.mcp.prompts.is_empty());
    }

    #[test]
    fn invalid_arguments_are_rejected_by_the_app_too() {
        let mut app = test_app("mcp-invalid");
        let first = first_pane(&app);
        let reply = call(&mut app, first, "terminal_read", json!({"lines": 99999999})).try_recv().unwrap();
        assert_eq!(code(&reply), "invalid");
        let reply = call(&mut app, first, "terminal_nuke", json!({})).try_recv().unwrap();
        assert_eq!(code(&reply), "unknown_tool");
        let reply = call(&mut app, first, "terminal_run", json!({"command": "x".repeat(5000)})).try_recv().unwrap();
        assert_eq!(code(&reply), "invalid");
        assert!(app.mcp.prompts.is_empty());
        assert_eq!(app.tabs.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn running_a_command_shows_the_full_command_and_nothing_runs_until_allowed() {
        let mut app = test_app("mcp-run-deny");
        let first = first_pane(&app);
        let rx = call(&mut app, first, "terminal_run", json!({"command": "echo hello-from-agent > /tmp/ms-mcp-should-not-exist-1"}));
        assert!(rx.try_recv().is_err());
        let state = app.mcp_prompt_state_json();
        assert_eq!(state["kind"], "run");
        assert_eq!(state["detail"]["command"], "echo hello-from-agent > /tmp/ms-mcp-should-not-exist-1");
        assert_eq!(state["client"], "test-agent");
        assert_eq!(app.tabs.len(), 1);
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::Deny));
        let reply = rx.try_recv().unwrap();
        assert_eq!(code(&reply), "denied");
        assert_eq!(app.tabs.len(), 1);
        assert!(!std::path::Path::new("/tmp/ms-mcp-should-not-exist-1").exists());
    }

    #[cfg(unix)]
    #[test]
    fn allowing_a_run_opens_a_new_background_tab_and_the_agent_may_read_its_output() {
        let mut app = test_app("mcp-run-allow");
        let first = first_pane(&app);
        let rx = call(&mut app, first, "terminal_run", json!({"command": "echo agent-ran-$((20+22))", "title": "agent job"}));
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::AllowOnce));
        let reply = rx.try_recv().unwrap();
        assert_eq!(reply["ok"], true, "{reply}");
        let new_pane = reply["result"]["pane_id"].as_u64().unwrap();
        assert_ne!(new_pane, first);
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.active_tab, 0);
        assert_eq!(app.tabs[1].name, "agent job");
        assert_eq!(app.tabs[0].panes.len(), 1);
        assert!(crate::test_support::read_until_contains(&mut app, PaneId::new(new_pane), "agent-ran-42"));
        let read = call(&mut app, first, "terminal_read", json!({"pane_id": new_pane})).try_recv().unwrap();
        assert_eq!(read["ok"], true);
        assert!(read["result"]["text"].as_str().unwrap().contains("agent-ran-42"));
        let list = call(&mut app, first, "terminal_list_panes", json!({})).try_recv().unwrap();
        let panes = list["result"]["panes"].as_array().unwrap();
        assert!(panes.iter().any(|pane| pane["pane_id"] == new_pane && pane["opened_by_you"] == true));
        assert_eq!(app.activity_log.iter().filter(|entry| entry.kind == "mcp_run").count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_pane_opened_by_one_agent_is_not_readable_by_another_without_asking() {
        let mut app = test_app("mcp-run-isolation");
        let first = first_pane(&app);
        let other = open_second_pane(&mut app);
        let rx = call(&mut app, first, "terminal_run", json!({"command": "echo mine"}));
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::AllowOnce));
        let spawned = rx.try_recv().unwrap()["result"]["pane_id"].as_u64().unwrap();
        let rx = call(&mut app, other, "terminal_read", json!({"pane_id": spawned}));
        assert!(rx.try_recv().is_err());
        assert_eq!(app.mcp.prompts.len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_run_session_grant_skips_the_dialog_for_the_next_run_but_not_for_other_panes() {
        let mut app = test_app("mcp-run-session");
        let first = first_pane(&app);
        let other = open_second_pane(&mut app);
        let rx = call(&mut app, first, "terminal_run", json!({"command": "true"}));
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::AllowSession));
        assert_eq!(rx.try_recv().unwrap()["ok"], true);
        let direct = call(&mut app, first, "terminal_run", json!({"command": "true"})).try_recv().unwrap();
        assert_eq!(direct["ok"], true);
        let rx = call(&mut app, other, "terminal_run", json!({"command": "true"}));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_dialog_that_nobody_answers_times_out_with_a_clear_error() {
        let mut app = test_app("mcp-timeout");
        let first = first_pane(&app);
        let rx = call(&mut app, first, "terminal_run", json!({"command": "true"}));
        app.tick_mcp(Instant::now());
        assert!(rx.try_recv().is_err());
        app.tick_mcp(Instant::now() + PERMISSION_TIMEOUT + Duration::from_secs(1));
        let reply = rx.try_recv().unwrap();
        assert_eq!(code(&reply), "timeout");
        assert!(app.mcp.prompts.is_empty());
    }

    #[test]
    fn a_cancelled_request_or_a_closed_requesting_pane_drops_its_dialog() {
        let mut app = test_app("mcp-cancel");
        let first = first_pane(&app);
        let second = open_second_pane(&mut app);
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        app.handle_mcp_call(
            McpOp { pane: first, client: String::new(), tool: "terminal_ask_user".into(), arguments: json!({"question": "ok?"}) },
            cancel.clone(),
            tx,
        );
        assert_eq!(app.mcp.prompts.len(), 1);
        cancel.store(true, Ordering::SeqCst);
        app.tick_mcp(Instant::now());
        assert_eq!(code(&rx.try_recv().unwrap()), "cancelled");
        assert!(app.mcp.prompts.is_empty());

        let rx = call(&mut app, second, "terminal_ask_user", json!({"question": "still there?"}));
        app.panes.remove(&PaneId::new(second));
        app.tick_mcp(Instant::now());
        assert_eq!(code(&rx.try_recv().unwrap()), "pane_not_found");
    }

    #[test]
    fn asking_the_user_returns_the_chosen_option_or_the_typed_text() {
        let mut app = test_app("mcp-ask");
        let first = first_pane(&app);
        let rx = call(&mut app, first, "terminal_ask_user", json!({"question": "Which?", "options": ["red", "blue"]}));
        assert_eq!(app.mcp_prompt_state_json()["kind"], "ask");
        app.resolve_mcp_prompt(PromptChoice::Option(1));
        let reply = rx.try_recv().unwrap();
        assert_eq!(reply["result"]["answer"], "blue");
        assert_eq!(reply["result"]["kind"], "option");

        let rx = call(&mut app, first, "terminal_ask_user", json!({"question": "Name?"}));
        app.resolve_mcp_prompt(PromptChoice::Text("  \u{1b}[31mAda\u{1b}[0m ".into()));
        assert_eq!(rx.try_recv().unwrap()["result"]["answer"], "Ada");
    }

    #[test]
    fn dismissing_a_question_with_esc_or_an_out_of_range_option_cancels_it() {
        let mut app = test_app("mcp-ask-esc");
        let first = first_pane(&app);
        let rx = call(&mut app, first, "terminal_ask_user", json!({"question": "Which?", "options": ["a"]}));
        app.resolve_mcp_prompt(PromptChoice::Permission(Choice::Deny));
        assert_eq!(code(&rx.try_recv().unwrap()), "cancelled");
        let rx = call(&mut app, first, "terminal_ask_user", json!({"question": "Which?", "options": ["a"]}));
        app.resolve_mcp_prompt(PromptChoice::Option(9));
        assert_eq!(code(&rx.try_recv().unwrap()), "cancelled");
    }

    #[test]
    fn a_permission_dialog_answered_with_a_question_answer_is_treated_as_deny() {
        let mut app = test_app("mcp-confused");
        let first = first_pane(&app);
        let rx = call(&mut app, first, "terminal_run", json!({"command": "true"}));
        app.resolve_mcp_prompt(PromptChoice::Option(0));
        assert_eq!(code(&rx.try_recv().unwrap()), "denied");
        assert_eq!(app.tabs.len(), 1);
    }

    #[test]
    fn too_many_waiting_dialogs_get_a_busy_error() {
        let mut app = test_app("mcp-busy");
        let first = first_pane(&app);
        let mut receivers = Vec::new();
        for _ in 0..MAX_PENDING_PROMPTS {
            receivers.push(call(&mut app, first, "terminal_ask_user", json!({"question": "q"})));
        }
        let overflow = call(&mut app, first, "terminal_ask_user", json!({"question": "q"})).try_recv().unwrap();
        assert_eq!(code(&overflow), "busy");
        assert_eq!(app.mcp.prompts.len(), MAX_PENDING_PROMPTS);
    }

    #[test]
    fn notices_are_shown_sanitized_and_rate_limited() {
        let mut app = test_app("mcp-notify");
        let first = first_pane(&app);
        let reply = call(&mut app, first, "terminal_notify", json!({"message": "build \u{1b}[31mdone\u{1b}[0m", "title": "CI"})).try_recv().unwrap();
        assert_eq!(reply["ok"], true);
        assert_eq!(app.activity_log.back().unwrap().kind, "mcp_notify");
        assert_eq!(app.activity_log.back().unwrap().detail, "build done");
        let second = call(&mut app, first, "terminal_notify", json!({"message": "again"})).try_recv().unwrap();
        assert_eq!(code(&second), "rate_limited");
    }

    #[test]
    fn while_a_dialog_is_open_the_terminal_counts_as_modal() {
        let mut app = test_app("mcp-modal");
        let first = first_pane(&app);
        assert!(!app.another_modal_is_open());
        let _rx = call(&mut app, first, "terminal_ask_user", json!({"question": "q"}));
        assert!(app.mcp_prompt_open());
        assert!(app.another_modal_is_open());
    }

    #[test]
    fn dialog_queue_is_answered_in_arrival_order() {
        let mut app = test_app("mcp-order");
        let first = first_pane(&app);
        let a = call(&mut app, first, "terminal_ask_user", json!({"question": "a", "options": ["x"]}));
        let b = call(&mut app, first, "terminal_ask_user", json!({"question": "b", "options": ["y"]}));
        app.resolve_mcp_prompt(PromptChoice::Option(0));
        assert_eq!(a.try_recv().unwrap()["result"]["answer"], "x");
        assert!(b.try_recv().is_err());
        assert_eq!(app.mcp_prompt_state_json()["detail"]["question"], "b");
    }
}
