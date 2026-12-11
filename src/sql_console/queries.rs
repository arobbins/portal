use sqlx::{AssertSqlSafe, PgExecutor};

use super::RelationColumn;

const RELATION_COLUMNS: &str = r"
SELECT n.nspname::text, c.relname::text, a.attname::text,
    format('%I.%I', n.nspname, c.relname), quote_ident(a.attname)
FROM pg_class c
JOIN pg_namespace n ON n.oid = c.relnamespace
JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f')
  AND n.nspname NOT LIKE 'pg\_%' AND n.nspname <> 'information_schema'
  AND (NOT $1::bool OR has_column_privilege(c.oid, a.attnum, 'SELECT'))
ORDER BY n.nspname, c.relname, a.attnum
";

pub(super) async fn query_list_relation_columns(
    db: impl PgExecutor<'_>,
) -> Result<Vec<RelationColumn>, sqlx::Error> {
    list_columns(false, db).await
}

pub(super) async fn query_list_readable_columns(
    db: impl PgExecutor<'_>,
) -> Result<Vec<RelationColumn>, sqlx::Error> {
    list_columns(true, db).await
}

async fn list_columns(
    readable_only: bool,
    db: impl PgExecutor<'_>,
) -> Result<Vec<RelationColumn>, sqlx::Error> {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(RELATION_COLUMNS)
        .bind(readable_only)
        .fetch_all(db)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(schema, table, column, relation, quoted)| RelationColumn {
            schema,
            table,
            column,
            relation,
            quoted,
        })
        .collect())
}

pub(super) async fn query_apply_column_grants(
    statements: &str,
    db: impl PgExecutor<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::raw_sql(AssertSqlSafe(statements)).execute(db).await?;
    Ok(())
}
