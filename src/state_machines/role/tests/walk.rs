use std::net::Ipv4Addr;

use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct RoleWalker<'a> {
    app: &'a App,
    email: String,
    ip: Ipv4Addr,
}

#[sqlx::test]
async fn random_walks_follow_the_role_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = RoleWalker {
        app: &app,
        email: String::new(),
        ip: Ipv4Addr::UNSPECIFIED,
    };
    Walk {
        machine: &ROLE,
        expect,
        test: "state_machines::role::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<RoleState, RoleEvent> for RoleWalker<'_> {
    async fn start(&mut self, walk: usize) -> RoleState {
        self.email = format!("walk-{walk}@example.test");
        self.ip = Ipv4Addr::from(0x0a00_0000 + u32::try_from(walk).unwrap());
        S::New
    }

    async fn step(
        &mut self,
        _from: RoleState,
        event: RoleEvent,
        expected: Expect<RoleState>,
    ) -> Step<RoleState> {
        let run = apply(&self.app.env(Some(self.ip.into())), event, &self.email).await;
        Step {
            state: run.state,
            accepted: run.accepted,
            broken: broken_rules(&run, expected),
        }
    }
}
