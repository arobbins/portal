use std::convert::Infallible;

use schemars::JsonSchema;
use serde::Deserialize;

use crate::action::{ActionResult, Caller, authorize};
use crate::admin::log::log_admin_action_about;
use crate::admin::log_action::AdminLogAction;
use crate::api_problems::queries::query_delete_api_problem;
use crate::env::Env;
use crate::permission::Permission;

const MAX_PART_LENGTH: usize = 100;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "The API problem an admin marks fixed: its endpoint, code and field.")]
pub struct ApiProblemKey {
    #[schemars(
        description = "The endpoint's operation id (`update-profile`), or `unknown` for MCP tools that don't exist.",
        length(min = 1, max = MAX_PART_LENGTH)
    )]
    pub endpoint: String,
    #[schemars(
        description = "The problem's code (`name_too_long`).",
        length(min = 1, max = MAX_PART_LENGTH)
    )]
    pub code: String,
    #[serde(default)]
    #[schemars(
        description = "The field the problem names, empty when it names none.",
        length(max = MAX_PART_LENGTH)
    )]
    pub field: String,
}

impl ApiProblemKey {
    pub fn subject(&self) -> String {
        [&self.endpoint, &self.code, &self.field]
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub async fn mark_api_problem_fixed(
    env: &Env<'_>,
    caller: &Caller,
    input: &ApiProblemKey,
) -> ActionResult<(), Infallible> {
    authorize!(caller.require(Permission::AdministerUsers));
    let mut tx = env.db().begin().await?;
    let cleared =
        query_delete_api_problem(&input.endpoint, &input.code, &input.field, &mut *tx).await?;
    if cleared > 0 {
        let action = AdminLogAction::ApiProblemFixed;
        let subject = input.subject();
        log_admin_action_about(&caller.user, action, &subject, env.ip, &mut tx).await?;
    }
    tx.commit().await?;

    Ok(Ok(()))
}
