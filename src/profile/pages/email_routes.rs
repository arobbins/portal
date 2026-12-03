use serde::{Deserialize, Serialize};
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        route,
    },
    runtime::procedure,
};

use crate::account::tabs::AccountPage;
use crate::action::{ActionResult, Caller, FieldError, browser_caller, require_browser_caller};
use crate::auth::actions::{ChangeEmail, ChangeEmailProblem, request_email_change};
use crate::auth::reauth::{return_passkey_proof, take_passkey_proof};
use crate::flash::{Flash, set_flash};
use crate::web::{env, session};

const EMAIL_CHANGE_FAILED: &str = "email_change_failed";

#[derive(Serialize, Deserialize)]
pub(super) struct EmailChangeFailure {
    pub problem: ChangeEmailProblem,
    pub new_email: String,
}

#[procedure]
pub(super) async fn send_email_change_link(
    cx: &Cx,
    new_email: String,
    current_password: String,
) -> Result<Result<String, FieldError>> {
    let Some(caller) = browser_caller(cx) else {
        return Ok(Err(FieldError::session_expired()));
    };
    let input = ChangeEmail {
        new_email,
        current_password,
    };

    match change_email(cx, &caller, &input).await? {
        Ok(()) => Ok(Ok(String::new())),
        Err(error) => Ok(Err(FieldError::of(error.for_browser()?))),
    }
}

#[route(POST "/account/email/change")]
pub async fn change_email_submit(cx: &Cx, Form(input): Form<ChangeEmail>) -> Result<SeeOther> {
    let caller = require_browser_caller(cx)?;

    let session = session(cx)?;
    match change_email(cx, &caller, &input).await? {
        Ok(()) => set_flash(&session, Flash::EmailChangeSent).await?,
        Err(error) => {
            let problem = error.for_browser()?;
            let new_email = input.new_email;
            let failure = EmailChangeFailure { problem, new_email };
            session.insert(EMAIL_CHANGE_FAILED, failure).await?;
        }
    }
    Ok(see_other(AccountPage::Profile.path()))
}

async fn change_email(
    cx: &Cx,
    caller: &Caller,
    input: &ChangeEmail,
) -> ActionResult<(), ChangeEmailProblem> {
    let env = env(cx);
    let session = session(cx)?;
    let passkey = take_passkey_proof(&session, &caller.user, env.now()).await?;
    let outcome = request_email_change(&env, caller, input, passkey).await?;
    if outcome.is_err() {
        return_passkey_proof(&session, passkey).await?;
    }
    Ok(outcome)
}

pub(super) async fn take_email_change_failure(cx: &Cx) -> Result<Option<EmailChangeFailure>> {
    Ok(session(cx)?.remove(EMAIL_CHANGE_FAILED).await?)
}
