#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BillingEventKind {
    CheckoutStarted,
    PaymentFailed,
    PlanChanged,
    Subscribed,
    SubscriptionCancelled,
    SubscriptionEnded,
    DuplicateRefunded,
}

impl BillingEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CheckoutStarted => "checkout_started",
            Self::PaymentFailed => "payment_failed",
            Self::PlanChanged => "plan_changed",
            Self::Subscribed => "subscribed",
            Self::SubscriptionCancelled => "subscription_cancelled",
            Self::SubscriptionEnded => "subscription_ended",
            Self::DuplicateRefunded => "duplicate_subscription_refunded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryEventKind {
    Bouncing,
    ReportedAsSpam,
    Reactivated,
}

impl DeliveryEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bouncing => "email_bouncing",
            Self::ReportedAsSpam => "email_reported_as_spam",
            Self::Reactivated => "email_reactivated",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermsEventKind {
    Agreed,
    Shown,
}

impl TermsEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Agreed => "terms_agreed",
            Self::Shown => "terms_shown",
        }
    }
}
