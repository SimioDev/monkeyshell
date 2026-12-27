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
                    let answer = tail_chars(&sanitize(&text), MAX_ANSWER_CHARS).0;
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
            pane.vt.recent_text(Some(*lines))
        };
        let cleaned = sanitize(&raw);
        let (text, truncated) = tail_chars(cleaned.trim_end(), *max_chars);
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
        let env_shell = std::env::var("SHELL").ok();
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
