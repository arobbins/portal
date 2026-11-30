use axum::http::{HeaderMap, HeaderValue, header::CONTENT_TYPE};
use serde::Deserialize;
use topcoat::{
    Result,
    context::Cx,
    router::{
        Body, BodyLimit, StatusCode,
        content::Form,
        error::{SeeOther, see_other},
        request::{self, Bytes, FromRequest},
        route,
    },
};

use crate::account::tabs::AccountPage;
use crate::action::require_browser_caller;
use crate::deliverability::actions::{
    ReactivateProblem, reactivate_email, receive_postmark_report,
};
use crate::flash::{Flash, set_flash};
use crate::web::{env, redisplay, session};

const MAX_REPORT_BODY: usize = 256 * 1024;
pub const FROM_FIELD: &str = "from";

pub struct ReactivationFailed {
    pub problem: ReactivateProblem,
}

#[derive(Debug, Deserialize)]
pub struct ReturnTo {
    #[serde(default)]
    from: String,
}

fn account_page_at(path: &str) -> AccountPage {
    AccountPage::ALL
        .into_iter()
        .find(|page| page.path() == path)
        .unwrap_or(AccountPage::Profile)
}

#[route(POST "/account/email-delivery/reactivate")]
pub async fn reactivate_email_submit(cx: &Cx, Form(input): Form<ReturnTo>) -> Result<SeeOther> {
    let caller = require_browser_caller(cx)?;
    let back = account_page_at(&input.from).path();
    match reactivate_email(&env(cx), &caller).await? {
        Ok(_) => {
            set_flash(&session(cx)?, Flash::EmailReactivated).await?;
            Ok(see_other(back))
        }
        Err(error) => {
            let problem = error.for_browser()?;
            Err(redisplay(back, ReactivationFailed { problem }))
        }
    }
}

#[route(POST "/webhooks/postmark", with(BodyLimit::max(MAX_REPORT_BODY)))]
pub async fn postmark_webhook(cx: &Cx, body: Body) -> Result<(StatusCode, HeaderMap, String)> {
    let authorization = request::headers(cx)
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let Ok(payload) = Bytes::from_request(cx, body).await else {
        return Ok(reply(StatusCode::PAYLOAD_TOO_LARGE));
    };
    let outcome = receive_postmark_report(&env(cx), authorization.as_deref(), &payload).await?;
    Ok(reply(outcome.status()))
}

fn reply(status: StatusCode) -> (StatusCode, HeaderMap, String) {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    let body = serde_json::json!({ "received": status.is_success() }).to_string();
    (status, headers, body)
}
