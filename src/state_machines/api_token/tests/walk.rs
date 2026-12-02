use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct TokenWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    admin: Caller,
    holder: Option<Holder>,
}

#[sqlx::test]
async fn random_walks_follow_the_api_token_model(db: PgPool) {
    let app = App::for_tests(db.clone());
    let mut walker = TokenWalker {
        app: &app,
        assets: assets(),
        admin: admin(&db).await,
        holder: None,
    };
    Walk {
        machine: &API_TOKEN,
        expect,
        test: "state_machines::api_token::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<TokenState, TokenEvent> for TokenWalker<'_> {
    async fn start(&mut self, walk: usize) -> TokenState {
        let email = format!("token-walk-{walk}@example.test");
        let ip = (0x0a00_0000 + u32::try_from(walk).unwrap()).to_be_bytes();
        let holder = Holder::arrange(self.app, &self.assets, &self.admin, &email, ip, S::New).await;
        self.holder = Some(holder);
        S::New
    }

    async fn step(
        &mut self,
        _from: TokenState,
        event: TokenEvent,
        _expected: Expect<TokenState>,
    ) -> Step<TokenState> {
        sqlx::query!("DELETE FROM rate_limit_hits WHERE bucket = 'failed_api_auth_by_ip'")
            .execute(&self.app.db)
            .await
            .unwrap();
        let holder = self.holder.as_mut().unwrap();
        let (state, accepted, broken) = step(holder, event).await;
        Step {
            state,
            accepted,
            broken,
        }
    }
}
