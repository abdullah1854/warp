#![allow(dead_code)]

use std::collections::HashMap;

use crate::ai::agent::conversation::{AIConversationId, ConversationStatus};
use uuid::Uuid;
use warpui::{Entity, EntityId, ModelContext, SingletonEntity};

/// Unique identifier for an agent swarm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SwarmId(pub Uuid);

/// Role assigned to an agent in a swarm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwarmAgentRole {
    Planner,
    Builder,
    Reviewer,
    Tester,
    Custom(String),
}

impl SwarmAgentRole {
    pub fn label(&self) -> &str {
        match self {
            SwarmAgentRole::Planner => "Planner",
            SwarmAgentRole::Builder => "Builder",
            SwarmAgentRole::Reviewer => "Reviewer",
            SwarmAgentRole::Tester => "Tester",
            SwarmAgentRole::Custom(label) => label.as_str(),
        }
    }
}

/// State of an individual agent within a swarm.
#[derive(Debug, Clone)]
pub struct SwarmAgent {
    /// The terminal view ID where this agent is running.
    pub terminal_view_id: EntityId,
    /// The conversation this swarm agent launched.
    pub conversation_id: AIConversationId,
    /// Human-readable name shown in the UI.
    pub name: String,
    /// Role of this agent.
    pub role: SwarmAgentRole,
    /// Current status of the agent.
    pub status: SwarmAgentStatus,
    /// Number of messages/actions this agent has produced.
    pub message_count: usize,
}

impl SwarmAgent {
    pub fn new(
        terminal_view_id: EntityId,
        conversation_id: AIConversationId,
        name: impl Into<String>,
        role: SwarmAgentRole,
        status: SwarmAgentStatus,
    ) -> Self {
        Self {
            terminal_view_id,
            conversation_id,
            name: name.into(),
            role,
            status,
            message_count: 0,
        }
    }
}

/// Status of a swarm agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwarmAgentStatus {
    Idle,
    Thinking,
    BlockedOnUser,
    Error,
    Cancelled,
    Completed,
}

impl SwarmAgentStatus {
    pub fn label(self) -> &'static str {
        match self {
            SwarmAgentStatus::Idle => "idle",
            SwarmAgentStatus::Thinking => "thinking",
            SwarmAgentStatus::BlockedOnUser => "blocked",
            SwarmAgentStatus::Error => "error",
            SwarmAgentStatus::Cancelled => "stopped",
            SwarmAgentStatus::Completed => "done",
        }
    }

    pub fn indicator(self) -> &'static str {
        match self {
            SwarmAgentStatus::Idle => "○",
            SwarmAgentStatus::Thinking => "●",
            SwarmAgentStatus::BlockedOnUser => "◆",
            SwarmAgentStatus::Error => "!",
            SwarmAgentStatus::Cancelled => "x",
            SwarmAgentStatus::Completed => "✓",
        }
    }

    pub fn from_conversation_status(status: &ConversationStatus) -> Self {
        match status {
            ConversationStatus::InProgress => SwarmAgentStatus::Thinking,
            ConversationStatus::Success => SwarmAgentStatus::Completed,
            ConversationStatus::Error => SwarmAgentStatus::Error,
            ConversationStatus::Cancelled => SwarmAgentStatus::Cancelled,
            ConversationStatus::Blocked { .. } => SwarmAgentStatus::BlockedOnUser,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwarmLifecycleStatus {
    Waiting,
    Running,
    Paused,
    Blocked,
    NeedsAttention,
    Complete,
}

impl SwarmLifecycleStatus {
    pub fn label(self) -> &'static str {
        match self {
            SwarmLifecycleStatus::Waiting => "Waiting",
            SwarmLifecycleStatus::Running => "Running",
            SwarmLifecycleStatus::Paused => "Paused",
            SwarmLifecycleStatus::Blocked => "Blocked",
            SwarmLifecycleStatus::NeedsAttention => "Needs attention",
            SwarmLifecycleStatus::Complete => "Complete",
        }
    }
}

/// An active swarm session.
#[derive(Debug, Clone)]
pub struct AgentSwarm {
    pub id: SwarmId,
    pub task_description: String,
    pub agents: Vec<SwarmAgent>,
    pub is_paused: bool,
}

impl AgentSwarm {
    pub fn lifecycle_status(&self) -> SwarmLifecycleStatus {
        if self.is_paused {
            return SwarmLifecycleStatus::Paused;
        }
        if self.agents.is_empty() {
            return SwarmLifecycleStatus::Waiting;
        }
        if self
            .agents
            .iter()
            .any(|agent| agent.status == SwarmAgentStatus::Error)
        {
            return SwarmLifecycleStatus::NeedsAttention;
        }
        if self
            .agents
            .iter()
            .any(|agent| agent.status == SwarmAgentStatus::Cancelled)
        {
            return SwarmLifecycleStatus::NeedsAttention;
        }
        if self
            .agents
            .iter()
            .any(|agent| agent.status == SwarmAgentStatus::BlockedOnUser)
        {
            return SwarmLifecycleStatus::Blocked;
        }
        if self
            .agents
            .iter()
            .all(|agent| agent.status == SwarmAgentStatus::Completed)
        {
            return SwarmLifecycleStatus::Complete;
        }
        SwarmLifecycleStatus::Running
    }

    pub fn completed_agent_count(&self) -> usize {
        self.agents
            .iter()
            .filter(|agent| agent.status == SwarmAgentStatus::Completed)
            .count()
    }

    pub fn progress_label(&self) -> String {
        let total_agents = self.agents.len();
        if total_agents == 0 {
            return "No agents".to_string();
        }
        format!("{}/{} complete", self.completed_agent_count(), total_agents)
    }

    pub fn agent_status_summary(&self) -> String {
        self.agents
            .iter()
            .map(|agent| {
                format!(
                    "{} {} {}",
                    agent.status.indicator(),
                    agent.name,
                    agent.status.label()
                )
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

#[derive(Debug, Clone)]
pub struct SwarmAgentLaunchSpec {
    pub name: String,
    pub role: SwarmAgentRole,
    pub prompt: String,
}

pub fn default_swarm_agent_launch_specs(task: &str) -> Vec<SwarmAgentLaunchSpec> {
    vec![
        SwarmAgentLaunchSpec {
            name: "Planner".to_string(),
            role: SwarmAgentRole::Planner,
            prompt: swarm_agent_prompt(
                "Planner",
                task,
                "Turn the objective into an execution plan. Identify likely files, dependencies, constraints, risks, acceptance criteria, and a safe order of operations. Do not edit files unless the user explicitly redirects you.",
            ),
        },
        SwarmAgentLaunchSpec {
            name: "Builder".to_string(),
            role: SwarmAgentRole::Builder,
            prompt: swarm_agent_prompt(
                "Builder",
                task,
                "Implement the highest-confidence slice with minimal, production-quality changes. Before editing, state the files you expect to own. Keep changes focused, reversible, and aligned with existing patterns.",
            ),
        },
        SwarmAgentLaunchSpec {
            name: "Tester".to_string(),
            role: SwarmAgentRole::Tester,
            prompt: swarm_agent_prompt(
                "Tester",
                task,
                "Find and run the smallest meaningful validation for the objective. Add or adjust focused tests only when they materially improve confidence. Report exact commands, results, and gaps.",
            ),
        },
        SwarmAgentLaunchSpec {
            name: "Reviewer".to_string(),
            role: SwarmAgentRole::Reviewer,
            prompt: swarm_agent_prompt(
                "Reviewer",
                task,
                "Review the plan and implementation for correctness, regressions, UX gaps, security issues, maintainability, and missing validation. Give prioritized, actionable findings only.",
            ),
        },
    ]
}

fn swarm_agent_prompt(role_name: &str, task: &str, role_focus: &str) -> String {
    format!(
        "You are the {role_name} agent in a Warp Agent Swarm.

Shared objective:
{task}

Swarm operating protocol:
- Stay strictly within your role and avoid duplicating the other agents.
- Only the Builder owns production-code edits by default. The Tester may edit focused tests only when useful. Planner and Reviewer must not edit files.
- Start with a concise status update using: Phase, Ownership, Plan, Risks, Next.
- Announce any files you intend to edit before editing them.
- If another agent should own something, call that out instead of doing overlapping work.
- Keep the slice small: no broad cleanup, no deploys, no pushes, and no unrelated formatting churn.
- Use evidence before conclusions: cite files, commands, logs, screenshots, or test output for claims.
- If blocked, state exactly what you need from the user or another agent.
- Finish with SWARM REPORT: outcome, files touched, validation, remaining risks.

Role focus:
{role_focus}"
    )
}

/// Global singleton that tracks all active agent swarms.
pub struct SwarmCoordinator {
    swarms: HashMap<SwarmId, AgentSwarm>,
    swarm_order: Vec<SwarmId>,
    current_swarm_id: Option<SwarmId>,
}

impl SwarmCoordinator {
    pub fn new() -> Self {
        Self {
            swarms: HashMap::new(),
            swarm_order: Vec::new(),
            current_swarm_id: None,
        }
    }

    /// Start a new swarm with the given task and agents.
    pub fn start_swarm(
        &mut self,
        task_description: String,
        agents: Vec<SwarmAgent>,
        ctx: &mut ModelContext<Self>,
    ) -> SwarmId {
        let id = SwarmId(Uuid::new_v4());
        let swarm = AgentSwarm {
            id,
            task_description,
            agents,
            is_paused: false,
        };
        self.swarms.insert(id, swarm.clone());
        self.swarm_order.push(id);
        self.current_swarm_id = Some(id);
        ctx.emit(SwarmCoordinatorEvent::SwarmStarted { swarm });
        id
    }

    /// Pause all agents in a swarm.
    pub fn pause_swarm(&mut self, id: SwarmId, ctx: &mut ModelContext<Self>) -> bool {
        if let Some(swarm) = self.swarms.get_mut(&id) {
            if swarm.is_paused {
                return false;
            }
            swarm.is_paused = true;
            ctx.emit(SwarmCoordinatorEvent::SwarmPaused { id });
            true
        } else {
            false
        }
    }

    /// Resume all agents in a swarm.
    pub fn resume_swarm(&mut self, id: SwarmId, ctx: &mut ModelContext<Self>) -> bool {
        if let Some(swarm) = self.swarms.get_mut(&id) {
            if !swarm.is_paused {
                return false;
            }
            swarm.is_paused = false;
            ctx.emit(SwarmCoordinatorEvent::SwarmResumed { id });
            true
        } else {
            false
        }
    }

    /// End a swarm and remove it from tracking.
    pub fn end_swarm(&mut self, id: SwarmId, ctx: &mut ModelContext<Self>) -> bool {
        if self.swarms.remove(&id).is_some() {
            self.swarm_order.retain(|swarm_id| *swarm_id != id);
            if self.current_swarm_id == Some(id) {
                self.current_swarm_id = self.swarm_order.last().copied();
            }
            ctx.emit(SwarmCoordinatorEvent::SwarmEnded { id });
            true
        } else {
            false
        }
    }

    /// Update the status of a specific agent in a swarm.
    pub fn update_agent_status(
        &mut self,
        swarm_id: SwarmId,
        conversation_id: AIConversationId,
        status: SwarmAgentStatus,
        ctx: &mut ModelContext<Self>,
    ) -> bool {
        if let Some(swarm) = self.swarms.get_mut(&swarm_id) {
            if let Some(agent) = swarm
                .agents
                .iter_mut()
                .find(|a| a.conversation_id == conversation_id)
            {
                if agent.status == status {
                    return false;
                }
                agent.status = status;
                ctx.emit(SwarmCoordinatorEvent::AgentStatusChanged {
                    swarm_id,
                    terminal_view_id: agent.terminal_view_id,
                    conversation_id,
                    status,
                });
                return true;
            }
        }
        false
    }

    /// Update the agent that owns the given conversation, regardless of which
    /// swarm is currently selected in the conductor.
    pub fn update_agent_status_for_conversation(
        &mut self,
        conversation_id: AIConversationId,
        status: SwarmAgentStatus,
        ctx: &mut ModelContext<Self>,
    ) -> bool {
        let Some(swarm_id) = self.swarm_order.iter().rev().copied().find(|swarm_id| {
            self.swarms.get(swarm_id).is_some_and(|swarm| {
                swarm
                    .agents
                    .iter()
                    .any(|agent| agent.conversation_id == conversation_id)
            })
        }) else {
            return false;
        };

        self.update_agent_status(swarm_id, conversation_id, status, ctx)
    }

    /// Get a reference to an active swarm.
    pub fn swarm(&self, id: SwarmId) -> Option<&AgentSwarm> {
        self.swarms.get(&id)
    }

    /// Get the current swarm. Today this is the most recently started swarm.
    pub fn current_swarm(&self) -> Option<&AgentSwarm> {
        self.current_swarm_id.and_then(|id| self.swarms.get(&id))
    }

    /// Get the current swarm ID.
    pub fn current_swarm_id(&self) -> Option<SwarmId> {
        self.current_swarm_id
    }

    /// Pause the current swarm.
    pub fn pause_current_swarm(&mut self, ctx: &mut ModelContext<Self>) -> bool {
        self.current_swarm_id
            .map(|id| self.pause_swarm(id, ctx))
            .unwrap_or(false)
    }

    /// Resume the current swarm.
    pub fn resume_current_swarm(&mut self, ctx: &mut ModelContext<Self>) -> bool {
        self.current_swarm_id
            .map(|id| self.resume_swarm(id, ctx))
            .unwrap_or(false)
    }

    /// End the current swarm.
    pub fn end_current_swarm(&mut self, ctx: &mut ModelContext<Self>) -> bool {
        self.current_swarm_id
            .map(|id| self.end_swarm(id, ctx))
            .unwrap_or(false)
    }

    /// Returns true if there are any active swarms.
    pub fn has_active_swarms(&self) -> bool {
        !self.swarms.is_empty()
    }

    /// Returns all active swarms.
    pub fn active_swarms(&self) -> Vec<&AgentSwarm> {
        self.swarm_order
            .iter()
            .filter_map(|id| self.swarms.get(id))
            .collect()
    }
}

impl Entity for SwarmCoordinator {
    type Event = SwarmCoordinatorEvent;
}

impl SingletonEntity for SwarmCoordinator {}

/// Events emitted by the SwarmCoordinator.
#[derive(Debug, Clone)]
pub enum SwarmCoordinatorEvent {
    SwarmStarted {
        swarm: AgentSwarm,
    },
    SwarmPaused {
        id: SwarmId,
    },
    SwarmResumed {
        id: SwarmId,
    },
    SwarmEnded {
        id: SwarmId,
    },
    AgentStatusChanged {
        swarm_id: SwarmId,
        terminal_view_id: EntityId,
        conversation_id: AIConversationId,
        status: SwarmAgentStatus,
    },
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
