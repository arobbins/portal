use topcoat::{
    Result,
    context::Cx,
    runtime::Signal,
    view::{Child, View, component, view},
};

use crate::account::area::AccountArea;
use crate::account::pages::account_nav::account_nav;
use crate::account::pages::profile_menu::profile_menu;
use crate::admin::pages::admin_access::admin_is_locked;
use crate::admin::pages::admin_unlock_dialog::{
    ADMIN_UNLOCK_MODAL, AdminUnlockDrafts, admin_unlock_dialog,
};
use crate::components::form::DialogForm;
use crate::components::theme_switcher::theme_switcher;
use crate::deliverability::pages::delivery_notice::email_delivery_notice;
use crate::passkeys::webauthn::accepted_credentials;
use crate::terms::pages::terms_toast::terms_toast;
use crate::user::model::{Role, User};
use crate::web::app;

#[component]
pub async fn account_shell(
    cx: &Cx,
    user: &User,
    display_name: &Signal<String>,
    active: AccountArea,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    let passkey_signals = accepted_credentials(app(cx), user).await?.to_string();
    let is_admin = user.role == Role::Admin;
    let locked = is_admin && admin_is_locked(cx, user).await?;
    let unlock_form = DialogForm::new(cx, ADMIN_UNLOCK_MODAL, None);
    let unlock_drafts = AdminUnlockDrafts::new(cx);

    Ok(view! {
        <section class="p-account">
            <div class="p-account__layout">
                <nav class="p-account__sub-nav l-nav" aria-label="Account">
                    <div
                        class="l-flex l-flex-space-between l-flex-align-items-center p-account__header"
                    >
                        <div class="l-flex l-flex-1 l-flex-align-items-center">
                            profile_menu(display_name: display_name)
                        </div>
                    </div>
                    account_nav(
                        active: active,
                        is_admin: is_admin,
                        admin_unlock: locked.then_some((&unlock_form, &unlock_drafts))
                    )
                    <div class="p-account__theme">theme_switcher(compact: true)</div>
                    <div hidden="" data-passkey-signals=(passkey_signals)></div>
                </nav>
                <section class="p-account__content">
                    if let AccountArea::Page(page) = active {
                        email_delivery_notice(page: page)
                    }
                    (child)
                </section>
                terms_toast(user: user)
                if locked {
                    admin_unlock_dialog(form: &unlock_form, drafts: &unlock_drafts)
                }
            </div>
        </section>
    })
}
