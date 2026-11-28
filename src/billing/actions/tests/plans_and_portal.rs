use sqlx::PgPool;

use super::*;
use crate::action::ActionError;
use crate::billing::actions::{
    BillingPage, OpenPortal, PlansProblem, PortalProblem, list_plans, open_billing_portal,
};
use crate::billing::testing::{FakeStripe, unreachable_stripe};

#[sqlx::test]
async fn the_plans_list_is_unavailable_while_stripe_cannot_be_reached(db: PgPool) {
    let app = unreachable_stripe(&db);

    let plans = list_plans(&app.env(None)).await.unwrap();

    assert_eq!(plans, Err(PlansProblem::Unavailable));
}

#[sqlx::test]
async fn an_account_that_never_chose_a_plan_has_no_portal_to_open(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let app = stripe.app(&db);
    let env = app.env(None);
    let newcomer = Caller::browser(active_user("newcomer@example.test", &db).await);
    let subscriber = Caller::browser(customer("paying@example.test", CUSTOMER, &db).await);
    let portal = OpenPortal {
        from: BillingPage::Plan,
    };

    let refused = open_billing_portal(&env, &newcomer, &portal).await.unwrap();

    assert_eq!(
        refused,
        Err(ActionError::Problem(PortalProblem::NothingToManage))
    );
    assert!(stripe.seen().is_empty());
    let opened = open_billing_portal(&env, &subscriber, &portal).await;
    assert!(opened.unwrap().is_ok());
}
