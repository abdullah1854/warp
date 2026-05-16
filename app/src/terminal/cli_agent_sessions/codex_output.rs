#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CodexOutputLineRole {
    System,
    User,
    Response,
}

pub(crate) fn classify_codex_output_line(line: &str) -> Option<CodexOutputLineRole> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }

    if is_user_prompt_line(line) {
        return Some(CodexOutputLineRole::User);
    }

    if is_system_line(line) {
        return Some(CodexOutputLineRole::System);
    }

    Some(CodexOutputLineRole::Response)
}

fn is_user_prompt_line(line: &str) -> bool {
    line.starts_with("› ")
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
    use super::{classify_codex_output_line, CodexOutputLineRole};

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
