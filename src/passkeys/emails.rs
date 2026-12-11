use crate::mail::{Email, EmailTemplate, Part};

pub fn passkey_added_email(recipient: &str, passkey_name: &str, security_url: &str) -> Email {
    let added = format!(
        "A new passkey ({passkey_name}) was added to your account. You can now use it to sign in."
    );
    EmailTemplate::new("A passkey was added to your account")
        .text(&added)
        .paragraph(vec![
            Part::Text("If this wasn't you, "),
            Part::Link {
                text: "change your password and remove the passkey",
                url: security_url,
            },
        ])
        .to(recipient)
}

#[derive(Debug, Clone, Copy)]
pub enum Removal<'a> {
    ByPasswordReset { passkeys_url: &'a str },
    ByOwner { password_url: &'a str },
}

pub fn passkeys_removed_email(recipient: &str, names: &[&str], removal: Removal<'_>) -> Email {
    let (subject, which, they) = match names {
        [name] => (
            "A passkey was removed from your account",
            format!("Your passkey ({name}) was"),
            "it",
        ),
        _ => (
            "Passkeys were removed from your account",
            format!("Your passkeys ({}) were", names.join(", ")),
            "they",
        ),
    };
    let (how, lead, text, url) = match removal {
        Removal::ByPasswordReset { passkeys_url } => (
            "when your password was reset",
            "To sign in with a passkey again, ",
            "add a new one",
            passkeys_url,
        ),
        Removal::ByOwner { password_url } => (
            "from your account",
            "If this wasn't you, ",
            "change your password",
            password_url,
        ),
    };
    let removed = format!("{which} removed {how}, so {they} can no longer sign in.");
    EmailTemplate::new(subject)
        .text(&removed)
        .paragraph(vec![
            Part::Text(lead),
            Part::Link { text, url },
            Part::Text("."),
        ])
        .to(recipient)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RESET: Removal<'static> = Removal::ByPasswordReset {
        passkeys_url: "https://example.test/passkeys",
    };
    const OWNER: Removal<'static> = Removal::ByOwner {
        password_url: "https://example.test/password",
    };

    #[test]
    fn a_reset_names_every_passkey_it_removed_and_offers_a_new_one() {
        let one = passkeys_removed_email("a@example.test", &["Phone"], RESET);
        let two = passkeys_removed_email("a@example.test", &["Work laptop", "Phone"], RESET);

        assert_eq!(one.subject, "A passkey was removed from your account");
        assert!(one.text.contains("Your passkey (Phone) was removed when your password was reset, so it can no longer sign in."), "{}", one.text);
        assert_eq!(two.subject, "Passkeys were removed from your account");
        assert!(two.text.contains("Your passkeys (Work laptop, Phone) were removed when your password was reset, so they can no longer sign in."), "{}", two.text);
        assert!(two.text.contains("add a new one"), "{}", two.text);
        assert!(
            two.text.contains("https://example.test/passkeys"),
            "{}",
            two.text
        );
    }

    #[test]
    fn a_removal_by_the_owner_points_to_the_password_if_it_wasnt_them() {
        let email = passkeys_removed_email("a@example.test", &["Phone"], OWNER);

        assert_eq!(email.subject, "A passkey was removed from your account");
        assert!(
            email.text.contains(
                "Your passkey (Phone) was removed from your account, so it can no longer sign in."
            ),
            "{}",
            email.text
        );
        assert!(
            email
                .text
                .contains("If this wasn't you, change your password"),
            "{}",
            email.text
        );
        assert!(
            email.text.contains("https://example.test/password"),
            "{}",
            email.text
        );
        assert!(!email.text.contains("reset"), "{}", email.text);
    }
}
