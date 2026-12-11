use crate::user::events::AccountEventKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum AdminLogAction {
    AccountDeleted,
    AccountDisabled,
    AccountEnabled,
    AdminGranted,
    AdminRevoked,
    ApiProblemFixed,
    SignedOutEverywhere,
    VerificationResent,
}

impl AdminLogAction {
    pub fn event_kind(self) -> Option<AccountEventKind> {
        match self {
            Self::AccountDeleted | Self::ApiProblemFixed => None,
            Self::AccountDisabled => Some(AccountEventKind::AccountDisabled),
            Self::AccountEnabled => Some(AccountEventKind::AccountEnabled),
            Self::AdminGranted => Some(AccountEventKind::AdminGranted),
            Self::AdminRevoked => Some(AccountEventKind::AdminRevoked),
            Self::SignedOutEverywhere => Some(AccountEventKind::SignedOutEverywhere),
            Self::VerificationResent => Some(AccountEventKind::VerificationResent),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AccountDeleted => "Deleted the account",
            Self::AccountDisabled => "Disabled the account",
            Self::AccountEnabled => "Enabled the account",
            Self::AdminGranted => "Made them an admin",
            Self::AdminRevoked => "Removed their admin role",
            Self::ApiProblemFixed => "Marked API problem fixed",
            Self::SignedOutEverywhere => "Signed them out everywhere",
            Self::VerificationResent => "Resent the confirmation email",
        }
    }
}
