use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

const FIRST_WALK_CELL: u32 = 1000;

struct ConnectionWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    admin: Caller,
    linked: Option<Linked>,
}

#[sqlx::test]
async fn random_walks_follow_the_connection_model(db: PgPool) {
    let app = App::for_tests(db.clone());
    let mut walker = ConnectionWalker {
        app: &app,
        assets: assets(),
        admin: admin_caller("connection-admin@example.test", &db).await,
        linked: None,
    };
    Walk {
        machine: &CONNECTION,
        expect,
        test: "state_machines::connection::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<ConnectionState, ConnectionEvent> for ConnectionWalker<'_> {
    async fn start(&mut self, walk: usize) -> ConnectionState {
        let cell = FIRST_WALK_CELL + u32::try_from(walk).unwrap();
        let linked = Linked::arrange(self.app, &self.assets, &self.admin, cell, S::None).await;
        self.linked = Some(linked);
        S::None
    }

    async fn step(
        &mut self,
        from: ConnectionState,
        event: ConnectionEvent,
        _expected: Expect<ConnectionState>,
    ) -> Step<ConnectionState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('authorization_starts_by_ip', 'token_requests_by_client_and_ip', 'token_requests_by_ip', 'password_submissions_by_ip', 'email_requests_by_ip', 'emails_to_address', 'security_emails_to_address', 'api_calls_by_app')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let linked = self.linked.as_mut().unwrap();
        linked.stay_signed_in(from).await;
        if from == S::Connected && event == E::AdminDisables {
            assert!(linked.refresh().await);
        }
        let (state, accepted, broken) = linked.step(from, event).await;
        Step {
            state,
            accepted,
            broken,
        }
    }
}

impl Linked {
    async fn stay_signed_in(&mut self, state: ConnectionState) {
        let disabled = matches!(
            state,
            S::Suspended | S::NoneSuspended | S::DisconnectedSuspended
        );
        if disabled
            || self.browser.get(crate::routes::ACCOUNT_PATH).await.status() == StatusCode::OK
        {
            return;
        }
        let email = self.user.email.clone();
        assert!(self.browser.sign_in(&email, self.password).await);
    }
}
