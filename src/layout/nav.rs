use crate::routes::ABOUT_PATH;
use crate::routes::ACCOUNT_PATH;
use crate::routes::API_DOCS_PATH;
use crate::routes::HOME_PATH;
use crate::routes::LOGIN_PATH;
use crate::routes::PRICING_PATH;
use crate::routes::REGISTER_PATH;
use crate::routes::STYLEGUIDE_PATH;
use crate::routes::WEBTRANSPORT_PATH;
use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

use crate::web::globals;

#[component]
async fn nav_item(cx: &Cx, href: String, label: &str) -> Result<impl View> {
    Ok(view! {
        <li class="l-nav__list-item">
            <a href=(href.as_str()) class="l-nav__link">(label)</a>
        </li>
    })
}

#[component]
pub async fn nav(cx: &Cx) -> Result<impl View> {
    let is_signed_in = globals(cx).current_user.is_some();

    Ok(view! {
        <nav class="l-nav l-nav--site" aria-label="Main">
            <ul class="l-nav__list l-nav__list--site">
                nav_item(href: HOME_PATH.to_string(), label: "Home")
                nav_item(href: ABOUT_PATH.to_string(), label: "About")
                nav_item(href: WEBTRANSPORT_PATH.to_string(), label: "WebTransport")
                nav_item(href: STYLEGUIDE_PATH.to_string(), label: "Styleguide")
                nav_item(href: PRICING_PATH.to_string(), label: "Pricing")
                nav_item(href: API_DOCS_PATH.to_string(), label: "API docs")
                if is_signed_in {
                    nav_item(href: ACCOUNT_PATH.to_string(), label: "Account")
                } else {
                    nav_item(href: REGISTER_PATH.to_string(), label: "Register")
                    nav_item(href: LOGIN_PATH.to_string(), label: "Sign in")
                }
            </ul>
        </nav>
    })
}
