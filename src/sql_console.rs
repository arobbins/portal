#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a command-line tool stops with the error"
)]

mod queries;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use serde_json::Value;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};

use queries::{
    query_apply_column_grants, query_list_readable_columns, query_list_relation_columns,
};

const HIDDEN_WORDS: [&str; 4] = ["password", "hash", "secret", "public_key"];
const HIDDEN_SCHEMAS: [&str; 1] = ["tower_sessions"];
const HIDDEN_COLUMNS: [(&str, &str, &str); 2] = [
    ("public", "jobs", "payload"),
    ("public", "user_passkeys", "passkey"),
];
const INSUFFICIENT_PRIVILEGE: &str = "42501";

struct RelationColumn {
    schema: String,
    table: String,
    column: String,
    relation: String,
    quoted: String,
}

impl RelationColumn {
    fn hidden(&self) -> bool {
        let named = (
            self.schema.as_str(),
            self.table.as_str(),
            self.column.as_str(),
        );
        let lowercase = self.column.to_lowercase();
        HIDDEN_SCHEMAS.contains(&named.0)
            || HIDDEN_COLUMNS.contains(&named)
            || HIDDEN_WORDS.iter().any(|word| lowercase.contains(word))
    }
}

#[derive(Debug)]
enum ConsoleError {
    Database(sqlx::Error),
    Exposed(String),
}

impl From<sqlx::Error> for ConsoleError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl std::fmt::Display for ConsoleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(error) => f.write_str(&explain(error)),
            Self::Exposed(column) => write!(
                f,
                "{column} is still readable after the console's grants, so this role bypasses \
                 them (a superuser or a member of pg_read_all_data): run the console as the \
                 app's own role"
            ),
        }
    }
}

pub async fn run(database_url: &str, query: Option<String>) {
    let Some(query) = query else {
        eprintln!("usage: webserver sql \"SELECT …\"");
        std::process::exit(2);
    };
    let db = PgPool::connect(database_url)
        .await
        .expect("could not connect to DATABASE_URL");

    match read_rows(&db, &query).await {
        Ok(rows) if rows.is_empty() => println!("(no rows)"),
        Ok(rows) => rows.iter().for_each(|row| println!("{row}")),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}

async fn read_rows(db: &PgPool, query: &str) -> Result<Vec<Value>, ConsoleError> {
    let mut tx = db.begin().await?;
    sqlx::query("SET LOCAL statement_timeout = '10s'")
        .execute(&mut *tx)
        .await?;
    sqlx::query("SET LOCAL idle_in_transaction_session_timeout = '10s'")
        .execute(&mut *tx)
        .await?;
    hide_secret_columns(&mut tx).await?;
    sqlx::query("SET TRANSACTION READ ONLY")
        .execute(&mut *tx)
        .await?;
    let wrapped = format!(
        "SELECT to_jsonb(row) FROM ({}) AS row",
        query.trim().trim_end_matches(';')
    );
    let rows: Vec<Value> = sqlx::query_scalar(AssertSqlSafe(wrapped))
        .fetch_all(&mut *tx)
        .await?;
    tx.rollback().await?;

    Ok(rows)
}

async fn hide_secret_columns(db: &mut PgConnection) -> Result<(), ConsoleError> {
    let columns = query_list_relation_columns(&mut *db).await?;
    let statements = grant_statements(&columns);
    if !statements.is_empty() {
        query_apply_column_grants(&statements, &mut *db).await?;
    }
    exposed(&query_list_readable_columns(db).await?)
}

fn grant_statements(columns: &[RelationColumn]) -> String {
    let mut visible: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for column in columns {
        let names = visible.entry(&column.relation).or_default();
        if !column.hidden() {
            names.push(&column.quoted);
        }
    }
    visible
        .iter()
        .map(|(relation, names)| {
            let revoke = format!("REVOKE ALL ON {relation} FROM PUBLIC, CURRENT_USER;");
            if names.is_empty() {
                revoke
            } else {
                let names = names.join(", ");
                format!("{revoke}\nGRANT SELECT ({names}) ON {relation} TO CURRENT_USER;")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn exposed(readable: &[RelationColumn]) -> Result<(), ConsoleError> {
    match readable.iter().find(|column| column.hidden()) {
        Some(column) => Err(ConsoleError::Exposed(format!(
            "{}.{}.{}",
            column.schema, column.table, column.column
        ))),
        None => Ok(()),
    }
}

fn explain(error: &sqlx::Error) -> String {
    let Some(refusal) = error.as_database_error().filter(|database| {
        database
            .code()
            .is_some_and(|code| code == INSUFFICIENT_PRIVILEGE)
    }) else {
        return error.to_string();
    };
    let columns: Vec<String> = HIDDEN_COLUMNS
        .iter()
        .map(|(_, table, column)| format!("{table}.{column}"))
        .collect();
    format!(
        "{}: hidden by the console (columns whose names contain {}, the {} schema and {}). \
         SELECT * and whole rows include them, so name the columns you need.",
        refusal.message(),
        HIDDEN_WORDS.join(", "),
        HIDDEN_SCHEMAS.join(", "),
        columns.join(", ")
    )
}
