#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a command-line tool stops with the error"
)]

use sqlx::{PgPool, Postgres, migrate::MigrateDatabase};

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
    let database_name = database_name(database_url);

    assert!(
        database_name.ends_with("_test"),
        "refusing to seed `{database_name}`: the seed command only runs against databases whose name ends in `_test`"
    );

    if !Postgres::database_exists(database_url).await.unwrap() {
        Postgres::create_database(database_url).await.unwrap();
    }

    let db = PgPool::connect(database_url).await.unwrap();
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

fn database_name(database_url: &str) -> &str {
    let path = database_url.rsplit('/').next().unwrap_or_default();
    path.split('?').next().unwrap_or_default()
}

async fn query_reset_users(db: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query!("TRUNCATE users, user_tokens, jobs, rate_limit_hits RESTART IDENTITY CASCADE")
        .execute(db)
        .await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::database_name;

    #[test]
    fn reads_database_name_from_url() {
        assert_eq!(
            database_name("postgres://user:pass@localhost:5432/app_test"),
            "app_test"
        );
        assert_eq!(
            database_name("postgres://localhost/app_test?sslmode=disable"),
            "app_test"
        );
        assert_eq!(database_name("postgres://localhost/app"), "app");
    }
}
