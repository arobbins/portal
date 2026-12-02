use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct LinkWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    admin: Caller,
    holder: Option<Holder>,
}

#[sqlx::test]
async fn random_walks_follow_the_emailed_link_model(db: PgPool) {
    let app = App::for_tests(db.clone());
    let mut walker = LinkWalker {
        app: &app,
        assets: assets(),
        admin: admin_caller("link-admin@example.test", &db).await,
        holder: None,
    };
    Walk {
        machine: &EMAILED_LINK,
        expect,
        test: "state_machines::emailed_link::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<LinkState, LinkEvent> for LinkWalker<'_> {
    async fn start(&mut self, walk: usize) -> LinkState {
        let ip = (0x0a00_0000 + u32::try_from(walk).unwrap()).to_be_bytes();
        let holder = Holder::arrange(self.app, &self.assets, &self.admin, ip, S::New).await;
        self.holder = Some(holder);
        S::New
    }

    async fn step(
        &mut self,
        _from: LinkState,
        event: LinkEvent,
        _expected: Expect<LinkState>,
    ) -> Step<LinkState> {
        let holder = self.holder.as_mut().unwrap();
        let (state, accepted, broken) = holder.run(event).await;
        Step {
            state: state.unwrap(),
            accepted,
            broken,
        }
    }
}
