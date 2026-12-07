#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a command-line tool stops with the error"
)]

use std::path::Path;
use std::process::Command;

use sqlx::{AssertSqlSafe, PgPool};

const SUFFIXES: [&str; 2] = ["_build", "_test"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    List,
    Drop,
}

pub async fn run(database_url: &str, args: &[String]) {
    let mode = match args.first().map(String::as_str) {
        None | Some("list") => Mode::List,
        Some("drop") => Mode::Drop,
        Some(_) => {
            eprintln!("usage: webserver scratch-databases [list|drop]");
            std::process::exit(2);
        }
    };
    let dev = dev_database_name(database_url).expect("DATABASE_URL names no database");
    let db = PgPool::connect(database_url)
        .await
        .expect("could not connect to DATABASE_URL");
    let scratch = find_scratch(&db, &dev, &live_worktree_slugs())
        .await
        .expect("could not list databases");
    report(mode, &scratch, &db).await;
}

async fn find_scratch(db: &PgPool, dev: &str, live: &[String]) -> Result<Vec<String>, sqlx::Error> {
    let names = query_database_names(db).await?;
    Ok(names
        .into_iter()
        .filter(|name| is_scratch(name, dev, live))
        .collect())
}

async fn report(mode: Mode, scratch: &[String], db: &PgPool) {
    if scratch.is_empty() {
        println!("No scratch databases.");
        return;
    }
    for name in scratch {
        match mode {
            Mode::List => println!("{name}"),
            Mode::Drop => match query_drop_database(name, db).await {
                Ok(()) => println!("Dropped {name}"),
                Err(error) => eprintln!("Couldn't drop {name}: {error}"),
            },
        }
    }
}

fn dev_database_name(database_url: &str) -> Option<String> {
    let without_query = database_url.split(['?', '#']).next()?;
    let (_, name) = without_query.rsplit_once('/')?;
    (!name.is_empty()).then(|| name.to_string())
}

fn is_scratch(name: &str, dev: &str, live: &[String]) -> bool {
    let Some(rest) = name
        .strip_prefix(dev)
        .and_then(|rest| rest.strip_prefix('_'))
    else {
        return false;
    };
    let Some(slug) = SUFFIXES.iter().find_map(|suffix| rest.strip_suffix(suffix)) else {
        return false;
    };
    let well_formed = !slug.is_empty()
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    well_formed && !live.iter().any(|live| live == slug)
}

fn slug_of(folder: &str) -> String {
    let lowered: String = folder
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let mut slug = String::new();
    for part in lowered.split('_').filter(|part| !part.is_empty()) {
        if !slug.is_empty() {
            slug.push('_');
        }
        slug.push_str(part);
    }
    slug
}

fn live_worktree_slugs() -> Vec<String> {
    let output = Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .output()
        .expect("could not run git worktree list");
    worktree_slugs(&String::from_utf8_lossy(&output.stdout))
}

fn worktree_slugs(porcelain: &str) -> Vec<String> {
    porcelain
        .lines()
        .filter_map(|line| line.strip_prefix("worktree "))
        .skip(1)
        .filter_map(|path| Path::new(path).file_name()?.to_str().map(slug_of))
        .collect()
}

async fn query_database_names(db: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT datname FROM pg_database WHERE NOT datistemplate ORDER BY datname")
        .fetch_all(db)
        .await
}

async fn query_drop_database(name: &str, db: &PgPool) -> Result<(), sqlx::Error> {
    assert!(!name.contains('"'), "database names never contain quotes");
    sqlx::query(AssertSqlSafe(format!("DROP DATABASE \"{name}\"")))
        .execute(db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEV: &str = "rust-websever";

    #[test]
    fn the_dev_name_ignores_the_query_and_fragment() {
        let url = "postgresql://u:p%40@localhost/rust-websever?sslmode=disable";
        assert_eq!(dev_database_name(url).as_deref(), Some(DEV));
        assert_eq!(
            dev_database_name("postgres://h/rust-websever#x").as_deref(),
            Some(DEV)
        );
        assert_eq!(dev_database_name("postgres://h/"), None);
    }

    #[test]
    fn only_build_and_test_copies_of_the_dev_database_are_scratch() {
        for name in [
            "rust-websever_agent_a625baf085eb5b0ef_build",
            "rust-websever_agent_a625baf085eb5b0ef_test",
            "rust-websever_terms_test",
        ] {
            assert!(is_scratch(name, DEV, &[]), "{name}");
        }
        for name in [
            "rust-websever",
            "rust-websever_test",
            "rust-websever_build",
            "crm",
            "postgres",
            "rust-websever_test_terms",
            "rust-websever_agent_x_build2",
            "rust-websever_Agent_X_test",
            "other_agent_x_test",
            "rust-webseverx_agent_x_test",
        ] {
            assert!(!is_scratch(name, DEV, &[]), "{name}");
        }
    }

    #[test]
    fn a_live_worktrees_databases_are_kept() {
        let live = vec!["agent_abc".to_string()];
        assert!(!is_scratch("rust-websever_agent_abc_build", DEV, &live));
        assert!(!is_scratch("rust-websever_agent_abc_test", DEV, &live));
        assert!(is_scratch("rust-websever_agent_abcd_test", DEV, &live));
    }

    #[sqlx::test]
    async fn drop_removes_only_scratch_copies(db: PgPool) {
        let dev = format!("wsprobe{}", std::process::id());
        let scratch = format!("{dev}_probe_test");
        let kept = [dev.clone(), format!("{dev}_test")];
        for name in kept.iter().chain([&scratch]) {
            sqlx::query(AssertSqlSafe(format!("CREATE DATABASE \"{name}\"")))
                .execute(&db)
                .await
                .unwrap();
        }

        let found = find_scratch(&db, &dev, &[]).await.unwrap();
        assert_eq!(found, vec![scratch.clone()]);
        report(Mode::Drop, &found, &db).await;

        let left = query_database_names(&db).await.unwrap();
        assert!(!left.contains(&scratch));
        for name in &kept {
            assert!(left.contains(name), "{name} was kept");
            query_drop_database(name, &db).await.unwrap();
        }
    }

    #[test]
    fn worktree_slugs_skip_the_main_checkout_and_match_the_e2e_names() {
        let porcelain = "worktree /repo\nHEAD 1\nbranch refs/heads/main\n\nworktree /repo/.claude/worktrees/agent-A1b2\nHEAD 2\n";
        assert_eq!(worktree_slugs(porcelain), vec!["agent_a1b2".to_string()]);
        assert_eq!(slug_of("--Agent--Q.9--"), "agent_q_9");
    }
}
