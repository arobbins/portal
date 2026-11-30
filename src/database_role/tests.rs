use sqlx::PgPool;

use super::queries::query_build_role_statement;
use super::*;

#[test]
fn the_role_is_named_after_the_dev_database() {
    assert_eq!(role_name_for("rust-websever"), "rust_websever");
    assert_eq!(role_name_for("webserver"), "webserver");
    assert!(is_role_name("rust_websever"));
    assert!(!is_role_name("Robert'); DROP"));
    assert!(!is_role_name(""));
}

#[test]
fn only_the_dev_database_and_its_scratch_copies_change_hands() {
    let dev = "rust-websever";
    assert!(is_project_database("rust-websever", dev));
    assert!(is_project_database("rust-websever_test", dev));
    assert!(is_project_database("rust-websever_feature_x_build", dev));
    assert!(!is_project_database("rust-websever-old", dev));
    assert!(!is_project_database("other_test", dev));
    assert!(!is_project_database("postgres", dev));
}

#[test]
fn the_maintenance_database_never_changes_hands() {
    assert!(!is_project_database("postgres", "postgres"));
    assert!(!is_project_database("postgres_x_test", "postgres"));
}

#[sqlx::test]
async fn every_object_the_migrations_made_is_handed_over(db: PgPool) {
    let statements = query_list_ownership_changes("new_owner", &db)
        .await
        .unwrap();
    let objects: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p', 'v', 'm')",
    )
    .fetch_one(&db)
    .await
    .unwrap();
    let functions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
         WHERE n.nspname = 'public'",
    )
    .fetch_one(&db)
    .await
    .unwrap();

    assert!(statements.contains(&"ALTER TABLE public.users OWNER TO new_owner".to_string()));
    assert!(
        statements
            .iter()
            .any(|s| s.starts_with("ALTER ROUTINE public.random_base62("))
    );
    assert_eq!(statements.len() as i64, objects + functions);
}

#[sqlx::test]
async fn nothing_is_left_to_hand_over_to_the_current_owner(db: PgPool) {
    let owner: String = sqlx::query_scalar("SELECT current_user::text")
        .fetch_one(&db)
        .await
        .unwrap();

    assert_eq!(
        query_list_ownership_changes(&owner, &db).await.unwrap(),
        Vec::<String>::new()
    );
}

#[test]
fn an_empty_piped_password_is_refused() {
    assert_eq!(piped_password(" \n"), None);
    assert_eq!(piped_password("s3cret\n").as_deref(), Some("s3cret"));
}

#[sqlx::test]
async fn a_superuser_the_connected_role_or_a_built_in_role_is_never_taken_over(db: PgPool) {
    let me: String = sqlx::query_scalar("SELECT current_user::text")
        .fetch_one(&db)
        .await
        .unwrap();

    assert!(refusal(&me, query_get_role(&me, &db).await.unwrap()).is_some());
    assert!(
        refusal(
            "pg_monitor",
            query_get_role("pg_monitor", &db).await.unwrap()
        )
        .is_some()
    );
    assert_eq!(
        refusal(
            "brand_new_role",
            query_get_role("brand_new_role", &db).await.unwrap()
        ),
        None
    );
    assert!(
        refusal(
            "someone",
            Some(ExistingRole {
                superuser: true,
                connected: false
            })
        )
        .is_some()
    );
}

#[sqlx::test]
async fn every_schema_and_what_it_holds_changes_hands(db: PgPool) {
    for statement in [
        "CREATE SCHEMA tower_sessions",
        "CREATE TABLE tower_sessions.session (id text PRIMARY KEY)",
    ] {
        sqlx::raw_sql(statement).execute(&db).await.unwrap();
    }

    let statements = query_list_ownership_changes("new_owner", &db)
        .await
        .unwrap();

    assert!(statements.contains(&"ALTER SCHEMA tower_sessions OWNER TO new_owner".to_string()));
    assert!(
        statements.contains(&"ALTER TABLE tower_sessions.session OWNER TO new_owner".to_string())
    );
    assert!(
        !statements
            .iter()
            .any(|s| s.starts_with("ALTER SCHEMA public"))
    );
}

#[test]
fn an_existing_role_keeps_its_password_unless_one_is_piped() {
    assert_eq!(password_source(true, true), PasswordSource::Keep);
    assert_eq!(password_source(false, true), PasswordSource::Generate);
    assert_eq!(password_source(true, false), PasswordSource::Piped);
    assert_eq!(password_source(false, false), PasswordSource::Piped);
}

#[sqlx::test]
async fn keeping_the_password_leaves_the_password_clause_out(db: PgPool) {
    let kept = query_build_role_statement("app_role", None, &db)
        .await
        .unwrap();
    let set = query_build_role_statement("app_role", Some("it's"), &db)
        .await
        .unwrap();

    assert!(!kept.contains("PASSWORD"), "{kept}");
    assert!(set.ends_with(" PASSWORD 'it''s'"), "{set}");
}
