mod data_card;
mod delete_account_card;
mod delete_routes;
mod email_card;
mod email_routes;
mod profile_routes;
pub mod profile_tab;

use crate::account::tabs::AccountPage;

pub fn change_email_link() -> String {
    format!(
        "{}#{}",
        AccountPage::Profile.path(),
        email_card::EMAIL_MODAL
    )
}
