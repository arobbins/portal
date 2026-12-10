use topcoat::{
    Result,
    context::Cx,
    router::href,
    runtime::{Signal, signal},
    view::{View, component, view},
};

use super::admin_confirm::{UNLOCK_HEADING, UNLOCK_MARK, admin_confirm_submit, unlock_intro};
use super::admin_unlock_routes::unlock_admin_js;
use crate::auth::pages::reauth_field::reauth_field;
use crate::auth::password::CURRENT_PASSWORD_FIELD;
use crate::components::form::{DialogForm, ModalSubmit, ModalSuccess, modal_form};
use crate::components::toaster::NO_TOAST;

pub const ADMIN_UNLOCK_MODAL: &str = "admin-unlock";
const UNREACHABLE: &str = "We couldn't open the admin area. Please try again.";

pub struct AdminUnlockDrafts {
    pub password: Signal<String>,
    pub next: Signal<String>,
}

impl AdminUnlockDrafts {
    pub fn new(cx: &Cx) -> Self {
        Self {
            password: signal(cx, String::new),
            next: signal(cx, String::new),
        }
    }
}

#[component]
pub async fn admin_unlock_dialog(
    cx: &Cx,
    form: &DialogForm,
    drafts: &AdminUnlockDrafts,
) -> Result<impl View> {
    let AdminUnlockDrafts { password, next } = drafts;
    let intro = unlock_intro();
    let toast = signal(cx, || NO_TOAST.to_string());
    let submit = ModalSubmit {
        procedure: unlock_admin_js,
        action: href!(admin_confirm_submit).resolve(cx),
        label: "Continue",
        success_toast: NO_TOAST,
        unreachable: UNREACHABLE,
    };

    Ok(view! {
        modal_form(
            id: ADMIN_UNLOCK_MODAL,
            heading: UNLOCK_HEADING,
            form: form,
            toast: &toast,
            submit: submit,
            args: $((password.get(), next.get())),
            mark: Some(UNLOCK_MARK),
            intro: &intro,
            on_success: ModalSuccess::NavigateToResult,
            reauth_field(
                id: "admin-unlock-password",
                attrs: form.input(cx, CURRENT_PASSWORD_FIELD, password)
            )
        )
    })
}
