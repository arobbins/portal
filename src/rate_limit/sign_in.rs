use std::net::IpAddr;

use sqlx::PgConnection;

use super::key::{account_key, failed_login_key};
use super::limit::Limit;
use super::queries::{query_delete_newest_rate_limit_hit, query_delete_rate_limit_hits};
use super::{Browser, RateLimits};

impl RateLimits {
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
}
