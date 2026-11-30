use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        route,
    },
};

use crate::action::{ForPage, require_browser_caller};
use crate::components::theme_switcher::safe_return_path;
use crate::terms::actions::note_terms_shown;
use crate::web::env;

#[derive(Deserialize)]
pub struct DismissForm {
    #[serde(default)]
    return_to: String,
}

#[route(POST "/account/terms/dismiss")]
pub async fn dismiss_terms_notice(cx: &Cx, Form(form): Form<DismissForm>) -> Result<SeeOther> {
    let caller = require_browser_caller(cx)?;
    note_terms_shown(&env(cx), &caller).await?.for_page()?;

    Ok(see_other(safe_return_path(&form.return_to)))
}
