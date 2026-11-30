use topcoat::{
    Result,
    context::Cx,
    router::{StatusCode, href},
    view::{View, component, view},
};

use super::authorize_page::{DECISION_FIELD, DENY, authorize_submit};
use crate::action::ID_FIELD;
use crate::components::button::{ButtonType, ButtonVariant, button};
use crate::components::form::form_actions;
use crate::layout::page_heading::page_heading;
use crate::routes::PRICING_PATH;

pub const UPGRADE_HEADING: &str = "Connected apps need Pro";

pub fn upgrade_explanation(client_name: &str) -> String {
    format!("Upgrade to Pro to connect AI assistants such as {client_name} to your account.")
}

#[component]
pub async fn upgrade_needed(cx: &Cx, request: &str, client_name: &str) -> Result<impl View> {
    let action = href!(authorize_submit).resolve(cx);
    let explanation = upgrade_explanation(client_name);

    Ok(view! {
        (StatusCode::FORBIDDEN)
        <section class="l-contain l-skinny p-authorize">
            page_heading(text: UPGRADE_HEADING)
            <p class="a-lead">(explanation.as_str())</p>
            <form method="post" action=(action.as_str())>
                <input type="hidden" name=(ID_FIELD) value=(request)>
                <input type="hidden" name=(DECISION_FIELD) value=(DENY)>
                form_actions(
                    button(href: Some(PRICING_PATH), "See plans")
                    button(
                        variant: ButtonVariant::Secondary,
                        button_type: ButtonType::Submit,
                        "Deny"
                    )
                )
            </form>
        </section>
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_explanation_names_the_app() {
        assert_eq!(
            upgrade_explanation("Claude"),
            "Upgrade to Pro to connect AI assistants such as Claude to your account."
        );
    }
}
