use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

use crate::routes::{PRIVACY_PATH, TERMS_PATH};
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
                <a href=(TERMS_PATH)>"Terms"</a>
                <a href=(PRIVACY_PATH)>"Privacy"</a>
            </nav>
        </footer>
    })
}
