pub mod actions;
pub mod model;
pub mod pages;
mod queries;
mod report;

use crate::env::App;

pub use actions::{follow_email_change, receives_optional_email};

const KEEP_REPORTS_FOR: time::Duration = time::Duration::days(45);

pub async fn delete_old_reports(app: &App) -> Result<u64, sqlx::Error> {
    queries::query_delete_old_postmark_reports(app.clock.now() - KEEP_REPORTS_FOR, &app.db).await
}
