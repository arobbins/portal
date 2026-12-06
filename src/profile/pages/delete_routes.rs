use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, route,
    },
    runtime::procedure,
};

use crate::account::tabs::AccountPage;
use crate::action::{ActionResult, Caller, FieldError, browser_caller, require_browser_caller};
use crate::auth::actions::{DeleteAccount, DeleteAccountProblem, delete_account};
use crate::auth::pages::login::login_page;
use crate::auth::pages::passkey_proof::with_passkey_proof;
use crate::flash::{Flash, set_flash};
use crate::web::{failure, redisplay, session};

#[procedure]
pub(super) async fn delete_account_js(
    cx: &Cx,
    confirmation: String,
    current_password: String,
) -> Result<Result<String, FieldError>> {
    let Some(caller) = browser_caller(cx) else {
        return Ok(Err(FieldError::session_expired()));
    };
    let input = DeleteAccount {
        confirmation,
        current_password,
    };

    match remove_account(cx, &caller, &input).await? {
        Ok(()) => Ok(Ok(String::new())),
        Err(error) => Ok(Err(FieldError::of(error.for_browser()?))),
    }
}

#[route(POST "/account/user/delete")]
pub async fn delete_account_submit(cx: &Cx, Form(input): Form<DeleteAccount>) -> Result<SeeOther> {
    let caller = require_browser_caller(cx)?;

    match remove_account(cx, &caller, &input).await? {
        Ok(()) => Ok(see_other(href!(login_page).resolve(cx))),
        Err(error) => {
            let problem = error.for_browser()?;
            Err(redisplay(AccountPage::Profile.path(), problem))
        }
    }
}

async fn remove_account(
    cx: &Cx,
    caller: &Caller,
    input: &DeleteAccount,
) -> ActionResult<(), DeleteAccountProblem> {
    let outcome = with_passkey_proof(cx, &caller.user, async |env, proof| {
        delete_account(env, caller, input, proof).await
    })
    .await?;
    if outcome.is_ok() {
        let session = session(cx)?;
        session.flush().await?;
        set_flash(&session, Flash::AccountDeleted).await?;
    }
    Ok(outcome)
}

pub(super) fn delete_account_problem(cx: &Cx) -> Option<DeleteAccountProblem> {
    failure::<DeleteAccountProblem>(cx)
}
