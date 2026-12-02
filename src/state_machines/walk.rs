use std::collections::BTreeSet;
use std::path::PathBuf;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use serde_json::json;

use super::{Expect, Labeled, Machine};
use crate::config::state_machine_walks;

const DEFAULT_WALKS: usize = 40;
const STEPS_PER_WALK: usize = 16;

pub struct Step<S> {
    pub state: S,
    pub accepted: bool,
    pub broken: Vec<&'static str>,
}

pub trait Walker<S, E> {
    async fn start(&mut self, walk: usize) -> S;
    async fn step(&mut self, from: S, event: E, expected: Expect<S>) -> Step<S>;
}

pub struct Walk<S: 'static, E: 'static> {
    pub machine: &'static Machine<S, E>,
    pub expect: fn(S, E) -> Expect<S>,
    pub test: &'static str,
}

struct Trail<'w, S: 'static, E: 'static> {
    walk: &'w Walk<S, E>,
    seed: u64,
    number: usize,
    lines: Vec<String>,
}

impl<S, E> Drop for Trail<'_, S, E> {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            return;
        }
        let steps: Vec<String> = self
            .lines
            .iter()
            .enumerate()
            .map(|(index, line)| format!("  {}. {line}", index + 1))
            .collect();
        eprintln!(
            "{} walk {}:\n{}\nReplay: STATE_MACHINE_WALK_SEED={} cargo test {}",
            self.walk.machine.name,
            self.number,
            steps.join("\n"),
            self.seed,
            self.walk.test
        );
    }
}

impl<S: Labeled, E: Labeled> Walk<S, E> {
    pub async fn run(&self, walker: &mut impl Walker<S, E>) {
        let settings = state_machine_walks();
        let seed = settings.seed.unwrap_or_else(rand::random);
        let walks = settings.walks.unwrap_or(DEFAULT_WALKS);
        let mut rng = StdRng::seed_from_u64(seed);
        let mut covered = BTreeSet::new();
        let mut steps = 0;
        for number in 0..walks {
            let mut trail = Trail {
                walk: self,
                seed,
                number,
                lines: Vec::new(),
            };
            self.walk_once(walker, &mut trail, &mut rng, &mut covered)
                .await;
            steps += trail.lines.len();
        }
        self.write_report(seed, walks, steps, &covered);
    }

    async fn walk_once(
        &self,
        walker: &mut impl Walker<S, E>,
        trail: &mut Trail<'_, S, E>,
        rng: &mut StdRng,
        covered: &mut BTreeSet<(&'static str, &'static str)>,
    ) {
        let mut state = walker.start(trail.number).await;
        while trail.lines.len() < STEPS_PER_WALK {
            let Some(event) = self.pick(state, rng) else {
                return;
            };
            let taken = format!("{} + {} →", state.label(), event.label());
            trail.lines.push(format!("{taken} ?"));
            let expected = (self.expect)(state, event);
            let step = walker.step(state, event, expected).await;
            *trail.lines.last_mut().unwrap() = format!("{taken} {}", step.state.label());
            if let Some(problem) = problem(state, &step, expected) {
                panic!(
                    "{} walk {} broke at step {}: {problem}",
                    self.machine.name,
                    trail.number,
                    trail.lines.len()
                );
            }
            covered.insert((state.id(), event.id()));
            state = step.state;
        }
    }

    fn pick(&self, state: S, rng: &mut StdRng) -> Option<E> {
        if self.machine.terminal.contains(&state) {
            return None;
        }
        let possible: Vec<E> = self
            .machine
            .events
            .iter()
            .copied()
            .filter(|&event| !matches!((self.expect)(state, event), Expect::Unreachable(_)))
            .collect();
        if possible.is_empty() {
            return None;
        }
        Some(possible[rng.gen_range(0..possible.len())])
    }

    fn reachable(&self) -> usize {
        self.machine
            .states
            .iter()
            .filter(|state| !self.machine.terminal.contains(state))
            .map(|&state| {
                self.machine
                    .events
                    .iter()
                    .filter(|&&event| {
                        !matches!((self.expect)(state, event), Expect::Unreachable(_))
                    })
                    .count()
            })
            .sum()
    }

    fn write_report(
        &self,
        seed: u64,
        walks: usize,
        steps: usize,
        covered: &BTreeSet<(&str, &str)>,
    ) {
        let report = json!({
            "name": self.machine.name,
            "test": self.test,
            "seed": seed,
            "walks": walks,
            "steps": steps,
            "covered": covered.len(),
            "reachable": self.reachable(),
        });
        let directory =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/state-machines/walks");
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join(format!(
            "{}.json",
            self.machine.name.to_lowercase().replace(' ', "-")
        ));
        std::fs::write(file, serde_json::to_string_pretty(&report).unwrap()).unwrap();
    }
}

fn problem<S: Labeled>(from: S, step: &Step<S>, expected: Expect<S>) -> Option<String> {
    if !step.broken.is_empty() {
        return Some(format!("broken rules: {:?}", step.broken));
    }
    match expected {
        Expect::Moves(to) if !step.accepted || step.state != to => Some(format!(
            "expected {}, got {} (accepted: {})",
            to.label(),
            step.state.label(),
            step.accepted
        )),
        Expect::Refused if step.state != from => Some(format!(
            "expected a refusal, but it moved to {}",
            step.state.label()
        )),
        _ => None,
    }
}
