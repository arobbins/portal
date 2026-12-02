use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct TermsWalker {
    app: App,
    assets: AssetBundle,
    reader: Option<Reader>,
}

#[sqlx::test]
async fn random_walks_follow_the_terms_record_model(db: PgPool) {
    let mut walker = TermsWalker {
        app: App::for_tests(db),
        assets: assets(),
        reader: None,
    };
    Walk {
        machine: &TERMS_RECORD,
        expect,
        test: "state_machines::terms_record::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<TermsState, TermsEvent> for TermsWalker {
    async fn start(&mut self, walk: usize) -> TermsState {
        let [high, low] = u16::try_from(walk).unwrap().to_be_bytes();
        self.reader = Some(Reader {
            app: self.app.clone(),
            assets: self.assets.clone(),
            browser: Browser::new(&self.app, &self.assets, [198, 52 + high, 171, low]),
            email: format!("walk-{walk}@example.test"),
            ip: [198, 52 + high, 172, low],
        });
        S::New
    }

    async fn step(
        &mut self,
        from: TermsState,
        event: TermsEvent,
        _expected: Expect<TermsState>,
    ) -> Step<TermsState> {
        let reader = self.reader.as_mut().unwrap();
        let (state, accepted, broken) = reader.step(from, event).await;
        if from == S::New && state != S::New {
            reader.confirm_email().await;
        }
        Step {
            state,
            accepted,
            broken,
        }
    }
}
