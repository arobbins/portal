use std::convert::Infallible;

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::json;
use sqlx::{PgConnection, PgExecutor};

use crate::action::{
    ActionProblem, ActionResult, Caller, ProblemSpec, TooManyAttempts, authorize, fail,
};
use crate::deliverability::model::{EmailDelivery, UndeliverableReason};
use crate::deliverability::queries::{
    query_delete_email_mark, query_delete_email_mark_by_bounce, query_get_email_mark,
};
use crate::env::Env;
use crate::ids::UserId;
use crate::permission::Permission;
use crate::user::events::{AccountEventKind, DeliveryEventKind, EventSource, record_event};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(description = "The address we'll send email to again.")]
pub struct Reactivated {
    #[schemars(description = "The account's email address.")]
    pub email: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactivateProblem {
    ReportedAsSpam,
    CouldNotReactivate,
    TooMany(TooManyAttempts),
}

impl ActionProblem for ReactivateProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::ReportedAsSpam => ProblemSpec::new(
                "reported_as_spam",
                "This address reported our emails as spam, so it can't be reactivated. Change your email instead.",
            ),
            Self::CouldNotReactivate => ProblemSpec::new(
                "could_not_reactivate",
                "We couldn't reactivate this address. Try changing your email instead.",
            ),
            Self::TooMany(problem) => problem.spec(),
        }
    }
}

pub async fn get_email_delivery(
    env: &Env<'_>,
    caller: &Caller,
) -> ActionResult<EmailDelivery, Infallible> {
    authorize!(caller.require(Permission::ViewProfile));
    let mark = query_get_email_mark(caller.user.id, env.db()).await?;

    Ok(Ok(EmailDelivery::of(mark.as_ref())))
}

pub async fn reactivate_email(
    env: &Env<'_>,
    caller: &Caller,
) -> ActionResult<Reactivated, ReactivateProblem> {
    authorize!(caller.require(Permission::EditProfile));
    let done = Reactivated {
        email: caller.user.email.clone(),
    };
    let Some(mark) = query_get_email_mark(caller.user.id, env.db()).await? else {
        return Ok(Ok(done));
    };
    if mark.reason == UndeliverableReason::SpamComplaint {
        return fail(ReactivateProblem::ReportedAsSpam);
    }
    if !env.limits().allow_reactivation(caller.user.id).await? {
        return fail(ReactivateProblem::TooMany(TooManyAttempts));
    }
    let Some(postmark) = env.app.config.postmark_api.as_ref() else {
        return fail(ReactivateProblem::CouldNotReactivate);
    };
    if postmark.activate_bounce(mark.bounce_id).await.is_err() {
        return fail(ReactivateProblem::CouldNotReactivate);
    }
    let mut tx = env.db().begin().await?;
    if query_delete_email_mark_by_bounce(caller.user.id, mark.bounce_id, &mut *tx).await? {
        let kind = AccountEventKind::Delivery(DeliveryEventKind::Reactivated);
        let detail = json!({ "by": "try_again" });
        record_event(env, &EventSource::of(caller), kind, detail, &mut *tx).await?;
    }
    tx.commit().await?;

    Ok(Ok(done))
}

pub async fn follow_email_change(
    env: &Env<'_>,
    user_id: UserId,
    tx: &mut PgConnection,
) -> topcoat::Result<()> {
    if query_delete_email_mark(user_id, &mut *tx).await? {
        let kind = AccountEventKind::Delivery(DeliveryEventKind::Reactivated);
        let detail = json!({ "by": "email_change" });
        record_event(env, &EventSource::browser(user_id), kind, detail, &mut *tx).await?;
    }
    Ok(())
}

pub async fn receives_optional_email(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<bool, sqlx::Error> {
    let mark = query_get_email_mark(user_id, db).await?;
    Ok(EmailDelivery::of(mark.as_ref()).receives_optional_email())
}

pub async fn email_delivery_of(
    env: &Env<'_>,
    user_id: UserId,
) -> Result<EmailDelivery, sqlx::Error> {
    let mark = query_get_email_mark(user_id, env.db()).await?;
    Ok(EmailDelivery::of(mark.as_ref()))
}
