use serde_json::json;
use sqlx::{PgConnection, PgExecutor};

use crate::account::tabs::AccountSection;
use crate::env::Env;
use crate::ids::UserId;
use crate::jobs::enqueue;
use crate::mail::SendEmail;
use crate::passkeys::emails::{Removal, passkeys_removed_email};
use crate::passkeys::queries::{query_delete_all_passkeys, query_list_passkey_names};
use crate::user::events::{AccountEventKind, EventSource, record_event};
use crate::user::model::User;

pub async fn passkey_names(
    user_id: UserId,
    db: impl PgExecutor<'_>,
) -> Result<Vec<String>, sqlx::Error> {
    query_list_passkey_names(user_id, db).await
}

pub async fn remove_every_passkey(
    env: &Env<'_>,
    source: &EventSource,
    user: &User,
    tx: &mut PgConnection,
) -> topcoat::Result<()> {
    let removed = query_delete_all_passkeys(user.id, &mut *tx).await?;
    if removed.is_empty() {
        return Ok(());
    }
    for passkey in &removed {
        let detail = json!({ "passkey": passkey.public_id, "name": passkey.name });
        let kind = AccountEventKind::PasskeyRemoved;
        record_event(env, source, kind, detail, &mut *tx).await?;
    }
    let names: Vec<&str> = removed
        .iter()
        .map(|passkey| passkey.name.as_str())
        .collect();
    let passkeys_url = env.app.url(&AccountSection::Passkeys.path());
    let removal = Removal::ByPasswordReset {
        passkeys_url: &passkeys_url,
    };
    let notice = passkeys_removed_email(&user.email, &names, removal);
    enqueue(&SendEmail(notice), &mut *tx).await?;
    Ok(())
}
