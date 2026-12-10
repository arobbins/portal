use serde_json::json;

use super::{ConfirmTwoFactorChange, TwoFactorProblem, replace_recovery_codes};
use crate::action::{ActionResult, Caller, authorize, fail};
use crate::auth::reauth::{PasskeyProof, check_reauth};
use crate::env::Env;
use crate::permission::Permission;
use crate::two_factor::queries::query_lock_two_factor;
use crate::user::events::{AccountEventKind, EventSource, record_event};

pub async fn regenerate_recovery_codes(
    env: &Env<'_>,
    caller: &Caller,
    input: &ConfirmTwoFactorChange,
    passkey: Option<PasskeyProof>,
) -> ActionResult<Vec<String>, TwoFactorProblem> {
    authorize!(caller.require(Permission::ManageTwoFactor));
    if let Err(problem) = check_reauth(env, &caller.user, &input.current_password, passkey).await? {
        return fail(TwoFactorProblem::Reauth(problem));
    }

    let mut tx = env.db().begin().await?;
    if !query_lock_two_factor(caller.user.id, &mut *tx).await? {
        return fail(TwoFactorProblem::NotOn);
    }
    let codes = replace_recovery_codes(caller.user.id, &mut tx).await?;
    let source = EventSource::of(caller);
    record_event(
        env,
        &source,
        AccountEventKind::RecoveryCodesRegenerated,
        json!({}),
        &mut *tx,
    )
    .await?;
    tx.commit().await?;

    Ok(Ok(codes))
}
