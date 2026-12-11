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

impl super::RateLimits {
    pub async fn login_blocked(
        &self,
        email: &str,
        ip: Option<std::net::IpAddr>,
    ) -> Result<bool, sqlx::Error> {
        use super::key::{account_key, failed_login_key};
        use super::limit::Limit;

        Ok(self
            .blocked(
                Limit::FailedLoginsByAccountAndIp,
                &failed_login_key(email, ip),
            )
            .await?
            || self
                .blocked(Limit::FailedLoginsByAccount, &account_key(email))
                .await?)
    }
}

pub async fn lock_out_account_everywhere(limits: &super::RateLimits, email: &str) {
    use std::net::{IpAddr, Ipv4Addr};

    let other_ip = |last| Some(IpAddr::V4(Ipv4Addr::new(198, 51, 100, last)));
    let max = super::Limit::FailedLoginsByAccount.rule().max;
    for last in 0..u8::try_from(max).unwrap() {
        let taken = limits
            .take_login_attempt(email, other_ip(last), super::Browser::Unknown)
            .await
            .unwrap();
        assert!(taken);
    }
    assert!(limits.login_blocked(email, other_ip(255)).await.unwrap());
}
