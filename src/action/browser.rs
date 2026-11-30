use topcoat::{Result, context::Cx, router::error::see_other};

use super::caller::Caller;
use crate::routes::LOGIN_PATH;
use crate::web::globals;

pub fn browser_caller(cx: &Cx) -> Option<Caller> {
    let globals = globals(cx);
    globals
        .current_user
        .map(|user| Caller::browser(user).with_features(globals.features))
}

pub fn require_browser_caller(cx: &Cx) -> Result<Caller> {
    browser_caller(cx).ok_or_else(|| see_other(LOGIN_PATH).into())
}
