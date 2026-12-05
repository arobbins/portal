use topcoat::{
    Result,
    context::Cx,
    runtime::{Signal, shard, signal},
    view::{View, ViewExt, component, view},
};

use super::checkout_pending::{checkout_pending, clear_checkout_pending, take_checkout_returned};
use super::confirmation_modal::confirmation_modal;
use super::payment_confirmation::{Arrival, Confirmation, plan_arrived};
use super::plan_actions::manage_billing_button;
use super::plan_includes::plan_includes;
use super::routes::take_billing_problem;
use crate::account::tabs::AccountSection;
use crate::action::{ForPage, browser_caller};
use crate::billing::actions::{Billing, BillingPage, BillingStatus, get_billing};
use crate::components::button::{ButtonSize, ButtonVariant, button};
use crate::components::card::{card, card_body, card_header};
use crate::components::notice::notice;
use crate::components::tone::Tone;
use crate::flash::{Flash, flash_toast, take_flash};
use crate::routes::PRICING_PATH;
use crate::time_zone::Zone;
use crate::web::{env, session};

const FLASHES: &[Flash] = &[Flash::CheckoutCancelled];
pub const NOT_SET_UP: &str = "Billing isn't set up yet.";
const PAYMENT_RECEIVED: &str = "Payment received. Your plan will update in a moment.";
const STATUS_PREFIX: &str = "Status:";

fn status_tone(status: BillingStatus) -> Tone {
    match status {
        BillingStatus::Free => Tone::Neutral,
        BillingStatus::Active => Tone::Success,
        BillingStatus::Cancelling => Tone::Warning,
        BillingStatus::PastDue => Tone::Error,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaymentWait {
    None,
    Waiting,
    Arrived,
}

#[component]
pub async fn plan_page(cx: &Cx) -> Result<impl View> {
    let cancelled = take_flash(cx, FLASHES).await?;
    let problem = take_billing_problem(cx).await?;
    let returned = take_checkout_returned(&session(cx)?).await?;
    let confirmation = Confirmation::new(cx, flash_toast(cx, None));

    Ok(view! {
        <div class="p-account__sub-page-content">
            if let Some(problem) = problem {
                <div role="alert">notice(tone: Tone::Error, (problem.message))</div>
            }
            if let Some(flash) = cancelled {
                <div role="status">notice(tone: Tone::Info, (flash.message()))</div>
            }
            your_plan(
                stage: confirmation.stage.clone(),
                waited: confirmation.waited.clone(),
                arrival: confirmation.arrival.clone(),
                toast: confirmation.toast.clone()
            )
            if returned {
                confirmation_modal(confirmation: &confirmation)
            }
        </div>
    }
    .boxed())
}

#[shard]
async fn your_plan(
    cx: &Cx,
    stage: Signal<String>,
    waited: Signal<bool>,
    arrival: Signal<Arrival>,
    toast: Signal<String>,
) -> Result<impl View> {
    let Some(caller) = browser_caller(cx) else {
        return Ok(
            view! { <p>"Your session has ended. Sign in again to see your plan."</p> }.boxed(),
        );
    };
    let billing = get_billing(&env(cx), &caller).await?.for_page()?;
    let wait = payment_wait(cx, &billing).await?;
    let checks = signal(cx, || 0u32);
    let _ = checks.get();
    let zone = caller.user.zone();
    let confirmation = Confirmation {
        stage,
        waited,
        arrival,
        toast,
    };

    Ok(view! {
        if wait == PaymentWait::Arrived {
            plan_arrived(confirmation: &confirmation, billing: &billing, zone: &zone)
        }
        plan_card(
            billing: &billing,
            zone: &zone,
            waiting: wait == PaymentWait::Waiting,
            checks: &checks
        )
    }
    .boxed())
}

#[component]
async fn plan_card(
    cx: &Cx,
    billing: &Billing,
    zone: &Zone,
    waiting: bool,
    checks: &Signal<u32>,
) -> Result<impl View> {
    let subscribed = billing.configured && billing.status != BillingStatus::Free;

    Ok(view! {
        card(
            id: Some(AccountSection::YourPlan.anchor()),
            card_header(
                title: AccountSection::YourPlan.label(),
                status: billing.configured.then(
                    || (billing.status.label(), status_tone(billing.status)),
                ),
                status_prefix: Some(STATUS_PREFIX),
                if subscribed {
                    manage_billing_button(from: BillingPage::Plan)
                } else if billing.configured {
                    button(
                        variant: ButtonVariant::Secondary,
                        size: ButtonSize::Sm,
                        href: Some(PRICING_PATH),
                        "See plans"
                    )
                }
            )
            card_body(
                if waiting {
                    payment_received(checks: checks)
                }
                plan_summary(billing: billing, zone: zone)
                if billing.configured {
                    plan_includes(plan: &billing.plan, always_titled: true)
                }
            )
        )
    }
    .boxed())
}

#[component]
async fn plan_summary(cx: &Cx, billing: &Billing, zone: &Zone) -> Result<impl View> {
    Ok(view! {
        if !billing.configured {
            <p>(NOT_SET_UP)</p>
        } else if billing.status != BillingStatus::Free {
            subscription_details(billing: billing, zone: zone)
        } else {
            <h3 class="p-billing__plan-name">(billing.plan_name.as_str())</h3>
        }
    })
}

async fn payment_wait(cx: &Cx, billing: &Billing) -> Result<PaymentWait> {
    let session = session(cx)?;
    if !checkout_pending(&session, env(cx).now()).await? {
        return Ok(PaymentWait::None);
    }
    if billing.status == BillingStatus::Free {
        return Ok(PaymentWait::Waiting);
    }
    clear_checkout_pending(&session).await?;
    Ok(PaymentWait::Arrived)
}

#[component]
async fn payment_received(cx: &Cx, checks: &Signal<u32>) -> Result<impl View> {
    Ok(view! {
        <div role="status">notice(tone: Tone::Info, (PAYMENT_RECEIVED))</div>
        <span
            class="p-billing__poll"
            aria-hidden="true"
            @animationiteration=$(|_e| checks.increment())
        ></span>
    })
}

#[component]
async fn subscription_details(cx: &Cx, billing: &Billing, zone: &Zone) -> Result<impl View> {
    let name = billing.plan_name.as_str();
    let next = match (billing.ends_at, billing.renews_at) {
        (Some(ends), _) => Some(format!("Ends {}, then you're on Free.", zone.date(ends))),
        (None, Some(renews)) => Some(format!("Renews {}", zone.date(renews))),
        (None, None) => None,
    };
    let failed = (billing.status == BillingStatus::PastDue)
        .then(|| format!("Your last payment failed. Update your card to keep {name}."));

    Ok(view! {
        if let Some(warning) = &failed {
            <div role="alert">notice(tone: Tone::Warning, (warning.as_str()))</div>
        }
        <h3 class="p-billing__plan-name">(name)</h3>
        if let Some(next) = &next {
            <p class="p-billing__next">(next.as_str())</p>
        }
    })
}

#[cfg(test)]
mod tests;
