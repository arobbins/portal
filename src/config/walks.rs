use std::env;
use std::str::FromStr;

pub struct WalkSettings {
    pub seed: Option<u64>,
    pub walks: Option<usize>,
}

pub fn state_machine_walks() -> WalkSettings {
    WalkSettings {
        seed: read("STATE_MACHINE_WALK_SEED"),
        walks: read("STATE_MACHINE_WALKS"),
    }
}

fn read<T: FromStr>(key: &str) -> Option<T> {
    let value = env::var(key).ok()?;
    match value.parse() {
        Ok(parsed) => Some(parsed),
        Err(_) => panic!("{key}={value} isn't a whole number"),
    }
}
