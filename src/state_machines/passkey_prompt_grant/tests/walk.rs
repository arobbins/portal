use topcoat::asset::AssetBundle;

use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct GrantWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    visitor: Option<Visitor>,
}

#[sqlx::test]
async fn random_walks_follow_the_passkey_prompt_grant_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = GrantWalker {
        app: &app,
        assets: assets(),
        visitor: None,
    };
    Walk {
        machine: &PASSKEY_PROMPT_GRANT,
        expect,
        test: "state_machines::passkey_prompt_grant::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<GrantState, GrantEvent> for GrantWalker<'_> {
    async fn start(&mut self, walk: usize) -> GrantState {
        let db = &self.app.db;
        let email = format!("granted-walk-{walk}@example.test");
        let other_email = format!("granted-other-walk-{walk}@example.test");
        let user = active_user(&email, db).await;
        let other = active_user(&other_email, db).await;
        sqlx::query!(
            "UPDATE users SET passkey_prompt_after = 'infinity' WHERE id = $1",
            other.id.get()
        )
        .execute(db)
        .await
        .unwrap();
        let ip = (0x0a00_0000 + u32::try_from(walk).unwrap()).to_be_bytes();
        let mut visitor = Visitor {
            db: db.clone(),
            browser: Browser::new(self.app, &self.assets, ip),
            user_id: user.id,
            own_id: user.id,
            email,
            other_email,
            password: TEST_PASSWORD,
        };
        visitor.arrange(S::None).await;
        self.visitor = Some(visitor);
        S::None
    }

    async fn step(
        &mut self,
        from: GrantState,
        event: GrantEvent,
        _expected: Expect<GrantState>,
    ) -> Step<GrantState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('password_submissions_by_ip', 'security_emails_to_address')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let (state, broken) = self.visitor.as_mut().unwrap().step(from, event).await;
        Step {
            state,
            accepted: true,
            broken,
        }
    }
}
