use topcoat::{
    Result,
    context::Cx,
    router::href,
    view::{View, component, view},
};

use crate::terms::pages::terms_pages::{privacy_page, terms_page};

#[component]
pub(super) async fn honeypot_field(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <div class="u-visually-hidden" aria-hidden="true">
            <label for="website">"Website"</label>
            <input
                type="text"
                id="website"
                name="website"
                tabindex="-1"
                autocomplete="off"
            >
        </div>
    })
}

#[component]
pub(super) async fn register_consent(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <p class="p-auth__newsletters">
            "We'll send you our newsletter and product updates. You can turn them off any time in Settings."
        </p>
        <p class="p-auth__terms">
            "By registering, you agree to the "
            <a href=(href!(terms_page))>"Terms"</a>
            " and "
            <a href=(href!(privacy_page))>"Privacy policy"</a>
            "."
        </p>
    })
}
