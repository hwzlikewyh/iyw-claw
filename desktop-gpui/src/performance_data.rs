use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Stats {
    pub cpu_usage: f64,
    pub private_memory_used_bytes: Option<u64>,
    pub system_memory: Option<Memory>,
    pub processes: Vec<Process>,
    #[serde(default)]
    pub agent_sessions: Vec<Session>,
    #[serde(default)]
    pub embedded_runtimes: Vec<Embedded>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Memory {
    pub available_bytes: u64,
    pub total_bytes: Option<u64>,
    pub pressure: Option<String>,
    pub shrinking_reserve_bytes: Option<u64>,
    pub emergency_reserve_bytes: Option<u64>,
    pub idle_agent_budget_bytes: Option<u64>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Process {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub display_name: String,
    pub agent_type: Option<String>,
    pub is_main_process: bool,
    pub cpu_usage: f64,
    pub memory_bytes: u64,
    pub private_memory_bytes: Option<u64>,
    pub group_id: Option<String>,
    pub group_display_name: Option<String>,
    pub process_role: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Session {
    pub connection_id: String,
    pub last_activity_at: Option<String>,
    pub buffers: Option<SessionBuffers>,
    pub conversation_title: Option<String>,
    pub agent_type: String,
    pub status: String,
    pub launcher_pid: Option<u32>,
    pub private_memory_bytes: Option<u64>,
    pub memory_bytes: u64,
    pub recoverable: bool,
    pub protection_reason: Option<String>,
    pub can_end: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SessionBuffers {
    pub message_bytes: u64,
    pub tool_bytes: u64,
    pub input_bytes: u64,
    pub config_bytes: u64,
    pub replay_bytes: u64,
    pub replay_events: usize,
    pub tool_calls: usize,
    pub queued_inputs: usize,
    pub context_used: Option<u64>,
    pub context_limit: Option<u64>,
}

impl SessionBuffers {
    pub fn total(&self) -> u64 {
        self.message_bytes + self.tool_bytes + self.input_bytes + self.config_bytes + self.replay_bytes
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Embedded {
    agent_type: String,
    pub session_count: u32,
    pub main_process_id: u32,
}
#[derive(Default)]
pub(super) struct Group {
    pub id: String,
    pub name: String,
    pub root: u32,
    pub cpu: f64,
    pub memory: u64,
    pub private: Option<u64>,
    pub processes: Vec<usize>,
    pub sessions: Vec<usize>,
    pub embedded: Option<usize>,
    agent: bool,
}
impl Group {
    fn rank(&self) -> u8 {
        if self.id == "main" || self.id == "desktop" {
            0
        } else if self.id.starts_with("webview2-") {
            1
        } else if self.id.starts_with("managed-browser-") {
            2
        } else if self.agent {
            3
        } else {
            4
        }
    }
}
impl Stats {
    pub fn groups(&self) -> Vec<Group> {
        let mut groups = HashMap::new();
        for (i, p) in self.processes.iter().enumerate() {
            let fallback = if p.is_main_process {
                "main".into()
            } else if p.agent_type.is_some() {
                format!("legacy-agent-{}", p.pid)
            } else {
                "other".into()
            };
            let id = p.group_id.clone().unwrap_or(fallback);
            let g = groups.entry(id.clone()).or_insert_with(|| Group {
                id,
                root: p.pid,
                private: Some(0),
                name: p
                    .agent_type
                    .as_deref()
                    .map(agent_name)
                    .map(str::to_owned)
                    .or_else(|| p.group_display_name.clone())
                    .unwrap_or_else(|| {
                        if p.is_main_process {
                            "iyw-claw"
                        } else {
                            "其他附属进程"
                        }
                        .into()
                    }),
                ..Group::default()
            });
            g.agent |= p.agent_type.is_some();
            g.cpu += p.cpu_usage;
            g.memory += p.memory_bytes;
            g.processes.push(i);
            g.private = g
                .private
                .zip(p.private_memory_bytes)
                .map(|(sum, n)| sum + n);
            if matches!(
                p.process_role.as_deref(),
                Some("main" | "launcher" | "controller")
            ) {
                g.root = p.pid;
            }
        }
        if let Some(group) = groups.get_mut("main") {
            group.name = if group.root == std::process::id() {
                "原助理主进程"
            } else {
                "后台服务"
            }.into();
        }
        self.add_sessions(&mut groups);
        let mut groups: Vec<_> = groups.into_values().collect();
        groups.sort_by_key(|g| {
            (
                g.rank(),
                std::cmp::Reverse(g.private.unwrap_or(g.memory)),
                g.root,
            )
        });
        groups
    }
    fn add_sessions(&self, groups: &mut HashMap<String, Group>) {
        for (i, e) in self.embedded_runtimes.iter().enumerate() {
            let id = format!("embedded-{}", e.agent_type);
            groups.insert(
                id.clone(),
                Group {
                    id,
                    name: agent_name(&e.agent_type).into(),
                    root: e.main_process_id,
                    agent: true,
                    embedded: Some(i),
                    ..Default::default()
                },
            );
        }
        for (i, s) in self.agent_sessions.iter().enumerate() {
            let id = format!("connection-{}", s.connection_id);
            if let Some(g) = groups.get_mut(&id) {
                g.sessions.push(i);
                continue;
            }
            if s.launcher_pid.is_none() {
                if let Some(g) = groups.get_mut(&format!("embedded-{}", s.agent_type)) {
                    g.sessions.push(i);
                    continue;
                }
                // 较早的服务可能只返回会话，没有运行时与宿主 PID 的关联。
                let id = format!("unmeasured-{}", s.agent_type);
                groups.entry(id.clone()).or_insert_with(|| Group {
                    id,
                    name: agent_name(&s.agent_type).into(),
                    agent: true,
                    ..Default::default()
                }).sessions.push(i);
                continue;
            }
            groups.insert(
                id.clone(),
                Group {
                    id,
                    name: agent_name(&s.agent_type).into(),
                    root: s.launcher_pid.unwrap_or_default(),
                    private: s.private_memory_bytes,
                    memory: s.memory_bytes,
                    agent: true,
                    sessions: vec![i],
                    ..Default::default()
                },
            );
        }
    }
}
fn agent_name(key: &str) -> &str {
    crate::session_manager::builtin_name(key).unwrap_or("其他智能体")
}
pub(super) fn bytes(amount: Option<u64>) -> String {
    const K: u64 = 1024;
    const M: u64 = K * K;
    const G: u64 = M * K;
    match amount {
        None => "不可用".into(),
        Some(0) => "0 B".into(),
        Some(n) if n < K => format!("{n} B"),
        Some(n) if n < M => format!("{:.1} KiB", n as f64 / K as f64),
        Some(n) if n < G => format!("{:.1} MiB", n as f64 / M as f64),
        Some(n) => format!("{:.2} GiB", n as f64 / G as f64),
    }
}
