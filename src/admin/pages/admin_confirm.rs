use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, page, route,
    },
    runtime::signal,
    view::{View, attributes, view},
};

use super::admin_access::{
    ADMIN_IDLE_LIMIT, admin_caller, admin_destination, take_return_to, unlock_admin,
};
use crate::action::ActionProblem;
use crate::admin::actions::{ConfirmAdmin, confirm_admin};
use crate::auth::pages::passkey_proof::with_passkey_proof;
use crate::auth::pages::reauth_field::reauth_field;
use crate::auth::reauth::ReauthProblem;
use crate::components::button::{ButtonType, button};
use crate::components::form::{FormVariant, form, form_actions, form_error};
use crate::components::icon::IconName;
use crate::components::panel::{PanelMark, panel, panel_header, panel_text};
use crate::site::page_title;
use crate::web::{env, failure, redisplay, session};

pub const UNLOCK_HEADING: &str = "Confirm it's you";
pub const UNLOCK_MARK: PanelMark<'static> = PanelMark::Icon(IconName::Shield);

pub fn unlock_intro() -> String {
    format!(
        "You're opening the admin area. It locks again after {} minutes without activity.",
        ADMIN_IDLE_LIMIT.whole_minutes()
    )
}

#[page("/admin/confirm", with(Metadata::new().title(page_title(UNLOCK_HEADING))))]
pub async fn admin_confirm_page(cx: &Cx) -> Result<impl View> {
    admin_caller(cx)?;
    let problem = failure::<ReauthProblem>(cx);
    let action = href!(admin_confirm_submit).resolve(cx);
    let is_submitting = signal(cx, || false);
    let intro = unlock_intro();

    Ok(view! {
        <section class="l-contain">
            panel(
                panel_header(
                    heading: UNLOCK_HEADING,
                    mark: Some(UNLOCK_MARK),
                    panel_text((intro))
                )
                form(
                    variant: FormVariant::Panel,
                    submitting: Some(&is_submitting),
                    attrs: attributes! { method="post" action=(action) },
                    reauth_field(id: "admin-confirm-password")
                    if let Some(problem) = problem {
                        form_error((problem.message()))
                    }
                    form_actions(
                        button(
                            button_type: ButtonType::Submit,
                            busy: $(is_submitting.get()),
                            "Continue"
                        )
                    )
                )
            )
        </section>
    })
}

#[route(POST "/admin/confirm")]
pub async fn admin_confirm_submit(cx: &Cx, Form(input): Form<ConfirmAdmin>) -> Result<SeeOther> {
    let caller = admin_caller(cx)?;
    let outcome = with_passkey_proof(cx, &caller.user, async |env, proof| {
        confirm_admin(env, &caller, &input, proof).await
    })
    .await?;

    match outcome {
        Ok(()) => {
            let session = session(cx)?;
            unlock_admin(&session, &caller.user, env(cx).now()).await?;
            let next = take_return_to(&session).await?;
            Ok(see_other(admin_destination(next)))
        }
        Err(error) => {
            let problem = error.for_browser()?;
            let path = href!(admin_confirm_page).resolve(cx);
            Err(redisplay(path, problem))
        }
    }
}
