#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum NotificationTopic {
    SignInAlerts,
}

impl NotificationTopic {
    pub const ALL: [Self; 1] = [Self::SignInAlerts];

    pub fn as_str(self) -> &'static str {
        self.into()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SignInAlerts => "New sign-in alerts",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::SignInAlerts => "sign-in-alerts",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|topic| topic.slug() == slug)
    }
}
