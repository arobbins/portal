use topcoat::{
    Result,
    context::{Cx, try_context},
    metadata::Metadata,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, page, route,
    },
    runtime::signal,
    view::{View, attributes, component, view},
};

use super::link_sent::{link_sent_notice, remember_link_sent_to, take_link_sent_to};
use super::switch_link::switch_link;
use crate::action::{ActionProblem, page_status};
use crate::auth::actions::{
    EMAIL_FIELD, RequestPasswordReset, ResetRequestProblem, request_password_reset,
};
use crate::auth::pages::login::login_page;
use crate::auth::session::redirect_signed_in_users;
use crate::auth::token_purpose::TokenPurpose;
use crate::components::button::{ButtonType, button};
use crate::components::form::{
    Autocomplete, FormVariant, InputType, form, form_actions, form_error, form_field,
};
use crate::components::panel::{panel, panel_header, panel_text};
use crate::flash::{Flash, set_flash, take_flash};
use crate::site::page_title;
use crate::web::{env, redisplay, session};

const FLASHES: &[Flash] = &[Flash::ResetLinkSent];

struct ResetRequestFailed {
    email: String,
    problem: ResetRequestProblem,
}

#[page("/reset-password", with(Metadata::new().title(page_title("Reset password"))))]
pub async fn reset_request_page(cx: &Cx) -> Result<impl View> {
    redirect_signed_in_users(cx)?;

    let flash = take_flash(cx, FLASHES).await?;
    let failed = try_context::<ResetRequestFailed>(cx);
    let email = failed.map(|failed| failed.email.clone());
    let problem = failed.map(|failed| failed.problem);
    let sent_to = match flash {
        Some(_) => take_link_sent_to(cx).await?,
        None => None,
    };
    let sent_after = format!(
        ", we sent it a link to choose a new password. It expires in {}.",
        TokenPurpose::PasswordReset.lifetime_text()
    );
    let reset_href = href!(reset_request_page).resolve(cx);
    let login_href = href!(login_page).resolve(cx);

    Ok(view! {
        <section class="l-contain">
            panel(
                if let Some(problem) = problem {
                    (page_status(problem))
                }
                panel_header(
                    heading: "Reset password",
                    if sent_to.is_none() {
                        panel_text(
                            "Enter your email to receive a link for choosing a fancy new password."
                        )
                    }
                )
                if let Some(email) = &sent_to {
                    link_sent_notice(
                        before: "If an account exists for ",
                        email: email.as_str(),
                        after: &sent_after,
                        again_href: &reset_href
                    )
                } else {
                    reset_form(email: email.as_deref(), problem: problem)
                    switch_link(
                        prompt: "Do you remember? ",
                        href: &login_href,
                        label: "Sign in instead"
                    )
                }
            )
        </section>
    })
}

#[route(POST "/reset-password")]
pub async fn reset_request_submit(
    cx: &Cx,
    Form(input): Form<RequestPasswordReset>,
) -> Result<SeeOther> {
    match request_password_reset(&env(cx), &input).await? {
        Ok(()) => {
            let session = session(cx)?;
            set_flash(&session, Flash::ResetLinkSent).await?;
            remember_link_sent_to(&session, &input.email).await?;
            Ok(see_other(href!(reset_request_page).resolve(cx)))
        }
        Err(problem) => {
            let failed = ResetRequestFailed {
                email: input.email,
                problem,
            };
            Err(redisplay(href!(reset_request_page).resolve(cx), failed))
        }
    }
}

#[component]
async fn reset_form(
    cx: &Cx,
    email: Option<&str>,
    problem: Option<ResetRequestProblem>,
) -> Result<impl View> {
    let is_submitting = signal(cx, || false);

    Ok(view! {
        form(
            submitting: Some(&is_submitting),
            variant: FormVariant::Panel,
            attrs: attributes! { method="post" action=(href!(reset_request_submit)) },
            form_field(
                label: "Email",
                id: "email",
                autocomplete: Some(Autocomplete::Email),
                name: EMAIL_FIELD,
                input_type: InputType::Email,
                placeholder: Some("Enter email"),
                value: email,
                required: true,
                invalid: problem == Some(ResetRequestProblem::InvalidEmail)
            )
            if let Some(problem) = problem {
                form_error((problem.message()))
            }
            form_actions(
                button(
                    button_type: ButtonType::Submit,
                    busy: $(is_submitting.get()),
                    "Send reset link"
                )
            )
        )
    })
}
