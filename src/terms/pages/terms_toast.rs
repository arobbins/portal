use topcoat::{
    Result,
    context::Cx,
    router::{href, request},
    runtime::signal,
    view::{View, component, view},
};

use super::terms_pages::terms_page;
use super::terms_routes::dismiss_terms_notice;
use crate::components::button::{ButtonSize, ButtonType, ButtonVariant, button};
use crate::components::toaster::toaster;
use crate::components::tone::Tone;
use crate::terms::actions::terms_notice_due;
use crate::user::model::User;
use crate::web::{env, toast_is_open};

pub const TOAST_TEXT: &str = "We've updated our Terms and Privacy policy.";
const TERMS_TOAST: &str = "terms";

#[component]
pub async fn terms_toast(cx: &Cx, user: &User) -> Result<impl View> {
    let show = !toast_is_open(cx) && terms_notice_due(&env(cx), user.id).await?;
    let toast = signal(cx, || TERMS_TOAST.to_string());
    let return_to = request::uri(cx).path().to_string();

    Ok(view! {
        if show {
            toaster(
                toast: &toast,
                name: TERMS_TOAST,
                tone: Tone::Info,
                persistent: true,
                <div class="p-terms-toast">
                    <p>(TOAST_TEXT)</p>
                    <div class="p-terms-toast__actions">
                        <a href=(href!(terms_page))>"Read the Terms"</a>
                        <form method="post" action=(href!(dismiss_terms_notice))>
                            <input
                                type="hidden"
                                name="return_to"
                                value=(return_to.as_str())
                            >
                            button(
                                button_type: ButtonType::Submit,
                                variant: ButtonVariant::Secondary,
                                size: ButtonSize::Sm,
                                "Dismiss"
                            )
                        </form>
                    </div>
                </div>
            )
        }
    })
}
