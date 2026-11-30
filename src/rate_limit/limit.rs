use super::{RELAXED_SCALE, RateLimitMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Limit {
    PasswordSubmissionsByIp,
    EmailRequestsByIp,
    PasskeyChallengesByIp,
    EmailsToAddress,
    SecurityEmailsToAddress,
    ApiCallsByToken,
    FailedLoginsByAccountAndIp,
    FailedLoginsByAccount,
    FailedSecondFactorsByAccount,
    FailedApiAuthByIp,
    FeedbackByToken,
    FeedbackByConnection,
    FeedbackByAccount,
    ExportsByAccount,
    BillingSessionsByAccount,
    PlanListsByIp,
    ApiCallsByApp,
    ClientRegistrationsByIp,
    AuthorizationStartsByIp,
    TokenRequestsByClientAndIp,
    TokenRequestsByIp,
    ReactivationsByAccount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Rule {
    pub(super) max: u32,
    pub(super) window_minutes: u64,
    pub(super) relaxes: bool,
}

const fn rule(max: u32, window_minutes: u64) -> Rule {
    Rule {
        max,
        window_minutes,
        relaxes: true,
    }
}

const fn strict(max: u32, window_minutes: u64) -> Rule {
    Rule {
        max,
        window_minutes,
        relaxes: false,
    }
}

const MINUTE: u64 = 1;
const HOUR: u64 = 60;
const DAY: u64 = 24 * HOUR;

impl Limit {
    #[cfg(test)]
    pub(super) const ALL: [Self; 22] = [
        Self::PasswordSubmissionsByIp,
        Self::EmailRequestsByIp,
        Self::PasskeyChallengesByIp,
        Self::EmailsToAddress,
        Self::SecurityEmailsToAddress,
        Self::ApiCallsByToken,
        Self::FailedLoginsByAccountAndIp,
        Self::FailedLoginsByAccount,
        Self::FailedSecondFactorsByAccount,
        Self::FailedApiAuthByIp,
        Self::FeedbackByToken,
        Self::FeedbackByConnection,
        Self::FeedbackByAccount,
        Self::ExportsByAccount,
        Self::BillingSessionsByAccount,
        Self::PlanListsByIp,
        Self::ApiCallsByApp,
        Self::ClientRegistrationsByIp,
        Self::AuthorizationStartsByIp,
        Self::TokenRequestsByClientAndIp,
        Self::TokenRequestsByIp,
        Self::ReactivationsByAccount,
    ];

    pub(super) const fn rule(self) -> Rule {
        match self {
            Self::PasswordSubmissionsByIp => rule(10, MINUTE),
            Self::EmailRequestsByIp => rule(5, 10),
            Self::PasskeyChallengesByIp => rule(30, MINUTE),
            Self::EmailsToAddress => rule(3, HOUR),
            Self::SecurityEmailsToAddress => rule(20, HOUR),
            Self::ApiCallsByToken | Self::ApiCallsByApp => rule(600, MINUTE),
            Self::FailedLoginsByAccountAndIp | Self::FailedSecondFactorsByAccount => strict(5, 15),
            Self::FailedLoginsByAccount => strict(50, HOUR),
            Self::FailedApiAuthByIp => rule(20, 10),
            Self::FeedbackByToken | Self::FeedbackByConnection => rule(20, HOUR),
            Self::FeedbackByAccount => rule(100, DAY),
            Self::ExportsByAccount => rule(5, HOUR),
            Self::BillingSessionsByAccount => rule(10, HOUR),
            Self::PlanListsByIp => rule(60, MINUTE),
            Self::ClientRegistrationsByIp => rule(20, HOUR),
            Self::AuthorizationStartsByIp => rule(30, HOUR),
            Self::TokenRequestsByClientAndIp => rule(60, MINUTE),
            Self::TokenRequestsByIp => rule(300, MINUTE),
            Self::ReactivationsByAccount => rule(3, HOUR),
        }
    }

    pub(super) fn bucket(self) -> &'static str {
        match self {
            Self::PasswordSubmissionsByIp => "password_submissions_by_ip",
            Self::EmailRequestsByIp => "email_requests_by_ip",
            Self::PasskeyChallengesByIp => "passkey_challenges_by_ip",
            Self::EmailsToAddress => "emails_to_address",
            Self::SecurityEmailsToAddress => "security_emails_to_address",
            Self::ApiCallsByToken => "api_calls_by_token",
            Self::FailedLoginsByAccountAndIp => "failed_logins_by_account_and_ip",
            Self::FailedLoginsByAccount => "failed_logins_by_account",
            Self::FailedSecondFactorsByAccount => "failed_second_factors_by_account",
            Self::FailedApiAuthByIp => "failed_api_auth_by_ip",
            Self::FeedbackByToken => "feedback_by_token",
            Self::FeedbackByConnection => "feedback_by_connection",
            Self::FeedbackByAccount => "feedback_by_account",
            Self::ExportsByAccount => "exports_by_account",
            Self::BillingSessionsByAccount => "billing_sessions_by_account",
            Self::PlanListsByIp => "plan_lists_by_ip",
            Self::ApiCallsByApp => "api_calls_by_app",
            Self::ClientRegistrationsByIp => "client_registrations_by_ip",
            Self::AuthorizationStartsByIp => "authorization_starts_by_ip",
            Self::TokenRequestsByClientAndIp => "token_requests_by_client_and_ip",
            Self::TokenRequestsByIp => "token_requests_by_ip",
            Self::ReactivationsByAccount => "reactivations_by_account",
        }
    }

    pub(super) fn window_seconds(self) -> f64 {
        (self.rule().window_minutes * 60) as f64
    }

    pub(super) fn max(self, mode: RateLimitMode) -> i64 {
        let Rule { max, relaxes, .. } = self.rule();
        let scale = match mode {
            RateLimitMode::Relaxed if relaxes => RELAXED_SCALE,
            _ => 1,
        };
        i64::from(max * scale)
    }
}
