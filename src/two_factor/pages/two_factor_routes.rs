use topcoat::{
    Result,
    context::{Cx, try_context},
    router::{
        content::Form,
        error::{SeeOther, see_other},
        route,
    },
};

use crate::account::tabs::AccountSection;
use crate::action::{ActionError, require_browser_caller};
use crate::auth::pages::passkey_proof::with_passkey_proof;
use crate::flash::{Flash, set_flash};
use crate::two_factor::actions::{
    ConfirmTwoFactorChange, EnableTwoFactor, TwoFactorProblem, disable_two_factor,
    enable_two_factor, regenerate_recovery_codes,
};
use crate::web::{redisplay, session};

pub struct RecoveryCodesShown {
    pub codes: Vec<String>,
}

pub struct TwoFactorFailed {
    pub problem: TwoFactorProblem,
    pub secret: Option<String>,
}

pub fn two_factor_failure(cx: &Cx) -> Option<&TwoFactorFailed> {
    try_context::<TwoFactorFailed>(cx)
}

pub fn shown_recovery_codes(cx: &Cx) -> Option<&RecoveryCodesShown> {
    try_context::<RecoveryCodesShown>(cx)
}

fn page() -> String {
    AccountSection::TwoFactor.page().path()
}

fn failed(error: ActionError<TwoFactorProblem>, secret: Option<String>) -> Result<SeeOther> {
    let problem = error.for_browser()?;
    Err(redisplay(page(), TwoFactorFailed { problem, secret }))
}

#[route(POST "/account/two-factor/enable")]
pub async fn enable_two_factor_submit(
    cx: &Cx,
    Form(input): Form<EnableTwoFactor>,
) -> Result<SeeOther> {
    let caller = require_browser_caller(cx)?;
    let outcome = with_passkey_proof(cx, &caller.user, async |env, proof| {
        enable_two_factor(env, &caller, &input, proof).await
    })
    .await?;

    match outcome {
        Ok(codes) => Err(redisplay(page(), RecoveryCodesShown { codes })),
        Err(error) => failed(error, Some(input.secret)),
    }
}

#[route(POST "/account/two-factor/recovery-codes")]
pub async fn regenerate_recovery_codes_submit(
    cx: &Cx,
    Form(input): Form<ConfirmTwoFactorChange>,
) -> Result<SeeOther> {
    let caller = require_browser_caller(cx)?;
    let outcome = with_passkey_proof(cx, &caller.user, async |env, proof| {
        regenerate_recovery_codes(env, &caller, &input, proof).await
    })
    .await?;

    match outcome {
        Ok(codes) => Err(redisplay(page(), RecoveryCodesShown { codes })),
        Err(error) => failed(error, None),
    }
}

#[route(POST "/account/two-factor/disable")]
pub async fn disable_two_factor_submit(
    cx: &Cx,
    Form(input): Form<ConfirmTwoFactorChange>,
) -> Result<SeeOther> {
    let caller = require_browser_caller(cx)?;
    let outcome = with_passkey_proof(cx, &caller.user, async |env, proof| {
        disable_two_factor(env, &caller, &input, proof).await
    })
    .await?;

    match outcome {
        Ok(()) => {
            set_flash(&session(cx)?, Flash::TwoFactorDisabled).await?;
            Ok(see_other(page()))
        }
        Err(error) => failed(error, None),
    }
}
