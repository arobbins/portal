use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

use super::forms::example_form_fields;
use super::styleguide_section;
use crate::components::button::{ButtonType, ButtonVariant, button};
use crate::components::confirm_dialog::confirm_dialog;
use crate::components::form::{form, form_actions};
use crate::components::icon::IconName;
use crate::components::modal::{modal, open_modal_button};
use crate::components::panel::PanelMark;

const CONFIRM_ID: &str = "styleguide-confirm";
const MARKED_ID: &str = "styleguide-marked-modal";

#[component]
pub async fn modal_section(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        styleguide_section(
            title: "Modals",
            <div class="p-styleguide__row">
                open_modal_button(modal_id: "styleguide-modal", "Open modal")
                open_modal_button(modal_id: MARKED_ID, "Open modal with a mark")
                open_modal_button(
                    modal_id: CONFIRM_ID,
                    variant: ButtonVariant::Danger,
                    "Delete account"
                )
            </div>
            modal(
                id: "styleguide-modal",
                heading: "Update profile",
                form(
                    example_form_fields(id_prefix: "styleguide-modal-form")
                    form_actions(button(button_type: ButtonType::Submit, "Submit"))
                )
            )
            modal(
                id: MARKED_ID,
                heading: "Open modal with a mark",
                mark: Some(PanelMark::Icon(IconName::Shield)),
                intro: "A mark and an intro centre the heading, for a dialog that is one task.",
                form(
                    example_form_fields(id_prefix: "styleguide-marked-modal-form")
                    form_actions(button(button_type: ButtonType::Submit, "Submit"))
                )
            )
            confirm_dialog(
                id: CONFIRM_ID,
                heading: "Delete your account?",
                confirm_label: "Delete account",
                <p>
                    "This permanently deletes your account, passkeys and data. You can't undo this."
                </p>
            )
        )
    })
}
