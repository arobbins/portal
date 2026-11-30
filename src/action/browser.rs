use topcoat::{Result, context::Cx, router::error::see_other};

use super::caller::Caller;
use crate::routes::LOGIN_PATH;
use crate::web::globals;

pub fn browser_caller(cx: &Cx) -> Option<Caller> {
    globals(cx).current_user.map(Caller::browser)
}

pub async fn entitled_browser_caller(cx: &Cx) -> Result<Option<Caller>> {
    let globals = globals(cx);
    let Some(user) = globals.current_user else {
        return Ok(None);
    };
    let features = globals.features.get().await?;
    Ok(Some(Caller::browser(user).with_features(features)))
}

pub async fn require_entitled_browser_caller(cx: &Cx) -> Result<Caller> {
    entitled_browser_caller(cx)
        .await?
        .ok_or_else(|| see_other(LOGIN_PATH).into())
}

pub fn require_browser_caller(cx: &Cx) -> Result<Caller> {
    browser_caller(cx).ok_or_else(|| see_other(LOGIN_PATH).into())
}
