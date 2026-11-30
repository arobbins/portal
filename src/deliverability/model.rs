use time::OffsetDateTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum UndeliverableReason {
    HardBounce,
    SpamComplaint,
}

impl UndeliverableReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HardBounce => "hard_bounce",
            Self::SpamComplaint => "spam_complaint",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailMark {
    pub email: String,
    pub reason: UndeliverableReason,
    pub bounce_id: i64,
    pub reported_at: OffsetDateTime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmailDelivery {
    Ok,
    Bouncing { since: OffsetDateTime },
    ReportedAsSpam { since: OffsetDateTime },
}

impl EmailDelivery {
    pub fn of(mark: Option<&EmailMark>) -> Self {
        match mark {
            None => Self::Ok,
            Some(mark) => match mark.reason {
                UndeliverableReason::HardBounce => Self::Bouncing {
                    since: mark.reported_at,
                },
                UndeliverableReason::SpamComplaint => Self::ReportedAsSpam {
                    since: mark.reported_at,
                },
            },
        }
    }

    pub fn receives_optional_email(self) -> bool {
        matches!(self, Self::Ok)
    }
}
