use crate::mail::{Email, EmailTemplate, Part};

pub fn alerts_turned_off_email(recipient: &str, settings_url: &str) -> Email {
    EmailTemplate::new("Sign-in alerts were turned off")
        .text("New sign-in alerts for your account were turned off from the link in one of our emails, so we won't email you when someone signs in from a new browser or device.")
        .paragraph(vec![
            Part::Text("If you didn't do this, "),
            Part::Link {
                text: "turn them back on in Settings → Notifications",
                url: settings_url,
            },
            Part::Text("."),
        ])
        .to(recipient)
}
