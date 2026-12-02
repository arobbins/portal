use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct SecondFactorWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    visitor: Option<Visitor>,
}

#[sqlx::test]
async fn random_walks_follow_the_second_factor_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = SecondFactorWalker {
        app: &app,
        assets: assets(),
        visitor: None,
    };
    Walk {
        machine: &SECOND_FACTOR,
        expect,
        test: "state_machines::second_factor::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<SecondFactorState, SecondFactorEvent> for SecondFactorWalker<'_> {
    async fn start(&mut self, walk: usize) -> SecondFactorState {
        let walk = u32::try_from(walk).unwrap();
        let email = format!("second-factor-walk-{walk}@example.test");
        let browser_ip = (0x0a00_0000 + walk).to_be_bytes();
        let enable_ip = (0x0b00_0000 + walk).to_be_bytes();
        let visitor = Visitor::enrolled(self.app, &self.assets, email, browser_ip, enable_ip).await;
        self.visitor = Some(visitor);
        S::SignedOut
    }

    async fn step(
        &mut self,
        from: SecondFactorState,
        event: SecondFactorEvent,
        _expected: Expect<SecondFactorState>,
    ) -> Step<SecondFactorState> {
        self.clear_limits().await;
        let visitor = self.visitor.as_mut().unwrap();
        if event == E::RightCode {
            visitor.browser.minutes += 1;
        }
        let (state, accepted, broken) = visitor.step(from, event).await;
        self.clear_limits().await;
        self.visitor.as_mut().unwrap().restore(state).await;
        Step {
            state,
            accepted,
            broken,
        }
    }
}

impl SecondFactorWalker<'_> {
    async fn clear_limits(&self) {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('password_submissions_by_ip', 'failed_second_factors_by_account', 'security_emails_to_address')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
    }
}

impl Visitor {
    async fn restore(&mut self, state: SecondFactorState) {
        if self.look().await == state {
            return;
        }
        self.browser.post(LOGOUT_PATH, "").await;
        if state != S::SignedOut {
            assert!(self.enter_password().await);
        }
        if state == S::SignedIn {
            self.browser.minutes += 1;
            let code = self.app_code();
            assert!(self.enter_code(&code).await);
        }
        assert_eq!(self.look().await, state, "restoring {}", self.email);
    }
}
