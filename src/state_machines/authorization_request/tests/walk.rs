use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

const FIRST_WALK_CELL: u32 = 1000;

struct RequestWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    owner: Option<Owner>,
}

#[sqlx::test]
async fn random_walks_follow_the_authorization_request_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = RequestWalker {
        app: &app,
        assets: assets(),
        owner: None,
    };
    Walk {
        machine: &AUTHORIZATION_REQUEST,
        expect,
        test: "state_machines::authorization_request::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<RequestState, RequestEvent> for RequestWalker<'_> {
    async fn start(&mut self, walk: usize) -> RequestState {
        let cell = FIRST_WALK_CELL + u32::try_from(walk).unwrap();
        self.owner = Some(Owner::arrange(self.app, &self.assets, cell, S::New).await);
        S::New
    }

    async fn step(
        &mut self,
        from: RequestState,
        event: RequestEvent,
        _expected: Expect<RequestState>,
    ) -> Step<RequestState> {
        sqlx::query!(
            "DELETE FROM rate_limit_hits WHERE bucket IN ('authorization_starts_by_ip', 'token_requests_by_client_and_ip', 'token_requests_by_ip', 'password_submissions_by_ip', 'security_emails_to_address')"
        )
        .execute(&self.app.db)
        .await
        .unwrap();
        let (state, accepted, broken) = self.owner.as_mut().unwrap().step(from, event).await;
        Step {
            state,
            accepted,
            broken,
        }
    }
}
