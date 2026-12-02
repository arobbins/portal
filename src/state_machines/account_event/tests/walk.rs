use std::net::Ipv4Addr;

use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct EventWalker {
    app: App,
    walk: usize,
    accounts: usize,
    owner: Option<Owner>,
}

#[sqlx::test]
async fn random_walks_follow_the_account_event_model(db: PgPool) {
    let mut walker = EventWalker {
        app: App::for_tests(db),
        walk: 0,
        accounts: 0,
        owner: None,
    };
    Walk {
        machine: &ACCOUNT_EVENT,
        expect,
        test: "state_machines::account_event::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<EventState, EventEvent> for EventWalker {
    async fn start(&mut self, walk: usize) -> EventState {
        self.walk = walk;
        self.owner = Some(self.new_owner().await);
        S::None
    }

    async fn step(
        &mut self,
        from: EventState,
        event: EventEvent,
        _expected: Expect<EventState>,
    ) -> Step<EventState> {
        let owner = self.owner.as_mut().unwrap();
        let (state, broken) = owner.step(event).await;
        if from == S::None && event == E::AccountDeleted {
            self.owner = Some(self.new_owner().await);
        }
        Step {
            state,
            accepted: true,
            broken,
        }
    }
}

impl EventWalker {
    async fn new_owner(&mut self) -> Owner {
        self.accounts += 1;
        let email = format!("walk-{}-{}@example.test", self.walk, self.accounts);
        Owner {
            app: self.app.clone(),
            user_id: active_user(&email, &self.app.db).await.id,
            entry: None,
            renames: 0,
            ip: Some(Ipv4Addr::from(0x0a00_0000 + u32::try_from(self.accounts).unwrap()).into()),
        }
    }
}
