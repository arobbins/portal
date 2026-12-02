use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct TwoFactorWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    person: Option<Person>,
}

#[sqlx::test]
async fn random_walks_follow_the_two_factor_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = TwoFactorWalker {
        app: &app,
        assets: assets(),
        person: None,
    };
    Walk {
        machine: &TWO_FACTOR,
        expect,
        test: "state_machines::two_factor::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<TwoFactorState, TwoFactorEvent> for TwoFactorWalker<'_> {
    async fn start(&mut self, walk: usize) -> TwoFactorState {
        let email = format!("two-factor-walk-{walk}@example.test");
        let user = active_user(&email, &self.app.db).await;
        let ip = (0x0a00_0000 + u32::try_from(walk).unwrap()).to_be_bytes();
        let mut person = Person {
            browser: Browser::new(self.app, &self.assets, ip),
            db: self.app.db.clone(),
            email,
            user_id: user.id,
            shown: Vec::new(),
        };
        assert!(person.browser.sign_in(&person.email, TEST_PASSWORD).await);
        self.person = Some(person);
        S::Off
    }

    async fn step(
        &mut self,
        _from: TwoFactorState,
        event: TwoFactorEvent,
        _expected: Expect<TwoFactorState>,
    ) -> Step<TwoFactorState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('password_submissions_by_ip', 'failed_logins_by_account_and_ip', 'failed_logins_by_account', 'emails_to_address', 'security_emails_to_address')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let (state, accepted, broken) = self.person.as_mut().unwrap().step(event).await;
        Step {
            state,
            accepted,
            broken,
        }
    }
}
