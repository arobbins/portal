use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct ChangeWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    admin: Caller,
    mover: Option<Mover>,
}

#[sqlx::test]
async fn random_walks_follow_the_email_change_model(db: PgPool) {
    let app = App::for_tests(db.clone());
    let mut walker = ChangeWalker {
        app: &app,
        assets: assets(),
        admin: admin_caller("change-admin@example.test", &db).await,
        mover: None,
    };
    Walk {
        machine: &EMAIL_CHANGE,
        expect,
        test: "state_machines::email_change::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<ChangeState, ChangeEvent> for ChangeWalker<'_> {
    async fn start(&mut self, walk: usize) -> ChangeState {
        let ip = (0x0a00_0000 + u32::try_from(walk).unwrap()).to_be_bytes();
        let mover = Mover::arrange(self.app, &self.assets, &self.admin, ip, S::Unchanged).await;
        self.mover = Some(mover);
        S::Unchanged
    }

    async fn step(
        &mut self,
        _from: ChangeState,
        event: ChangeEvent,
        _expected: Expect<ChangeState>,
    ) -> Step<ChangeState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('email_requests_by_ip', 'password_submissions_by_ip')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let (state, accepted, broken) = self.mover.as_mut().unwrap().run(event).await;
        Step {
            state,
            accepted,
            broken,
        }
    }
}
