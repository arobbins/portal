use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, page, path_param, route,
    },
    view::{View, ViewExt, component, view},
};

use crate::auth::actions::LinkPasswordProblem;
use crate::auth::actions::{NewPassword, link_is_valid, link_payload, set_password_from_link};
use crate::auth::handoff::{Handoff, keep_handoff_alive, remember_handoff};
use crate::auth::pages::expired_link::expired_link;
use crate::auth::pages::link_password_failure::link_password_failed;
use crate::auth::pages::new_password_form::new_password_form;
use crate::auth::pages::register::register_page;
use crate::auth::session::sign_in;
use crate::auth::token_purpose::TokenPurpose;
use crate::components::panel::{panel, panel_header, panel_text};
use crate::devices::lifecycle::SignInMethod;
use crate::flash::{Flash, set_flash};
use crate::passkeys::pages::passkey_setup::after_password_sign_in;
use crate::site::page_title;
use crate::web::{env, failure, session};

const PURPOSE: TokenPurpose = TokenPurpose::EmailVerification;

path_param!(token);

#[page(
    "/verify-email/{token}",
    with(Metadata::new().title(page_title("Set your password")))
)]
pub async fn verify_email_page(cx: &Cx) -> Result<impl View> {
    if !link_is_valid(&env(cx), PURPOSE, token(cx)).await? {
        return Ok(view! { used_up_link() }.boxed());
    }

    keep_handoff_alive(&env(cx), link_handoff(cx).await?.as_ref()).await?;
    let problem = failure::<LinkPasswordProblem>(cx);

    Ok(view! {
        <section class="l-contain">
            panel(
                panel_header(
                    heading: "Set your password",
                    panel_text(
                        "Your email is almost confirmed. Choose a password to finish setting up your account."
                    )
                )
                new_password_form(submit_label: "Set password", problem: problem)
            )
        </section>
    }
    .boxed())
}

#[component]
async fn used_up_link(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        expired_link(
            panel_text(
                "This confirmation link is invalid or has already been used. Links work once and expire after "
                (PURPOSE.lifetime_text())
                "."
            )
            panel_text(
                "To get a new one, "
                <a href=(href!(register_page).resolve(cx))>"register again"</a>
                " with the same email."
            )
        )
    })
}

async fn link_handoff(cx: &Cx) -> Result<Option<Handoff>> {
    let payload = link_payload(&env(cx), PURPOSE, token(cx)).await?;
    Ok(payload.as_deref().and_then(Handoff::from_payload))
}

#[route(POST "/verify-email/{token}")]
pub async fn set_password_submit(cx: &Cx, Form(input): Form<NewPassword>) -> Result<SeeOther> {
    let handoff = link_handoff(cx).await?;
    match set_password_from_link(&env(cx), PURPOSE, token(cx), &input).await? {
        Ok(user) => {
            let session = session(cx)?;
            sign_in(cx, &session, &user, SignInMethod::NewAccount).await?;
            if handoff.is_none() {
                set_flash(&session, Flash::EmailConfirmed).await?;
            }
            remember_handoff(&env(cx), &session, handoff).await?;
            Ok(see_other(
                after_password_sign_in(cx, &session, &user).await?,
            ))
        }
        Err(problem) => Err(link_password_failed(cx, problem)),
    }
}
