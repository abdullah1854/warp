use std::collections::HashMap;
use std::sync::Arc;

use warp_core::features::FeatureFlag;
use warpui::{AppContext, ModelContext, SingletonEntity};

use crate::{
    ai::{
        agent::{
            conversation::AIConversationId, AIAgentContext, AIAgentInput, CancellationReason,
            CloneRepositoryURL, EntrypointType, RequestMetadata, UserQueryMode,
        },
        blocklist::agent_view::AgentViewEntryOrigin,
    },
    search::slash_command_menu::static_commands::commands,
    terminal::{input::slash_commands::SlashCommandTrigger, model::block::BlockState},
    BlocklistAIHistoryModel,
};

use super::{
    input_context_for_request, parse_context_attachments, BlocklistAIController,
    BlocklistAIControllerEvent, RequestInput,
};

pub enum SlashCommandRequest {
    CreateNewProject {
        query: String,
    },
    CloneRepository {
        url: String,
    },
    InitProjectRules,
    CreateEnvironment {
        repos: Vec<String>,
        use_current_dir: bool,
    },
    Summarize {
        prompt: Option<String>,
    },
    /// Personal fork Rec #10: feeds full session (BlockList commands/outputs + context + todos) to agent
    /// for a gorgeous structured journal-style markdown summary.
    SessionSummary {
        focus: Option<String>,
    },
    /// Personal fork: feeds the most recent failed (non-zero exit, executed, non-background)
    /// block in the current pane to the agent for root-cause diagnosis and fix proposals.
    ExplainLastError,
    FetchReviewComments {
        repo_path: String,
    },
    /// Invoke a skill.
    InvokeSkill {
        skill: ai::skills::ParsedSkill,
        user_query: Option<String>,
    },
}

impl SlashCommandRequest {
    /// Parses user input into a SlashCommandRequest for slash commands that are handled
    /// via the AI query flow (as opposed to action-based slash commands handled in input.rs).
    pub fn from_query(query: &str) -> Option<SlashCommandRequest> {
        // Check if this is an exact /init query and route it to InitProjectRules instead
        if query == "/init" {
            return Some(Self::InitProjectRules);
        }

        // Check if query starts with /compact and route to summarize conversation
        if let Some(prompt) = query.strip_prefix(commands::COMPACT.name) {
            return Some(Self::Summarize {
                prompt: prompt.strip_prefix(' ').map(String::from),
            });
        }

        // Personal fork: /summarize-session (Rec #10) — one-click session journal
        if query == commands::SESSION_SUMMARY.name {
            return Some(Self::SessionSummary { focus: None });
        }
        if let Some(focus) = query
            .strip_prefix(commands::SESSION_SUMMARY.name)
            .and_then(|rest| rest.strip_prefix(' '))
        {
            let focus = focus.trim_start();
            return Some(Self::SessionSummary {
                focus: (!focus.is_empty()).then(|| focus.to_string()),
            });
        }

        // Personal fork: /explain-last-error (no args)
        if query == commands::EXPLAIN_LAST_ERROR.name {
            return Some(Self::ExplainLastError);
        }

        None
    }

    pub(super) fn send_request(
        self,
        controller: &mut BlocklistAIController,
        is_queued_prompt: bool,
        ctx: &mut ModelContext<BlocklistAIController>,
    ) {
        let conversation_id = self.conversation_id(controller, ctx);
        // For skill invocations, include user-attached context (images, blocks, and selected
        // text) so the skill's agent sees the same attachments a non-slash-command user query
        // would. Other slash commands continue to pass `false` to preserve existing behavior.
        let is_invoke_skill = matches!(self, Self::InvokeSkill { .. });
        let context = input_context_for_request(
            is_invoke_skill,
            controller.context_model.as_ref(ctx),
            controller.active_session.as_ref(ctx),
            conversation_id,
            vec![],
            ctx,
        );
        let entrypoint = self.entrypoint();
        let is_summarize = matches!(self, Self::Summarize { .. });
        let inputs = match self {
            Self::ExplainLastError => {
                let (visible_query, additional) = build_explain_last_error_inputs(controller);
                let ctx_with_attach = input_context_for_request(
                    true,
                    controller.context_model.as_ref(ctx),
                    controller.active_session.as_ref(ctx),
                    conversation_id,
                    additional,
                    ctx,
                );
                vec![AIAgentInput::UserQuery {
                    query: visible_query,
                    context: ctx_with_attach,
                    static_query_type: None,
                    referenced_attachments: HashMap::new(),
                    user_query_mode: UserQueryMode::Normal,
                    running_command: None,
                    intended_agent: None,
                }]
            }
            Self::SessionSummary { focus } => {
                // Special path for Rec #10: build a secret-obfuscated transcript from the current
                // pane and attach it as SelectedText so the visible query stays compact.
                let transcript = build_session_transcript(controller);
                let focus_note = focus
                    .as_deref()
                    .map(|f| format!("\n\nFocus for this summary: {}", f))
                    .unwrap_or_default();
                let additional = vec![AIAgentContext::SelectedText(format!(
                    "TERMINAL SESSION TRANSCRIPT (full command history from this pane):\n{}{}",
                    transcript, focus_note
                ))];
                let ctx_with_transcript = input_context_for_request(
                    true,
                    controller.context_model.as_ref(ctx),
                    controller.active_session.as_ref(ctx),
                    conversation_id,
                    additional,
                    ctx,
                );
                let short_query = "📓 Generate a beautiful, structured personal journal-style markdown summary of my entire terminal session (commands, outputs, agent activity, todos, decisions). Use the attached session transcript + current conversation context. Follow this format precisely and make it insightful and therapeutic:\n\n# 📓 Session Summary — [date/time]\n\n## 🎯 Focus & Outcome\n...\n\n## 🛠️ Notable Commands & Results\n- ...\n\n## 🤖 AI Agent Involvement\n...\n\n## ✅ Completed & 📌 Remaining\n...\n\n## 💡 Reflections & Learnings\n...\n\n## ⏭️ Suggested Next\n...\n\nKeep ~500 words, quote real commands, use emoji sparingly for scan, end encouragingly.".to_string();
                vec![AIAgentInput::UserQuery {
                    query: short_query,
                    context: ctx_with_transcript,
                    static_query_type: None,
                    referenced_attachments: HashMap::new(),
                    user_query_mode: UserQueryMode::Normal,
                    running_command: None,
                    intended_agent: None,
                }]
            }
            request => request.input(context, controller.context_model.as_ref(ctx), ctx),
        };
        if inputs.is_empty() {
            return;
        }
        let active_conversation_id = BlocklistAIHistoryModel::as_ref(ctx)
            .active_conversation_id(controller.terminal_view_id);

        // If no existing conversation, create a new one.
        // When AgentView is enabled, enter agent view which creates the conversation
        // and ensures AI blocks render correctly in the agent view.
        let Some(conversation_id) = conversation_id.or_else(|| {
            if FeatureFlag::AgentView.is_enabled() {
                controller.context_model.update(ctx, |context_model, ctx| {
                    context_model
                        .try_enter_agent_view_for_new_conversation(
                            AgentViewEntryOrigin::SlashCommand {
                                trigger: SlashCommandTrigger::input(),
                            },
                            ctx,
                        )
                        .ok()
                })
            } else {
                Some(controller.start_new_conversation_for_request(ctx).id())
            }
        }) else {
            log::error!("Failed to get conversation ID for slash command request");
            return;
        };

        let cancellation_reason = CancellationReason::FollowUpSubmitted {
            is_for_same_conversation: active_conversation_id
                .is_some_and(|id| id == conversation_id),
        };
        if let Some(active_conversation_id) = active_conversation_id {
            controller.cancel_conversation_progress(
                active_conversation_id,
                cancellation_reason,
                ctx,
            );
        }

        let Some(conversation) =
            BlocklistAIHistoryModel::as_ref(ctx).conversation(&conversation_id)
        else {
            return;
        };

        let request_input = RequestInput::for_task(
            inputs,
            conversation.get_root_task_id().clone(),
            &controller.active_session,
            controller.get_current_response_initiator(),
            conversation_id,
            controller.terminal_view_id,
            ctx,
        );
        let model_id = request_input.model_id.clone();

        match controller.send_request_input(
            request_input,
            Some(RequestMetadata {
                is_autodetected_user_query: false,
                entrypoint,
                is_auto_resume_after_error: false,
            }),
            /*default_to_follow_up_on_success*/ true,
            /*can_attempt_resume_on_error*/ true,
            is_queued_prompt,
            ctx,
        ) {
            Ok((_, stream_id)) => {
                // Skill invocations now consume user-attached context (images, blocks, and
                // selected text) the same way regular user queries do. `send_request_input`
                // only clears that context for `AIAgentInput::UserQuery`, so we mirror its
                // reset here for `InvokeSkill` to avoid pending attachments sticking around
                // and getting re-sent on subsequent messages.
                if is_invoke_skill {
                    controller.context_model.update(ctx, |context_model, ctx| {
                        context_model.reset_context_to_default(ctx);
                    });
                }
                // SummarizeConversation is not a UserQuery, so mirror the normal user-query event
                // for input clearing. SessionSummary uses AIAgentInput::UserQuery, and
                // send_request_input already emits SentRequest for it.
                if is_summarize {
                    ctx.emit(BlocklistAIControllerEvent::SentRequest {
                        contains_user_query: true,
                        is_queued_prompt,
                        model_id,
                        stream_id,
                    });
                }
            }
            Err(e) => log::error!("Failed to send agent slash command request: {e:?}"),
        }
    }

    pub(super) fn conversation_id(
        &self,
        controller: &BlocklistAIController,
        app: &AppContext,
    ) -> Option<AIConversationId> {
        match self {
            Self::Summarize { .. }
            | Self::SessionSummary { .. }
            | Self::ExplainLastError
            | Self::CreateEnvironment { .. }
            | Self::InvokeSkill { .. }
            | Self::FetchReviewComments { .. } => controller
                .context_model
                .as_ref(app)
                .selected_conversation_id(app),
            _ => None,
        }
    }

    fn input(
        self,
        context: Arc<[AIAgentContext]>,
        context_model: &crate::ai::blocklist::BlocklistAIContextModel,
        app: &AppContext,
    ) -> Vec<AIAgentInput> {
        match self {
            SlashCommandRequest::CreateNewProject { query } => {
                vec![AIAgentInput::CreateNewProject { query, context }]
            }
            SlashCommandRequest::CloneRepository { url } => {
                vec![AIAgentInput::CloneRepository {
                    clone_repo_url: CloneRepositoryURL::new(url),
                    context,
                }]
            }
            SlashCommandRequest::InitProjectRules => vec![AIAgentInput::InitProjectRules {
                context,
                display_query: Some("/init".to_string()),
            }],
            SlashCommandRequest::CreateEnvironment {
                mut repos,
                use_current_dir,
            } => {
                let display_query = if repos.is_empty() {
                    "/create-environment".to_string()
                } else {
                    format!("/create-environment {}", repos.join(" "))
                };

                // Add "." to represent the current working directory
                if use_current_dir {
                    repos.push(String::from("."));
                }

                vec![AIAgentInput::CreateEnvironment {
                    context,
                    display_query: Some(display_query),
                    repo_paths: repos,
                }]
            }
            SlashCommandRequest::Summarize { prompt, .. } => {
                vec![AIAgentInput::SummarizeConversation { prompt, context }]
            }
            SlashCommandRequest::SessionSummary { focus } => {
                // Real rich UserQuery (with transcript fed via additional_context + short visible query)
                // is constructed in send_request for access to terminal_model. This is fallback.
                let display_query = focus
                    .as_ref()
                    .map(|f| format!("/summarize-session {}", f))
                    .unwrap_or_else(|| "/summarize-session".to_string());
                vec![AIAgentInput::UserQuery {
                    query: display_query,
                    context,
                    static_query_type: None,
                    referenced_attachments: HashMap::new(),
                    user_query_mode: UserQueryMode::Normal,
                    running_command: None,
                    intended_agent: None,
                }]
            }
            SlashCommandRequest::ExplainLastError => {
                // Real rich UserQuery (with failed-block transcript) is constructed in
                // send_request for access to terminal_model. This is the fallback.
                vec![AIAgentInput::UserQuery {
                    query: "/explain-last-error".to_string(),
                    context,
                    static_query_type: None,
                    referenced_attachments: HashMap::new(),
                    user_query_mode: UserQueryMode::Normal,
                    running_command: None,
                    intended_agent: None,
                }]
            }
            SlashCommandRequest::FetchReviewComments { repo_path } => {
                vec![AIAgentInput::FetchReviewComments { repo_path, context }]
            }
            SlashCommandRequest::InvokeSkill { skill, user_query } => {
                let user_query = if FeatureFlag::SkillArguments.is_enabled() {
                    user_query
                        .map(|query| query.trim().to_string())
                        .filter(|query| !query.is_empty())
                        .map(|query| crate::ai::agent::InvokeSkillUserQuery {
                            referenced_attachments: parse_context_attachments(
                                &query,
                                context_model,
                                app,
                            ),
                            query,
                        })
                } else {
                    None
                };
                vec![AIAgentInput::InvokeSkill {
                    skill,
                    user_query,
                    context,
                }]
            }
        }
    }

    fn entrypoint(&self) -> EntrypointType {
        match self {
            SlashCommandRequest::CloneRepository { .. } => EntrypointType::CloneRepository,
            SlashCommandRequest::InitProjectRules => EntrypointType::InitProjectRules,
            SlashCommandRequest::CreateNewProject { .. }
            | SlashCommandRequest::CreateEnvironment { .. }
            | SlashCommandRequest::Summarize { .. }
            | SlashCommandRequest::SessionSummary { .. }
            | SlashCommandRequest::ExplainLastError
            | SlashCommandRequest::FetchReviewComments { .. }
            | SlashCommandRequest::InvokeSkill { .. } => EntrypointType::UserInitiated,
        }
    }
}

const SESSION_SUMMARY_MAX_BLOCKS: usize = 40;
const SESSION_SUMMARY_MAX_OUTPUT_CHARS_PER_BLOCK: usize = 1100;

/// Builds a compact, safe transcript of the current terminal pane's executed shell commands
/// (using only public Block API). Used to feed the LLM for the session summary without
/// bloating the visible user query bubble (we pass it as SelectedText attachment instead).
fn build_session_transcript(controller: &BlocklistAIController) -> String {
    let terminal_model = controller.terminal_model.lock();
    let blocks = terminal_model.block_list().blocks();
    let completed_blocks: Vec<_> = blocks
        .iter()
        .filter(|block| {
            !block.is_background()
                && matches!(
                    block.state(),
                    BlockState::DoneWithExecution | BlockState::DoneWithNoExecution
                )
        })
        .collect();
    let skipped_count = completed_blocks
        .len()
        .saturating_sub(SESSION_SUMMARY_MAX_BLOCKS);

    let mut out =
        String::from("=== TERMINAL SESSION COMMAND HISTORY (chronological, recent last) ===\n\n");
    let mut cmd_count = 0usize;

    if skipped_count > 0 {
        out.push_str(&format!(
            "(Skipped {skipped_count} older command blocks to keep this summary context compact.)\n\n"
        ));
    }

    for block in completed_blocks.into_iter().skip(skipped_count) {
        cmd_count += 1;
        let (cmd, output) = block.command_and_output_with_secret_obfuscated(false);
        let exit = block.exit_code();
        let exit_icon = if exit.was_successful() { "✅" } else { "❌" };
        let dur = block
            .duration()
            .map(|d| {
                let secs = d.num_seconds() as f32 + (d.num_milliseconds() % 1000) as f32 / 1000.0;
                format!("{:.1}s", secs)
            })
            .unwrap_or_else(|| "—".to_string());

        let out_trunc = truncate_for_llm(&output, SESSION_SUMMARY_MAX_OUTPUT_CHARS_PER_BLOCK);
        out.push_str(&format!(
            "--- Command #{} {} | exit {} | {} ---\n$ {}\n\n{}\n\n",
            cmd_count,
            exit_icon,
            exit,
            dur,
            cmd.trim(),
            out_trunc
        ));
    }

    if cmd_count == 0 {
        out.push_str("(No executed non-background command blocks yet in this pane.)\n");
    }
    out.push_str("=== END OF TRANSCRIPT ===\n");
    out
}

fn truncate_for_llm(text: &str, max_chars: usize) -> String {
    let t = text.trim();
    let total_chars = t.chars().count();
    if total_chars <= max_chars {
        return t.to_owned();
    }
    let head_chars = max_chars * 2 / 3;
    let tail_chars = max_chars / 3;
    let head: String = t.chars().take(head_chars).collect();
    let tail: String = t
        .chars()
        .rev()
        .take(tail_chars)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!(
        "{}\n... [{} chars of output truncated for summary] ...\n{}",
        head,
        total_chars.saturating_sub(head_chars + tail_chars),
        tail
    )
}

const EXPLAIN_LAST_ERROR_MAX_OUTPUT_CHARS: usize = 1200;
const EXPLAIN_LAST_ERROR_PROMPT: &str = "Diagnose the root cause of this failed command. Propose 2-3 concrete fixes ranked by likelihood. Suggest one verification step to confirm the fix. Be terse.";

/// Walks the current pane's blocks in reverse to find the most recent failed
/// (executed, non-background, non-zero exit) block, formats it as a SelectedText
/// attachment, and returns `(visible_query, additional_context)`. If no failed
/// block is found, returns a short user-facing fallback query and empty context.
fn build_explain_last_error_inputs(
    controller: &BlocklistAIController,
) -> (String, Vec<AIAgentContext>) {
    let terminal_model = controller.terminal_model.lock();
    let failed = terminal_model.block_list().blocks().iter().rev().find(|b| {
        !b.is_background()
            && matches!(b.state(), BlockState::DoneWithExecution)
            && !b.exit_code().was_successful()
    });
    let Some(block) = failed else {
        return (
            "No failed commands in this pane to explain.".to_string(),
            vec![],
        );
    };
    let (cmd, output) = block.command_and_output_with_secret_obfuscated(false);
    let exit = block.exit_code();
    let dur = block
        .duration()
        .map(|d| {
            let secs = d.num_seconds() as f32 + (d.num_milliseconds() % 1000) as f32 / 1000.0;
            format!("{:.1}s", secs)
        })
        .unwrap_or_else(|| "—".to_string());
    let out_trunc = truncate_for_llm(&output, EXPLAIN_LAST_ERROR_MAX_OUTPUT_CHARS);
    let attachment = format!(
        "LAST FAILED COMMAND (from current pane)\n\n$ {}\n\nexit: {} | duration: {}\n\n--- OUTPUT ---\n{}\n--- END OUTPUT ---",
        cmd.trim(),
        exit,
        dur,
        out_trunc,
    );
    (
        EXPLAIN_LAST_ERROR_PROMPT.to_string(),
        vec![AIAgentContext::SelectedText(attachment)],
    )
}

#[cfg(test)]
mod tests {
    // NOTE: `SlashCommandRequest::from_query` is the actual public parser entry point on
    // the type (the task description used the placeholder name `parse_request`). We call
    // the real method `from_query` here. Tests intentionally do not import the type at
    // module-level so they remain trivially relocatable.

    #[test]
    fn truncate_for_llm_returns_short_text_unchanged() {
        assert_eq!(super::truncate_for_llm("short", 100), "short");
    }

    #[test]
    fn truncate_for_llm_trims_whitespace() {
        assert_eq!(super::truncate_for_llm("   spaced   ", 100), "spaced");
    }

    #[test]
    fn truncate_for_llm_handles_empty_input() {
        assert_eq!(super::truncate_for_llm("", 100), "");
    }

    #[test]
    fn truncate_for_llm_truncates_long_input_with_marker_and_endpoints() {
        let long = "x".repeat(10_000);
        let out = super::truncate_for_llm(&long, 300);
        assert!(
            out.contains("chars of output truncated for summary"),
            "expected truncation marker in output, got: {out}"
        );
        assert!(out.starts_with('x'), "expected output to start with 'x'");
        assert!(out.ends_with('x'), "expected output to end with 'x'");
        assert!(
            out.chars().count() < 10_000,
            "expected truncated output to be shorter than input"
        );
    }

    #[test]
    fn truncate_for_llm_boundary_exactly_max_chars_returns_unchanged() {
        let exact = "a".repeat(50);
        assert_eq!(super::truncate_for_llm(&exact, 50), exact);
    }

    #[test]
    fn parses_summarize_session_without_focus() {
        let parsed = super::SlashCommandRequest::from_query("/summarize-session");
        assert!(matches!(
            parsed,
            Some(super::SlashCommandRequest::SessionSummary { focus: None })
        ));
    }

    #[test]
    fn parses_summarize_session_with_focus() {
        let parsed =
            super::SlashCommandRequest::from_query("/summarize-session debugging the auth bug");
        match parsed {
            Some(super::SlashCommandRequest::SessionSummary { focus }) => {
                assert_eq!(focus.as_deref(), Some("debugging the auth bug"));
            }
            Some(_) => panic!("unexpected variant"),
            None => panic!("expected Some(SessionSummary), got None"),
        }
    }

    #[test]
    fn parses_summarize_session_with_empty_focus_treats_as_none() {
        let parsed = super::SlashCommandRequest::from_query("/summarize-session ");
        assert!(matches!(
            parsed,
            Some(super::SlashCommandRequest::SessionSummary { focus: None })
        ));
    }

    #[test]
    fn parses_explain_last_error_with_no_args() {
        let parsed = super::SlashCommandRequest::from_query("/explain-last-error");
        assert!(matches!(
            parsed,
            Some(super::SlashCommandRequest::ExplainLastError)
        ));
    }

    #[test]
    fn non_matching_query_returns_none_for_explain_last_error() {
        // A query that resembles the command but isn't an exact match must NOT parse.
        let parsed = super::SlashCommandRequest::from_query("/explain-last-error-foo");
        assert!(parsed.is_none());
        // A totally unrelated query likewise returns None.
        let parsed = super::SlashCommandRequest::from_query("just a normal query");
        assert!(parsed.is_none());
    }
}
