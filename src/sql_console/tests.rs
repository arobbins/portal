use serde_json::json;
use sqlx::PgPool;
use tower_sessions_sqlx_store::PostgresStore;

use super::*;
use crate::user::testing::active_user;

async fn console_db(db: &PgPool) -> PgPool {
    PostgresStore::new(db.clone()).migrate().await.unwrap();
    active_user("reader@example.test", db).await;
    db.clone()
}

async fn refusal(db: &PgPool, query: &str) -> String {
    let error = read_rows(db, query)
        .await
        .expect_err(&format!("the console ran {query}"));
    error.to_string()
}

#[sqlx::test]
async fn ordinary_queries_still_read_rows(db: PgPool) {
    let db = console_db(&db).await;

    let one = read_rows(&db, "SELECT 1 AS one;").await.unwrap();
    let users = read_rows(&db, "SELECT name, email FROM users")
        .await
        .unwrap();
    let jobs = read_rows(&db, "SELECT count(kind) AS jobs FROM jobs")
        .await
        .unwrap();

    assert_eq!(one, vec![json!({ "one": 1 })]);
    assert_eq!(users.len(), 1);
    assert_eq!(users[0]["email"], json!("reader@example.test"));
    assert_eq!(jobs, vec![json!({ "jobs": 0 })]);
}

#[sqlx::test]
async fn secret_columns_are_refused_however_the_query_names_them(db: PgPool) {
    let db = console_db(&db).await;

    for query in [
        "SELECT password AS x FROM users",
        "SELECT left(password, 9) AS p FROM users",
        "SELECT row_to_json(u) FROM users u",
        "SELECT * FROM users",
        "SELECT id FROM tower_sessions.session",
        "SELECT payload FROM jobs",
        "SELECT secret FROM user_two_factor",
        "SELECT token_hash FROM api_tokens",
        "SELECT code_hash FROM recovery_codes",
        "SELECT query_to_xml('SELECT password FROM users', true, false, '')",
        "SELECT set_config('role', session_user, true), \
         query_to_xml('SELECT password FROM users', true, false, '')",
    ] {
        let message = refusal(&db, query).await;
        assert!(
            message.contains("hidden by the console"),
            "{query}: {message}"
        );
    }
}

#[sqlx::test]
async fn the_app_keeps_every_column_after_the_console_runs(db: PgPool) {
    let db = console_db(&db).await;
    refusal(&db, "SELECT password FROM users").await;

    let passwords: Vec<Option<String>> = sqlx::query_scalar("SELECT password FROM users")
        .fetch_all(&db)
        .await
        .unwrap();

    assert_eq!(passwords.len(), 1);
}

#[sqlx::test]
async fn the_console_refuses_writes_and_stays_read_only(db: PgPool) {
    let db = console_db(&db).await;

    for (query, said) in [
        (
            "WITH gone AS (DELETE FROM users RETURNING id) SELECT * FROM gone",
            "top level",
        ),
        (
            "SELECT nextval(pg_get_serial_sequence('jobs', 'id'))",
            "read-only transaction",
        ),
        ("SELECT lo_create(0)", "read-only transaction"),
        (
            "SELECT set_config('transaction_read_only', 'off', true)",
            "read-write mode",
        ),
    ] {
        let message = refusal(&db, query).await;
        assert!(message.contains(said), "{query}: {message}");
    }
}

#[sqlx::test]
async fn no_statistics_expose_a_hidden_column(db: PgPool) {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT DISTINCT n.nspname::text, c.relname::text, a.attname::text, '', ''
         FROM pg_depend d
         JOIN pg_class c ON c.oid = d.refobjid
         JOIN pg_namespace n ON n.oid = c.relnamespace
         JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = d.refobjsubid
         WHERE d.refclassid = 'pg_class'::regclass
           AND (d.classid = 'pg_statistic_ext'::regclass
             OR EXISTS (SELECT 1 FROM pg_index i
                        WHERE i.indexrelid = d.objid AND i.indexprs IS NOT NULL))",
    )
    .fetch_all(&db)
    .await
    .unwrap();

    let exposed: Vec<String> = rows
        .into_iter()
        .map(|(schema, table, name, _, _)| column(&schema, &table, &name))
        .filter(RelationColumn::hidden)
        .map(|hidden| format!("{}.{}", hidden.relation, hidden.column))
        .collect();

    assert!(exposed.is_empty(), "pg_stats shows values of {exposed:?}");
}

fn column(schema: &str, table: &str, name: &str) -> RelationColumn {
    RelationColumn {
        schema: schema.into(),
        table: table.into(),
        column: name.into(),
        relation: format!("{schema}.{table}"),
        quoted: name.into(),
    }
}

#[test]
fn a_role_that_still_reads_a_hidden_column_stops_the_console() {
    let readable = [
        column("public", "users", "email"),
        column("public", "users", "password"),
    ];

    let stopped = exposed(&readable).expect_err("a readable password ran the query");

    assert!(stopped.to_string().contains("public.users.password"));
    assert!(exposed(&[column("public", "users", "email")]).is_ok());
}

#[test]
fn hidden_columns_follow_the_deny_list() {
    assert!(column("public", "users", "Password").hidden());

    assert!(column("public", "users", "password").hidden());
    assert!(column("public", "known_devices", "token_hash").hidden());
    assert!(column("public", "jobs", "payload").hidden());
    assert!(column("public", "user_passkeys", "passkey").hidden());
    assert!(column("tower_sessions", "session", "expiry_date").hidden());
    assert!(!column("public", "user_tokens", "payload").hidden());
    assert!(!column("public", "users", "email").hidden());
}
