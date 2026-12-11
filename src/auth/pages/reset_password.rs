use topcoat::{
    Result,
    context::{Cx, try_context},
    metadata::Metadata,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, page, path_param, route,
    },
    view::{View, ViewExt, component, view},
};

use super::link_password_failure::{CodeUsedUpLink, link_password_failed_with};
use super::reset_request::reset_request_page;
use crate::action::{ActionProblem, page_status};
use crate::auth::actions::{
    LinkPasswordProblem, LinkState, NewPassword, link_state, set_password_from_link,
};
use crate::auth::pages::expired_link::expired_link;
use crate::auth::pages::new_password_form::new_password_form;
use crate::auth::session::sign_in;
use crate::auth::token_purpose::TokenPurpose;
use crate::components::panel::{panel, panel_header, panel_text};
use crate::devices::lifecycle::SignInMethod;
use crate::flash::{Flash, set_flash};
use crate::routes::ACCOUNT_PATH;
use crate::site::page_title;
use crate::web::{env, failure, session};

const PURPOSE: TokenPurpose = TokenPurpose::PasswordReset;

#[derive(Debug, Clone, Copy)]
struct ResetFailure {
    problem: LinkPasswordProblem,
    remove_passkeys: bool,
}

path_param!(token);

#[page(
    "/reset-password/{token}",
    with(Metadata::new().title(page_title("Choose a new password")))
)]
pub async fn choose_password_page(cx: &Cx) -> Result<impl View> {
    if try_context::<CodeUsedUpLink>(cx).is_some() {
        return Ok(view! { used_up_link(after_wrong_code: true) }.boxed());
    }
    let LinkState::Valid {
        asks_code,
        passkeys,
    } = link_state(&env(cx), PURPOSE, token(cx)).await?
    else {
        return Ok(view! { used_up_link(after_wrong_code: false) }.boxed());
    };

    Ok(view! {
        choose_password_panel(
            asks_code: asks_code,
            passkeys: &passkeys,
            failed: failure::<ResetFailure>(cx)
        )
    }
    .boxed())
}

#[component]
async fn choose_password_panel(
    cx: &Cx,
    asks_code: bool,
    passkeys: &[String],
    failed: Option<ResetFailure>,
) -> Result<impl View> {
    let problem = failed.map(|failed| failed.problem);
    let remove_passkeys =
        (!passkeys.is_empty()).then(|| failed.is_none_or(|failed| failed.remove_passkeys));
    let passkey_note = format!(
        "Your passkeys: {}. Passkeys still sign in after a reset unless you remove them.",
        passkeys.join(", ")
    );

    Ok(view! {
        <section class="l-contain">
            panel(
                if let Some(problem) = problem {
                    (page_status(problem))
                }
                panel_header(
                    heading: "Choose a new password",
                    panel_text(
                        "Choosing a new password signs you out on every other device."
                    )
                    if remove_passkeys.is_some() {
                        panel_text((passkey_note.as_str()))
                    }
                )
                new_password_form(
                    submit_label: "Reset password",
                    problem: problem,
                    asks_code: asks_code,
                    remove_passkeys: remove_passkeys
                )
            )
        </section>
    })
}

#[component]
async fn used_up_link(cx: &Cx, after_wrong_code: bool) -> Result<impl View> {
    let message = if after_wrong_code {
        LinkPasswordProblem::WrongCode.message().to_string()
    } else {
        format!(
            "This reset link is invalid or has already been used. Links work once and expire after {}.",
            PURPOSE.lifetime_text()
        )
    };

    Ok(view! {
        expired_link(
            panel_text((message.as_str()))
            panel_text(
                <a href=(href!(reset_request_page).resolve(cx))>"Request a new link"</a>
            )
        )
    })
}

#[route(POST "/reset-password/{token}")]
pub async fn choose_password_submit(cx: &Cx, Form(input): Form<NewPassword>) -> Result<SeeOther> {
    match set_password_from_link(&env(cx), PURPOSE, token(cx), &input).await? {
        Ok(user) => {
            let session = session(cx)?;
            sign_in(cx, &session, &user, SignInMethod::PasswordReset).await?;
            set_flash(&session, Flash::PasswordReset).await?;
            Ok(see_other(ACCOUNT_PATH))
        }
        Err(problem) => {
            let failure = ResetFailure {
                problem,
                remove_passkeys: input.remove_passkeys,
            };
            Err(link_password_failed_with(cx, problem, failure))
        }
    }
}
