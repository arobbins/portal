use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct LogWalker {
    app: App,
    viewer: Caller,
    walk: usize,
    admins: usize,
    bench: Option<Bench>,
}

#[sqlx::test]
async fn random_walks_follow_the_admin_log_model(db: PgPool) {
    let app = App::for_tests(db.clone());
    let mut walker = LogWalker {
        app,
        viewer: admin_caller("log-viewer@example.test", &db).await,
        walk: 0,
        admins: 0,
        bench: None,
    };
    Walk {
        machine: &ADMIN_LOG,
        expect,
        test: "state_machines::admin_log::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<LogState, LogEvent> for LogWalker {
    async fn start(&mut self, walk: usize) -> LogState {
        self.walk = walk;
        sqlx::query!("DELETE FROM admin_log")
            .execute(&self.app.db)
            .await
            .unwrap();
        let target = active_user(&format!("logged-walk-{walk}@example.test"), &self.app.db).await;
        self.bench = Some(Bench {
            app: self.app.clone(),
            admin: self.next_admin().await,
            viewer: self.viewer.clone(),
            target: TargetUser {
                id: target.public_id.clone(),
            },
            target_email: target.email.clone(),
        });
        S::Nothing
    }

    async fn step(
        &mut self,
        _from: LogState,
        event: LogEvent,
        _expected: Expect<LogState>,
    ) -> Step<LogState> {
        let (state, accepted, broken) = self.bench.as_ref().unwrap().step(event).await;
        if event == E::ActingAdminLeaves {
            let admin = self.next_admin().await;
            self.bench.as_mut().unwrap().admin = admin;
        }
        Step {
            state,
            accepted,
            broken,
        }
    }
}

impl LogWalker {
    async fn next_admin(&mut self) -> Caller {
        self.admins += 1;
        let email = format!("acting-walk-{}-{}@example.test", self.walk, self.admins);
        admin_caller(&email, &self.app.db).await
    }
}
