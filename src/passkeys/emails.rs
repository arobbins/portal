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

pub fn passkeys_removed_email(recipient: &str, names: &[&str], passkeys_url: &str) -> Email {
    let (subject, removed) = match names {
        [name] => (
            "A passkey was removed from your account",
            format!(
                "Your passkey ({name}) was removed when your password was reset, so it can no longer sign in."
            ),
        ),
        _ => (
            "Passkeys were removed from your account",
            format!(
                "Your passkeys ({}) were removed when your password was reset, so they can no longer sign in.",
                names.join(", ")
            ),
        ),
    };
    EmailTemplate::new(subject)
        .text(&removed)
        .paragraph(vec![
            Part::Text("To sign in with a passkey again, "),
            Part::Link {
                text: "add a new one",
                url: passkeys_url,
            },
            Part::Text("."),
        ])
        .to(recipient)
}
