use schemars::JsonSchema;
use serde::Serialize;

use super::{Unavailable, too_many_attempts};
use crate::action::{ActionProblem, ListedProblem, Outcome, ProblemSpec, fail};
use crate::billing::catalog::{PaidPrice, load_catalog};
use crate::env::Env;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(description = "The paid plans' prices, cheapest first.")]
pub struct PlanList {
    #[schemars(description = "Every price on offer.")]
    pub data: Vec<PaidPrice>,
    #[schemars(description = "Always null: every price fits on one page.")]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlansProblem {
    Unavailable,
    TooManyRequests,
}

impl PlansProblem {
    pub const ALL: [Self; 2] = [Self::Unavailable, Self::TooManyRequests];
}

impl ListedProblem for PlansProblem {
    fn all() -> &'static [Self] {
        &Self::ALL
    }
}

impl ActionProblem for PlansProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::Unavailable => Unavailable.spec(),
            Self::TooManyRequests => too_many_attempts(),
        }
    }
}

pub async fn list_plans(env: &Env<'_>) -> Outcome<PlanList, PlansProblem> {
    if !env.limits().allow_plan_list(env.ip).await? {
        return fail(PlansProblem::TooManyRequests);
    }
    match offered_plans(env).await {
        Ok(list) => Ok(Ok(list)),
        Err(Unavailable) => fail(PlansProblem::Unavailable),
    }
}

pub async fn offered_plans(env: &Env<'_>) -> Result<PlanList, Unavailable> {
    let Some(stripe) = env.stripe() else {
        return Ok(PlanList {
            data: Vec::new(),
            next_cursor: None,
        });
    };
    match load_catalog(stripe).await {
        Ok(catalog) => Ok(PlanList {
            data: catalog.prices,
            next_cursor: None,
        }),
        Err(error) => {
            tracing::warn!("plans unavailable: {error}");
            Err(Unavailable)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::billing::period::Interval;

    #[test]
    fn a_price_lists_how_many_intervals_it_charges_for() {
        let quarterly = PaidPrice {
            plan_key: "team".to_string(),
            plan_name: "Team".to_string(),
            price_id: "price_team_quarterly".to_string(),
            amount: 3000,
            currency: "usd".to_string(),
            interval: Interval::Month,
            interval_count: 3,
        };

        let listed = serde_json::to_value(&quarterly).unwrap();

        assert_eq!(listed["interval"], "month");
        assert_eq!(listed["interval_count"], 3);
    }
}
