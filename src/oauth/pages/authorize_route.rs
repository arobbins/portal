use topcoat::{
    Result,
    context::Cx,
    router::{
        Body,
        error::{SeeOther, see_other},
        request::{Bytes, FromRequest},
        route,
    },
};

use crate::action::{
    ActionError, ActionResult, Caller, Denied, ID_FIELD, require_entitled_browser_caller,
};
use crate::api::scope::ApiScope;
use crate::auth::pages::passkey_proof::with_passkey_proof;
use crate::auth::password::CURRENT_PASSWORD_FIELD;
use crate::oauth::actions::{ConnectApp, ConnectProblem, connect_app, deny_app};
use crate::oauth::authorize::request_path;
use crate::web::{env, redisplay};

pub const SCOPE_FIELD: &str = "scope";
pub const DECISION_FIELD: &str = "decision";
pub const DENY: &str = "deny";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Approve,
    Deny,
}

impl Decision {
    fn of(value: &str) -> Self {
        if value == DENY {
            Self::Deny
        } else {
            Self::Approve
        }
    }
}

#[route(POST "/oauth/authorize")]
pub async fn authorize_submit(cx: &Cx, body: Body) -> Result<SeeOther> {
    let caller = require_entitled_browser_caller(cx).await?;
    let bytes = Bytes::from_request(cx, body).await.unwrap_or_default();
    let fields: Vec<(String, String)> = url::form_urlencoded::parse(&bytes).into_owned().collect();
    let value = |name: &str| {
        fields
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    };
    let request = value(ID_FIELD);
    let outcome = if Decision::of(&value(DECISION_FIELD)) == Decision::Deny {
        deny_app(&env(cx), &caller, &request).await?
    } else {
        let scopes = fields
            .iter()
            .filter(|(key, _)| key == SCOPE_FIELD)
            .filter_map(|(_, scope)| ApiScope::from_str(scope))
            .collect();
        let current_password = value(CURRENT_PASSWORD_FIELD);
        let input = ConnectApp {
            request: request.clone(),
            scopes,
            current_password,
        };
        connect(cx, &caller, &input).await?
    };
    after_decision(outcome, &request)
}

fn after_decision(
    outcome: std::result::Result<String, ActionError<ConnectProblem>>,
    request: &str,
) -> Result<SeeOther> {
    match outcome {
        Ok(redirect) => Ok(see_other(redirect)),
        Err(ActionError::Denied(Denied::UpgradeRequired(_))) => {
            Ok(see_other(request_path(request)))
        }
        Err(error) => {
            let problem = error.for_browser()?;
            Err(redisplay(request_path(request), problem))
        }
    }
}

async fn connect(
    cx: &Cx,
    caller: &Caller,
    input: &ConnectApp,
) -> ActionResult<String, ConnectProblem> {
    with_passkey_proof(cx, &caller.user, async |env, proof| {
        connect_app(env, caller, input, proof).await
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entitlement::Feature;

    #[test]
    fn allowing_access_without_the_feature_shows_the_upgrade_page_again() {
        let denied = Err(ActionError::Denied(Denied::UpgradeRequired(
            Feature::ConnectedApps,
        )));

        let redirect = after_decision(denied, "oar_abc").unwrap();

        assert_eq!(
            format!("{redirect:?}"),
            format!("{:?}", see_other(request_path("oar_abc")))
        );
    }
}
