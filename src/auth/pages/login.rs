use topcoat::{
    Result,
    context::{Cx, try_context},
    metadata::Metadata,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, page, request, route,
    },
    runtime::signal,
    view::{View, attributes, component, view},
};

use super::switch_link::switch_link;
use crate::action::{ActionProblem, page_status};
use crate::auth::actions::{
    EMAIL_FIELD, PasswordSignIn, SignIn, SignInProblem, sign_in_with_password,
};
use crate::auth::handoff::{handoff_param, remember_handoff, with_handoff};
use crate::auth::pages::register::register_page;
use crate::auth::pages::reset_request::reset_request_page;
use crate::auth::password::PASSWORD_FIELD;
use crate::auth::session::{redirect_signed_in_users, sign_in};
use crate::components::button::{ButtonType, ButtonVariant, button};
use crate::components::form::{
    Autocomplete, FormVariant, InputType, LabelLink, form, form_actions, form_error, form_field,
};
use crate::components::panel::{panel, panel_header};
use crate::devices::known::known_device_token;
use crate::devices::lifecycle::SignInMethod;
use crate::flash::{Flash, flash_toast, flash_toasts, take_flash};
use crate::passkeys::pages::passkey_setup::after_password_sign_in;
use crate::site::page_title;
use crate::two_factor::challenge::{begin_second_factor, end_second_factor};
use crate::two_factor::pages::challenge_page::two_factor_page;
use crate::web::{env, redisplay, session};

const PASSKEY_ERROR_ID: &str = "passkey-error";
const FLASHES: &[Flash] = &[Flash::AccountDeleted];

struct LoginFailed {
    email: String,
    problem: SignInProblem,
}

#[page("/login", with(Metadata::new().title(page_title("Sign in"))))]
pub async fn login_page(cx: &Cx) -> Result<impl View> {
    redirect_signed_in_users(cx)?;
    let session = session(cx)?;
    end_second_factor(&session).await?;
    let handoff = handoff_param(cx);
    let register_href = with_handoff(&href!(register_page).resolve(cx), handoff.as_ref());
    remember_handoff(&env(cx), &session, handoff).await?;

    let flash = take_flash(cx, FLASHES).await?;
    let toast = flash_toast(cx, flash);
    let failed = try_context::<LoginFailed>(cx);
    let email = failed.map(|failed| failed.email.clone());
    let problem = failed.map(|failed| failed.problem);

    Ok(view! {
        <section class="l-contain">
            if let Some(problem) = problem {
                (page_status(problem))
            }
            flash_toasts(toast: &toast, flashes: FLASHES)
            panel(
                panel_header(heading: "Sign in")
                login_form(email: email.as_deref(), problem: problem)
                passkey_sign_in()
                switch_link(
                    prompt: "Don't have an account yet? ",
                    href: &register_href,
                    label: "Register"
                )
            )
        </section>
    })
}

#[component]
async fn login_form(
    cx: &Cx,
    email: Option<&str>,
    problem: Option<SignInProblem>,
) -> Result<impl View> {
    let is_submitting = signal(cx, || false);
    let invalid_credentials = problem == Some(SignInProblem::InvalidCredentials);
    let reset_href = href!(reset_request_page).resolve(cx);

    Ok(view! {
        form(
            submitting: Some(&is_submitting),
            variant: FormVariant::Panel,
            attrs: attributes! { method="post" action=(href!(login_submit)) },
            form_field(
                label: "Email",
                id: "email",
                autocomplete: Some(Autocomplete::UsernameWebauthn),
                name: EMAIL_FIELD,
                input_type: InputType::Email,
                placeholder: Some("Enter email"),
                value: email,
                invalid: invalid_credentials
            )
            form_field(
                label: "Password",
                id: "password",
                autocomplete: Some(Autocomplete::CurrentPassword),
                name: PASSWORD_FIELD,
                input_type: InputType::Password,
                placeholder: Some("Enter password"),
                invalid: invalid_credentials,
                label_link: Some(
                    LabelLink { href: &reset_href, text: "Forgot password?" },
                )
            )
            if let Some(problem) = problem {
                form_error((problem.message()))
            }
            form_actions(
                button(
                    button_type: ButtonType::Submit,
                    busy: $(is_submitting.get()),
                    "Sign in"
                )
            )
        )
    })
}

#[component]
async fn passkey_sign_in(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <div class="p-auth__passkey u-needs-js">
            <p class="p-auth__passkey-divider">"or"</p>
            button(
                variant: ButtonVariant::Secondary,
                attrs: attributes! { data-passkey-login="" },
                "Sign in with a passkey"
            )
            form_error(id: Some(PASSKEY_ERROR_ID), hidden: true, "")
        </div>
        <p class="p-auth__passkey-note u-without-js">
            "Signing in with a passkey needs JavaScript."
        </p>
    })
}

#[route(POST "/login")]
pub async fn login_submit(cx: &Cx, Form(input): Form<SignIn>) -> Result<SeeOther> {
    let known_device = known_device_token(request::headers(cx));
    match sign_in_with_password(&env(cx), &input, known_device.as_deref()).await? {
        Ok(PasswordSignIn::NeedsCode(user)) => {
            let now = env(cx).now();
            begin_second_factor(&session(cx)?, &user, now).await?;
            Ok(see_other(href!(two_factor_page).resolve(cx)))
        }
        Ok(PasswordSignIn::SignedIn(user)) => {
            let session = session(cx)?;
            sign_in(cx, &session, &user, SignInMethod::Password).await?;
            Ok(see_other(
                after_password_sign_in(cx, &session, &user).await?,
            ))
        }
        Err(problem) => Err(redisplay(
            href!(login_page).resolve(cx),
            LoginFailed {
                email: input.email,
                problem,
            },
        )),
    }
}
