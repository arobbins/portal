use std::net::Ipv4Addr;

use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct AccountWalker<'a> {
    bench: Bench<'a>,
    email: String,
    user_id: Option<UserId>,
    password: &'static str,
}

#[sqlx::test]
async fn random_walks_follow_the_account_model(db: PgPool) {
    let app = App::for_tests(db.clone());
    let mut walker = AccountWalker {
        bench: Bench {
            app: &app,
            env: app.env(None),
            admin: admin(&db).await,
            db: &db,
        },
        email: String::new(),
        user_id: None,
        password: TEST_PASSWORD,
    };
    Walk {
        machine: &ACCOUNT,
        expect,
        test: "state_machines::account::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<AccountState, AccountEvent> for AccountWalker<'_> {
    async fn start(&mut self, walk: usize) -> AccountState {
        self.email = format!("walk-{walk}@example.test");
        self.user_id = None;
        let ip = Ipv4Addr::from(0x0a00_0000 + u32::try_from(walk).unwrap());
        self.bench.env = self.bench.app.env(Some(ip.into()));
        S::New
    }

    async fn step(
        &mut self,
        _from: AccountState,
        event: AccountEvent,
        expected: Expect<AccountState>,
    ) -> Step<AccountState> {
        let run = match self.user_id {
            None => self.bench.run_registration(event, &self.email).await,
            Some(user_id) => self.apply(event, user_id).await,
        };
        if run.accepted
            && matches!(
                event,
                E::ConfirmEmail | E::ResetPassword | E::ChangePassword
            )
        {
            self.password = NEW_PASSWORD;
        }
        if self.user_id.is_none() {
            self.user_id = self.bench.user_id_for(&self.email).await;
        }
        Step {
            state: run.state,
            accepted: run.accepted,
            broken: broken_rules(&run, expected),
        }
    }
}

impl AccountWalker<'_> {
    async fn apply(&self, event: AccountEvent, user_id: UserId) -> Run {
        let user = self.bench.user(user_id).await.unwrap();
        let before = self.bench.snapshot(user_id).await;
        let accepted = self.bench.apply(event, &user, self.password).await;
        Run {
            event,
            state: self.bench.state_of(user_id).await,
            accepted,
            before: Some(before),
            after: self.bench.snapshot(user_id).await,
        }
    }
}
