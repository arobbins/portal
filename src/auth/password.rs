use std::sync::LazyLock;

use argon2::password_hash::{PasswordHash, SaltString};
use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use topcoat::{Error, Result};

use crate::action::{ActionProblem, Outcome, ProblemSpec, TooManyAttempts, fail};
use crate::env::Env;
use crate::rate_limit::Browser;
use crate::secret::random_base62;
use crate::user::model::{AccountStatus, User};

pub const MIN_PASSWORD_LENGTH: usize = 8;
pub const MAX_PASSWORD_LENGTH: usize = 256;
pub const PASSWORD_FIELD: &str = "password";
pub const CONFIRMATION_FIELD: &str = "confirm_password";
pub const CURRENT_PASSWORD_FIELD: &str = "current_password";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordProblem {
    TooShort,
    TooLong,
    Mismatch,
}

impl PasswordProblem {
    pub fn invalid_password(self) -> bool {
        matches!(self, Self::TooShort | Self::TooLong)
    }

    pub fn invalid_confirmation(self) -> bool {
        self == Self::Mismatch
    }
}

impl ActionProblem for PasswordProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::TooShort => ProblemSpec::new(
                "password_too_short",
                "Password must be at least 8 characters.",
            )
            .on_field(PASSWORD_FIELD),
            Self::TooLong => ProblemSpec::new(
                "password_too_long",
                "Password must be 256 characters or fewer.",
            )
            .on_field(PASSWORD_FIELD),
            Self::Mismatch => ProblemSpec::new("password_mismatch", "Passwords do not match.")
                .on_field(CONFIRMATION_FIELD),
        }
    }
}

pub fn check_new_password(password: &str, confirmation: &str) -> Result<(), PasswordProblem> {
    let length = password.chars().count();

    if length < MIN_PASSWORD_LENGTH {
        return Err(PasswordProblem::TooShort);
    }

    if length > MAX_PASSWORD_LENGTH {
        return Err(PasswordProblem::TooLong);
    }

    if password != confirmation {
        return Err(PasswordProblem::Mismatch);
    }

    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CurrentPasswordProblem {
    Wrong,
    TooManyAttempts,
}

impl ActionProblem for CurrentPasswordProblem {
    fn spec(self) -> ProblemSpec {
        match self {
            Self::Wrong => {
                ProblemSpec::new("wrong_password", "Your current password is incorrect.")
                    .on_field(CURRENT_PASSWORD_FIELD)
            }
            Self::TooManyAttempts => TooManyAttempts.spec(),
        }
    }
}

pub async fn check_current_password(
    env: &Env<'_>,
    user: &User,
    password: &str,
) -> Outcome<(), CurrentPasswordProblem> {
    let limits = env.limits();
    let ip = env.ip;
    if !limits.allow_password_submission(ip).await?
        || !limits
            .take_login_attempt(&user.email, ip, Browser::Known)
            .await?
    {
        return fail(CurrentPasswordProblem::TooManyAttempts);
    }

    let hash = match user.status() {
        AccountStatus::Active { password_hash } => Some(password_hash),
        AccountStatus::AwaitingPassword | AccountStatus::Disabled { .. } => None,
    };
    if !password_matches(hash, password).await? {
        return fail(CurrentPasswordProblem::Wrong);
    }
    limits.clear_failed_logins(&user.email, ip).await?;

    Ok(Ok(()))
}

#[expect(
    clippy::expect_used,
    reason = "argon2 hashes any password with valid parameters"
)]
static UNMATCHABLE_HASH: LazyLock<String> =
    LazyLock::new(|| hash(&random_base62(32)).expect("argon2 can hash a random password"));

pub async fn password_matches(password_hash: Option<&str>, password: &str) -> Result<bool> {
    let password_hash = password_hash.map(str::to_owned);
    let password = password.to_owned();
    off_the_async_threads(move || matches(password_hash.as_deref(), &password)).await
}

pub async fn hash_password(password: &str) -> Result<String> {
    let password = password.to_owned();
    off_the_async_threads(move || hash(&password)).await?
}

async fn off_the_async_threads<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| Error::msg(format!("password hashing stopped: {e}")))
}

fn matches(password_hash: Option<&str>, password: &str) -> bool {
    let checked_hash = password_hash.unwrap_or(&UNMATCHABLE_HASH);
    let matches = PasswordHash::new(checked_hash).is_ok_and(|parsed| {
        Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok()
    });

    matches && password_hash.is_some()
}

fn hash(password: &str) -> Result<String> {
    let salt = SaltString::generate(rand::thread_rng());
    Ok(Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| Error::msg(e.to_string()))?
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_matching_password_of_a_sensible_length() {
        assert_eq!(check_new_password("long-enough", "long-enough"), Ok(()));
    }

    #[test]
    fn rejects_short_long_and_mismatched_passwords() {
        assert_eq!(
            check_new_password("short", "short"),
            Err(PasswordProblem::TooShort)
        );
        let long = "a".repeat(MAX_PASSWORD_LENGTH + 1);
        assert_eq!(
            check_new_password(&long, &long),
            Err(PasswordProblem::TooLong)
        );
        assert_eq!(
            check_new_password("long-enough", "different"),
            Err(PasswordProblem::Mismatch)
        );
    }

    #[test]
    fn counts_characters_not_bytes() {
        assert_eq!(
            check_new_password("ééééééé", "ééééééé"),
            Err(PasswordProblem::TooShort)
        );
    }

    #[test]
    fn the_length_messages_match_the_limits() {
        assert!(
            PasswordProblem::TooShort
                .message()
                .contains(&format!("{MIN_PASSWORD_LENGTH} characters"))
        );
        assert!(
            PasswordProblem::TooLong
                .message()
                .contains(&format!("{MAX_PASSWORD_LENGTH} characters"))
        );
    }

    #[tokio::test]
    async fn passwords_match_only_their_own_hash() {
        let hash = hash_password("correct-password").await.unwrap();
        let matches = async |hash, password| password_matches(hash, password).await.unwrap();

        assert!(matches(Some(hash.as_str()), "correct-password").await);
        assert!(!matches(Some(hash.as_str()), "wrong-password").await);
        assert!(!matches(Some("not-a-hash"), "correct-password").await);
        assert!(!matches(None, "correct-password").await);
    }

    #[test]
    fn checking_an_unknown_account_costs_as_much_as_a_real_one() {
        let real = hash("a-real-password").unwrap();
        let cost = |hash: &str| {
            let parsed = PasswordHash::new(hash).unwrap();
            (
                parsed.algorithm.to_string(),
                parsed.version,
                parsed.params.to_string(),
            )
        };

        assert_eq!(cost(&UNMATCHABLE_HASH), cost(&real));
    }

    #[sqlx::test]
    async fn five_wrong_current_passwords_lock_out_even_the_right_one(db: sqlx::PgPool) {
        use crate::user::testing::{TEST_PASSWORD, active_user};

        let app = crate::env::App::for_tests(db.clone());
        let env = app.env(None);
        let user = active_user("owner@example.test", &db).await;
        let bystander = active_user("bystander@example.test", &db).await;
        for _ in 0..5 {
            let wrong = check_current_password(&env, &user, "a-wrong-guess").await;
            assert_eq!(wrong.unwrap(), Err(CurrentPasswordProblem::Wrong));
        }

        let locked = check_current_password(&env, &user, TEST_PASSWORD).await;
        let unaffected = check_current_password(&env, &bystander, TEST_PASSWORD).await;

        assert_eq!(
            locked.unwrap(),
            Err(CurrentPasswordProblem::TooManyAttempts)
        );
        assert_eq!(unaffected.unwrap(), Ok(()));
    }

    #[sqlx::test]
    async fn failures_from_other_ips_never_lock_the_signed_in_owner_out(db: sqlx::PgPool) {
        use crate::rate_limit::lock_out_account_everywhere;
        use crate::user::testing::{TEST_PASSWORD, active_user};

        let app = crate::env::App::for_tests(db.clone());
        let env = app.env("203.0.113.7".parse().ok());
        let user = active_user("owner@example.test", &db).await;
        lock_out_account_everywhere(env.limits(), &user.email).await;

        let confirmed = check_current_password(&env, &user, TEST_PASSWORD).await;

        assert_eq!(confirmed.unwrap(), Ok(()));
    }

    #[sqlx::test]
    async fn the_owners_own_wrong_passwords_still_lock_out_their_ip(db: sqlx::PgPool) {
        use crate::rate_limit::lock_out_account_everywhere;
        use crate::user::testing::{TEST_PASSWORD, active_user};

        let app = crate::env::App::for_tests(db.clone());
        let env = app.env("203.0.113.7".parse().ok());
        let elsewhere = app.env("203.0.113.8".parse().ok());
        let user = active_user("owner@example.test", &db).await;
        lock_out_account_everywhere(env.limits(), &user.email).await;
        for _ in 0..5 {
            let wrong = check_current_password(&env, &user, "a-wrong-guess").await;
            assert_eq!(wrong.unwrap(), Err(CurrentPasswordProblem::Wrong));
        }

        let locked = check_current_password(&env, &user, TEST_PASSWORD).await;
        let other_ip = check_current_password(&elsewhere, &user, TEST_PASSWORD).await;

        assert_eq!(
            locked.unwrap(),
            Err(CurrentPasswordProblem::TooManyAttempts)
        );
        assert_eq!(other_ip.unwrap(), Ok(()));
    }
}
