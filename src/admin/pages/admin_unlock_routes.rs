use topcoat::{Result, context::Cx, runtime::procedure};

use super::admin_access::{admin_caller, admin_destination, unlock_admin};
use crate::action::FieldError;
use crate::admin::actions::{ConfirmAdmin, confirm_admin};
use crate::auth::pages::passkey_proof::with_passkey_proof;
use crate::web::{env, session};

#[procedure]
pub(super) async fn unlock_admin_js(
    cx: &Cx,
    current_password: String,
    next: String,
) -> Result<std::result::Result<String, FieldError>> {
    let Ok(caller) = admin_caller(cx) else {
        return Ok(Err(FieldError::session_expired()));
    };
    let input = ConfirmAdmin { current_password };
    let outcome = with_passkey_proof(cx, &caller.user, async |env, proof| {
        confirm_admin(env, &caller, &input, proof).await
    })
    .await?;

    match outcome {
        Ok(()) => {
            unlock_admin(&session(cx)?, &caller.user, env(cx).now()).await?;
            Ok(Ok(admin_destination(Some(next))))
        }
        Err(error) => Ok(Err(FieldError::of(error.for_browser()?))),
    }
}
