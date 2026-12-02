use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

const FIRST_WALK_CELL: u32 = 1000;

struct PromptWalker<'a> {
    app: &'a App,
    assets: AssetBundle,
    person: Option<Person>,
}

#[sqlx::test]
async fn random_walks_follow_the_passkey_prompt_model(db: PgPool) {
    let app = App::for_tests(db);
    let mut walker = PromptWalker {
        app: &app,
        assets: assets(),
        person: None,
    };
    Walk {
        machine: &PASSKEY_PROMPT,
        expect,
        test: "state_machines::passkey_prompt::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<PromptState, PromptEvent> for PromptWalker<'_> {
    async fn start(&mut self, walk: usize) -> PromptState {
        let cell = FIRST_WALK_CELL + u32::try_from(walk).unwrap();
        let person = Person::arrange(self.app, &self.assets, cell, S::Due).await;
        self.person = Some(person);
        S::Due
    }

    async fn step(
        &mut self,
        from: PromptState,
        event: PromptEvent,
        _expected: Expect<PromptState>,
    ) -> Step<PromptState> {
        let (state, broken) = self.person.as_mut().unwrap().step(from, event).await;
        Step {
            state,
            accepted: true,
            broken,
        }
    }
}
