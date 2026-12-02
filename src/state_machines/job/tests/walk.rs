use super::*;
use crate::state_machines::walk::{Step, Walk, Walker};

struct JobWalker {
    app: App,
    bench: Option<Bench>,
}

#[sqlx::test]
async fn random_walks_follow_the_job_model(db: PgPool) {
    let _one_at_a_time = ONE_AT_A_TIME.lock().await;
    let mut walker = JobWalker {
        app: App::for_tests(db),
        bench: None,
    };
    Walk {
        machine: &JOB,
        expect,
        test: "state_machines::job::tests::walk",
    }
    .run(&mut walker)
    .await;
}

impl Walker<JobState, JobEvent> for JobWalker {
    async fn start(&mut self, _walk: usize) -> JobState {
        sqlx::query!("DELETE FROM jobs")
            .execute(&self.app.db)
            .await
            .unwrap();
        self.bench = Some(Bench::new(&self.app));
        S::New
    }

    async fn step(
        &mut self,
        from: JobState,
        event: JobEvent,
        _expected: Expect<JobState>,
    ) -> Step<JobState> {
        let bench = self.bench.as_mut().unwrap();
        let (state, accepted, broken) = bench.step(from, event).await;
        Step {
            state: state.unwrap(),
            accepted,
            broken,
        }
    }
}
