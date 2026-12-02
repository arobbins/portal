use topcoat::asset::AssetBundle;

use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct ProofWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    holder: Option<Holder>,
}

#[sqlx::test]
async fn random_walks_follow_the_passkey_reauth_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = ProofWalker {
        app: &app,
        assets: assets(),
        holder: None,
    };
    Walk {
        machine: &PASSKEY_REAUTH,
        expect,
        test: "state_machines::passkey_reauth::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<ProofState, ProofEvent> for ProofWalker<'_> {
    async fn start(&mut self, walk: usize) -> ProofState {
        let db = &self.app.db;
        let user = active_user(&format!("proof-walk-{walk}@example.test"), db).await;
        let other = active_user(&format!("proof-other-walk-{walk}@example.test"), db).await;
        let ip = (0x0a00_0000 + u32::try_from(walk).unwrap()).to_be_bytes();
        let mut holder = Holder {
            db: db.clone(),
            browser: Browser::new(self.app, &self.assets, ip),
            user: fetch(user.id, db).await,
            other: fetch(other.id, db).await,
            password: TEST_PASSWORD,
            other_password: TEST_PASSWORD,
            changes: 0,
        };
        let email = holder.user.email.clone();
        assert!(holder.browser.sign_in(&email, TEST_PASSWORD).await);
        holder.arrange(S::None).await;
        self.holder = Some(holder);
        S::None
    }

    async fn step(
        &mut self,
        from: ProofState,
        event: ProofEvent,
        _expected: Expect<ProofState>,
    ) -> Step<ProofState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('password_submissions_by_ip', 'email_requests_by_ip', 'emails_to_address', 'security_emails_to_address')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let (state, broken) = self.holder.as_mut().unwrap().run(from, event).await;
        Step {
            state,
            accepted: true,
            broken,
        }
    }
}
