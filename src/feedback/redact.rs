use crate::api_tokens::token::TOKEN_PREFIX;
use crate::oauth::secrets::SecretKind;

const REDACTED: &str = "[redacted]";
const BEARER: &str = "bearer";

enum Bearer {
    Absent,
    ValueIsNextWord,
    ValueStartsAt(usize),
}

pub fn redact_secrets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut hide_next = false;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        let gap = &piece[word.len()..];
        if hide_next && !word.is_empty() {
            out.push_str(REDACTED);
            hide_next = false;
        } else if !word.is_empty() {
            match find_bearer(word) {
                Bearer::Absent => out.push_str(&redact_tokens(word)),
                Bearer::ValueIsNextWord => {
                    out.push_str(&redact_tokens(word));
                    hide_next = true;
                }
                Bearer::ValueStartsAt(start) => {
                    out.push_str(&redact_tokens(&word[..start]));
                    out.push_str(REDACTED);
                }
            }
        }
        out.push_str(gap);
    }
    out
}

fn find_bearer(word: &str) -> Bearer {
    let lower = word.to_ascii_lowercase();
    for (at, _) in lower.match_indices(BEARER) {
        let starts_word = word[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let end = at + BEARER.len();
        let rest = &word[end..];
        if !starts_word {
            continue;
        }
        if rest.chars().all(|c| !c.is_alphanumeric()) {
            return Bearer::ValueIsNextWord;
        }
        let value = rest.trim_start_matches([':', '=']);
        if value.len() < rest.len() {
            return Bearer::ValueStartsAt(word.len() - value.len());
        }
    }
    Bearer::Absent
}

fn redact_tokens(word: &str) -> String {
    let mut out = String::new();
    let mut rest = word;
    while let Some((start, prefix)) = first_secret(rest) {
        out.push_str(&rest[..start]);
        let after = &rest[start + prefix.len()..];
        let end = after
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(after.len());
        out.push_str(REDACTED);
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn secret_prefixes() -> impl Iterator<Item = &'static str> {
    std::iter::once(TOKEN_PREFIX).chain(SecretKind::ALL.iter().map(|kind| kind.prefix()))
}

fn first_secret(text: &str) -> Option<(usize, &'static str)> {
    secret_prefixes()
        .filter_map(|prefix| text.find(prefix).map(|start| (start, prefix)))
        .min_by_key(|(start, _)| *start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_secret_kind_is_redacted() {
        for prefix in SecretKind::ALL.map(SecretKind::prefix) {
            let text = format!("leaked {prefix}abc123 here");
            assert_eq!(redact_secrets(&text), "leaked [redacted] here", "{prefix}");
        }
    }

    #[test]
    fn tokens_and_bearer_values_are_removed() {
        assert_eq!(
            redact_secrets("Sent Authorization: Bearer abc.def and wsk_live_123, got 401"),
            "Sent Authorization: Bearer [redacted] and [redacted], got 401"
        );
        assert_eq!(
            redact_secrets("token=\"wsk_9xY\"\nnext"),
            "token=\"[redacted]\"\nnext"
        );
    }

    #[test]
    fn ordinary_text_is_left_alone() {
        let text = "The name field rejects  emoji.\nExpected 200.";

        assert_eq!(redact_secrets(text), text);
    }

    #[test]
    fn a_bearer_value_on_the_next_line_or_missing_is_handled() {
        assert_eq!(
            redact_secrets("Bearer\nabc rest"),
            "Bearer\n[redacted] rest"
        );
        assert_eq!(redact_secrets("ends with Bearer"), "ends with Bearer");
    }

    #[test]
    fn every_kind_of_secret_is_removed() {
        assert_eq!(
            redact_secrets("code wsc_1a and access wsa_2b, refresh (wsr_3c) key wsk_4d"),
            "code [redacted] and access [redacted], refresh ([redacted]) key [redacted]"
        );
    }

    #[test]
    fn a_bearer_glued_to_its_header_or_value_is_handled() {
        assert_eq!(
            redact_secrets("Authorization:Bearer abc next"),
            "Authorization:Bearer [redacted] next"
        );
        assert_eq!(redact_secrets("bearer=abc next"), "bearer=[redacted] next");
        assert_eq!(
            redact_secrets("Authorization:Bearer:abc next"),
            "Authorization:Bearer:[redacted] next"
        );
        assert_eq!(redact_secrets("unbearer abc"), "unbearer abc");
    }
}
