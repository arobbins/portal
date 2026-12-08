use crate::account::tabs::{AccountPage, AccountSection};
use crate::api::browser_task::{BrowserTask, register_browser_tasks};
use crate::api::problem_count::register_problem_counter;
use crate::api::registry::register_tools;
use crate::api::tool::{Tool, public_tool, tool};
use crate::api_problems::count::count_api_problem;
use crate::billing::api::{GetBillingAction, ListPlansAction, StartCheckoutAction};
use crate::feedback::api::SendFeedbackAction;
use crate::permission::Permission;
use crate::preferences::api::{GetNewslettersAction, UpdateNewslettersAction};
use crate::profile::api::{GetProfileAction, UpdateProfileAction};

pub fn register() {
    register_tools(tools);
    register_browser_tasks(browser_task);
    register_problem_counter(count_api_problem);
}

fn tools() -> Vec<Tool> {
    vec![
        tool::<GetProfileAction>(),
        tool::<UpdateProfileAction>(),
        tool::<GetNewslettersAction>(),
        tool::<UpdateNewslettersAction>(),
        tool::<SendFeedbackAction>(),
        public_tool::<ListPlansAction>(),
        tool::<GetBillingAction>(),
        tool::<StartCheckoutAction>(),
    ]
}

fn browser_task(permission: Permission) -> Option<BrowserTask> {
    use AccountSection as S;
    use Permission as P;
    let (what, path) = match permission {
        P::ManageEmail => ("Change the email address", AccountPage::Profile.path()),
        P::ManagePassword => ("Change the password", S::Password.path()),
        P::ManagePasskeys => ("Add or remove passkeys", S::Passkeys.path()),
        P::ManageTwoFactor => (
            "Turn two-factor authentication on or off",
            S::TwoFactor.path(),
        ),
        P::ManageDevices => ("See signed-in devices or sign them out", S::Devices.path()),
        P::ViewActivity => ("See recent activity on the account", S::Activity.path()),
        P::ManageConnectedApps => ("See or disconnect connected apps", S::ConnectedApps.path()),
        P::DeleteAccount => ("Delete the account", S::DeleteAccount.path()),
        P::ExportData => ("Export the account's data", S::ExportData.path()),
        P::ManageBilling => (
            "Change the payment method or cancel the plan",
            S::YourPlan.path(),
        ),
        P::ViewProfile
        | P::EditProfile
        | P::ConfirmIdentity
        | P::ManageApiTokens
        | P::ConnectApps
        | P::AdministerUsers
        | P::SendApiFeedback
        | P::ViewPlans
        | P::ViewBilling
        | P::StartCheckout
        | P::AcknowledgeTerms => return None,
    };
    Some(BrowserTask { what, path })
}

#[cfg(test)]
mod tests {
    use crate::api::browser_task::browser_task;
    use crate::api::registry::tools;
    use crate::permission::{Permission, TokenAccess};

    const NEITHER_TOOL_NOR_TASK: [Permission; 5] = [
        Permission::ConfirmIdentity,
        Permission::ConnectApps,
        Permission::AdministerUsers,
        Permission::AcknowledgeTerms,
        Permission::ManageApiTokens,
    ];

    #[test]
    fn every_permission_is_a_tool_a_browser_task_or_neither_on_purpose() {
        for permission in Permission::ALL {
            let tool = tools().iter().any(|tool| tool.permission == permission);
            let task = browser_task(permission).is_some();
            let neither = NEITHER_TOOL_NOR_TASK.contains(&permission);
            let name: &str = permission.into();
            assert_eq!(
                [tool, task, neither].into_iter().filter(|is| *is).count(),
                1,
                "{name}: tool {tool}, browser task {task}, neither {neither}"
            );
        }
    }

    #[test]
    fn browser_tasks_are_for_browser_only_permissions_and_link_an_account_card() {
        for permission in Permission::ALL {
            let Some(task) = browser_task(permission) else {
                continue;
            };
            assert_eq!(
                permission.token_access(),
                TokenAccess::BrowserOnly,
                "{}",
                task.what
            );
            assert!(task.path.starts_with("/account"), "{}", task.path);
        }
    }
}
