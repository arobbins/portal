use topcoat::{
    Result,
    context::{Cx, try_context},
    metadata::Metadata,
    router::{
        Body, BodyLimit, OriginPolicy, StatusCode,
        error::SeeOther,
        page, path_param,
        request::{self, Bytes, FromRequest},
        route,
    },
    runtime::signal,
    view::{View, ViewExt, attributes, component, view},
};

use crate::action::ActionProblem;
use crate::components::button::{ButtonType, ButtonVariant, button};
use crate::components::form::{FormVariant, form, form_actions};
use crate::components::panel::{panel, panel_header, panel_text};
use crate::preferences::actions::{
    TopicChoice, UnsubscribeProblem, check_unsubscribe_link, set_topic_from_link,
};
use crate::site::page_title;
use crate::web::{env, redisplay};

path_param!(token);

const MAX_BODY: usize = 4 * 1024;
const CHOICE_FIELD: &str = "choice";

struct TopicChanged(TopicChoice);

fn turns_on(payload: &[u8]) -> bool {
    url::form_urlencoded::parse(payload).any(|(name, value)| name == CHOICE_FIELD && value == "on")
}

#[page("/unsubscribe/{token}", with(Metadata::new().title(page_title("Sign-in alerts"))))]
pub async fn unsubscribe_page(cx: &Cx) -> Result<impl View> {
    let choice = match try_context::<TopicChanged>(cx) {
        Some(TopicChanged(choice)) => Ok(Some(*choice)),
        None => check_unsubscribe_link(&env(cx), token(cx))
            .await?
            .map(|_| None),
    };
    Ok(match choice {
        Err(problem) => view! { invalid_link(problem: problem) }.boxed(),
        Ok(None) => view! {
            choice_form(
                heading: "Turn off new sign-in alerts?",
                lead: "We'll stop emailing you when someone signs in from a new browser or device. You can turn them back on any time in Settings.",
                choice: "off",
                label: "Turn off alerts",
                variant: ButtonVariant::Primary
            )
        }
        .boxed(),
        Ok(Some(TopicChoice { on: false, .. })) => view! {
            choice_form(
                heading: "New sign-in alerts are off.",
                lead: "We won't email you about new sign-ins. Changed your mind?",
                choice: "on",
                label: "Turn them back on",
                variant: ButtonVariant::Secondary
            )
        }
        .boxed(),
        Ok(Some(TopicChoice { on: true, .. })) => view! {
            choice_form(
                heading: "New sign-in alerts are on.",
                lead: "We'll email you when someone signs in from a new browser or device.",
                choice: "off",
                label: "Turn off alerts",
                variant: ButtonVariant::Secondary
            )
        }
        .boxed(),
    })
}

#[component]
async fn invalid_link(cx: &Cx, problem: UnsubscribeProblem) -> Result<impl View> {
    Ok(view! {
        (StatusCode::BAD_REQUEST)
        <section class="l-contain">
            panel(
                panel_header(
                    heading: problem.message(),
                    panel_text(
                        "Use the link from your most recent email, or change your notification settings after signing in."
                    )
                )
            )
        </section>
    })
}

#[component]
async fn choice_form(
    cx: &Cx,
    heading: &str,
    lead: &str,
    choice: &str,
    label: &str,
    variant: ButtonVariant,
) -> Result<impl View> {
    let is_submitting = signal(cx, || false);
    let action = request::uri(cx).path().to_string();

    Ok(view! {
        <section class="l-contain">
            panel(
                panel_header(heading: heading, panel_text((lead)))
                form(
                    submitting: Some(&is_submitting),
                    variant: FormVariant::Panel,
                    attrs: attributes! { method="post" action=(&action) },
                    <input type="hidden" name=(CHOICE_FIELD) value=(choice) />
                    form_actions(
                        button(
                            variant: variant,
                            button_type: ButtonType::Submit,
                            busy: $(is_submitting.get()),
                            (label)
                        )
                    )
                )
            )
        </section>
    })
}

#[route(
    POST "/unsubscribe/{token}",
    with(BodyLimit::max(MAX_BODY)),
    with(OriginPolicy::dangerous_disable())
)]
pub async fn unsubscribe_submit(cx: &Cx, body: Body) -> Result<SeeOther> {
    let payload = Bytes::from_request(cx, body).await.unwrap_or_default();
    let path = request::uri(cx).path().to_string();
    match set_topic_from_link(&env(cx), token(cx), turns_on(&payload)).await? {
        Ok(choice) => Err(redisplay(path, TopicChanged(choice))),
        Err(_) => Err(redisplay(path, ())),
    }
}
