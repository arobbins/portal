use topcoat::{
    Result,
    context::Cx,
    router::href,
    runtime::{Signal, signal},
    view::{View, component, view},
};

use super::export_routes::{export_data_js, export_data_submit};
use crate::account::tabs::AccountSection;
use crate::auth::pages::reauth_field::reauth_field;
use crate::auth::password::CURRENT_PASSWORD_FIELD;
use crate::components::button::{ButtonSize, ButtonVariant, button};
use crate::components::form::{
    DialogForm, LinkOpener, ModalSubmit, ModalSuccess, dialog_link_opener, dialog_opener,
    form_group, modal_form,
};
use crate::components::property_list::property;
use crate::components::toaster::NO_TOAST;

pub const EXPORT_MODAL: &str = "export-data-dialog";
const UNREACHABLE: &str = "We couldn't prepare your data. Please try again.";

pub struct ExportDrafts {
    password: Signal<String>,
}

impl ExportDrafts {
    pub fn new(cx: &Cx) -> Self {
        Self {
            password: signal(cx, String::new),
        }
    }
}

#[component]
pub async fn export_row(cx: &Cx, form: &DialogForm, drafts: &ExportDrafts) -> Result<impl View> {
    let ExportDrafts { password } = drafts;
    let section = AccountSection::ExportData;

    Ok(view! {
        property(
            name: section.label(),
            id: Some(section.anchor()),
            description: Some(
                "Download a copy of everything we keep about you, as spreadsheet (CSV) files in one ZIP.",
            ),
            button(
                variant: ButtonVariant::Secondary,
                size: ButtonSize::Sm,
                attrs: dialog_opener(cx, form, EXPORT_MODAL, &[&form.blank, password]),
                "Export data"
            )
        )
    })
}

#[component]
pub async fn export_dialog(
    cx: &Cx,
    form: &DialogForm,
    drafts: &ExportDrafts,
    toast: &Signal<String>,
) -> Result<impl View> {
    let ExportDrafts { password } = drafts;
    let submit = ModalSubmit {
        procedure: export_data_js,
        action: href!(export_data_submit).resolve(cx),
        label: "Export data",
        success_toast: NO_TOAST,
        unreachable: UNREACHABLE,
    };

    Ok(view! {
        modal_form(
            id: EXPORT_MODAL,
            heading: "Export data",
            form: form,
            toast: toast,
            submit: submit,
            args: $((password.get(),)),
            on_success: ModalSuccess::DownloadFile,
            clear: Some((&form.blank, password)),
            export_fields(form: form, drafts: drafts)
        )
    })
}

#[component]
async fn export_fields(cx: &Cx, form: &DialogForm, drafts: &ExportDrafts) -> Result<impl View> {
    let ExportDrafts { password } = drafts;

    Ok(view! {
        form_group(
            <p>
                "Confirm it's you. The file holds your sign-in history and IP addresses, so keep it somewhere safe."
            </p>
        )
        reauth_field(
            id: "export-data-password",
            attrs: form.input(cx, CURRENT_PASSWORD_FIELD, password)
        )
    })
}

#[component]
pub async fn export_first_prompt(
    cx: &Cx,
    from_modal: &str,
    form: &DialogForm,
    drafts: &ExportDrafts,
) -> Result<impl View> {
    let opener = dialog_link_opener(
        cx,
        form,
        LinkOpener {
            modal_id: EXPORT_MODAL,
            closes: Some(from_modal),
            clear: [&form.blank, &drafts.password],
            remember: None,
        },
    );

    Ok(view! {
        form_group(
            <p>
                "Want a copy first? "
                <button
                    type="button"
                    class="u-link-button"
                    command="show-modal"
                    commandfor=(EXPORT_MODAL)
                    (opener)
                >
                    "Export your data"
                </button>
            </p>
        )
    })
}
