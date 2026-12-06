use topcoat::{
    Result,
    context::Cx,
    router::href,
    view::{View, component, view},
};

use crate::terms::pages::terms_pages::{privacy_page, terms_page};
use crate::web::globals;

#[component]
pub async fn footer(cx: &Cx) -> Result<impl View> {
    let year = globals(cx).year;

    Ok(view! {
        <footer class="l-footer">
            <p>
                "© "
                (year)
                " Andrew Robbins / GitHub / Email"
            </p>
            <nav class="l-footer__links" aria-label="Legal">
                <a href=(href!(terms_page))>"Terms"</a>
                <a href=(href!(privacy_page))>"Privacy"</a>
            </nav>
        </footer>
    })
}
