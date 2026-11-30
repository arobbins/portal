use topcoat::{
    Result,
    context::{Cx, try_context},
    router::href,
    runtime::signal,
    view::{View, ViewExt, attributes, component, view},
};

use super::delivery_routes::{FROM_FIELD, ReactivationFailed, reactivate_email_submit};
use crate::account::tabs::AccountPage;
use crate::action::{Caller, ForPage, browser_caller, page_status};
use crate::components::button::{ButtonSize, ButtonType, ButtonVariant, button};
use crate::components::form::form;
use crate::components::notice::notice;
use crate::components::toaster::{NO_TOAST, toaster};
use crate::components::tone::Tone;
use crate::deliverability::actions::get_email_delivery;
use crate::deliverability::model::EmailDelivery;
use crate::flash::{Flash, take_flash};
use crate::profile::pages::change_email_link;
use crate::web::env;

const FLASHES: &[Flash] = &[Flash::EmailReactivated];

fn message(delivery: EmailDelivery, email: &str, failed: bool) -> Option<String> {
    match delivery {
        EmailDelivery::Ok => None,
        EmailDelivery::Bouncing { .. } if failed => Some(format!(
            "We couldn't reactivate {email}. Try changing your email instead."
        )),
        EmailDelivery::Bouncing { .. } => Some(format!(
            "Emails to {email} are bouncing, so you may miss sign-in alerts and other messages."
        )),
        EmailDelivery::ReportedAsSpam { .. } => Some(format!(
            "Emails to {email} were reported as spam, so we've stopped sending optional emails."
        )),
    }
}

async fn load(cx: &Cx, caller: &Caller) -> Result<(EmailDelivery, Option<Flash>)> {
    let delivery = get_email_delivery(&env(cx), caller).await?.for_page()?;
    let flash = take_flash(cx, FLASHES).await?;
    Ok((delivery, flash))
}

#[component]
pub async fn email_delivery_notice(cx: &Cx, page: AccountPage) -> Result<impl View> {
    let Some(caller) = browser_caller(cx) else {
        return Ok(view! {}.boxed());
    };
    let (delivery, flash) = Box::pin(load(cx, &caller)).await?;
    let failure = try_context::<ReactivationFailed>(cx).map(|failed| failed.problem);
    let toast_name = flash.map_or(NO_TOAST, Flash::name);
    let toast = signal(cx, move || toast_name.to_string());
    let email = caller.user.email.as_str();
    let reactivated = format!("We'll send to {email} again.");
    let text = message(delivery, email, failure.is_some());
    let can_retry = matches!(delivery, EmailDelivery::Bouncing { .. });
    let action = href!(reactivate_email_submit).resolve(cx);
    let from = page.path();
    let change_link = change_email_link();

    Ok(view! {
        if let Some(problem) = failure {
            (page_status(problem))
        }
        if let Some(text) = &text {
            <div class="p-account__delivery">
                notice(
                    tone: Tone::Warning,
                    <div class="p-account__delivery-body">
                        <p>(text.as_str())</p>
                        <div class="p-account__delivery-actions">
                            button(
                                variant: ButtonVariant::Secondary,
                                size: ButtonSize::Sm,
                                href: Some(change_link.as_str()),
                                "Change email"
                            )
                            if can_retry {
                                form(
                                    attrs: attributes! { method="post" action=(action.as_str()) },
                                    <input
                                        type="hidden"
                                        name=(FROM_FIELD)
                                        value=(from.as_str())
                                    />
                                    button(
                                        variant: ButtonVariant::Secondary,
                                        size: ButtonSize::Sm,
                                        button_type: ButtonType::Submit,
                                        "Try again"
                                    )
                                )
                            }
                        </div>
                    </div>
                )
            </div>
        }
        toaster(
            toast: &toast,
            name: Flash::EmailReactivated.name(),
            tone: Tone::Success,
            (reactivated.as_str())
        )
    }
    .boxed())
}
