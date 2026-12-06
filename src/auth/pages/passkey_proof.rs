use topcoat::context::Cx;

use crate::action::Outcome;
use crate::auth::reauth::{PasskeyProof, return_passkey_proof, take_passkey_proof};
use crate::env::Env;
use crate::user::model::User;
use crate::web::{env, session};

pub async fn with_passkey_proof<T, E>(
    cx: &Cx,
    user: &User,
    run: impl AsyncFnOnce(&Env<'_>, Option<PasskeyProof>) -> Outcome<T, E>,
) -> Outcome<T, E> {
    let env = env(cx);
    let session = session(cx)?;
    let proof = take_passkey_proof(&session, user, env.now()).await?;
    let outcome = run(&env, proof).await?;
    if outcome.is_err() {
        return_passkey_proof(&session, proof).await?;
    }
    Ok(outcome)
}
