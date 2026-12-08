use std::collections::BTreeSet;
use std::convert::Infallible;

use time::OffsetDateTime;

use super::queries::{ProblemCountRow, query_list_api_problem_counts};
use crate::action::{ActionResult, Caller, authorize};
use crate::env::Env;
use crate::permission::Permission;

mod mark_fixed;

pub use mark_fixed::{ApiProblemKey, mark_api_problem_fixed};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemAccount {
    pub public_id: String,
    pub email: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountLine {
    pub account: Option<ProblemAccount>,
    pub client: String,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiProblemView {
    pub key: ApiProblemKey,
    pub first_seen_at: OffsetDateTime,
    pub last_seen_at: OffsetDateTime,
    pub lines: Vec<AccountLine>,
}

impl ApiProblemView {
    pub fn errors(&self) -> i64 {
        self.lines.iter().map(|line| line.count).sum()
    }

    pub fn accounts(&self) -> i64 {
        let named: BTreeSet<&str> = self
            .lines
            .iter()
            .filter_map(|line| line.account.as_ref())
            .map(|account| account.public_id.as_str())
            .collect();
        let deleted = self.lines.iter().filter(|line| line.account.is_none());
        (named.len() + deleted.count()) as i64
    }

    fn start(row: ProblemCountRow) -> Self {
        let key = ApiProblemKey {
            endpoint: row.endpoint.clone(),
            code: row.code.clone(),
            field: row.field.clone(),
        };
        let mut view = Self {
            key,
            first_seen_at: row.first_seen_at,
            last_seen_at: row.last_seen_at,
            lines: Vec::new(),
        };
        view.add(row);
        view
    }

    fn holds(&self, row: &ProblemCountRow) -> bool {
        self.key.endpoint == row.endpoint
            && self.key.code == row.code
            && self.key.field == row.field
    }

    fn add(&mut self, row: ProblemCountRow) {
        self.first_seen_at = self.first_seen_at.min(row.first_seen_at);
        self.last_seen_at = self.last_seen_at.max(row.last_seen_at);
        let account = row
            .user_public_id
            .zip(row.email)
            .map(|(public_id, email)| ProblemAccount { public_id, email });
        self.lines.push(AccountLine {
            account,
            client: row.client,
            count: row.count,
        });
    }
}

pub async fn list_api_problems(
    env: &Env<'_>,
    caller: &Caller,
) -> ActionResult<Vec<ApiProblemView>, Infallible> {
    authorize!(caller.require(Permission::AdministerUsers));
    let rows = query_list_api_problem_counts(env.db()).await?;

    Ok(Ok(signals_of(rows)))
}

fn signals_of(rows: Vec<ProblemCountRow>) -> Vec<ApiProblemView> {
    let mut signals: Vec<ApiProblemView> = Vec::new();
    for row in rows {
        match signals.last_mut() {
            Some(signal) if signal.holds(&row) => signal.add(row),
            _ => signals.push(ApiProblemView::start(row)),
        }
    }
    signals
}

#[cfg(test)]
mod tests;
