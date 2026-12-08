use schemars::JsonSchema;
use serde::Deserialize;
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
    view::{View, attributes, component, view},
};

use crate::action::{ActionProblem, page_status};
use crate::auth::session::sign_in;
use crate::components::button::{ButtonType, ButtonVariant, button};
use crate::components::form::{
    Autocomplete, FormVariant, form, form_actions, form_error, form_field,
};
use crate::components::panel::{panel, panel_header, panel_text};
use crate::devices::lifecycle::SignInMethod;
use crate::passkeys::pages::passkey_setup::after_password_sign_in;
use crate::routes::LOGIN_PATH;
use crate::site::page_title;
use crate::two_factor::actions::{CODE_FIELD, SecondFactorProblem, verify_second_factor};
use crate::two_factor::challenge::pending_user;
use crate::web::{env, failure, redisplay, session};

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SecondFactor {
    #[serde(default)]
    pub code: String,
}

#[page(
    "/login/two-factor",
    with(Metadata::new().title(page_title("Two-factor authentication")))
)]
pub async fn two_factor_page(cx: &Cx) -> Result<impl View> {
    if pending_user(&env(cx), &session(cx)?).await?.is_none() {
        return Err(see_other(LOGIN_PATH).into());
    }
    let problem = failure::<SecondFactorProblem>(cx);
    Ok(view! {
        <section class="l-contain">
            panel(
                if let Some(problem) = problem {
                    (page_status(problem))
                }
                panel_header(
                    heading: "Enter your code",
                    panel_text(
                        "Open your authenticator app and enter the 6-digit code for this account. No phone? Enter one of your recovery codes."
                    )
                )
                code_form(problem: problem)
            )
        </section>
    })
}

#[component]
async fn code_form(cx: &Cx, problem: Option<SecondFactorProblem>) -> Result<impl View> {
    let is_submitting = signal(cx, || false);

    Ok(view! {
        form(
            submitting: Some(&is_submitting),
            variant: FormVariant::Panel,
            attrs: attributes! { method="post" action=(href!(two_factor_submit)) },
            form_field(
                label: "Code",
                id: "two-factor-code",
                name: CODE_FIELD,
                autocomplete: Some(Autocomplete::OneTimeCode),
                required: true,
                invalid: problem.is_some(),
                attrs: attributes! { autofocus="" autocapitalize="off" spellcheck="false" }
            )
            if let Some(problem) = problem {
                form_error((problem.message()))
            }
            form_actions(
                button(
                    button_type: ButtonType::Submit,
                    busy: $(is_submitting.get()),
                    "Verify code"
                )
                button(
                    variant: ButtonVariant::Secondary,
                    href: Some(LOGIN_PATH),
                    "Cancel"
                )
            )
        )
    })
}

#[route(POST "/login/two-factor")]
pub async fn two_factor_submit(cx: &Cx, Form(input): Form<SecondFactor>) -> Result<SeeOther> {
    let env = env(cx);
    let session = session(cx)?;
    let Some(user) = pending_user(&env, &session).await? else {
        return Ok(see_other(LOGIN_PATH));
    };

    match verify_second_factor(&env, &user, &input.code).await? {
        Ok(()) => {
            sign_in(cx, &session, &user, SignInMethod::Password).await?;
            Ok(see_other(
                after_password_sign_in(cx, &session, &user).await?,
            ))
        }
        Err(problem) => Err(redisplay(href!(two_factor_page).resolve(cx), problem)),
    }
}
