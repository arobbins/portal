const MAX_EMAIL_LENGTH: usize = 254;

pub fn checkbox<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum Checked {
        Flag(bool),
        Text(String),
    }

    Ok(
        match <Checked as serde::Deserialize>::deserialize(deserializer)? {
            Checked::Flag(flag) => flag,
            Checked::Text(text) => matches!(text.as_str(), "on" | "true"),
        },
    )
}

pub fn parse_email(input: &str) -> Option<String> {
    let email = input.trim();
    let is_plausible = email.len() <= MAX_EMAIL_LENGTH
        && email
            .split_once('@')
            .is_some_and(|(local, domain)| is_local_part(local) && is_domain(domain));

    is_plausible.then(|| email.to_lowercase())
}

fn is_local_part(local: &str) -> bool {
    const FORBIDDEN: &[char] = &['@', ',', ';', '<', '>', '"', '(', ')', '[', ']', '\\', ':'];
    !local.is_empty()
        && !local
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || FORBIDDEN.contains(&c))
}

fn is_domain(domain: &str) -> bool {
    let labels: Vec<&str> = domain.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}

pub fn count(n: i64, one: &str, many: &str) -> String {
    let noun = if n == 1 { one } else { many };
    format!("{n} {noun}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn counts_say_one_thing_or_several_things() {
        assert_eq!(super::count(1, "device", "devices"), "1 device");
        assert_eq!(super::count(0, "device", "devices"), "0 devices");
        assert_eq!(super::count(2, "passkey", "passkeys"), "2 passkeys");
    }

    use super::*;

    #[test]
    fn normalizes_a_valid_email() {
        assert_eq!(
            parse_email("  Ada@Example.TEST "),
            Some("ada@example.test".to_string())
        );
    }

    #[test]
    fn rejects_missing_parts_and_oversized_input() {
        assert_eq!(parse_email(""), None);
        assert_eq!(parse_email("no-at-sign"), None);
        assert_eq!(parse_email("@example.test"), None);
        assert_eq!(parse_email("ada@"), None);
        assert_eq!(
            parse_email(&format!("{}@example.test", "a".repeat(250))),
            None
        );
    }

    #[test]
    fn accepts_ordinary_addresses() {
        for email in [
            "ada@example.test",
            "ada.lovelace+news@mail.example.co.uk",
            "o'brien_1-x@sub-domain.example.test",
        ] {
            assert_eq!(parse_email(email).as_deref(), Some(email));
        }
    }

    #[test]
    fn rejects_lists_and_unsafe_shapes() {
        for email in [
            "ada lovelace@example.test",
            "ada@example .test",
            "ada@example.test\tbob@example.test",
            "ada@example.test,bob@example.test",
            "ada@example.test;bob@example.test",
            "Ada <ada@example.test>",
            "<ada@example.test>",
            "\"ada\"@example.test",
            "'ada@example.test'",
            "ada(comment)@example.test",
            "ada\\@example.test",
            "ada\u{0}@example.test",
            "ada\u{7f}@example.test",
            "ada@example.test\nBcc: bob@example.test",
            "ada@bob@example.test",
            "@example.test",
            "ada@localhost",
            "ada@example",
            "ada@.example.test",
            "ada@example.test.",
            "ada@example..test",
            "ada@",
        ] {
            assert_eq!(parse_email(email), None, "{email:?} should be rejected");
        }
    }
}
