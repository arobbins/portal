use topcoat::asset::AssetBundle;

use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct SubscriptionWalker<'a> {
    stripe: &'a FakeStripe,
    app: App,
    assets: AssetBundle,
    subscriber: Option<Subscriber<'a>>,
}

#[sqlx::test]
async fn random_walks_follow_the_subscription_model(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let mut walker = SubscriptionWalker {
        stripe: &stripe,
        app: stripe.app(&db),
        assets: assets(),
        subscriber: None,
    };
    Walk {
        machine: &SUBSCRIPTION,
        expect,
        test: "state_machines::subscription::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl<'a> Walker<PlanState, StripeChange> for SubscriptionWalker<'a> {
    async fn start(&mut self, walk: usize) -> PlanState {
        let cell = 1000 + walk;
        let [high, low] = u16::try_from(cell).unwrap().to_be_bytes();
        let browser = Browser::new(&self.app, &self.assets, [198, 51 + high, 140, low]);
        self.subscriber = Some(Subscriber::new(self.stripe, &self.app, browser, cell).await);
        S::Free
    }

    async fn step(
        &mut self,
        from: PlanState,
        event: StripeChange,
        _expected: Expect<PlanState>,
    ) -> Step<PlanState> {
        let subscriber = self.subscriber.as_mut().unwrap();
        let live = (subscriber.subscription.clone(), subscriber.truth.clone());
        let (state, accepted, broken) = subscriber.step(from, event).await;
        let duplicate = event == E::Subscribes && !matches!(from, S::Free | S::Ended);
        if duplicate {
            (subscriber.subscription, subscriber.truth) = live;
        }
        if state == S::Free {
            subscriber.forget_unseen_subscription();
        }
        Step {
            state,
            accepted,
            broken,
        }
    }
}

impl Subscriber<'_> {
    fn forget_unseen_subscription(&mut self) {
        self.subscriptions += 1;
        self.subscription = format!("sub_{}_{}", self.cell, self.subscriptions);
        self.deleted = false;
        self.truth = Truth {
            status: "active",
            cancel: false,
            price: "price_pro",
        };
    }
}
