use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, not_found, see_other},
        route,
    },
};

use crate::account::tabs::AccountSection;
use crate::action::require_browser_caller;
use crate::auth::pages::passkey_proof::with_passkey_proof;
use crate::flash::{Flash, set_flash};
use crate::passkeys::actions::{
    RemovePasskey, RemovePasskeyProblem, RenamePasskey, RenamePasskeyProblem, remove_passkey,
    rename_passkey,
};
use crate::web::{env, failure, redisplay, session};

#[route(POST "/account/passkeys/rename")]
pub async fn rename_passkey_submit(cx: &Cx, Form(input): Form<RenamePasskey>) -> Result<SeeOther> {
    let caller = require_browser_caller(cx)?;

    match rename_passkey(&env(cx), &caller, &input).await? {
        Ok(()) => {
            set_flash(&session(cx)?, Flash::PasskeyRenamed).await?;
            Ok(see_other(AccountSection::Passkeys.path()))
        }
        Err(error) => match error.for_browser()? {
            RenamePasskeyProblem::NotFound => Err(not_found().into()),
            problem => Err(redisplay(AccountSection::Passkeys.page().path(), problem)),
        },
    }
}

#[route(POST "/account/passkeys/remove")]
pub async fn remove_passkey_submit(cx: &Cx, Form(input): Form<RemovePasskey>) -> Result<SeeOther> {
    let caller = require_browser_caller(cx)?;
    let outcome = with_passkey_proof(cx, &caller.user, async |env, proof| {
        remove_passkey(env, &caller, &input, proof).await
    })
    .await?;

    if let Err(error) = outcome {
        return match error.for_browser()? {
            RemovePasskeyProblem::NotFound => Err(not_found().into()),
            problem => Err(redisplay(AccountSection::Passkeys.page().path(), problem)),
        };
    }
    set_flash(&session(cx)?, Flash::PasskeyRemoved).await?;

    Ok(see_other(AccountSection::Passkeys.path()))
}

pub fn rename_problem(cx: &Cx) -> Option<RenamePasskeyProblem> {
    failure::<RenamePasskeyProblem>(cx)
}

pub fn remove_problem(cx: &Cx) -> Option<RemovePasskeyProblem> {
    failure::<RemovePasskeyProblem>(cx)
}
