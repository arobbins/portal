use std::convert::Infallible;

use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;

use super::queries::{
    NewTermsRecord, query_delete_terms_records, query_get_terms_record_for_version,
    query_insert_terms_record, query_list_terms_records,
};
use super::record::{TermsRecord, TermsRecordKind};
use super::version::{CURRENT_TERMS, TermsVersion};
use crate::action::{ActionResult, Caller, authorize};
use crate::data_export::utc;
use crate::env::Env;
use crate::ids::UserId;
use crate::permission::Permission;
use crate::user::events::{AccountEventKind, EventSource, TermsEventKind, record_event};
use crate::user::queries::query_get_user_by_email;
use crate::utils::count;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermsAgreement {
    pub version: String,
    pub agreed_at: i64,
}

impl TermsAgreement {
    pub fn current(env: &Env<'_>) -> Self {
        Self {
            version: CURRENT_TERMS.name(),
            agreed_at: env.now().unix_timestamp(),
        }
    }
}

pub async fn record_agreement(
    env: &Env<'_>,
    user_id: UserId,
    agreement: &TermsAgreement,
    tx: &mut PgConnection,
) -> topcoat::Result<()> {
    let Some(version) = TermsVersion::parse(&agreement.version) else {
        return Ok(());
    };
    let recorded_at =
        OffsetDateTime::from_unix_timestamp(agreement.agreed_at).unwrap_or_else(|_| env.now());
    let record = NewTermsRecord {
        user_id,
        version: version.date(),
        kind: TermsRecordKind::Agreed,
        recorded_at,
    };
    store_record(env, &record, TermsEventKind::Agreed, tx).await
}

pub async fn seed_current_agreement(
    user_id: UserId,
    at: OffsetDateTime,
    db: impl sqlx::PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    let record = NewTermsRecord {
        user_id,
        version: CURRENT_TERMS.date(),
        kind: TermsRecordKind::Agreed,
        recorded_at: at,
    };
    query_insert_terms_record(&record, db).await?;
    Ok(())
}

pub async fn note_terms_shown(env: &Env<'_>, caller: &Caller) -> ActionResult<(), Infallible> {
    authorize!(caller.require(Permission::AcknowledgeTerms));
    let record = NewTermsRecord {
        user_id: caller.owner_id(),
        version: CURRENT_TERMS.date(),
        kind: TermsRecordKind::Shown,
        recorded_at: env.now(),
    };
    let mut tx = env.db().begin().await?;
    store_record(env, &record, TermsEventKind::Shown, &mut tx).await?;
    tx.commit().await?;

    Ok(Ok(()))
}

async fn store_record(
    env: &Env<'_>,
    record: &NewTermsRecord,
    kind: TermsEventKind,
    tx: &mut PgConnection,
) -> topcoat::Result<()> {
    if !query_insert_terms_record(record, &mut *tx).await? {
        return Ok(());
    }
    let version = TermsVersion::of(record.version).name();
    let source = EventSource::browser(record.user_id);
    record_event(
        env,
        &source,
        AccountEventKind::Terms(kind),
        json!({ "version": version }),
        &mut *tx,
    )
    .await
}

pub async fn terms_notice_due(env: &Env<'_>, user_id: UserId) -> Result<bool, sqlx::Error> {
    let record =
        query_get_terms_record_for_version(user_id, CURRENT_TERMS.date(), env.db()).await?;
    Ok(record.is_none())
}

pub async fn terms_records_of(
    env: &Env<'_>,
    user_id: UserId,
) -> Result<Vec<TermsRecord>, sqlx::Error> {
    query_list_terms_records(user_id, env.db()).await
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClearedTerms {
    NoAccount,
    Cleared(Vec<TermsRecord>),
}

impl ClearedTerms {
    pub fn report(&self, email: &str) -> String {
        let records = match self {
            Self::NoAccount => return format!("No account for {email}"),
            Self::Cleared(records) if records.is_empty() => {
                return format!("No terms records for {email}");
            }
            Self::Cleared(records) => records,
        };
        let removed: Vec<String> = records
            .iter()
            .map(|record| {
                format!(
                    "{} {} on {}",
                    record.kind.verb(),
                    record.version().name(),
                    utc(record.recorded_at)
                )
            })
            .collect();
        let count = count(records.len() as i64, "terms record", "terms records");
        format!("Removed {count} for {email}: {}", removed.join("; "))
    }
}

pub async fn clear_terms(db: &PgPool, email: &str) -> Result<ClearedTerms, sqlx::Error> {
    let mut tx = db.begin().await?;
    let Some(user) = query_get_user_by_email(email, &mut *tx).await? else {
        return Ok(ClearedTerms::NoAccount);
    };
    let removed = query_delete_terms_records(user.id, &mut *tx).await?;
    tx.commit().await?;

    Ok(ClearedTerms::Cleared(removed))
}

#[cfg(test)]
mod tests;
