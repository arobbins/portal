mod job;
mod template;
mod transport;

pub use job::SendEmail;
pub use template::{EmailTemplate, Part};
pub use transport::{Mailer, Postmark};

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Email {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub html: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
}

impl Email {
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.insert(name.to_string(), value.to_string());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailError(String);

impl MailError {
    fn new(error: impl std::fmt::Display) -> Self {
        Self(error.to_string())
    }
}

impl std::fmt::Display for MailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MailError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_file_mailer_records_extra_headers() {
        let dir = std::env::temp_dir().join(format!("mail-{}", crate::secret::random_base62(12)));
        let email = EmailTemplate::new("Hi")
            .text("Body")
            .to("ada@example.test")
            .with_header("List-Unsubscribe", "<https://example.test/u>");

        Mailer::File { dir: dir.clone() }
            .send(&email)
            .await
            .unwrap();

        let mut files = std::fs::read_dir(&dir).unwrap();
        let path = files.next().unwrap().unwrap().path();
        let written: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            written["headers"]["List-Unsubscribe"],
            "<https://example.test/u>"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn jobs_queued_before_headers_existed_still_read() {
        let old = r#"{"to":"a@example.test","subject":"S","text":"T","html":"H"}"#;
        let email: Email = serde_json::from_str(old).unwrap();

        assert!(email.headers.is_empty());
    }
}
