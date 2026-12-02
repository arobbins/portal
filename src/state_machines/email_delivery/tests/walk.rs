use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct DeliveryWalker {
    app: App,
    assets: AssetBundle,
    activated: Activated,
    recipient: Option<Recipient>,
}

#[sqlx::test]
async fn random_walks_follow_the_email_delivery_model(db: PgPool) {
    let activated = Activated::default();
    let app = app_with_postmark(db, activated.clone()).await;
    let mut walker = DeliveryWalker {
        app,
        assets: assets(),
        activated,
        recipient: None,
    };
    Walk {
        machine: &EMAIL_DELIVERY,
        expect,
        test: "state_machines::email_delivery::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<DeliveryState, DeliveryEvent> for DeliveryWalker {
    async fn start(&mut self, walk: usize) -> DeliveryState {
        let cell = 1000 + u16::try_from(walk).unwrap();
        let email = format!("walk-{walk}@example.test");
        let mut recipient = Recipient {
            app: self.app.clone(),
            assets: self.assets.clone(),
            browser: Browser::new(&self.app, &self.assets, address(cell, 173)),
            user: active_user(&email, &self.app.db).await,
            cell,
            strangers: 0,
            activated: self.activated.clone(),
            reports: i64::from(cell) * 1000,
            last_hard_bounce: None,
            last_report: None,
        };
        assert!(recipient.browser.sign_in(&email, TEST_PASSWORD).await);
        recipient.arrange(S::Ok).await;
        recipient.forget_reactivations().await;
        self.recipient = Some(recipient);
        S::Ok
    }

    async fn step(
        &mut self,
        from: DeliveryState,
        event: DeliveryEvent,
        _expected: Expect<DeliveryState>,
    ) -> Step<DeliveryState> {
        let recipient = self.recipient.as_mut().unwrap();
        let (state, accepted, broken) = recipient.step(from, event).await;
        recipient.forget_reactivations().await;
        if state == S::Bouncing {
            assert!(recipient.report("HardBounce").await);
            recipient.forget_reactivations().await;
        }
        Step {
            state,
            accepted,
            broken,
        }
    }
}

impl Recipient {
    async fn forget_reactivations(&self) {
        sqlx::query!("DELETE FROM rate_limit_hits WHERE bucket = 'reactivations_by_account'")
            .execute(&self.app.db)
            .await
            .unwrap();
    }
}
