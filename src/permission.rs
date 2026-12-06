use crate::api::scope::ApiScope;
use crate::entitlement::Feature;

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum Permission {
    ViewProfile,
    EditProfile,
    ManagePassword,
    ManageEmail,
    ConfirmIdentity,
    ManagePasskeys,
    ManageTwoFactor,
    ManageDevices,
    ViewActivity,
    ManageApiTokens,
    ManageConnectedApps,
    ConnectApps,
    DeleteAccount,
    ExportData,
    AdministerUsers,
    SendApiFeedback,
    ViewPlans,
    ViewBilling,
    StartCheckout,
    ManageBilling,
    AcknowledgeTerms,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenAccess {
    BrowserOnly,
    Scope(ApiScope),
    AnyToken,
    Public,
}

impl Permission {
    pub const ALL: [Self; 21] = [
        Self::ViewProfile,
        Self::EditProfile,
        Self::ManagePassword,
        Self::ManageEmail,
        Self::ConfirmIdentity,
        Self::ManagePasskeys,
        Self::ManageTwoFactor,
        Self::ManageDevices,
        Self::ViewActivity,
        Self::ManageApiTokens,
        Self::ManageConnectedApps,
        Self::ConnectApps,
        Self::DeleteAccount,
        Self::ExportData,
        Self::AdministerUsers,
        Self::SendApiFeedback,
        Self::ViewPlans,
        Self::ViewBilling,
        Self::StartCheckout,
        Self::ManageBilling,
        Self::AcknowledgeTerms,
    ];

    pub fn token_access(self) -> TokenAccess {
        match self {
            Self::ViewProfile => TokenAccess::Scope(ApiScope::ProfileRead),
            Self::EditProfile => TokenAccess::Scope(ApiScope::ProfileWrite),
            Self::SendApiFeedback => TokenAccess::AnyToken,
            Self::ViewPlans => TokenAccess::Public,
            Self::ViewBilling => TokenAccess::Scope(ApiScope::BillingRead),
            Self::StartCheckout => TokenAccess::Scope(ApiScope::BillingWrite),
            Self::ManagePassword
            | Self::ManageEmail
            | Self::ConfirmIdentity
            | Self::ManagePasskeys
            | Self::ManageTwoFactor
            | Self::ManageDevices
            | Self::ViewActivity
            | Self::ManageApiTokens
            | Self::ManageConnectedApps
            | Self::ConnectApps
            | Self::DeleteAccount
            | Self::ExportData
            | Self::AdministerUsers
            | Self::ManageBilling
            | Self::AcknowledgeTerms => TokenAccess::BrowserOnly,
        }
    }

    pub fn admins_only(self) -> bool {
        matches!(self, Self::AdministerUsers)
    }

    pub fn feature(self) -> Option<Feature> {
        (self == Self::ConnectApps).then_some(Feature::ConnectedApps)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceRole {
    Owner,
}

impl WorkspaceRole {
    pub fn grants(self, permission: Permission) -> bool {
        match self {
            Self::Owner => Permission::ALL.contains(&permission),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_settings_are_browser_only() {
        for permission in [
            Permission::ManagePassword,
            Permission::ManageEmail,
            Permission::ConfirmIdentity,
            Permission::ManagePasskeys,
            Permission::ManageTwoFactor,
            Permission::ManageDevices,
            Permission::ViewActivity,
            Permission::ManageApiTokens,
            Permission::ManageConnectedApps,
            Permission::ConnectApps,
            Permission::DeleteAccount,
            Permission::ExportData,
            Permission::AdministerUsers,
            Permission::ManageBilling,
            Permission::AcknowledgeTerms,
        ] {
            assert_eq!(permission.token_access(), TokenAccess::BrowserOnly);
        }
    }

    #[test]
    fn any_token_may_send_api_feedback() {
        assert_eq!(
            Permission::SendApiFeedback.token_access(),
            TokenAccess::AnyToken
        );
    }

    #[test]
    fn anyone_may_see_the_plans() {
        assert_eq!(Permission::ViewPlans.token_access(), TokenAccess::Public);
    }

    #[test]
    fn every_api_scope_belongs_to_a_permission() {
        for scope in ApiScope::ALL {
            assert!(
                Permission::ALL
                    .into_iter()
                    .any(|permission| permission.token_access() == TokenAccess::Scope(scope)),
                "{}",
                scope.as_str()
            );
        }
    }

    #[test]
    fn only_connecting_an_app_needs_a_paid_feature() {
        for permission in Permission::ALL {
            let expected =
                (permission == Permission::ConnectApps).then_some(Feature::ConnectedApps);
            assert_eq!(permission.feature(), expected, "{permission:?}");
        }
    }

    #[test]
    fn the_owner_can_do_everything() {
        for permission in Permission::ALL {
            assert!(WorkspaceRole::Owner.grants(permission));
        }
    }
}
