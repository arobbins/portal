use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        error::{SeeOther, see_other},
        page, path_param, request, route,
    },
    runtime::signal,
    view::{View, ViewExt, attributes, component, view},
};

use crate::account::tabs::AccountPage;
use crate::action::{ActionProblem, page_status};
use crate::auth::actions::{ConfirmEmailProblem, confirm_email_change, pending_email_change};
use crate::auth::pages::expired_link::expired_link;
use crate::auth::session::{current_device, current_user, stay_signed_in};
use crate::auth::token_purpose::TokenPurpose;
use crate::components::button::{ButtonType, button};
use crate::components::form::{FormVariant, form, form_actions, form_error};
use crate::components::notice::notice;
use crate::components::panel::{panel, panel_header, panel_text};
use crate::components::tone::Tone;
use crate::flash::{Flash, set_flash};
use crate::site::page_title;
use crate::web::{app, env, failure, redisplay, session};

path_param!(token);

#[page(
    "/confirm-email/{token}",
    with(Metadata::new().title(page_title("Confirm your new email")))
)]
pub async fn confirm_email_page(cx: &Cx) -> Result<impl View> {
    let Some(pending) = pending_email_change(&env(cx), token(cx)).await? else {
        return Ok(view! { spent_link() }.boxed());
    };
    let problem = failure::<ConfirmEmailProblem>(cx);
    let signed_in_as = current_user(cx)
        .filter(|user| user.id != pending.user_id)
        .map(|user| user.email.clone());

    Ok(view! {
        confirm_email_form(
            new_email: &pending.new_email,
            signed_in_as: signed_in_as.as_deref(),
            problem: problem
        )
    }
    .boxed())
}

#[component]
async fn spent_link(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        expired_link(
            panel_text(
                "This confirmation link is invalid or has already been used. Links work once and expire after "
                (TokenPurpose::EmailChange.lifetime_text())
                "."
            )
            panel_text("To get a new one, change your email again from your profile.")
        )
    })
}

#[component]
async fn confirm_email_form(
    cx: &Cx,
    new_email: &str,
    signed_in_as: Option<&str>,
    problem: Option<ConfirmEmailProblem>,
) -> Result<impl View> {
    let is_submitting = signal(cx, || false);
    let action = request::uri(cx).path().to_string();

    Ok(view! {
        <section class="l-contain">
            panel(
                if let Some(problem) = problem {
                    (page_status(problem))
                }
                panel_header(
                    heading: "Confirm your new email",
                    panel_text(
                        "From now on you'll sign in with "
                        <strong>(new_email)</strong>
                        "."
                    )
                )
                if let Some(other) = signed_in_as {
                    notice(
                        tone: Tone::Info,
                        <p>
                            "You're signed in as "
                            <strong>(other)</strong>
                            ". This link changes the email of a different account; you'll stay signed in."
                        </p>
                    )
                }
                form(
                    submitting: Some(&is_submitting),
                    variant: FormVariant::Panel,
                    attrs: attributes! { method="post" action=(&action) },
                    if let Some(problem) = problem {
                        form_error((problem.message()))
                    }
                    form_actions(
                        button(
                            button_type: ButtonType::Submit,
                            busy: $(is_submitting.get()),
                            "Confirm email"
                        )
                    )
                )
            )
        </section>
    })
}

#[route(POST "/confirm-email/{token}")]
pub async fn confirm_email_submit(cx: &Cx) -> Result<SeeOther> {
    let session = session(cx)?;
    let keep = match current_user(cx) {
        Some(_) => current_device(&session).await?,
        None => None,
    };
    match confirm_email_change(&env(cx), token(cx), keep.as_deref()).await? {
        Ok(user) => {
            let signed_in = current_user(cx).map(|signed_in| signed_in.id);
            if signed_in == Some(user.id) {
                stay_signed_in(app(cx), &session, &user).await?;
            }
            let flash = match signed_in {
                Some(id) if id != user.id => Flash::OtherEmailChanged,
                _ => Flash::EmailChanged,
            };
            set_flash(&session, flash).await?;
            Ok(see_other(AccountPage::Profile.path()))
        }
        Err(problem) => Err(redisplay(request::uri(cx).path(), problem)),
    }
}
