use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct KnownWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    visitor: Option<Visitor>,
}

#[sqlx::test]
async fn random_walks_follow_the_known_device_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = KnownWalker {
        app: &app,
        assets: assets(),
        visitor: None,
    };
    Walk {
        machine: &KNOWN_DEVICE,
        expect,
        test: "state_machines::known_device::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<KnownState, KnownEvent> for KnownWalker<'_> {
    async fn start(&mut self, walk: usize) -> KnownState {
        let ip = (0x0a00_0000 + u32::try_from(walk).unwrap()).to_be_bytes();
        let email = format!("known-walk-{walk}@example.test");
        self.visitor = Some(Visitor {
            app: self.app.clone(),
            browser: Browser::new(self.app, &self.assets, ip),
            user: active_user(&email, &self.app.db).await,
            password: TEST_PASSWORD,
            alerts_on: true,
        });
        S::Unknown
    }

    async fn step(
        &mut self,
        from: KnownState,
        event: KnownEvent,
        _expected: Expect<KnownState>,
    ) -> Step<KnownState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('emails_to_address', 'security_emails_to_address', 'email_requests_by_ip', 'password_submissions_by_ip')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let visitor = self.visitor.as_mut().unwrap();
        visitor.browser.post(LOGOUT_PATH, "").await;
        let (state, accepted, broken) = step(visitor, from, event).await;
        Step {
            state,
            accepted,
            broken,
        }
    }
}
