use std::convert::Infallible;

use schemars::JsonSchema;
use serde::Deserialize;
use sqlx::PgConnection;
use topcoat::router::StatusCode;

use super::queries::{
    UserCounts, UserListing, UserOrder, query_count_user_things, query_search_users,
};
use crate::action::{
    ActionError, ActionProblem, ActionResult, Caller, Outcome, ProblemSpec, authorize, fail,
};
use crate::activity::actions::{ActivityView, activity_of};
use crate::billing::actions::{AdminBilling, admin_billing};
use crate::deliverability::actions::email_delivery_of;
use crate::deliverability::model::EmailDelivery;
use crate::env::Env;
use crate::listing::{ListQuery, SortDirection, SortKey};
use crate::permission::Permission;
use crate::preferences::newsletters::Newsletter;
use crate::preferences::newsletters_of;
use crate::secret::PublicIdKind;
use crate::terms::actions::terms_records_of;
use crate::terms::record::TermsRecord;
use crate::user::model::{Role, User};
use crate::user::queries::{query_get_user_by_public_id, query_lock_user_by_public_id};

mod confirm;
mod log;
mod manage;
mod sort;

pub use confirm::{ConfirmAdmin, confirm_admin};
pub use log::{LOG_ENTRIES_SHOWN, list_admin_log};
pub use manage::{delete_user, disable_user, enable_user, resend_verification, sign_out_user};
pub use sort::UserSort;

pub const USERS_PER_PAGE: i64 = 50;
const MAX_SEARCH_LENGTH: usize = 254;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[schemars(description = "Find users by email or name.")]
pub struct FindUsers {
    #[serde(default)]
    #[schemars(description = "Part of an email address or name.", length(max = MAX_SEARCH_LENGTH))]
    pub q: String,
    #[serde(default)]
    #[schemars(description = "Which page of results, starting at 0.")]
    pub page: u32,
    #[serde(default)]
    #[schemars(description = "The column to sort by.")]
    pub sort: UserSort,
    #[serde(default, rename = "dir")]
    #[schemars(description = "The sort direction.")]
    pub direction: SortDirection,
}

impl From<ListQuery<UserSort>> for FindUsers {
    fn from(list: ListQuery<UserSort>) -> Self {
        Self {
            q: list.q,
            page: list.page,
            sort: list.sort,
            direction: list.direction,
        }
    }
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(description = "The user an admin action applies to.")]
pub struct TargetUser {
    #[schemars(description = "The user's id (usr_…).")]
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserPage {
    pub users: Vec<UserListing>,
    pub page: u32,
    pub has_next: bool,
}

#[derive(Debug)]
pub struct UserOverview {
    pub user: User,
    pub counts: UserCounts,
    pub activity: Vec<ActivityView>,
    pub newsletters: Vec<(Newsletter, bool)>,
    pub billing: AdminBilling,
    pub email_delivery: EmailDelivery,
    pub terms: Option<TermsRecord>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminUserProblem {
    NotFound,
    Yourself,
    AnotherAdmin,
    AlreadyHasPassword,
    Disabled,
    TooManyEmails,
}

impl ActionProblem for AdminUserProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::NotFound => ProblemSpec::new("user_not_found", "That user doesn't exist.")
                .with_status(StatusCode::NOT_FOUND),
            Self::Yourself => ProblemSpec::new(
                "own_account",
                "You can't do that to your own account here. Use your account settings instead.",
            ),
            Self::AnotherAdmin => ProblemSpec::new(
                "user_is_admin",
                "Admins can't be changed here. Remove their admin role on the server first.",
            ),
            Self::AlreadyHasPassword => ProblemSpec::new(
                "already_confirmed",
                "This user has already confirmed their email and set a password.",
            ),
            Self::Disabled => ProblemSpec::new(
                "user_disabled",
                "This account is disabled. Enable it before sending it email.",
            ),
            Self::TooManyEmails => ProblemSpec::new(
                "too_many_emails",
                "This address has had several emails recently. Try again in an hour.",
            )
            .with_status(StatusCode::TOO_MANY_REQUESTS),
        }
    }
}

pub async fn list_users(
    env: &Env<'_>,
    caller: &Caller,
    input: &FindUsers,
) -> ActionResult<UserPage, Infallible> {
    authorize!(caller.require(Permission::AdministerUsers));
    let search: String = input.q.trim().chars().take(MAX_SEARCH_LENGTH).collect();
    let offset = i64::from(input.page) * USERS_PER_PAGE;
    let order = UserOrder {
        sort: input.sort.as_str(),
        descending: input.direction == SortDirection::Descending,
    };
    let mut users =
        query_search_users(&search, order, USERS_PER_PAGE + 1, offset, env.db()).await?;
    let has_next = users.len() as i64 > USERS_PER_PAGE;
    users.truncate(USERS_PER_PAGE as usize);

    Ok(Ok(UserPage {
        users,
        page: input.page,
        has_next,
    }))
}

pub async fn get_user(
    env: &Env<'_>,
    caller: &Caller,
    input: &TargetUser,
) -> ActionResult<UserOverview, AdminUserProblem> {
    authorize!(caller.require(Permission::AdministerUsers));
    let user = match find_target(env, &input.id).await? {
        Ok(user) => user,
        Err(problem) => return fail(problem),
    };
    let counts = query_count_user_things(user.id, env.now(), env.db()).await?;
    let activity = activity_of(env, user.id).await?;
    let newsletters = newsletters_of(user.id, env.db()).await?;
    let email_delivery = email_delivery_of(env, user.id).await?;
    let terms = terms_records_of(env, user.id).await?.into_iter().next();
    let billing = match admin_billing(env, caller, user.id).await? {
        Ok(billing) => billing,
        Err(ActionError::Denied(denied)) => return Ok(Err(ActionError::Denied(denied))),
        Err(ActionError::Problem(never)) => match never {},
    };

    Ok(Ok(UserOverview {
        user,
        counts,
        activity,
        newsletters,
        billing,
        email_delivery,
        terms,
    }))
}

async fn find_target(env: &Env<'_>, id: &str) -> Outcome<User, AdminUserProblem> {
    if !PublicIdKind::User.is_valid(id) {
        return fail(AdminUserProblem::NotFound);
    }
    match query_get_user_by_public_id(id, env.db()).await? {
        Some(user) => Ok(Ok(user)),
        None => fail(AdminUserProblem::NotFound),
    }
}

async fn locked_target(
    caller: &Caller,
    id: &str,
    tx: &mut PgConnection,
) -> Outcome<User, AdminUserProblem> {
    if !PublicIdKind::User.is_valid(id) {
        return fail(AdminUserProblem::NotFound);
    }
    match query_lock_user_by_public_id(id, tx).await? {
        Some(user) => Ok(guard_target(caller, user)),
        None => fail(AdminUserProblem::NotFound),
    }
}

fn guard_target(caller: &Caller, user: User) -> Result<User, AdminUserProblem> {
    if user.id == caller.user.id {
        return Err(AdminUserProblem::Yourself);
    }
    if user.role == Role::Admin {
        return Err(AdminUserProblem::AnotherAdmin);
    }
    Ok(user)
}

#[cfg(test)]
mod tests;
