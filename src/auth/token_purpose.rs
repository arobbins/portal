use time::Duration;

use crate::config::Config;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::IntoStaticStr,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum TokenPurpose {
    EmailVerification,
    PasswordReset,
    EmailChange,
}

impl TokenPurpose {
    pub const ALL: [Self; 3] = [
        Self::EmailVerification,
        Self::PasswordReset,
        Self::EmailChange,
    ];

    pub fn as_str(self) -> &'static str {
        self.into()
    }

    pub fn lifetime(self) -> Duration {
        match self {
            Self::EmailVerification | Self::EmailChange => Duration::hours(24),
            Self::PasswordReset => Duration::hours(1),
        }
    }

    pub fn lifetime_text(self) -> &'static str {
        match self {
            Self::EmailVerification | Self::EmailChange => "24 hours",
            Self::PasswordReset => "1 hour",
        }
    }

    pub fn path(self, token: &str) -> String {
        match self {
            Self::EmailVerification => format!("/verify-email/{token}"),
            Self::PasswordReset => format!("/reset-password/{token}"),
            Self::EmailChange => format!("/confirm-email/{token}"),
        }
    }

    pub fn url(self, config: &Config, token: &str) -> String {
        config.url(&self.path(token))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_paths_carry_the_token() {
        assert_eq!(
            TokenPurpose::EmailVerification.path("abc"),
            "/verify-email/abc"
        );
        assert_eq!(
            TokenPurpose::PasswordReset.path("abc"),
            "/reset-password/abc"
        );
        assert_eq!(TokenPurpose::EmailChange.path("abc"), "/confirm-email/abc");
    }

    #[test]
    fn the_lifetime_text_matches_the_lifetime() {
        for purpose in TokenPurpose::ALL {
            let hours = purpose.lifetime().whole_hours();
            let unit = if hours == 1 { "hour" } else { "hours" };
            assert_eq!(purpose.lifetime_text(), format!("{hours} {unit}"));
        }
    }
}
