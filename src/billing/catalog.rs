use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::money::{decimal_amount, money};
use super::period::{BillingPeriod, Interval};
use crate::stripe::{Request, Stripe, StripeError, is_id};

pub const FREE_PLAN_KEY: &str = "free";
pub const FREE_PLAN_NAME: &str = "Free";
const PLAN_KEY_METADATA: &str = "plan_key";
const PRICES_PATH: &str = "/v1/prices?active=true&type=recurring&limit=100&expand[]=data.product";
const MAX_PRICE_PAGES: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[schemars(
    rename = "PlanPrice",
    description = "One price of a paid plan. Free isn't listed: it needs no Checkout."
)]
pub struct PaidPrice {
    #[serde(rename = "plan")]
    #[schemars(description = "The plan's stable key, e.g. pro.")]
    pub plan_key: String,
    #[schemars(description = "The plan's display name, e.g. Pro.")]
    pub plan_name: String,
    #[serde(rename = "price")]
    #[schemars(description = "The Stripe price id to pass to start_checkout (price_…).")]
    pub price_id: String,
    #[schemars(description = "The price in the currency's smallest unit (cents).")]
    pub amount: i64,
    #[schemars(description = "Lowercase ISO currency code, e.g. usd.")]
    pub currency: String,
    #[schemars(description = "How often it's charged: day, week, month or year.")]
    pub interval: Interval,
    #[schemars(
        description = "How many intervals each charge covers, e.g. 3 with month for every three months; usually 1."
    )]
    pub interval_count: i64,
}

impl PaidPrice {
    pub fn label(&self) -> String {
        let every = match self.interval_count {
            1 => self.interval.as_str().to_string(),
            count => format!("{count} {}s", self.interval.as_str()),
        };
        format!("{} / {every}", money(self.amount, &self.currency))
    }

    pub fn decimal_amount(&self) -> String {
        decimal_amount(self.amount, &self.currency)
    }

    pub fn period(&self) -> Option<BillingPeriod> {
        BillingPeriod::of_interval(self.interval, self.interval_count)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub prices: Vec<PaidPrice>,
}

impl Catalog {
    pub fn from_prices(listed: &[Value]) -> Self {
        let mut prices: Vec<PaidPrice> = listed.iter().filter_map(offered_price).collect();
        prices.sort_by(|a, b| {
            a.amount
                .cmp(&b.amount)
                .then_with(|| a.plan_name.cmp(&b.plan_name))
                .then_with(|| a.price_id.cmp(&b.price_id))
        });
        Self { prices }
    }

    pub fn price(&self, price_id: &str) -> Option<&PaidPrice> {
        self.prices.iter().find(|price| price.price_id == price_id)
    }
}

pub async fn load_catalog(stripe: &Stripe) -> Result<Catalog, StripeError> {
    let mut prices = Vec::new();
    let mut path = PRICES_PATH.to_string();
    for _ in 0..MAX_PRICE_PAGES {
        let page = stripe.get_cached(&path).await?;
        let data = page["data"].as_array().cloned().unwrap_or_default();
        let last = data
            .last()
            .and_then(|price| price["id"].as_str())
            .filter(|id| is_price_id(id))
            .map(str::to_string);
        prices.extend(data);
        match last {
            Some(last) if page["has_more"].as_bool() == Some(true) => {
                path = format!("{PRICES_PATH}&starting_after={last}");
            }
            _ => break,
        }
    }
    Ok(Catalog::from_prices(&prices))
}

pub async fn find_price(stripe: &Stripe, price_id: &str) -> Result<Option<PaidPrice>, StripeError> {
    if let Some(price) = load_catalog(stripe).await?.price(price_id) {
        return Ok(Some(price.clone()));
    }
    if !is_price_id(price_id) {
        return Ok(None);
    }
    let path = format!("/v1/prices/{price_id}?expand[]=product");
    match stripe.send(Request::get(&path)).await {
        Ok(price) => Ok(plan_price(&price)),
        Err(error) if error.is_not_found() => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn is_price_id(value: &str) -> bool {
    is_id(value, "price_")
}

fn offered_price(price: &Value) -> Option<PaidPrice> {
    let offered = price["active"].as_bool() == Some(true)
        && price["type"].as_str() == Some("recurring")
        && price["product"]["active"].as_bool() == Some(true);
    offered.then(|| plan_price(price)).flatten()
}

fn plan_price(price: &Value) -> Option<PaidPrice> {
    let product = &price["product"];
    let plan_key = product["metadata"][PLAN_KEY_METADATA]
        .as_str()
        .map(str::trim)
        .filter(|key| !key.is_empty() && *key != FREE_PLAN_KEY)?;
    Some(PaidPrice {
        plan_key: plan_key.to_string(),
        plan_name: product["name"].as_str()?.to_string(),
        price_id: price["id"].as_str()?.to_string(),
        amount: price["unit_amount"].as_i64()?,
        currency: price["currency"].as_str()?.to_lowercase(),
        interval: Interval::parse(price["recurring"]["interval"].as_str()?)?,
        interval_count: price["recurring"]["interval_count"].as_i64().unwrap_or(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn price(id: &str, amount: i64, product: Value) -> Value {
        json!({
            "id": id, "active": true, "type": "recurring", "currency": "usd",
            "unit_amount": amount, "recurring": { "interval": "month", "interval_count": 1 },
            "product": product,
        })
    }

    fn product(name: &str, key: Option<&str>) -> Value {
        let metadata = key.map_or_else(|| json!({}), |key| json!({ "plan_key": key }));
        json!({ "id": format!("prod_{name}"), "active": true, "name": name, "metadata": metadata })
    }

    #[test]
    fn only_keyed_active_products_are_offered_cheapest_first() {
        let list = json!({ "data": [
            price("price_business", 4900, product("Business", Some("business"))),
            price("price_addon", 500, product("Add-on", None)),
            price("price_pro", 1200, product("Pro", Some("pro"))),
            price("price_old", 900, json!({ "active": false, "name": "Old", "metadata": { "plan_key": "old" } })),
        ] });

        let catalog = Catalog::from_prices(list["data"].as_array().unwrap());

        let keys: Vec<&str> = catalog.prices.iter().map(|p| p.plan_key.as_str()).collect();
        assert_eq!(keys, vec!["pro", "business"]);
        assert_eq!(catalog.price("price_pro").unwrap().label(), "$12 / month");
        assert_eq!(
            catalog.price("price_pro").unwrap().decimal_amount(),
            "12.00"
        );
        assert!(catalog.price("price_addon").is_none());
    }

    fn paid(amount: i64, currency: &str) -> PaidPrice {
        PaidPrice {
            plan_key: "pro".to_string(),
            plan_name: "Pro".to_string(),
            price_id: "price_pro".to_string(),
            amount,
            currency: currency.to_string(),
            interval: Interval::Month,
            interval_count: 1,
        }
    }

    #[test]
    fn a_price_labels_its_amount_in_its_own_currency() {
        assert_eq!(paid(1200, "jpy").label(), "1200 JPY / month");
        assert_eq!(paid(12345, "kwd").decimal_amount(), "12.345");
    }

    #[tokio::test]
    async fn the_catalog_follows_every_page_of_prices() {
        let fake = crate::billing::testing::FakeStripe::start().await;
        let many: Vec<Value> = (0..150)
            .map(|n| crate::billing::testing::price(&format!("price_{n}"), 100 + n, "Pro", "pro"))
            .collect();
        fake.set_prices(json!(many));

        let catalog = load_catalog(&fake.stripe()).await.unwrap();

        assert_eq!(catalog.prices.len(), 150);
        assert_eq!(fake.seen_at("GET", "/v1/prices").len(), 2);
        let stripe = fake.stripe();
        load_catalog(&stripe).await.unwrap();
        let again = load_catalog(&stripe).await.unwrap();
        assert_eq!(again.prices.len(), 150);
        assert_eq!(fake.seen_at("GET", "/v1/prices").len(), 4);
    }

    #[test]
    fn price_ids_are_checked_before_use() {
        assert!(is_price_id("price_pro_monthly"));
        assert!(!is_price_id("prod_pro"));
        assert!(!is_price_id("price_../../customers"));
        assert!(!is_price_id("price_"));
    }

    #[test]
    fn a_price_with_an_unknown_interval_is_left_out() {
        let mut odd = price("price_odd", 1200, product("Pro", Some("pro")));
        odd["recurring"]["interval"] = json!("fortnight");
        let list = json!({ "data": [odd] });

        assert!(
            Catalog::from_prices(list["data"].as_array().unwrap())
                .prices
                .is_empty()
        );
    }
}
