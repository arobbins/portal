use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

use super::delete_account_card::{DeleteDrafts, delete_account_row};
use crate::components::card::{card, card_body, card_header};
use crate::components::form::DialogForm;
use crate::components::property_list::property_list;
use crate::data_export::pages::export_card::{ExportDrafts, export_row};

#[component]
pub(super) async fn data_card(
    cx: &Cx,
    forms: (&DialogForm, &DialogForm),
    drafts: (&ExportDrafts, &DeleteDrafts),
) -> Result<impl View> {
    let (export_form, delete_form) = forms;
    let (export_drafts, delete_drafts) = drafts;

    Ok(view! {
        card(
            id: Some("your-data"),
            card_header(title: "Your data")
            card_body(
                property_list(
                    export_row(form: export_form, drafts: export_drafts)
                    delete_account_row(form: delete_form, drafts: delete_drafts)
                )
            )
        )
    })
}
