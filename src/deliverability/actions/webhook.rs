use serde_json::json;
use time::OffsetDateTime;
use topcoat::router::StatusCode;

use crate::deliverability::model::UndeliverableReason;
use crate::deliverability::queries::{
    NewMark, query_mark_email_undeliverable, query_record_postmark_report,
    query_update_email_mark_bounce,
};
use crate::deliverability::report::{PostmarkReport, ReportKind, parse_report};
use crate::env::Env;
use crate::ids::UserId;
use crate::user::events::{AccountEventKind, DeliveryEventKind, EventSource, record_event};
use crate::user::queries::{query_get_user_by_email, query_lock_user};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handled {
    Marked,
    Unchanged,
    UnknownAddress,
    Ignored,
    Repeated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportReply {
    Accepted(Handled),
    Unauthorized,
    BadPayload,
    NotConfigured,
}

impl ReportReply {
    pub fn status(self) -> StatusCode {
        match self {
            Self::Accepted(_) => StatusCode::OK,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::BadPayload => StatusCode::BAD_REQUEST,
            Self::NotConfigured => StatusCode::NOT_FOUND,
        }
    }
}

pub async fn receive_postmark_report(
    env: &Env<'_>,
    authorization: Option<&str>,
    payload: &[u8],
) -> topcoat::Result<ReportReply> {
    let Some(webhook) = env.app.config.postmark_webhook.as_ref() else {
        return Ok(ReportReply::NotConfigured);
    };
    if !webhook.accepts(authorization) {
        return Ok(ReportReply::Unauthorized);
    }
    let Some(report) = parse_report(payload) else {
        return Ok(ReportReply::BadPayload);
    };
    let ReportKind::Undeliverable(reason) = report.kind else {
        return Ok(ReportReply::Accepted(Handled::Ignored));
    };
    Ok(ReportReply::Accepted(mark(env, &report, reason).await?))
}

async fn mark(
    env: &Env<'_>,
    report: &PostmarkReport,
    reason: UndeliverableReason,
) -> topcoat::Result<Handled> {
    let mut tx = env.db().begin().await?;
    if !query_record_postmark_report(report.bounce_id, &mut *tx).await? {
        return Ok(Handled::Repeated);
    }
    let Some(user) = query_get_user_by_email(&report.email, &mut *tx).await? else {
        tx.commit().await?;
        return Ok(Handled::UnknownAddress);
    };
    query_lock_user(user.id, &mut *tx).await?;
    let new_mark = mark_of(report, reason, user.id, env.now());
    let changed = query_mark_email_undeliverable(&new_mark, &mut *tx).await?;
    if !changed && reason == UndeliverableReason::HardBounce {
        query_update_email_mark_bounce(user.id, report.bounce_id, &mut *tx).await?;
    }
    if changed {
        let source = EventSource::postmark(user.id);
        record_event(env, &source, event_for(reason), json!({}), &mut *tx).await?;
    }
    tx.commit().await?;

    Ok(if changed {
        Handled::Marked
    } else {
        Handled::Unchanged
    })
}

fn mark_of(
    report: &PostmarkReport,
    reason: UndeliverableReason,
    user_id: UserId,
    now: OffsetDateTime,
) -> NewMark<'_> {
    NewMark {
        user_id,
        email: &report.email,
        reason,
        bounce_id: report.bounce_id,
        reported_at: report.at.map_or(now, |at| at.min(now)),
    }
}

fn event_for(reason: UndeliverableReason) -> AccountEventKind {
    AccountEventKind::Delivery(match reason {
        UndeliverableReason::HardBounce => DeliveryEventKind::Bouncing,
        UndeliverableReason::SpamComplaint => DeliveryEventKind::ReportedAsSpam,
    })
}
