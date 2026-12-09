const MARKER: &str = "requires confirmation";

fn bar_text(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    let rest = trimmed.strip_prefix('│').or_else(|| trimmed.strip_prefix('|'))?;
    Some(rest.trim())
}

fn drop_source_tag(text: &str) -> &str {
    let text = text.trim_end();
    match text.rfind(" [") {
        Some(i) if text.ends_with(']') && !text[i + 2..text.len() - 1].contains(' ') => text[..i].trim_end(),
        _ => text,
    }
}

pub fn reason_from_screen(lines: &[String]) -> Option<String> {
    let start = lines.iter().rposition(|l| l.contains(MARKER))?;
    let mut parts = Vec::new();
    for line in &lines[start + 1..] {
        let Some(text) = bar_text(line) else {
            break;
        };
        if !text.is_empty() {
            parts.push(text.to_string());
        }
    }
    let joined = parts.join(" ");
    let reason = drop_source_tag(&joined).trim();
    (!reason.is_empty()).then(|| reason.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|l| l.to_string()).collect()
    }

    #[test]
    fn reads_the_hook_reason_under_the_confirmation_line() {
        let lines = screen(&[
            " Bash command",
            " │ cd deneme && git push",
            "",
            " │ Hook PreToolUse:Bash requires confirmation for this command:",
            " │ git push canlıyı etkileyebilir (kural 5-6) [settings]",
            " settings.json to update hooks",
            "",
            " Do you want to proceed?",
        ]);
        assert_eq!(reason_from_screen(&lines).as_deref(), Some("git push canlıyı etkileyebilir (kural 5-6)"));
    }

    #[test]
    fn wrapped_reason_is_joined_and_latest_dialog_wins() {
        let lines = screen(&[
            "│ Hook PreToolUse:Read requires confirmation for this read:",
            "│ eski gerekçe [settings]",
            "",
            "│ Hook PreToolUse:Bash requires confirmation for this command:",
            "│ git merge: açık komut gerekir (kural 5, 9, 25); git push",
            "│ canlıyı etkileyebilir (kural 5-6) [settings]",
        ]);
        assert_eq!(
            reason_from_screen(&lines).as_deref(),
            Some("git merge: açık komut gerekir (kural 5, 9, 25); git push canlıyı etkileyebilir (kural 5-6)")
        );
    }

    #[test]
    fn brackets_that_are_part_of_the_reason_stay() {
        let lines = screen(&["│ Hook PreToolUse:Bash requires confirmation:", "│ dosya [a b] siliniyor"]);
        assert_eq!(reason_from_screen(&lines).as_deref(), Some("dosya [a b] siliniyor"));
    }

    #[test]
    fn no_dialog_or_no_reason_gives_none() {
        assert_eq!(reason_from_screen(&screen(&["Do you want to proceed?", "> 1. Yes"])), None);
        assert_eq!(reason_from_screen(&screen(&["│ Hook PreToolUse:Bash requires confirmation:", "Do you want to proceed?"])), None);
        assert_eq!(reason_from_screen(&[]), None);
    }
}
