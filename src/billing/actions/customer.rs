use sha2::{Digest, Sha256};

use super::stripe_call::StripeCall;
use crate::billing::queries::{query_get_customer_id, query_insert_customer};
use crate::env::Env;
use crate::stripe::is_id;
use crate::stripe::{Request, Stripe, StripeError};
use crate::user::model::User;

pub async fn ensure_customer(env: &Env<'_>, stripe: &Stripe, user: &User) -> StripeCall<String> {
    if let Some(customer) = query_get_customer_id(user.id, env.db()).await? {
        return Ok(customer);
    }
    let form = [
        ("email", user.email.as_str()),
        ("name", user.name.as_str()),
        ("metadata[user]", user.public_id.as_str()),
        ("metadata[app]", env.app.config.origin()),
    ];
    let key = customer_key(&user.public_id, &user.email, &user.name);
    let request = Request::post("/v1/customers", &form).idempotent(Some(&key));
    let created = stripe.send(request).await?;
    let Some(id) = created["id"].as_str().filter(|id| is_id(id, "cus_")) else {
        return Err(StripeError::Unreachable(
            "Stripe returned a customer without an id".to_string(),
        )
        .into());
    };
    query_insert_customer(user.id, id, env.db()).await?;
    let stored = query_get_customer_id(user.id, env.db()).await?;

    Ok(stored.unwrap_or_else(|| id.to_string()))
}

fn customer_key(public_id: &str, email: &str, name: &str) -> String {
    let digest = Sha256::new()
        .chain_update(email)
        .chain_update([0])
        .chain_update(name)
        .finalize();
    format!("customer-{public_id}-{}", &hex::encode(digest)[..16])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_customer_key_changes_with_the_details_sent() {
        let key = customer_key("usr_a", "a@example.test", "Ann");

        assert_eq!(key, customer_key("usr_a", "a@example.test", "Ann"));
        assert_ne!(key, customer_key("usr_a", "b@example.test", "Ann"));
        assert_ne!(key, customer_key("usr_a", "a@example.test", "Anne"));
        assert_ne!(
            customer_key("usr_a", "a@example.test\nx", ""),
            customer_key("usr_a", "a@example.test", "x")
        );
        assert!(key.starts_with("customer-usr_a-"));
        assert!(key.len() <= 255);
    }
}
