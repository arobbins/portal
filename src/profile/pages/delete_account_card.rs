use topcoat::{
    Result,
    context::Cx,
    router::href,
    runtime::{Signal, signal},
    view::{View, attributes, component, view},
};

use super::delete_routes::{delete_account_js, delete_account_submit};
use crate::account::tabs::AccountSection;
use crate::action::browser_caller;
use crate::auth::actions::CONFIRMATION_FIELD;
use crate::auth::pages::login::login_page;
use crate::auth::pages::reauth_field::reauth_field;
use crate::auth::password::CURRENT_PASSWORD_FIELD;
use crate::billing::subscription_to_cancel;
use crate::components::button::{ButtonSize, ButtonVariant, button};
use crate::components::form::{
    DialogForm, ModalSubmit, ModalSuccess, dialog_opener, form_field, form_group, modal_form,
};
use crate::components::notice::notice;
use crate::components::property_list::property;
use crate::components::tone::Tone;
use crate::data_export::pages::export_card::{ExportDrafts, export_first_prompt};
use crate::flash::Flash;
use crate::web::env;

pub(super) const DELETE_MODAL: &str = "delete-account-dialog";
const UNREACHABLE: &str = "We couldn't delete your account. Please try again.";

pub struct DeleteDrafts {
    confirmation: Signal<String>,
    password: Signal<String>,
}

impl DeleteDrafts {
    pub fn new(cx: &Cx) -> Self {
        Self {
            confirmation: signal(cx, String::new),
            password: signal(cx, String::new),
        }
    }
}

#[component]
pub async fn delete_account_row(
    cx: &Cx,
    form: &DialogForm,
    drafts: &DeleteDrafts,
) -> Result<impl View> {
    let DeleteDrafts {
        confirmation,
        password,
    } = drafts;
    let section = AccountSection::DeleteAccount;

    Ok(view! {
        property(
            name: section.label(),
            id: Some(section.anchor()),
            description: Some(
                "Permanently delete your account, passkeys and API tokens. This happens right away and can't be undone.",
            ),
            button(
                variant: ButtonVariant::Danger,
                size: ButtonSize::Sm,
                attrs: dialog_opener(
                    cx,
                    form,
                    DELETE_MODAL,
                    &[&form.blank, confirmation, password],
                ),
                "Delete account"
            )
        )
    })
}

#[component]
pub async fn delete_account_dialog(
    cx: &Cx,
    form: &DialogForm,
    drafts: &DeleteDrafts,
    export: (&DialogForm, &ExportDrafts),
    toast: &Signal<String>,
) -> Result<impl View> {
    let (export_form, export_drafts) = export;
    let DeleteDrafts {
        confirmation,
        password,
    } = drafts;
    let login = href!(login_page).resolve(cx);
    let cancelled = cancelled_subscription(cx).await?;
    let submit = ModalSubmit {
        procedure: delete_account_js,
        action: href!(delete_account_submit).resolve(cx),
        label: "Delete account",
        success_toast: Flash::AccountDeleted.name(),
        unreachable: UNREACHABLE,
    };

    Ok(view! {
        modal_form(
            id: DELETE_MODAL,
            heading: "Delete account",
            form: form,
            toast: toast,
            submit: submit,
            args: $((confirmation.get(), password.get())),
            variant: ButtonVariant::Danger,
            on_success: ModalSuccess::Navigate(&login),
            form_group(
                notice(
                    tone: Tone::Error,
                    "Your account, passkeys and API tokens are deleted right away. This can't be undone."
                    if let Some(cancelled) = &cancelled {
                        " "
                        (cancelled.as_str())
                    }
                )
            )
            export_first_prompt(
                from_modal: DELETE_MODAL,
                form: export_form,
                drafts: export_drafts
            )
            confirmation_field(form: form, confirmation: confirmation)
            reauth_field(
                id: "delete-account-password",
                attrs: form.input(cx, CURRENT_PASSWORD_FIELD, password)
            )
        )
    })
}

async fn cancelled_subscription(cx: &Cx) -> Result<Option<String>> {
    let plan = match browser_caller(cx) {
        Some(caller) => subscription_to_cancel(&env(cx), &caller).await?,
        None => None,
    };
    Ok(plan.map(|plan| format!("Your {plan} subscription is cancelled now, with no refund.")))
}

#[component]
async fn confirmation_field(
    cx: &Cx,
    form: &DialogForm,
    confirmation: &Signal<String>,
) -> Result<impl View> {
    Ok(view! {
        form_field(
            label: "Type DELETE to confirm",
            id: "delete-account-confirmation",
            name: CONFIRMATION_FIELD,
            required: true,
            attrs: attributes! {
                autofocus=""
                autocomplete="off"
                autocapitalize="characters"
                spellcheck="false"
                (form.input(cx, CONFIRMATION_FIELD, confirmation))
            }
        )
    })
}
