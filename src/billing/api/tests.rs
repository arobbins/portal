use super::*;
use crate::api::tool::tool_name;
use crate::permission::TokenAccess;

#[test]
fn list_plans_names_the_checkout_step_on_both_channels_and_its_scope() {
    let TokenAccess::Scope(scope) = StartCheckoutAction::PERMISSION.token_access() else {
        panic!("starting a checkout needs a scope");
    };
    let names = [
        format!("`{}`", StartCheckoutAction::ID),
        format!("`{}`", tool_name(StartCheckoutAction::ID)),
        format!("`{}`", scope.as_str()),
    ];

    for name in names {
        assert!(ListPlansAction::DESCRIPTION.contains(&name), "{name}");
    }
}
