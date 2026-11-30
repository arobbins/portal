use topcoat::{
    Result,
    context::Cx,
    router::{href, request},
    view::{View, component, view},
};

use super::terms_pages::{privacy_page, terms_page};
use super::terms_routes::dismiss_terms_notice;
use crate::components::button::{ButtonSize, ButtonType, ButtonVariant, button};
use crate::components::notice::notice;
use crate::components::tone::Tone;
use crate::terms::actions::terms_notice_due;
use crate::web::{env, globals};

pub const BANNER_TEXT: &str = "We've updated our Terms and Privacy policy.";

#[component]
pub async fn terms_banner(cx: &Cx) -> Result<impl View> {
    let show = banner_due(cx).await?;
    let return_to = request::uri(cx)
        .path_and_query()
        .map_or_else(|| "/".to_string(), |path| path.as_str().to_string());

    Ok(view! {
        if show {
            <div class="p-terms-banner-row">
                notice(
                    tone: Tone::Info,
                    <div class="p-terms-banner">
                        <p class="p-terms-banner__text">(BANNER_TEXT)</p>
                        <div class="p-terms-banner__actions">
                            <a class="p-terms-banner__link" href=(href!(terms_page))>
                                "Read the Terms"
                            </a>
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
            </div>
        }
    })
}

async fn banner_due(cx: &Cx) -> Result<bool> {
    let Some(user) = globals(cx).current_user else {
        return Ok(false);
    };
    let path = request::uri(cx).path();
    let on_the_policy = [
        href!(terms_page).resolve(cx),
        href!(privacy_page).resolve(cx),
    ]
    .iter()
    .any(|policy| policy == path);
    if on_the_policy {
        return Ok(false);
    }
    Ok(terms_notice_due(&env(cx), user.id).await?)
}
