use std::collections::HashMap;

use axum::http::{HeaderValue, header::CACHE_CONTROL};
use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::{error::see_other, page, request, response::response_headers},
    view::{View, ViewExt, view},
};

use super::approval_form::{Approval, approval_form};
use super::cant_connect::cant_connect;
use super::upgrade_needed::upgrade_needed;
use crate::action::{entitled_browser_caller, page_status};
use crate::auth::handoff::{Handoff, with_handoff};
use crate::oauth::actions::ConnectProblem;
use crate::oauth::authorize::{
    AuthorizeParams, CantConnect, REQUEST_PARAM, Started, keep_request_alive, live_request,
    request_path, start_authorization,
};
use crate::oauth::queries::RequestRow;
use crate::oauth::redirect::return_host;
use crate::permission::Permission;
use crate::routes::LOGIN_PATH;
use crate::site::page_title;
use crate::web::{env, failure};

fn query_params(cx: &Cx) -> HashMap<String, String> {
    let query = request::uri(cx).query().unwrap_or_default();
    url::form_urlencoded::parse(query.as_bytes())
        .into_owned()
        .collect()
}

#[page("/oauth/authorize", with(Metadata::new().title(page_title("Connect an app"))))]
pub async fn authorize_page(cx: &Cx) -> Result<impl View> {
    response_headers(cx).append(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    let env = env(cx);
    let mut query = query_params(cx);
    let Some(request_id) = query.remove(REQUEST_PARAM) else {
        let params: AuthorizeParams =
            serde_json::from_value(serde_json::to_value(query)?).unwrap_or_default();
        return match start_authorization(&env, &params).await? {
            Started::Request(id) => Err(see_other(request_path(&id)).into()),
            Started::ReturnError(url) => Err(see_other(url).into()),
            Started::Refused(reason) => Ok(view! { cant_connect(reason: reason) }.boxed()),
        };
    };
    let Some(request) = live_request(&env, &request_id).await? else {
        return Ok(view! { cant_connect(reason: CantConnect::Expired) }.boxed());
    };
    let Some(caller) = entitled_browser_caller(cx).await? else {
        let handoff = Handoff::Authorize(request.public_id.clone());
        return Err(see_other(with_handoff(LOGIN_PATH, Some(&handoff))).into());
    };
    keep_request_alive(&env, &request.public_id).await?;
    if caller.lacks_feature_for(Permission::ConnectApps) {
        return Ok(view! {
            upgrade_needed(
                request: &request.public_id,
                client_name: &request.client_name,
                account: &caller.user.email
            )
        }
        .boxed());
    }
    let problem = failure::<ConnectProblem>(cx);
    let approval = approval_of(&request, &caller.user.email);

    Ok(view! {
        if let Some(problem) = problem {
            (page_status(problem))
        }
        approval_form(approval: &approval, problem: problem)
    }
    .boxed())
}

fn approval_of(request: &RequestRow, account: &str) -> Approval {
    Approval {
        request: request.public_id.clone(),
        name: request.client_name.clone(),
        return_host: return_host(&request.redirect_uri),
        scopes: request.scopes.clone(),
        account: account.to_owned(),
    }
}
