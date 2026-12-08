use std::convert::Infallible;

use super::{ActivityView, RECENT_ACTIVITY_LIMIT};
use crate::action::{ActionResult, Caller, authorize};
use crate::env::Env;
use crate::oauth::actions::list_connected_apps;
use crate::oauth::app_label;
use crate::permission::Permission;
use crate::user::event_history::query_list_recent_account_events_of_connection;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppActivity {
    pub label: String,
    pub entries: Vec<ActivityView>,
}

pub async fn list_app_activity(
    env: &Env<'_>,
    caller: &Caller,
    connection: &str,
) -> ActionResult<Option<AppActivity>, Infallible> {
    authorize!(caller.require(Permission::ViewActivity));
    let connections = match list_connected_apps(env, caller).await? {
        Ok(connections) => connections,
        Err(error) => return Ok(Err(error)),
    };
    let Some(app) = connections.into_iter().find(|app| app.id == connection) else {
        return Ok(Ok(None));
    };

    let events = query_list_recent_account_events_of_connection(
        caller.owner_id(),
        &app.id,
        RECENT_ACTIVITY_LIMIT,
        env.db(),
    )
    .await?;
    Ok(Ok(Some(AppActivity {
        label: app_label(&app.name, &app.return_host),
        entries: events.into_iter().map(ActivityView::of).collect(),
    })))
}
