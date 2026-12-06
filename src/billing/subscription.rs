use time::OffsetDateTime;

use crate::ids::UserId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum SubscriptionStatus {
    Active,
    Cancelling,
    PastDue,
    Ended,
}

impl SubscriptionStatus {
    pub fn as_str(self) -> &'static str {
        self.into()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Cancelling => "Cancelling",
            Self::PastDue => "Past due",
            Self::Ended => "Ended",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subscription {
    pub id: i32,
    pub user_id: UserId,
    pub stripe_subscription_id: String,
    pub plan_key: String,
    pub plan_name: String,
    pub price_id: String,
    pub status: SubscriptionStatus,
    pub current_period_end: OffsetDateTime,
    pub ends_at: Option<OffsetDateTime>,
    pub last_event_at: OffsetDateTime,
    pub synced_at: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRef {
    pub plan_key: String,
    pub plan_name: String,
    pub price_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionState {
    pub stripe_subscription_id: String,
    pub customer_id: String,
    pub plan_key: String,
    pub plan_name: String,
    pub price_id: String,
    pub status: SubscriptionStatus,
    pub current_period_end: OffsetDateTime,
    pub ends_at: Option<OffsetDateTime>,
}
