use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct SignedInWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    admin: Caller,
    pair: Option<Pair>,
}

#[sqlx::test]
async fn random_walks_follow_the_signed_in_model(db: PgPool) {
    let app = App::for_tests(db.clone());
    let mut walker = SignedInWalker {
        app: &app,
        assets: assets(),
        admin: admin(&db).await,
        pair: None,
    };
    Walk {
        machine: &SIGNED_IN,
        expect,
        test: "state_machines::signed_in::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<SignedInState, SignedInEvent> for SignedInWalker<'_> {
    async fn start(&mut self, walk: usize) -> SignedInState {
        let walk = u32::try_from(walk).unwrap();
        let email = format!("signed-in-walk-{walk}@example.test");
        let user = active_user(&email, &self.app.db).await;
        let mut pair = Pair {
            app: self.app.clone(),
            admin: self.admin.clone(),
            user,
            here: Browser::new(self.app, &self.assets, (0x0a00_0000 + walk).to_be_bytes()),
            other: Browser::new(self.app, &self.assets, (0x0b00_0000 + walk).to_be_bytes()),
            other_device: String::new(),
            password: TEST_PASSWORD,
        };
        pair.keep_other_signed_in().await;
        self.pair = Some(pair);
        S::SignedOut
    }

    async fn step(
        &mut self,
        _from: SignedInState,
        event: SignedInEvent,
        _expected: Expect<SignedInState>,
    ) -> Step<SignedInState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('password_submissions_by_ip', 'failed_logins_by_account_and_ip', 'failed_logins_by_account', 'security_emails_to_address')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let pair = self.pair.as_mut().unwrap();
        pair.keep_other_signed_in().await;
        let (state, accepted, broken) = pair.step(event).await;
        Step {
            state,
            accepted,
            broken,
        }
    }
}

impl Pair {
    async fn keep_other_signed_in(&mut self) {
        let user = query_get_user_by_id(self.user.id, &self.app.db)
            .await
            .unwrap()
            .unwrap();
        self.user = Arc::new(user);
        if signed_in(&mut self.other).await == S::SignedIn {
            return;
        }
        assert!(self.other.sign_in(&self.user.email, self.password).await);
        self.other_device = devices_of(self.user.id, &self.app.db).await.pop().unwrap();
    }
}
