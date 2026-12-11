use topcoat::{
    Result,
    context::Cx,
    router::{StatusCode, href},
    view::{View, attributes, component, view},
};

use super::authorize_route::{DECISION_FIELD, DENY, authorize_submit};
use super::signed_in_as::signed_in_as;
use crate::action::ID_FIELD;
use crate::components::button::{ButtonType, ButtonVariant, button};
use crate::components::form::{FormVariant, form, form_actions};
use crate::components::panel::{PanelMark, panel, panel_header, panel_text};
use crate::routes::PRICING_PATH;

pub const UPGRADE_HEADING: &str = "Connected apps need Pro";

pub fn upgrade_explanation(client_name: &str) -> String {
    format!("Upgrade to Pro to connect AI assistants such as {client_name} to your account.")
}

#[component]
pub async fn upgrade_needed(
    cx: &Cx,
    request: &str,
    client_name: &str,
    account: &str,
) -> Result<impl View> {
    let action = href!(authorize_submit).resolve(cx);
    let explanation = upgrade_explanation(client_name);

    Ok(view! {
        (StatusCode::FORBIDDEN)
        <section class="l-contain">
            panel(
                panel_header(
                    heading: UPGRADE_HEADING,
                    mark: Some(PanelMark::Connection(client_name)),
                    panel_text((explanation.as_str()))
                )
                form(
                    variant: FormVariant::Panel,
                    attrs: attributes! { method="post" action=(action.as_str()) },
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
                )
                signed_in_as(account: account)
            )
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
