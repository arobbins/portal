use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::queries::query_get_user_of_customer;
use crate::env::App;
use crate::jobs::{Job, JobError};
use crate::stripe::{Request, Stripe, expandable_id, is_id};
use crate::user::queries::query_get_user_by_id;

const RETRY_FOR_DAYS_OF_ATTEMPTS: i32 = 100;
const ALREADY_REFUNDED: &str = "charge_already_refunded";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelStripeSubscription {
    pub subscription: String,
    #[serde(default)]
    pub refund: bool,
}

impl Job for CancelStripeSubscription {
    const KIND: &'static str = "cancel_stripe_subscription";
    const MAX_ATTEMPTS: i32 = RETRY_FOR_DAYS_OF_ATTEMPTS;

    async fn run(self, app: &App) -> Result<(), JobError> {
        if !is_id(&self.subscription, "sub_") {
            return Err(JobError::new("not a Stripe subscription id"));
        }
        let stripe = configured(app)?;
        let path = format!("/v1/subscriptions/{}", self.subscription);
        match stripe.send(Request::delete(&path)).await {
            Ok(_) => {}
            Err(error) if error.is_not_found() || error.is_already_cancelled() => {}
            Err(error) => return Err(JobError::new(error)),
        }
        if self.refund {
            refund_latest_invoice(stripe, &self.subscription).await?;
        }
        Ok(())
    }
}

async fn refund_latest_invoice(stripe: &Stripe, subscription: &str) -> Result<(), JobError> {
    let path = format!("/v1/invoices?subscription={subscription}&limit=1&expand[]=data.payments");
    let invoices = stripe
        .send(Request::get(&path))
        .await
        .map_err(JobError::new)?;
    let invoice = &invoices["data"][0];
    if invoice["amount_paid"].as_i64().unwrap_or(0) <= 0 {
        tracing::warn!(
            subscription,
            "duplicate subscription cancelled with nothing paid to refund yet"
        );
        return Ok(());
    }
    let Some(paid_with) = paid_with(invoice) else {
        return Err(JobError::new("the invoice has no payment to refund"));
    };
    let form = [(paid_with.field(), paid_with.id())];
    let key = format!("refund-{subscription}");
    let request = Request::post("/v1/refunds", &form).idempotent(Some(&key));
    match stripe.send(request).await {
        Ok(_) => Ok(()),
        Err(error) if error.has_code(ALREADY_REFUNDED) => Ok(()),
        Err(error) => Err(JobError::new(error)),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RefundFrom {
    PaymentIntent(String),
    Charge(String),
}

impl RefundFrom {
    fn field(&self) -> &'static str {
        match self {
            Self::PaymentIntent(_) => "payment_intent",
            Self::Charge(_) => "charge",
        }
    }

    fn id(&self) -> &str {
        match self {
            Self::PaymentIntent(id) | Self::Charge(id) => id,
        }
    }

    fn in_source(source: &Value) -> Option<Self> {
        let id = |field: &str| expandable_id(&source[field]).map(str::to_string);
        id("payment_intent")
            .map(Self::PaymentIntent)
            .or_else(|| id("charge").map(Self::Charge))
    }
}

fn paid_with(invoice: &Value) -> Option<RefundFrom> {
    let payments = invoice["payments"]["data"].as_array().into_iter().flatten();
    let paid = payments
        .filter(|payment| {
            payment["status"]
                .as_str()
                .is_none_or(|status| status == "paid")
        })
        .map(|payment| &payment["payment"]);
    paid.chain(std::iter::once(invoice))
        .find_map(RefundFrom::in_source)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateStripeCustomerEmail {
    pub customer: String,
}

impl Job for UpdateStripeCustomerEmail {
    const KIND: &'static str = "update_stripe_customer_email";

    async fn run(self, app: &App) -> Result<(), JobError> {
        if !is_id(&self.customer, "cus_") {
            return Err(JobError::new("not a Stripe customer id"));
        }
        let Some(email) = current_email(app, &self.customer).await? else {
            return Ok(());
        };
        let path = format!("/v1/customers/{}", self.customer);
        let form = [("email", email.as_str())];
        configured(app)?
            .send(Request::post(&path, &form))
            .await
            .map(|_| ())
            .map_err(JobError::new)
    }
}

async fn current_email(app: &App, customer: &str) -> Result<Option<String>, JobError> {
    let Some(user_id) = query_get_user_of_customer(customer, &app.db)
        .await
        .map_err(JobError::new)?
    else {
        return Ok(None);
    };
    let user = query_get_user_by_id(user_id, &app.db)
        .await
        .map_err(JobError::new)?;
    Ok(user.map(|user| user.email))
}

fn configured(app: &App) -> Result<&Stripe, JobError> {
    app.config
        .stripe
        .as_ref()
        .ok_or_else(|| JobError::new("billing isn't configured"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_paid_payment_is_refunded_by_its_payment_intent() {
        let invoice = json!({ "payments": { "data": [
            { "status": "paid", "payment": { "payment_intent": "pi_1", "charge": "ch_1" } }
        ] } });
        assert_eq!(
            paid_with(&invoice),
            Some(RefundFrom::PaymentIntent("pi_1".to_string()))
        );
    }

    #[test]
    fn an_unpaid_payment_is_skipped_for_the_next_paid_one() {
        let invoice = json!({ "payments": { "data": [
            { "status": "open", "payment": { "payment_intent": "pi_open" } },
            { "status": "paid", "payment": { "charge": { "id": "ch_2" } } }
        ] } });
        assert_eq!(
            paid_with(&invoice),
            Some(RefundFrom::Charge("ch_2".to_string()))
        );
    }

    #[test]
    fn a_payment_without_a_status_counts_as_paid() {
        let invoice = json!({ "payments": { "data": [
            { "payment": { "payment_intent": "pi_3" } }
        ] } });
        assert_eq!(
            paid_with(&invoice),
            Some(RefundFrom::PaymentIntent("pi_3".to_string()))
        );
    }

    #[test]
    fn without_payments_the_invoice_fields_are_used() {
        let invoice = json!({ "payment_intent": { "id": "pi_4" } });
        assert_eq!(
            paid_with(&invoice),
            Some(RefundFrom::PaymentIntent("pi_4".to_string()))
        );
        assert_eq!(
            paid_with(&json!({ "charge": "ch_5" })),
            Some(RefundFrom::Charge("ch_5".to_string()))
        );
    }

    #[test]
    fn nothing_paid_means_nothing_to_refund() {
        let invoice = json!({ "payments": { "data": [
            { "status": "open", "payment": { "payment_intent": "pi_open" } }
        ] } });
        assert_eq!(paid_with(&invoice), None);
        let refund = RefundFrom::Charge("ch_6".to_string());
        assert_eq!((refund.field(), refund.id()), ("charge", "ch_6"));
    }
}
