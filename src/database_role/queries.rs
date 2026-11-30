use sqlx::PgPool;

use super::ExistingRole;

const OWNERSHIP_CHANGES: &str = r#"
WITH owned AS (
    SELECT c.oid, c.relowner AS owner, 'pg_class'::regclass AS catalog,
        format('ALTER %s public.%I OWNER TO %I',
            CASE c.relkind WHEN 'v' THEN 'VIEW' WHEN 'm' THEN 'MATERIALIZED VIEW'
                WHEN 'S' THEN 'SEQUENCE' ELSE 'TABLE' END,
            c.relname, $1::text) AS statement
    FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p', 'v', 'm', 'S')
      AND NOT (c.relkind = 'S' AND EXISTS (
          SELECT 1 FROM pg_depend d WHERE d.objid = c.oid AND d.deptype IN ('a', 'i')))
    UNION ALL
    SELECT p.oid, p.proowner, 'pg_proc'::regclass,
        format('ALTER ROUTINE public.%I(%s) OWNER TO %I',
            p.proname, pg_get_function_identity_arguments(p.oid), $1::text)
    FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
    WHERE n.nspname = 'public'
    UNION ALL
    SELECT t.oid, t.typowner, 'pg_type'::regclass,
        format('ALTER %s public.%I OWNER TO %I',
            CASE t.typtype WHEN 'd' THEN 'DOMAIN' ELSE 'TYPE' END, t.typname, $1::text)
    FROM pg_type t JOIN pg_namespace n ON n.oid = t.typnamespace
    WHERE n.nspname = 'public' AND (t.typtype IN ('e', 'd', 'r')
        OR (t.typtype = 'c' AND EXISTS (
            SELECT 1 FROM pg_class c WHERE c.oid = t.typrelid AND c.relkind = 'c')))
)
SELECT statement FROM owned
WHERE pg_get_userbyid(owner) <> $1::text
  AND NOT EXISTS (
      SELECT 1 FROM pg_depend d
      WHERE d.classid = owned.catalog AND d.objid = owned.oid AND d.deptype = 'e')
ORDER BY statement
"#;

pub(super) async fn query_save_role(
    role: &str,
    password: &str,
    db: &PgPool,
) -> Result<(), sqlx::Error> {
    let statement: String = sqlx::query_scalar(
        "SELECT format('%s ROLE %I WITH LOGIN NOSUPERUSER NOCREATEROLE CREATEDB PASSWORD %L',
            CASE WHEN EXISTS (SELECT 1 FROM pg_roles WHERE rolname = $1) THEN 'ALTER' ELSE 'CREATE' END,
            $1::text, $2::text)",
    )
    .bind(role)
    .bind(password)
    .fetch_one(db)
    .await?;
    run_statement(&statement, db).await
}

pub(super) async fn query_get_role(
    role: &str,
    db: &PgPool,
) -> Result<Option<ExistingRole>, sqlx::Error> {
    let row: Option<(bool, bool)> =
        sqlx::query_as("SELECT rolsuper, rolname = current_user FROM pg_roles WHERE rolname = $1")
            .bind(role)
            .fetch_optional(db)
            .await?;
    Ok(row.map(|(superuser, connected)| ExistingRole {
        superuser,
        connected,
    }))
}

pub(super) async fn query_list_database_names(db: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT datname::text FROM pg_database WHERE NOT datistemplate ORDER BY datname",
    )
    .fetch_all(db)
    .await
}

pub(super) async fn query_set_database_owner(
    name: &str,
    role: &str,
    db: &PgPool,
) -> Result<(), sqlx::Error> {
    let statement: String =
        sqlx::query_scalar("SELECT format('ALTER DATABASE %I OWNER TO %I', $1::text, $2::text)")
            .bind(name)
            .bind(role)
            .fetch_one(db)
            .await?;
    run_statement(&statement, db).await
}

pub(super) async fn query_list_ownership_changes(
    role: &str,
    db: &PgPool,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(OWNERSHIP_CHANGES)
        .bind(role)
        .fetch_all(db)
        .await
}

pub(super) async fn run_statement(statement: &str, db: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(statement).execute(db).await?;
    Ok(())
}
