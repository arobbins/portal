use topcoat::asset::AssetBundle;

use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct FlashWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    visitor: Option<Visitor>,
}

#[sqlx::test]
async fn random_walks_follow_the_flash_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = FlashWalker {
        app: &app,
        assets: assets(),
        visitor: None,
    };
    Walk {
        machine: &FLASH,
        expect,
        test: "state_machines::flash::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<FlashState, FlashEvent> for FlashWalker<'_> {
    async fn start(&mut self, walk: usize) -> FlashState {
        let email = format!("flash-walk-{walk}@example.test");
        active_user(&email, &self.app.db).await;
        let ip = (0x0a00_0000 + u32::try_from(walk).unwrap()).to_be_bytes();
        let mut visitor = Visitor {
            browser: Browser::new(self.app, &self.assets, ip),
            email,
            password: TEST_PASSWORD,
            last_location: None,
        };
        assert!(visitor.browser.sign_in(&visitor.email, TEST_PASSWORD).await);
        visitor.arrange(S::Empty).await;
        self.visitor = Some(visitor);
        S::Empty
    }

    async fn step(
        &mut self,
        from: FlashState,
        event: FlashEvent,
        _expected: Expect<FlashState>,
    ) -> Step<FlashState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('password_submissions_by_ip', 'security_emails_to_address')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let visitor = self.visitor.as_mut().unwrap();
        let (state, broken) = visitor.run(from, event).await;
        if event == E::SignOut {
            let email = visitor.email.clone();
            assert!(visitor.browser.sign_in(&email, visitor.password).await);
        }
        Step {
            state,
            accepted: true,
            broken,
        }
    }
}
