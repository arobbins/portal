use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

const FIRST_WALK_CELL: u32 = 1000;

struct HandoffWalker {
    app: App,
    assets: AssetBundle,
    visitor: Option<Visitor>,
}

#[sqlx::test]
async fn random_walks_follow_the_sign_in_handoff_model(db: PgPool) {
    let stripe = FakeStripe::start().await;
    let mut walker = HandoffWalker {
        app: stripe.app(&db),
        assets: assets(),
        visitor: None,
    };
    Walk {
        machine: &SIGN_IN_HANDOFF,
        expect,
        test: "state_machines::sign_in_handoff::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl HandoffWalker {
    async fn stay_free(&self) {
        sqlx::query!("DELETE FROM subscriptions")
            .execute(&self.app.db)
            .await
            .unwrap();
    }
}

impl Walker<HandoffState, HandoffEvent> for HandoffWalker {
    async fn start(&mut self, walk: usize) -> HandoffState {
        let cell = FIRST_WALK_CELL + u32::try_from(walk).unwrap();
        let visitor = Visitor::arrange(&self.app, &self.assets, cell, S::SignedOut).await;
        self.visitor = Some(visitor);
        S::SignedOut
    }

    async fn step(
        &mut self,
        from: HandoffState,
        event: HandoffEvent,
        _expected: Expect<HandoffState>,
    ) -> Step<HandoffState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('password_submissions_by_ip', 'email_requests_by_ip', 'emails_to_address', 'security_emails_to_address', 'authorization_starts_by_ip', 'billing_sessions_by_account')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let (state, accepted, broken) = self.visitor.as_mut().unwrap().step(from, event).await;
        if event == E::SubscriptionArrives {
            self.stay_free().await;
        }
        Step {
            state,
            accepted,
            broken,
        }
    }
}
