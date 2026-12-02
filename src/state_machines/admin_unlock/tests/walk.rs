use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct UnlockWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    email: String,
    admin: Option<Admin>,
}

#[sqlx::test]
async fn random_walks_follow_the_admin_unlock_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = UnlockWalker {
        app: &app,
        assets: assets(),
        email: String::new(),
        admin: None,
    };
    Walk {
        machine: &ADMIN_UNLOCK,
        expect,
        test: "state_machines::admin_unlock::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<UnlockState, UnlockEvent> for UnlockWalker<'_> {
    async fn start(&mut self, walk: usize) -> UnlockState {
        let ip = (0x0a00_0000 + u32::try_from(walk).unwrap()).to_be_bytes();
        self.email = format!("unlock-walk-{walk}@example.test");
        let mut admin = Admin {
            browser: Browser::new(self.app, &self.assets, ip),
            db: self.app.db.clone(),
            last_confirm_target: None,
            password: TEST_PASSWORD,
        };
        admin.arrange(S::Locked, &self.email).await;
        self.admin = Some(admin);
        S::Locked
    }

    async fn step(
        &mut self,
        from: UnlockState,
        event: UnlockEvent,
        _expected: Expect<UnlockState>,
    ) -> Step<UnlockState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('password_submissions_by_ip', 'failed_logins_by_account_and_ip', 'failed_logins_by_account')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let admin = self.admin.as_mut().unwrap();
        let (state, accepted, broken) = admin.step(from, event, &self.email).await;
        Step {
            state,
            accepted,
            broken,
        }
    }
}
