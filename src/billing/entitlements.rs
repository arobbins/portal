use sqlx::PgExecutor;

use crate::billing::catalog::FREE_PLAN_KEY;
use crate::billing::queries::query_get_current_subscription;
use crate::billing::subscription::Subscription;
use crate::entitlement::{Feature, Features};
use crate::user::model::{Role, User};

const PLAN_FEATURES: &[(&str, &[Feature])] =
    &[(FREE_PLAN_KEY, &[]), ("pro", &[Feature::ConnectedApps])];

pub fn plan_features(plan_key: &str) -> &'static [Feature] {
    PLAN_FEATURES
        .iter()
        .find(|(key, _)| *key == plan_key)
        .map_or(&[], |(_, features)| features)
}

pub fn features_of(role: Role, current: Option<&Subscription>) -> Features {
    let plan = current.map_or(FREE_PLAN_KEY, |subscription| &subscription.plan_key);
    match role {
        Role::Admin => Features::all(),
        Role::Subscriber => Features::of(plan_features(plan)),
    }
}

pub async fn account_features(
    user: &User,
    db: impl PgExecutor<'_>,
) -> Result<Features, sqlx::Error> {
    if user.role == Role::Admin {
        return Ok(Features::all());
    }
    let current = query_get_current_subscription(user.id, db).await?;
    Ok(features_of(user.role, current.as_ref()))
}

#[cfg(test)]
mod tests;
