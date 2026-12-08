use std::convert::Infallible;

use time::OffsetDateTime;

use crate::action::{ActionResult, Caller, authorize};
use crate::env::Env;
use crate::ids::UserId;
use crate::permission::Permission;
use crate::user::event_history::{PastEvent, query_list_recent_account_events};
use crate::user::events::AccountEventKind;

pub use app::list_app_activity;
use summary::{actor, summarize, text};

mod app;
mod summary;

pub const RECENT_ACTIVITY_LIMIT: i64 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityView {
    pub summary: String,
    pub device: Option<String>,
    pub ip: Option<String>,
    pub by: Option<String>,
    pub at: OffsetDateTime,
}

pub async fn list_recent_activity(
    env: &Env<'_>,
    caller: &Caller,
) -> ActionResult<Vec<ActivityView>, Infallible> {
    authorize!(caller.require(Permission::ViewActivity));

    Ok(Ok(activity_of(env, caller.owner_id()).await?))
}

pub async fn activity_of(env: &Env<'_>, user_id: UserId) -> Result<Vec<ActivityView>, sqlx::Error> {
    let events = query_list_recent_account_events(user_id, RECENT_ACTIVITY_LIMIT, env.db()).await?;

    Ok(events.into_iter().map(ActivityView::of).collect())
}

pub async fn activity_history(
    env: &Env<'_>,
    user_id: UserId,
) -> Result<Vec<ActivityView>, sqlx::Error> {
    let events = query_list_recent_account_events(user_id, i64::MAX, env.db()).await?;

    Ok(events.into_iter().map(ActivityView::of).collect())
}

impl ActivityView {
    fn of(event: PastEvent) -> Self {
        let device = match event.kind {
            AccountEventKind::SignedIn => text(&event.detail, "name"),
            _ => None,
        };

        Self {
            summary: summarize(event.kind, &event.detail),
            device,
            ip: event.ip,
            by: actor(event.via, &event.detail),
            at: event.at,
        }
    }
}

#[cfg(test)]
mod tests;
