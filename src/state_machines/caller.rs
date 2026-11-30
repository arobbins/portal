use super::{Expect, Labeled, Machine};
use crate::permission::Permission;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerState {
    SubscriberBrowser,
    ProBrowser,
    AdminBrowser,
    ReadToken,
    WriteToken,
    AdminWriteToken,
    ProApp,
    PausedApp,
    Allowed,
    NeedsBrowser,
    MissingScope,
    NotPermitted,
    UpgradeRequired,
}

use CallerState as S;
use Permission as P;

pub const CALLER: Machine<CallerState, Permission> = Machine {
    name: "Caller",
    summary: "Who a request comes from (a browser, an API token or a connected app; a Free, Pro or admin account) and what each kind of caller is allowed to do.",
    states: &[
        S::SubscriberBrowser,
        S::ProBrowser,
        S::AdminBrowser,
        S::ReadToken,
        S::WriteToken,
        S::AdminWriteToken,
        S::ProApp,
        S::PausedApp,
        S::Allowed,
        S::NeedsBrowser,
        S::MissingScope,
        S::NotPermitted,
        S::UpgradeRequired,
    ],
    terminal: &[
        S::Allowed,
        S::NeedsBrowser,
        S::MissingScope,
        S::NotPermitted,
        S::UpgradeRequired,
    ],
    events: &Permission::ALL,
    stored_in: &[],
    rules: &[ENDPOINTS_AGREE, BROWSER_ONLY_HAS_NO_ENDPOINT],
    writers: &[],
};

pub const ENDPOINTS_AGREE: &str = "Every API endpoint answers a token exactly as the table says: served when allowed, 403 otherwise.";
pub const BROWSER_ONLY_HAS_NO_ENDPOINT: &str =
    "A permission that needs a browser has no API endpoint or MCP tool at all.";

const A_DECISION: &str = "A decision, not a caller.";

pub fn expect(from: CallerState, permission: Permission) -> Expect<CallerState> {
    use Expect::{Moves, Unreachable};
    let decision = match (from, permission) {
        (
            S::Allowed | S::NeedsBrowser | S::MissingScope | S::NotPermitted | S::UpgradeRequired,
            _,
        ) => {
            return Unreachable(A_DECISION);
        }
        (S::AdminBrowser, _) => S::Allowed,
        (S::PausedApp, P::SendApiFeedback | P::ViewProfile) => S::UpgradeRequired,
        (S::ProApp | S::PausedApp, _) => token_decision(S::ReadToken, permission),
        (S::SubscriberBrowser | S::ProBrowser, P::AdministerUsers) => S::NotPermitted,
        (S::SubscriberBrowser, P::ConnectApps) => S::UpgradeRequired,
        (S::SubscriberBrowser | S::ProBrowser, _) => S::Allowed,
        (S::ReadToken | S::WriteToken | S::AdminWriteToken, _) => token_decision(from, permission),
    };
    Moves(decision)
}

fn token_decision(token: CallerState, permission: Permission) -> CallerState {
    match (token, permission) {
        (S::AdminWriteToken, P::AdministerUsers) => S::NeedsBrowser,
        (_, P::AdministerUsers) => S::NotPermitted,
        (_, P::SendApiFeedback | P::ViewPlans | P::ViewProfile) => S::Allowed,
        (_, P::ViewBilling | P::StartCheckout) => S::MissingScope,
        (S::ReadToken, P::EditProfile) => S::MissingScope,
        (_, P::EditProfile) => S::Allowed,
        _ => S::NeedsBrowser,
    }
}

impl Labeled for CallerState {
    fn id(self) -> &'static str {
        match self {
            S::SubscriberBrowser => "subscriber_browser",
            S::ProBrowser => "pro_browser",
            S::AdminBrowser => "admin_browser",
            S::ReadToken => "read_token",
            S::WriteToken => "write_token",
            S::AdminWriteToken => "admin_write_token",
            S::ProApp => "pro_app",
            S::PausedApp => "paused_app",
            S::Allowed => "allowed",
            S::NeedsBrowser => "needs_browser",
            S::MissingScope => "missing_scope",
            S::NotPermitted => "not_permitted",
            S::UpgradeRequired => "upgrade_required",
        }
    }

    fn label(self) -> &'static str {
        match self {
            S::SubscriberBrowser => "Free subscriber in a browser",
            S::ProBrowser => "Pro subscriber in a browser",
            S::AdminBrowser => "Admin in a browser",
            S::ReadToken => "Token with profile:read",
            S::WriteToken => "Token with profile:write",
            S::AdminWriteToken => "Admin's token with profile:write",
            S::ProApp => "Pro account's app with profile:read",
            S::PausedApp => "Free account's app with profile:read",
            S::Allowed => "Allowed",
            S::NeedsBrowser => "Denied: browser only",
            S::MissingScope => "Denied: missing scope",
            S::NotPermitted => "Denied: role",
            S::UpgradeRequired => "Denied: upgrade required",
        }
    }
}

impl Labeled for Permission {
    fn id(self) -> &'static str {
        match self {
            P::ViewProfile => "view_profile",
            P::EditProfile => "edit_profile",
            P::ManagePassword => "manage_password",
            P::ManageEmail => "manage_email",
            P::ConfirmIdentity => "confirm_identity",
            P::ManagePasskeys => "manage_passkeys",
            P::ManageTwoFactor => "manage_two_factor",
            P::ManageDevices => "manage_devices",
            P::ViewActivity => "view_activity",
            P::ManageApiTokens => "manage_api_tokens",
            P::ManageConnectedApps => "manage_connected_apps",
            P::ConnectApps => "connect_apps",
            P::DeleteAccount => "delete_account",
            P::ExportData => "export_data",
            P::AdministerUsers => "administer_users",
            P::SendApiFeedback => "send_api_feedback",
            P::ViewPlans => "view_plans",
            P::ViewBilling => "view_billing",
            P::StartCheckout => "start_checkout",
            P::ManageBilling => "manage_billing",
            P::AcknowledgeTerms => "acknowledge_terms",
        }
    }

    fn label(self) -> &'static str {
        match self {
            P::ViewProfile => "View profile",
            P::EditProfile => "Edit profile",
            P::ManagePassword => "Manage password",
            P::ManageEmail => "Manage email",
            P::ConfirmIdentity => "Confirm identity",
            P::ManagePasskeys => "Manage passkeys",
            P::ManageTwoFactor => "Manage two-factor authentication",
            P::ManageDevices => "Manage devices",
            P::ViewActivity => "View activity",
            P::ManageApiTokens => "Manage API tokens",
            P::ManageConnectedApps => "Manage connected apps",
            P::ConnectApps => "Connect an app",
            P::DeleteAccount => "Delete account",
            P::ExportData => "Export data",
            P::AdministerUsers => "Administer users",
            P::SendApiFeedback => "Send API feedback",
            P::ViewPlans => "View plans",
            P::ViewBilling => "View billing",
            P::StartCheckout => "Start a checkout",
            P::ManageBilling => "Manage billing",
            P::AcknowledgeTerms => "Acknowledge the terms",
        }
    }
}

#[cfg(test)]
mod tests;
