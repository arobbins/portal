pub const AUTHORIZATION_STARTS_PER_IP_PER_HOUR: u32 =
    super::Limit::AuthorizationStartsByIp.rule().max;
pub const BILLING_SESSIONS_PER_ACCOUNT_PER_HOUR: u32 =
    super::Limit::BillingSessionsByAccount.rule().max;
pub const CLIENT_REGISTRATIONS_PER_IP_PER_HOUR: u32 =
    super::Limit::ClientRegistrationsByIp.rule().max;
pub const EXPORTS_PER_ACCOUNT_PER_HOUR: u32 = super::Limit::ExportsByAccount.rule().max;
pub const FEEDBACK_PER_ACCOUNT_PER_DAY: u32 = super::Limit::FeedbackByAccount.rule().max;
pub const FEEDBACK_PER_CONNECTION_PER_HOUR: u32 = super::Limit::FeedbackByConnection.rule().max;
pub const FEEDBACK_PER_TOKEN_PER_HOUR: u32 = super::Limit::FeedbackByToken.rule().max;
pub const PLAN_LISTS_PER_IP_PER_MINUTE: u32 = super::Limit::PlanListsByIp.rule().max;
pub const TOKEN_REQUESTS_PER_CLIENT_AND_IP_PER_MINUTE: u32 =
    super::Limit::TokenRequestsByClientAndIp.rule().max;
pub const TOKEN_REQUESTS_PER_IP_PER_MINUTE: u32 = super::Limit::TokenRequestsByIp.rule().max;
pub const REACTIVATIONS_PER_ACCOUNT_PER_HOUR: u32 = super::Limit::ReactivationsByAccount.rule().max;
