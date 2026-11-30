use crate::account::tabs::AccountPage;
use crate::admin::sections::AdminSection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountArea {
    Page(AccountPage),
    Admin(AdminSection),
}
