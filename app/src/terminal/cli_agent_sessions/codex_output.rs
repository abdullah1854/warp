use crate::terminal::CLIAgent;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodexOutputLineRole {
    System,
    User,
    Response,
}

#[allow(dead_code)]
pub(crate) fn classify_codex_output_line(line: &str) -> Option<CodexOutputLineRole> {
    classify_cli_agent_output_line(line, CLIAgent::Codex, true)
}

pub(crate) fn classify_cli_agent_output_line(
    line: &str,
    agent: CLIAgent,
    allow_default_response: bool,
) -> Option<CodexOutputLineRole> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }

    if is_user_prompt_line(line) {
        return Some(CodexOutputLineRole::User);
    }

    if is_explicit_response_line(line) {
        return Some(CodexOutputLineRole::Response);
    }

    if is_system_line(line) || is_agent_specific_system_line(line, agent) {
        return Some(CodexOutputLineRole::System);
    }

    if allow_default_response {
        Some(CodexOutputLineRole::Response)
    } else {
        None
    }
}

fn is_user_prompt_line(line: &str) -> bool {
    line.starts_with("› ")
        || line.starts_with("> ")
        || line.starts_with("▶ ")
        || line.starts_with("YOU ")
        || line.starts_with("HUMAN ")
        || line.starts_with("USER ")
}

fn is_explicit_response_line(line: &str) -> bool {
    line.starts_with("● ")
        || line.starts_with("⏺ ")
        || line.starts_with("✦ ")
        || line.starts_with("AI ")
        || line.starts_with("ASSISTANT ")
}

fn is_system_line(line: &str) -> bool {
    line.starts_with('╭')
        || line.starts_with('│')
        || line.starts_with('╰')
        || line.starts_with("OpenAI Codex")
        || line.starts_with("model:")
        || line.starts_with("directory:")
        || line.starts_with("Tip:")
        || line.starts_with("⚠")
        || line.starts_with("Warning:")
        || line.starts_with("Under-development")
        || line.starts_with("• Ready")
        || is_status_line(line)
}

fn is_agent_specific_system_line(line: &str, agent: CLIAgent) -> bool {
    match agent {
        CLIAgent::Claude => {
            line.starts_with("Claude Code")
                || line.starts_with("Opus ")
                || line.starts_with("Sonnet ")
                || line.starts_with("Haiku ")
                || line.starts_with("/remote-control ")
                || line.starts_with("Lines:")
                || line.starts_with("Previous session ")
                || line.contains("bypass permissions")
                || line.starts_with('✻')
                || line.starts_with('✢')
                || line.starts_with('✶')
                || line.starts_with("👤")
        }
        CLIAgent::Gemini => {
            line.starts_with("GEMINI CLI")
                || line.starts_with("Using model:")
                || line.starts_with("Tips for getting started")
                || line.starts_with("Type /help")
                || line.contains("MCP servers initialized")
                || line.starts_with("gemini-")
        }
        CLIAgent::Grok => {
            line.starts_with("Grok")
                || line.starts_with("xAI")
                || line.starts_with("Using model:")
                || line.starts_with("Type /help")
                || line.starts_with("grok-")
        }
        _ => false,
    }
}

fn is_status_line(line: &str) -> bool {
    (line.starts_with("gpt-") || has_o_series_model_prefix(line))
        && line.contains(" used ")
        && line.contains(" window ")
}

fn has_o_series_model_prefix(line: &str) -> bool {
    ["o1", "o3", "o4", "o5"].iter().any(|prefix| {
        let Some(rest) = line.strip_prefix(prefix) else {
            return false;
        };
        matches!(rest.as_bytes().first(), None | Some(b'-' | b' ' | b'.'))
    })
}

#[cfg(test)]
mod tests {
    use crate::terminal::CLIAgent;

    use super::{classify_cli_agent_output_line, classify_codex_output_line, CodexOutputLineRole};

    #[test]
    fn classifies_codex_prompt_echo_as_user() {
        assert_eq!(
            classify_codex_output_line("› Write tests for @filename"),
            Some(CodexOutputLineRole::User)
        );
    }

    #[test]
    fn classifies_codex_status_and_warnings_as_system() {
        assert_eq!(
            classify_codex_output_line("⚠ Warning: Exceeded skills context budget"),
            Some(CodexOutputLineRole::System)
        );
        assert_eq!(
            classify_codex_output_line("gpt-5.5 xhigh · 30.1K used · 258K window · 5h 87%"),
            Some(CodexOutputLineRole::System)
        );
        assert_eq!(
            classify_codex_output_line("o4-mini high · 30.1K used · 258K window · 5h 87%"),
            Some(CodexOutputLineRole::System)
        );
    }

    #[test]
    fn classifies_claude_transcript_lines_without_defaulting_everything() {
        assert_eq!(
            classify_cli_agent_output_line("› Hi", CLIAgent::Claude, false),
            Some(CodexOutputLineRole::User)
        );
        assert_eq!(
            classify_cli_agent_output_line("> Hi", CLIAgent::Claude, false),
            Some(CodexOutputLineRole::User)
        );
        assert_eq!(
            classify_cli_agent_output_line("● Hi. Ready for task.", CLIAgent::Claude, false),
            Some(CodexOutputLineRole::Response)
        );
        assert_eq!(
            classify_cli_agent_output_line("Claude Code v2.1.143", CLIAgent::Claude, false),
            Some(CodexOutputLineRole::System)
        );
        assert_eq!(
            classify_cli_agent_output_line("plain command output", CLIAgent::Claude, false),
            None
        );
    }

    #[test]
    fn classifies_gemini_user_prompt() {
        assert_eq!(
            classify_cli_agent_output_line("▶ Tell me about X", CLIAgent::Gemini, false),
            Some(CodexOutputLineRole::User)
        );
    }

    #[test]
    fn classifies_gemini_response() {
        assert_eq!(
            classify_cli_agent_output_line("✦ Sure, here is...", CLIAgent::Gemini, false),
            Some(CodexOutputLineRole::Response)
        );
    }

    #[test]
    fn classifies_gemini_system_line() {
        assert_eq!(
            classify_cli_agent_output_line("GEMINI CLI v1.0", CLIAgent::Gemini, false),
            Some(CodexOutputLineRole::System)
        );
        assert_eq!(
            classify_cli_agent_output_line("gemini-2.0-flash-exp", CLIAgent::Gemini, false),
            Some(CodexOutputLineRole::System)
        );
    }

    #[test]
    fn classifies_grok_system_line() {
        assert_eq!(
            classify_cli_agent_output_line("Grok CLI", CLIAgent::Grok, false),
            Some(CodexOutputLineRole::System)
        );
        assert_eq!(
            classify_cli_agent_output_line("grok-4-fast", CLIAgent::Grok, false),
            Some(CodexOutputLineRole::System)
        );
    }

    #[test]
    fn grok_plain_text_does_not_default_to_response() {
        assert_eq!(
            classify_cli_agent_output_line("hello world", CLIAgent::Grok, false),
            None
        );
    }

    #[test]
    fn gemini_plain_text_does_not_default_to_response() {
        assert_eq!(
            classify_cli_agent_output_line("hello world", CLIAgent::Gemini, false),
            None
        );
    }

    #[test]
    fn classifies_regular_codex_text_as_response() {
        assert_eq!(
            classify_codex_output_line("I added the focused unit tests and ran them."),
            Some(CodexOutputLineRole::Response)
        );
        assert_eq!(
            classify_codex_output_line("our parser used a sliding window to keep context small."),
            Some(CodexOutputLineRole::Response)
        );
    }
}
