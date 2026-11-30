#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a command-line tool stops with the error"
)]

mod queries;
#[cfg(test)]
mod tests;

use std::io::{IsTerminal, Read};

use sqlx::PgPool;
use url::Url;

use crate::secret::random_base62;
use queries::{
    query_get_role, query_list_database_names, query_list_ownership_changes, query_save_role,
    query_set_database_owner, run_statement,
};

const PASSWORD_LENGTH: usize = 32;
const SCRATCH_SUFFIXES: [&str; 2] = ["_test", "_build"];
const MAINTENANCE_DATABASE: &str = "postgres";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasswordSource {
    Keep,
    Generate,
    Piped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ExistingRole {
    pub(super) superuser: bool,
    pub(super) connected: bool,
}

pub async fn run(database_url: &str, args: &[String]) {
    let admin_url = Url::parse(database_url).expect("DATABASE_URL is not a URL");
    let dev = admin_url.path().trim_start_matches('/').to_string();
    let role = args.first().cloned().unwrap_or_else(|| role_name_for(&dev));
    if !is_role_name(&role) {
        eprintln!("usage: webserver database-role [role] (lowercase letters, digits and _)");
        std::process::exit(2);
    }
    let admin = PgPool::connect(database_url)
        .await
        .expect("could not connect to DATABASE_URL");
    let existing = query_get_role(&role, &admin)
        .await
        .expect("could not look up the role");
    if let Some(reason) = refusal(&role, existing) {
        eprintln!("Refusing to change `{role}`: {reason}");
        std::process::exit(2);
    }
    let source = password_source(existing.is_some(), std::io::stdin().is_terminal());
    let password = new_password(source);
    query_save_role(&role, password.as_deref(), &admin)
        .await
        .expect("could not create or update the role (connect as a superuser)");
    for name in project_databases(&dev, &admin).await {
        hand_over(&admin_url, &name, &role, &admin).await;
        println!("{role} now owns {name}");
    }
    print_next_step(&admin_url, &role, source, password.as_deref());
}

async fn project_databases(dev: &str, admin: &PgPool) -> Vec<String> {
    query_list_database_names(admin)
        .await
        .expect("could not list databases")
        .into_iter()
        .filter(|name| is_project_database(name, dev))
        .collect()
}

async fn hand_over(admin_url: &Url, name: &str, role: &str, admin: &PgPool) {
    query_set_database_owner(name, role, admin)
        .await
        .expect("could not change the database owner");
    let mut url = admin_url.clone();
    url.set_path(&format!("/{name}"));
    let db = PgPool::connect(url.as_str())
        .await
        .expect("could not connect to the database");
    let statements = query_list_ownership_changes(role, &db)
        .await
        .expect("could not list the database's objects");
    for statement in statements {
        run_statement(&statement, &db)
            .await
            .expect("could not change an owner");
    }
    db.close().await;
}

fn password_source(role_exists: bool, stdin_is_terminal: bool) -> PasswordSource {
    match (stdin_is_terminal, role_exists) {
        (false, _) => PasswordSource::Piped,
        (true, true) => PasswordSource::Keep,
        (true, false) => PasswordSource::Generate,
    }
}

fn new_password(source: PasswordSource) -> Option<String> {
    match source {
        PasswordSource::Keep => None,
        PasswordSource::Generate => Some(random_base62(PASSWORD_LENGTH)),
        PasswordSource::Piped => Some(read_piped_password()),
    }
}

fn read_piped_password() -> String {
    let mut piped = String::new();
    std::io::stdin()
        .read_to_string(&mut piped)
        .expect("could not read the password from stdin");
    piped_password(&piped).unwrap_or_else(|| {
        eprintln!("The piped password is empty; pipe one in, or run without a pipe");
        std::process::exit(2);
    })
}

fn piped_password(raw: &str) -> Option<String> {
    let password = raw.trim();
    (!password.is_empty()).then(|| password.to_string())
}

fn refusal(role: &str, existing: Option<ExistingRole>) -> Option<&'static str> {
    if role.starts_with("pg_") {
        return Some("names starting with pg_ belong to Postgres");
    }
    match existing {
        Some(ExistingRole {
            connected: true, ..
        }) => Some("it's the role you're connected as; connect as a superuser to create a new one"),
        Some(ExistingRole {
            superuser: true, ..
        }) => Some("it's a superuser, and this would take that away"),
        _ => None,
    }
}

fn print_next_step(admin_url: &Url, role: &str, source: PasswordSource, password: Option<&str>) {
    match (source, password) {
        (PasswordSource::Generate, Some(generated)) => {
            let mut url = admin_url.clone();
            url.set_username(role).expect("the URL takes a user name");
            url.set_password(Some(generated))
                .expect("the URL takes a password");
            println!("\nSet DATABASE_URL to this; the app no longer needs the superuser:\n{url}");
        }
        (PasswordSource::Piped, _) => {
            println!(
                "\n{role}'s password is now the one you piped; DATABASE_URL must use that password."
            );
        }
        _ => println!("\n{role} kept its password, so DATABASE_URL stays as it is."),
    }
}

fn role_name_for(dev: &str) -> String {
    dev.chars()
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_lowercase(),
            false => '_',
        })
        .collect()
}

fn is_role_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn is_project_database(name: &str, dev: &str) -> bool {
    if dev == MAINTENANCE_DATABASE {
        return false;
    }
    name == dev
        || name.strip_prefix(dev).is_some_and(|rest| {
            rest.starts_with('_') && SCRATCH_SUFFIXES.iter().any(|suffix| rest.ends_with(suffix))
        })
}
