use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct LockWalker {
    app: App,
    assets: AssetBundle,
    attempts: Option<Attempts>,
}

#[sqlx::test]
async fn random_walks_follow_the_rate_limit_model(db: PgPool) {
    let mut walker = LockWalker {
        app: App::for_tests(db),
        assets: assets(),
        attempts: None,
    };
    Walk {
        machine: &RATE_LIMIT,
        expect,
        test: "state_machines::rate_limit::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<LockState, LockEvent> for LockWalker {
    async fn start(&mut self, walk: usize) -> LockState {
        let cell = 1000 + u16::try_from(walk).unwrap();
        let email = format!("walk-{walk}@example.test");
        let other_email = format!("walk-other-{walk}@example.test");
        active_user(&email, &self.app.db).await;
        active_user(&other_email, &self.app.db).await;
        self.attempts = Some(Attempts {
            app: self.app.clone(),
            assets: self.assets.clone(),
            email,
            other_email,
            cell,
            browsers: 0,
        });
        S::Clear
    }

    async fn step(
        &mut self,
        from: LockState,
        event: LockEvent,
        _expected: Expect<LockState>,
    ) -> Step<LockState> {
        sqlx::query!("DELETE FROM rate_limit_hits WHERE bucket = 'password_submissions_by_ip'")
            .execute(&self.app.db)
            .await
            .unwrap();
        let attempts = self.attempts.as_mut().unwrap();
        let answer = attempts.apply(event).await;
        let state = attempts.state().await;
        let broken = attempts.broken_rules(from, event, answer, state).await;
        Step {
            state,
            accepted: true,
            broken,
        }
    }
}
