#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a command-line tool stops with the error"
)]

use std::str::FromStr;

use sqlx::postgres::PgConnectOptions;
use sqlx::{PgExecutor, PgPool, Postgres, migrate::MigrateDatabase};

use crate::auth::password::hash_password;
use crate::passkeys::actions::never_prompt_for_passkeys;
use crate::server::migrations;
use crate::terms::actions::seed_current_agreement;
use crate::user::model::Role;
use crate::user::queries::{
    NewUser, query_insert_user, query_set_password_and_verify_user, query_set_role_by_email,
};

struct SeedUser {
    name: &'static str,
    email: &'static str,
    password: Option<&'static str>,
    admin: bool,
}

const SEED_PASSWORD: &str = "correct-horse-battery-staple";

const SEED_USERS: &[SeedUser] = &[
    SeedUser {
        name: "Verified Tester",
        email: "verified@example.test",
        password: Some(SEED_PASSWORD),
        admin: false,
    },
    SeedUser {
        name: "Awaiting Password Tester",
        email: "awaiting-password@example.test",
        password: None,
        admin: false,
    },
    SeedUser {
        name: "Admin Tester",
        email: "admin@example.test",
        password: Some(SEED_PASSWORD),
        admin: true,
    },
];

pub async fn run(database_url: &str) {
    let database_name = effective_database(database_url).unwrap_or_default();

    assert!(
        is_test_database(&database_name),
        "refusing to seed `{database_name}`: the seed command only runs against databases whose name ends in `_test`"
    );

    if !Postgres::database_exists(database_url).await.unwrap() {
        Postgres::create_database(database_url).await.unwrap();
    }

    let db = PgPool::connect(database_url).await.unwrap();
    let connected = query_current_database(&db).await.unwrap();
    assert!(
        is_test_database(&connected),
        "refusing to seed `{connected}`: the seed command only runs against databases whose name ends in `_test`"
    );
    migrations::apply(&db).await.unwrap();
    query_reset_users(&db).await.unwrap();

    for user in SEED_USERS {
        seed_user(user, &db).await;
    }

    tracing::info!("seeded {} users into `{database_name}`", SEED_USERS.len());
}

async fn seed_user(user: &SeedUser, db: &PgPool) {
    let new_user = NewUser {
        name: user.name,
        email: user.email,
    };
    let user_id = query_insert_user(&new_user, db).await.unwrap().unwrap();
    let now = crate::env::Clock::System.now();
    seed_current_agreement(user_id, now, db).await.unwrap();

    if let Some(password) = user.password {
        let password_hash = hash_password(password).await.unwrap();
        query_set_password_and_verify_user(user_id, &password_hash, now, db)
            .await
            .unwrap()
            .unwrap();
        never_prompt_for_passkeys(user_id, db).await.unwrap();
    }
    if user.admin {
        query_set_role_by_email(user.email, Role::Admin, now, db)
            .await
            .unwrap();
    }
}

fn effective_database(database_url: &str) -> Option<String> {
    let options = PgConnectOptions::from_str(database_url).ok()?;
    options.get_database().map(str::to_string)
}

fn is_test_database(name: &str) -> bool {
    name.ends_with("_test")
}

async fn query_current_database(db: impl PgExecutor<'_>) -> Result<String, sqlx::Error> {
    sqlx::query_scalar!(r#"SELECT current_database() AS "name!""#)
        .fetch_one(db)
        .await
}

async fn query_reset_users(db: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query!("TRUNCATE users, user_tokens, jobs, rate_limit_hits RESTART IDENTITY CASCADE")
        .execute(db)
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::{effective_database, is_test_database, query_current_database};

    #[test]
    fn reads_the_database_postgres_will_use() {
        assert_eq!(
            effective_database("postgres://user:pass@localhost:5432/app_test").as_deref(),
            Some("app_test")
        );
        assert_eq!(
            effective_database("postgres://localhost/app_test?sslmode=disable").as_deref(),
            Some("app_test")
        );
        assert_eq!(
            effective_database("postgres://h/x_test?dbname=webserver").as_deref(),
            Some("webserver")
        );
        assert_eq!(
            effective_database("postgres://h/x?dbname=y_test").as_deref(),
            Some("y_test")
        );
    }

    #[test]
    fn only_a_database_named_test_may_be_seeded() {
        let allowed =
            |url: &str| effective_database(url).is_some_and(|name| is_test_database(&name));

        assert!(allowed("postgres://localhost/app_test"));
        assert!(!allowed("postgres://h/x_test?dbname=webserver"));
        assert!(!allowed("postgres://localhost/app"));
        assert!(!allowed("not a url"));
    }

    #[sqlx::test]
    async fn the_connected_database_is_read_from_the_server(db: PgPool) {
        let connected = query_current_database(&db).await.unwrap();

        assert_eq!(
            Some(connected.as_str()),
            db.connect_options().get_database()
        );
    }
}
