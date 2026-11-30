use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{error::not_found, href, page, path_param},
    view::{View, component, view},
};

use super::admin_access::require_admin;
use super::admin_shell::admin_shell;
use super::user_actions::user_actions_card;
use super::user_routes::admin_action_problem;
use super::user_view::{listed_status, role_label, status_label, terms_line};
use super::users_page::admin_users_page;
use crate::action::ActionProblem;
use crate::activity::pages::activity_card::activity_list;
use crate::admin::actions::{TargetUser, UserOverview, get_user};
use crate::admin::sections::AdminSection;
use crate::components::card::{CardHeadingLevel, card, card_body, card_header};
use crate::components::notice::notice;
use crate::components::property_list::{PropertyTag, property, property_list};
use crate::components::tone::Tone;
use crate::deliverability::model::EmailDelivery;
use crate::flash::{Flash, flash_toast, flash_toasts, take_flash};
use crate::site::page_title;
use crate::utils::count;
use crate::web::env;

path_param!(pub id);

const FLASHES: &[Flash] = &[
    Flash::UserDisabled,
    Flash::UserEnabled,
    Flash::UserSignedOut,
    Flash::VerificationResent,
];

#[page("/admin/users/{id}", with(Metadata::new().title(page_title("User"))))]
pub async fn admin_user_page(cx: &Cx) -> Result<impl View> {
    let caller = require_admin(cx).await?;
    let target = TargetUser {
        id: id(cx).to_string(),
    };
    let Ok(overview) = get_user(&env(cx), &caller, &target).await? else {
        return Err(not_found().into());
    };
    let problem = admin_action_problem(cx);
    let toast = flash_toast(cx, take_flash(cx, FLASHES).await?);
    let is_self = overview.user.id == caller.user.id;
    let back = href!(admin_users_page).resolve(cx);

    Ok(view! {
        admin_shell(
            user: caller.user.as_ref(),
            section: AdminSection::Users,
            <a class="p-admin__back" href=(back)>"All users"</a>
            <h2 class="p-admin__user-name">(overview.user.name.as_str())</h2>
            if let Some(problem) = problem {
                notice(tone: Tone::Error, (problem.message()))
            }
            account_card(overview: &overview)
            newsletters_card(overview: &overview)
            billing_card(overview: &overview)
            terms_card(overview: &overview)
            user_actions_card(user: &overview.user, is_self: is_self)
            card(
                card_header(title: "Recent activity", level: CardHeadingLevel::H3)
                card_body(activity_list(activity: &overview.activity))
            )
            flash_toasts(toast: &toast, flashes: FLASHES)
        )
    })
}

#[component]
async fn account_card(cx: &Cx, overview: &UserOverview) -> Result<impl View> {
    let user = &overview.user;
    let (status, tone) = status_label(listed_status(user));
    let status_tags = vec![PropertyTag::new(status, tone)];
    let counts = &overview.counts;
    let security = [
        count(counts.passkeys, "passkey", "passkeys"),
        count(counts.devices, "signed-in device", "signed-in devices"),
        count(counts.api_tokens, "API token", "API tokens"),
    ]
    .join(" · ");
    let zone = crate::auth::session::viewer_zone(cx);
    let joined = zone.date(counts.created_at);
    let delivery = match overview.email_delivery {
        EmailDelivery::Ok => "Email delivery: OK".to_string(),
        EmailDelivery::Bouncing { since } => {
            format!("Email delivery: Bouncing since {}", zone.date(since))
        }
        EmailDelivery::ReportedAsSpam { since } => {
            format!(
                "Email delivery: Reported as spam since {}",
                zone.date(since)
            )
        }
    };

    Ok(view! {
        card(
            card_header(title: "Account", level: CardHeadingLevel::H3)
            card_body(
                property_list(
                    property(
                        name: "Email",
                        description: Some(user.email.as_str()),
                        detail: Some(delivery.as_str())
                    )
                    property(name: "Status", tags: &status_tags)
                    property(name: "Role", description: Some(role_label(user.role)))
                    property(name: "Joined", description: Some(joined.as_str()))
                    property(name: "Security", description: Some(security.as_str()))
                    property(
                        name: "User id",
                        description: Some(user.public_id.as_str())
                    )
                )
            )
        )
    })
}

#[component]
async fn billing_card(cx: &Cx, overview: &UserOverview) -> Result<impl View> {
    let billing = &overview.billing;
    let plan = format!("Plan: {}", billing.plan_name);
    let status = format!("Status: {}", billing.status.label());

    Ok(view! {
        card(
            card_header(title: "Billing", level: CardHeadingLevel::H3)
            card_body(
                <p>(plan.as_str())</p>
                " "
                <p>(status.as_str())</p>
                " "
                if let Some(url) = &billing.stripe_url {
                    <p>
                        <a
                            href=(url.as_str())
                            target="_blank"
                            rel="noopener noreferrer"
                        >
                            "Open in Stripe"
                        </a>
                    </p>
                }
            )
        )
    })
}

#[component]
async fn terms_card(cx: &Cx, overview: &UserOverview) -> Result<impl View> {
    let zone = crate::auth::session::viewer_zone(cx);
    let line = terms_line(overview.terms.as_ref(), &zone);

    Ok(view! {
        card(
            card_header(title: "Terms and privacy", level: CardHeadingLevel::H3)
            card_body(<p>(line.as_str())</p>)
        )
    })
}

#[component]
async fn newsletters_card(cx: &Cx, overview: &UserOverview) -> Result<impl View> {
    Ok(view! {
        card(
            card_header(title: "Newsletters", level: CardHeadingLevel::H3)
            card_body(
                property_list(
                    #[key(newsletter.as_str())]
                    for (newsletter, on) in overview.newsletters.iter().copied() {
                        property(
                            name: newsletter.label(),
                            description: Some(
                                if on { "Subscribed" } else { "Not subscribed" },
                            )
                        )
                    }
                )
            )
        )
    })
}
