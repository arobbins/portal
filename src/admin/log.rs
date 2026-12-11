use std::net::IpAddr;

use serde_json::{Value, json};
use sqlx::PgConnection;

use super::log_action::AdminLogAction;
use super::queries::{LogTarget, NewLogEntry, query_insert_admin_log};
use crate::user::events::{EventSource, NewAccountEvent, query_insert_account_event};
use crate::user::model::User;

pub async fn log_admin_action(
    admin: Option<&User>,
    action: AdminLogAction,
    target: &User,
    ip: Option<IpAddr>,
    tx: &mut PgConnection,
) -> Result<(), sqlx::Error> {
    let entry = NewLogEntry {
        admin_public_id: admin.map(|admin| admin.public_id.as_str()),
        admin_email: admin.map(|admin| admin.email.as_str()),
        action,
        target: LogTarget::Account {
            public_id: &target.public_id,
            email: &target.email,
        },
        ip: ip.map(|ip| ip.to_string()),
    };
    query_insert_admin_log(&entry, &mut *tx).await?;
    let Some(kind) = action.event_kind() else {
        return Ok(());
    };
    let (source, detail) = event_source(admin, target);
    let event = NewAccountEvent {
        source: &source,
        kind,
        detail: &detail,
        ip,
    };
    query_insert_account_event(&event, &mut *tx).await
}

fn event_source(admin: Option<&User>, target: &User) -> (EventSource, Value) {
    match admin {
        Some(admin) => (
            EventSource::admin(target.id),
            json!({ "admin": admin.public_id }),
        ),
        None => (EventSource::console(target.id), json!({})),
    }
}

pub async fn log_admin_action_about(
    admin: &User,
    action: AdminLogAction,
    subject: &str,
    ip: Option<IpAddr>,
    tx: &mut PgConnection,
) -> Result<(), sqlx::Error> {
    let entry = NewLogEntry {
        admin_public_id: Some(&admin.public_id),
        admin_email: Some(&admin.email),
        action,
        target: LogTarget::Subject(subject),
        ip: ip.map(|ip| ip.to_string()),
    };
    query_insert_admin_log(&entry, tx).await
}
