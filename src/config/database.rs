use std::env;

use super::reader::Reader;

const DEFAULT_DATABASE_CONNECTIONS: u32 = 10;

#[expect(
    clippy::expect_used,
    reason = "startup and command-line tools stop without a database"
)]
pub fn database_url() -> String {
    env::var("DATABASE_URL").expect("DATABASE_URL must be set")
}

pub(super) fn parse_database_connections(reader: &mut Reader<'_>) -> u32 {
    let connections = reader
        .parse_optional("DATABASE_MAX_CONNECTIONS", "a whole number, 1 or more")
        .unwrap_or(DEFAULT_DATABASE_CONNECTIONS);
    if connections == 0 {
        reader
            .problems
            .push("DATABASE_MAX_CONNECTIONS must be 1 or more".to_string());
    }
    connections
}
