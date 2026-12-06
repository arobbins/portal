use sqlx::PgExecutor;

use crate::ids::UserId;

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

pub async fn sends(
    user_id: UserId,
    topic: NotificationTopic,
    db: &mut sqlx::PgConnection,
) -> Result<bool, sqlx::Error> {
    Ok(wants(user_id, topic, &mut *db).await?
        && crate::deliverability::receives_optional_email(user_id, &mut *db).await?)
}

pub async fn wants(
    user_id: UserId,
    topic: NotificationTopic,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let opted_out = super::queries::query_get_opt_out(user_id, topic, db).await?;
    Ok(!opted_out)
}
