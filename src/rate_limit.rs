use std::net::IpAddr;

use sqlx::{PgConnection, PgPool};

mod key;
mod limit;
mod queries;
#[cfg(test)]
mod testing;
mod window;

use key::{account_key, client_and_ip_key, failed_login_key, ip_key};
use limit::Limit;
use queries::{
    query_delete_newest_rate_limit_hit, query_delete_old_rate_limit_hits,
    query_delete_rate_limit_hits,
};
#[cfg(test)]
pub use testing::*;

use crate::ids::{ApiTokenId, ConnectionId, UserId};

const RELAXED_SCALE: u32 = 1000;
pub const API_CALLS_PER_MINUTE: u32 = Limit::ApiCallsByToken.rule().max;
pub const BAD_API_TOKENS_PER_WINDOW: u32 = Limit::FailedApiAuthByIp.rule().max;
pub const BAD_API_TOKEN_WINDOW_MINUTES: u64 = Limit::FailedApiAuthByIp.rule().window_minutes;
const KEEP_HITS_FOR: time::Duration = time::Duration::days(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateLimitMode {
    Strict,
    Relaxed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Known,
    Unknown,
}

pub struct RateLimits {
    db: PgPool,
    mode: RateLimitMode,
}

impl RateLimits {
    pub fn new(db: PgPool, mode: RateLimitMode) -> Self {
        Self { db, mode }
    }

    pub async fn allow_password_submission(&self, ip: Option<IpAddr>) -> Result<bool, sqlx::Error> {
        self.allow(Limit::PasswordSubmissionsByIp, &ip_key(ip))
            .await
    }

    pub async fn allow_email_request(&self, ip: Option<IpAddr>) -> Result<bool, sqlx::Error> {
        self.allow(Limit::EmailRequestsByIp, &ip_key(ip)).await
    }

    pub async fn allow_passkey_challenge(&self, ip: Option<IpAddr>) -> Result<bool, sqlx::Error> {
        self.allow(Limit::PasskeyChallengesByIp, &ip_key(ip)).await
    }

    pub async fn allow_email_to(&self, address: &str) -> Result<bool, sqlx::Error> {
        self.allow(Limit::EmailsToAddress, &account_key(address))
            .await
    }

    pub async fn allow_security_email_to(&self, address: &str) -> Result<bool, sqlx::Error> {
        self.allow(Limit::SecurityEmailsToAddress, &account_key(address))
            .await
    }

    pub async fn allow_api_call(&self, token_id: ApiTokenId) -> Result<bool, sqlx::Error> {
        self.allow(Limit::ApiCallsByToken, &token_id.to_string())
            .await
    }

    pub async fn allow_app_call(&self, connection_id: ConnectionId) -> Result<bool, sqlx::Error> {
        self.allow(Limit::ApiCallsByApp, &connection_id.to_string())
            .await
    }

    pub async fn allow_client_registration(&self, ip: Option<IpAddr>) -> Result<bool, sqlx::Error> {
        self.allow(Limit::ClientRegistrationsByIp, &ip_key(ip))
            .await
    }

    pub async fn allow_authorization_start(&self, ip: Option<IpAddr>) -> Result<bool, sqlx::Error> {
        self.allow(Limit::AuthorizationStartsByIp, &ip_key(ip))
            .await
    }

    pub async fn allow_token_request(
        &self,
        client_id: &str,
        ip: Option<IpAddr>,
    ) -> Result<bool, sqlx::Error> {
        let key = client_and_ip_key(client_id, ip);
        Ok(self.allow(Limit::TokenRequestsByIp, &ip_key(ip)).await?
            && self.allow(Limit::TokenRequestsByClientAndIp, &key).await?)
    }

    pub async fn allow_feedback(
        &self,
        token_id: Option<ApiTokenId>,
        connection_id: Option<ConnectionId>,
        user_id: UserId,
    ) -> Result<bool, sqlx::Error> {
        let senders = [
            token_id.map(|id| (Limit::FeedbackByToken, id.to_string())),
            connection_id.map(|id| (Limit::FeedbackByConnection, id.to_string())),
        ];
        let mut tx = self.db.begin().await?;
        for (limit, id) in senders.into_iter().flatten() {
            if !self.take_slot(limit, &id, &mut tx).await? {
                return Ok(false);
            }
        }
        let taken = self
            .take_slot(Limit::FeedbackByAccount, &user_id.to_string(), &mut tx)
            .await?;
        if taken {
            tx.commit().await?;
        }
        Ok(taken)
    }

    pub async fn allow_export(&self, user_id: UserId) -> Result<bool, sqlx::Error> {
        self.allow(Limit::ExportsByAccount, &user_id.to_string())
            .await
    }

    pub async fn allow_reactivation(&self, user_id: UserId) -> Result<bool, sqlx::Error> {
        self.allow(Limit::ReactivationsByAccount, &user_id.to_string())
            .await
    }

    pub async fn allow_billing_session(&self, user_id: UserId) -> Result<bool, sqlx::Error> {
        self.allow(Limit::BillingSessionsByAccount, &user_id.to_string())
            .await
    }

    pub async fn allow_plan_list(&self, ip: Option<IpAddr>) -> Result<bool, sqlx::Error> {
        self.allow(Limit::PlanListsByIp, &ip_key(ip)).await
    }

    pub async fn login_blocked(
        &self,
        email: &str,
        ip: Option<IpAddr>,
    ) -> Result<bool, sqlx::Error> {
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

    pub async fn take_login_attempt(
        &self,
        email: &str,
        ip: Option<IpAddr>,
        browser: Browser,
    ) -> Result<bool, sqlx::Error> {
        let mut tx = self.db.begin().await?;
        let taken = self
            .take_slot(
                Limit::FailedLoginsByAccountAndIp,
                &failed_login_key(email, ip),
                &mut tx,
            )
            .await?
            && self.count_against_account(email, browser, &mut tx).await?;
        if taken {
            tx.commit().await?;
        }
        Ok(taken)
    }

    async fn count_against_account(
        &self,
        email: &str,
        browser: Browser,
        tx: &mut PgConnection,
    ) -> Result<bool, sqlx::Error> {
        let (limit, key) = (Limit::FailedLoginsByAccount, account_key(email));
        match browser {
            Browser::Unknown => self.take_slot(limit, &key, tx).await,
            Browser::Known => self.record_in(limit, &key, tx).await.map(|()| true),
        }
    }

    pub async fn clear_failed_logins(
        &self,
        email: &str,
        ip: Option<IpAddr>,
    ) -> Result<(), sqlx::Error> {
        let key = failed_login_key(email, ip);
        let mut tx = self.db.begin().await?;
        query_delete_rate_limit_hits(Limit::FailedLoginsByAccountAndIp.bucket(), &key, &mut *tx)
            .await?;
        let bucket = Limit::FailedLoginsByAccount.bucket();
        query_delete_newest_rate_limit_hit(bucket, &account_key(email), &mut *tx).await?;
        tx.commit().await
    }

    pub async fn take_second_factor_attempt(&self, email: &str) -> Result<bool, sqlx::Error> {
        self.allow(Limit::FailedSecondFactorsByAccount, &account_key(email))
            .await
    }

    pub async fn clear_failed_second_factors(&self, email: &str) -> Result<(), sqlx::Error> {
        let bucket = Limit::FailedSecondFactorsByAccount.bucket();
        query_delete_rate_limit_hits(bucket, &account_key(email), &self.db).await
    }

    pub async fn api_auth_blocked(&self, ip: Option<IpAddr>) -> Result<bool, sqlx::Error> {
        self.blocked(Limit::FailedApiAuthByIp, &ip_key(ip)).await
    }

    pub async fn forget_old_hits(&self, now: time::OffsetDateTime) -> Result<u64, sqlx::Error> {
        query_delete_old_rate_limit_hits(now - KEEP_HITS_FOR, &self.db).await
    }

    pub async fn record_failed_api_auth(&self, ip: Option<IpAddr>) -> Result<(), sqlx::Error> {
        self.record(Limit::FailedApiAuthByIp, &ip_key(ip)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn ip(last: u8) -> Option<IpAddr> {
        Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, last)))
    }

    async fn allowed_in_a_row(times: usize, check: impl AsyncFn() -> bool) -> bool {
        for _ in 0..times {
            if !check().await {
                return false;
            }
        }
        true
    }

    #[sqlx::test]
    async fn password_submissions_are_limited_per_ip(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);

        assert!(
            allowed_in_a_row(10, async || limits
                .allow_password_submission(ip(1))
                .await
                .unwrap())
            .await
        );
        assert!(!limits.allow_password_submission(ip(1)).await.unwrap());
        assert!(limits.allow_password_submission(ip(2)).await.unwrap());
    }

    #[sqlx::test]
    async fn concurrent_takes_never_pass_the_limit(db: PgPool) {
        let limits = std::sync::Arc::new(RateLimits::new(db, RateLimitMode::Strict));
        let mut takes = tokio::task::JoinSet::new();
        for _ in 0..50 {
            let limits = limits.clone();
            takes.spawn(async move { limits.allow_email_request(ip(1)).await.unwrap() });
        }

        let allowed = takes.join_all().await.into_iter().filter(|&ok| ok).count();

        assert_eq!(allowed, 5);
    }

    #[sqlx::test]
    async fn email_requests_are_limited_per_ip(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);

        assert!(
            allowed_in_a_row(5, async || limits.allow_email_request(ip(1)).await.unwrap()).await
        );
        assert!(!limits.allow_email_request(ip(1)).await.unwrap());
        assert!(limits.allow_email_request(ip(2)).await.unwrap());
    }

    #[sqlx::test]
    async fn emails_are_limited_per_address_regardless_of_case(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);

        assert!(
            allowed_in_a_row(3, async || limits
                .allow_email_to("victim@example.test")
                .await
                .unwrap())
            .await
        );
        assert!(!limits.allow_email_to("Victim@Example.test").await.unwrap());
        assert!(
            limits
                .allow_email_to("someone-else@example.test")
                .await
                .unwrap()
        );
    }

    #[sqlx::test]
    async fn security_emails_have_their_own_budget_per_address(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);
        while limits.allow_email_to("owner@example.test").await.unwrap() {}

        assert!(
            allowed_in_a_row(
                Limit::SecurityEmailsToAddress.rule().max as usize,
                async || {
                    limits
                        .allow_security_email_to("Owner@example.test")
                        .await
                        .unwrap()
                }
            )
            .await
        );
        assert!(
            !limits
                .allow_security_email_to("owner@example.test")
                .await
                .unwrap()
        );
        assert_eq!(Limit::SecurityEmailsToAddress.rule().max, 20);
    }

    #[sqlx::test]
    async fn a_refused_account_check_leaves_the_sender_budget_alone(db: PgPool) {
        let limits = RateLimits::new(db.clone(), RateLimitMode::Strict);
        for _ in 0..FEEDBACK_PER_ACCOUNT_PER_DAY {
            assert!(
                limits
                    .allow_feedback(None, None, UserId::new(1))
                    .await
                    .unwrap()
            );
        }

        assert!(
            !limits
                .allow_feedback(Some(ApiTokenId::new(5)), None, UserId::new(1))
                .await
                .unwrap()
        );
        assert!(
            !limits
                .allow_feedback(None, Some(ConnectionId::new(6)), UserId::new(1))
                .await
                .unwrap()
        );

        let sender_hits = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM rate_limit_hits WHERE bucket IN ('feedback_by_token', 'feedback_by_connection')"#
        )
        .fetch_one(&db)
        .await
        .unwrap();
        assert_eq!(sender_hits, 0);
    }

    #[sqlx::test]
    async fn five_failed_logins_block_that_account_from_that_ip(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);

        for _ in 0..5 {
            assert!(
                !limits
                    .login_blocked("owner@example.test", ip(1))
                    .await
                    .unwrap()
            );
            limits
                .take_login_attempt("owner@example.test", ip(1), Browser::Unknown)
                .await
                .unwrap();
        }

        assert!(
            limits
                .login_blocked("Owner@Example.test", ip(1))
                .await
                .unwrap()
        );
        assert!(
            !limits
                .login_blocked("owner@example.test", ip(2))
                .await
                .unwrap()
        );
        assert!(
            !limits
                .login_blocked("someone-else@example.test", ip(1))
                .await
                .unwrap()
        );
    }

    #[sqlx::test]
    async fn a_successful_login_clears_the_failures(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);
        for _ in 0..5 {
            limits
                .take_login_attempt("owner@example.test", ip(1), Browser::Unknown)
                .await
                .unwrap();
        }

        limits
            .clear_failed_logins("owner@example.test", ip(1))
            .await
            .unwrap();

        assert!(
            !limits
                .login_blocked("owner@example.test", ip(1))
                .await
                .unwrap()
        );
    }

    #[sqlx::test]
    async fn many_failures_from_many_ips_block_the_account_everywhere(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);
        for attempt in 0..50u8 {
            limits
                .take_login_attempt("owner@example.test", ip(attempt), Browser::Unknown)
                .await
                .unwrap();
        }

        assert!(
            limits
                .login_blocked("owner@example.test", ip(200))
                .await
                .unwrap()
        );
    }

    #[sqlx::test]
    async fn failures_expire_after_the_window(db: PgPool) {
        let limits = RateLimits::new(db.clone(), RateLimitMode::Strict);
        for _ in 0..5 {
            limits
                .take_login_attempt("owner@example.test", ip(1), Browser::Unknown)
                .await
                .unwrap();
        }
        sqlx::query!("UPDATE rate_limit_hits SET at = now() - interval '16 minutes'")
            .execute(&db)
            .await
            .unwrap();

        assert!(
            !limits
                .login_blocked("owner@example.test", ip(1))
                .await
                .unwrap()
        );
    }

    #[sqlx::test]
    async fn twenty_bad_api_tokens_block_that_ip_only(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);
        for _ in 0..BAD_API_TOKENS_PER_WINDOW {
            assert!(!limits.api_auth_blocked(ip(7)).await.unwrap());
            limits.record_failed_api_auth(ip(7)).await.unwrap();
        }

        assert!(limits.api_auth_blocked(ip(7)).await.unwrap());
        assert!(!limits.api_auth_blocked(ip(8)).await.unwrap());
    }

    #[sqlx::test]
    async fn api_calls_are_limited_per_token(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);

        assert!(
            allowed_in_a_row(API_CALLS_PER_MINUTE as usize, async || limits
                .allow_api_call(ApiTokenId::new(1))
                .await
                .unwrap())
            .await
        );
        assert!(!limits.allow_api_call(ApiTokenId::new(1)).await.unwrap());
        assert!(limits.allow_api_call(ApiTokenId::new(2)).await.unwrap());
    }

    #[sqlx::test]
    async fn relaxed_mode_allows_far_more_but_never_relaxes_login_lockout(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Relaxed);

        assert!(
            allowed_in_a_row(50, async || limits
                .allow_password_submission(ip(1))
                .await
                .unwrap())
            .await
        );
        for _ in 0..5 {
            limits
                .take_login_attempt("owner@example.test", ip(1), Browser::Unknown)
                .await
                .unwrap();
        }
        assert!(
            limits
                .login_blocked("owner@example.test", ip(1))
                .await
                .unwrap()
        );
    }

    #[sqlx::test]
    async fn old_hits_are_cleaned_up(db: PgPool) {
        let limits = RateLimits::new(db.clone(), RateLimitMode::Strict);
        limits.record_failed_api_auth(ip(1)).await.unwrap();
        sqlx::query!("UPDATE rate_limit_hits SET at = now() - interval '2 days'")
            .execute(&db)
            .await
            .unwrap();

        let limits = RateLimits::new(db.clone(), RateLimitMode::Strict);
        assert_eq!(
            limits
                .forget_old_hits(time::OffsetDateTime::now_utc())
                .await
                .unwrap(),
            1
        );
    }

    #[sqlx::test]
    async fn each_connected_app_has_its_own_call_budget(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);
        let busy = ConnectionId::new(1);

        assert!(
            allowed_in_a_row(API_CALLS_PER_MINUTE as usize, async || limits
                .allow_app_call(busy)
                .await
                .unwrap())
            .await
        );
        assert!(!limits.allow_app_call(busy).await.unwrap());
        assert!(limits.allow_app_call(ConnectionId::new(2)).await.unwrap());
    }

    #[sqlx::test]
    async fn a_correct_second_factor_gives_the_failed_attempts_back(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);
        let email = "two-step@example.test";

        assert!(
            allowed_in_a_row(
                Limit::FailedSecondFactorsByAccount.rule().max as usize,
                async || limits.take_second_factor_attempt(email).await.unwrap()
            )
            .await
        );
        assert!(!limits.take_second_factor_attempt(email).await.unwrap());
        limits.clear_failed_second_factors(email).await.unwrap();
        assert!(limits.take_second_factor_attempt(email).await.unwrap());
    }

    #[sqlx::test]
    async fn cleanup_forgets_only_hits_older_than_a_day(db: PgPool) {
        let limits = RateLimits::new(db, RateLimitMode::Strict);
        for last in 1..=3 {
            assert!(limits.allow_email_request(ip(last)).await.unwrap());
        }
        let now = time::OffsetDateTime::now_utc();

        assert_eq!(limits.forget_old_hits(now).await.unwrap(), 0);
        assert_eq!(
            limits
                .forget_old_hits(now + KEEP_HITS_FOR + time::Duration::minutes(1))
                .await
                .unwrap(),
            3
        );
    }

    #[test]
    fn every_limit_keeps_its_hits_in_its_own_bucket() {
        let buckets: std::collections::HashSet<_> =
            Limit::ALL.into_iter().map(Limit::bucket).collect();

        assert_eq!(buckets.len(), Limit::ALL.len());
    }
}
