use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    view::{View, component, view},
};

use super::policy_text::{PRIVACY_TEXT, TERMS_TEXT, policy_text};
use crate::action::{ForPage, browser_caller};
use crate::layout::page_heading::page_heading;
use crate::site::page_title;
use crate::terms::actions::note_terms_shown;
use crate::terms::version::CURRENT_TERMS;
use crate::web::env;

#[page("/terms", with(Metadata::new().title(page_title("Terms"))))]
pub async fn terms_page(cx: &Cx) -> Result<impl View> {
    note_shown_if_signed_in(cx).await?;

    Ok(view! { policy_page(heading: "Terms", text: TERMS_TEXT) })
}

#[page("/privacy", with(Metadata::new().title(page_title("Privacy policy"))))]
pub async fn privacy_page(cx: &Cx) -> Result<impl View> {
    note_shown_if_signed_in(cx).await?;

    Ok(view! { policy_page(heading: "Privacy policy", text: PRIVACY_TEXT) })
}

async fn note_shown_if_signed_in(cx: &Cx) -> Result<()> {
    let Some(caller) = browser_caller(cx) else {
        return Ok(());
    };
    note_terms_shown(&env(cx), &caller).await?.for_page()
}

#[component]
async fn policy_page(cx: &Cx, heading: &'static str, text: &'static str) -> Result<impl View> {
    let updated = format!("Last updated {}", CURRENT_TERMS.written_out());

    Ok(view! {
        <section class="l-contain l-skinny p-policy">
            page_heading(text: heading)
            <p class="a-lead p-policy__updated">(updated.as_str())</p>
            policy_text(text: text)
        </section>
    })
}
