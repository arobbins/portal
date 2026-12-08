use std::sync::Arc;

use crate::api::scope::{ApiScope, grants};
use crate::entitlement::{Feature, Features};
use crate::ids::{ApiTokenId, ConnectionId, UserId};
use crate::permission::{Permission, TokenAccess, WorkspaceRole};
use crate::user::model::{Role, User};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Channel {
    Browser,
    ApiToken {
        id: ApiTokenId,
        scopes: Vec<ApiScope>,
    },
    App(ConnectedApp),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectedApp {
    pub connection_id: ConnectionId,
    pub public_id: String,
    pub scopes: Vec<ApiScope>,
    pub label: String,
}

impl Channel {
    pub fn api_token_id(&self) -> Option<ApiTokenId> {
        match self {
            Self::Browser | Self::App(_) => None,
            Self::ApiToken { id, .. } => Some(*id),
        }
    }

    fn feature(&self) -> Option<Feature> {
        match self {
            Self::App(_) => Some(Feature::ConnectedApps),
            Self::Browser | Self::ApiToken { .. } => None,
        }
    }

    fn scopes(&self) -> Option<&[ApiScope]> {
        match self {
            Self::Browser => None,
            Self::ApiToken { scopes, .. } | Self::App(ConnectedApp { scopes, .. }) => Some(scopes),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Workspace {
    Personal,
}

#[derive(Debug, Clone)]
pub struct Caller {
    pub user: Arc<User>,
    pub via: Channel,
    pub workspace: Workspace,
    pub features: Features,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denied {
    NotPermitted(Permission),
    MissingScope(ApiScope),
    BrowserOnly,
    UpgradeRequired(Feature),
}

impl Caller {
    pub fn browser(user: Arc<User>) -> Self {
        Self {
            features: Features::baseline(user.role),
            user,
            via: Channel::Browser,
            workspace: Workspace::Personal,
        }
    }

    pub fn api_token(user: Arc<User>, id: ApiTokenId, scopes: Vec<ApiScope>) -> Self {
        Self {
            features: Features::baseline(user.role),
            user,
            via: Channel::ApiToken { id, scopes },
            workspace: Workspace::Personal,
        }
    }

    pub fn connected_app(user: Arc<User>, app: ConnectedApp) -> Self {
        Self {
            features: Features::baseline(user.role),
            user,
            via: Channel::App(app),
            workspace: Workspace::Personal,
        }
    }

    pub fn with_features(self, features: Features) -> Self {
        Self { features, ..self }
    }

    pub fn owner_id(&self) -> UserId {
        match self.workspace {
            Workspace::Personal => self.user.id,
        }
    }

    pub fn role(&self) -> WorkspaceRole {
        match self.workspace {
            Workspace::Personal => WorkspaceRole::Owner,
        }
    }

    pub fn require(&self, permission: Permission) -> std::result::Result<(), Denied> {
        if !self.role().grants(permission) {
            return Err(Denied::NotPermitted(permission));
        }
        if permission.admins_only() && self.user.role != Role::Admin {
            return Err(Denied::NotPermitted(permission));
        }
        if let Some(scopes) = self.via.scopes() {
            match permission.token_access() {
                TokenAccess::Public => return Ok(()),
                TokenAccess::AnyToken => {}
                TokenAccess::BrowserOnly => return Err(Denied::BrowserOnly),
                TokenAccess::Scope(scope) if grants(scopes, scope) => {}
                TokenAccess::Scope(scope) => return Err(Denied::MissingScope(scope)),
            }
        }
        self.require_features(permission)
    }

    pub fn lacks_feature_for(&self, permission: Permission) -> bool {
        matches!(self.require(permission), Err(Denied::UpgradeRequired(_)))
    }

    fn require_features(&self, permission: Permission) -> std::result::Result<(), Denied> {
        match permission
            .feature()
            .into_iter()
            .chain(self.via.feature())
            .find(|feature| !self.features.has(*feature))
        {
            Some(feature) => Err(Denied::UpgradeRequired(feature)),
            None => Ok(()),
        }
    }

    pub fn api_token_id(&self) -> Option<ApiTokenId> {
        self.via.api_token_id()
    }

    pub fn app(&self) -> Option<&ConnectedApp> {
        match &self.via {
            Channel::App(app) => Some(app),
            Channel::Browser | Channel::ApiToken { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caller(via: Channel) -> Caller {
        Caller {
            via,
            ..Caller::browser(Arc::new(User::default_for_tests()))
        }
    }

    #[test]
    fn the_browser_has_every_scope() {
        let browser = caller(Channel::Browser).with_features(Features::all());

        for permission in Permission::ALL.into_iter().filter(|p| !p.admins_only()) {
            assert_eq!(browser.require(permission), Ok(()));
        }
        assert_eq!(browser.api_token_id(), None);
        assert_eq!(browser.owner_id(), browser.user.id);
    }

    #[test]
    fn a_token_has_only_its_scopes_and_never_browser_only_actions() {
        let reader = caller(Channel::ApiToken {
            id: ApiTokenId::new(7),
            scopes: vec![ApiScope::ProfileRead],
        });
        let writer = caller(Channel::ApiToken {
            id: ApiTokenId::new(8),
            scopes: vec![ApiScope::ProfileWrite],
        });

        assert_eq!(reader.require(Permission::ViewProfile), Ok(()));
        assert_eq!(
            reader.require(Permission::EditProfile),
            Err(Denied::MissingScope(ApiScope::ProfileWrite))
        );
        assert_eq!(writer.require(Permission::ViewProfile), Ok(()));
        assert_eq!(
            writer.require(Permission::ManageApiTokens),
            Err(Denied::BrowserOnly)
        );
        assert_eq!(writer.api_token_id(), Some(ApiTokenId::new(8)));
    }

    #[test]
    fn a_token_without_scopes_can_still_send_api_feedback() {
        let bare = caller(Channel::ApiToken {
            id: ApiTokenId::new(9),
            scopes: Vec::new(),
        });

        assert_eq!(bare.require(Permission::SendApiFeedback), Ok(()));
        assert_eq!(
            bare.require(Permission::ViewProfile),
            Err(Denied::MissingScope(ApiScope::ProfileRead))
        );
    }

    #[test]
    fn only_admins_may_administer_users() {
        let subscriber = caller(Channel::Browser);
        let admin = Caller::browser(Arc::new(User {
            role: Role::Admin,
            ..User::default_for_tests()
        }));
        let admin_token = Caller {
            via: Channel::ApiToken {
                id: ApiTokenId::new(1),
                scopes: ApiScope::ALL.to_vec(),
            },
            ..admin.clone()
        };

        assert_eq!(
            subscriber.require(Permission::AdministerUsers),
            Err(Denied::NotPermitted(Permission::AdministerUsers))
        );
        assert_eq!(admin.require(Permission::AdministerUsers), Ok(()));
        assert_eq!(
            admin_token.require(Permission::AdministerUsers),
            Err(Denied::BrowserOnly)
        );
    }

    fn app(scopes: Vec<ApiScope>) -> Channel {
        Channel::App(ConnectedApp {
            connection_id: ConnectionId::new(1),
            public_id: "app_test".to_string(),
            scopes,
            label: "Claude (claude.ai)".to_string(),
        })
    }

    #[test]
    fn connecting_an_app_needs_the_feature_and_managing_apps_does_not() {
        let free = caller(Channel::Browser);
        let pro = free
            .clone()
            .with_features(Features::of(&[Feature::ConnectedApps]));

        assert_eq!(
            free.require(Permission::ConnectApps),
            Err(Denied::UpgradeRequired(Feature::ConnectedApps))
        );
        assert_eq!(free.require(Permission::ManageConnectedApps), Ok(()));
        assert_eq!(free.require(Permission::ViewProfile), Ok(()));
        assert_eq!(pro.require(Permission::ConnectApps), Ok(()));
        assert!(free.lacks_feature_for(Permission::ConnectApps));
        assert!(!free.lacks_feature_for(Permission::ManageConnectedApps));
        assert!(!pro.lacks_feature_for(Permission::ConnectApps));
    }

    #[test]
    fn a_paused_app_keeps_its_scopes_but_needs_an_upgrade_for_the_account() {
        let paused = caller(app(vec![ApiScope::ProfileRead]));
        let working = paused.clone().with_features(Features::all());

        assert_eq!(
            paused.require(Permission::ViewProfile),
            Err(Denied::UpgradeRequired(Feature::ConnectedApps))
        );
        assert_eq!(
            paused.require(Permission::SendApiFeedback),
            Err(Denied::UpgradeRequired(Feature::ConnectedApps))
        );
        assert_eq!(
            paused.require(Permission::EditProfile),
            Err(Denied::MissingScope(ApiScope::ProfileWrite))
        );
        assert_eq!(paused.require(Permission::ViewPlans), Ok(()));
        assert_eq!(working.require(Permission::ViewProfile), Ok(()));
    }

    #[test]
    fn hand_made_tokens_never_need_a_paid_feature() {
        let token = caller(Channel::ApiToken {
            id: ApiTokenId::new(3),
            scopes: ApiScope::ALL.to_vec(),
        });

        assert_eq!(token.features, Features::NONE);
        assert_eq!(token.require(Permission::ViewProfile), Ok(()));
        assert_eq!(token.require(Permission::StartCheckout), Ok(()));
    }

    #[test]
    fn an_admins_app_is_never_paused() {
        let admin = Arc::new(User {
            role: Role::Admin,
            ..User::default_for_tests()
        });
        let Channel::App(connected) = app(vec![ApiScope::ProfileRead]) else {
            unreachable!()
        };
        let admin_app = Caller::connected_app(admin, connected);

        assert_eq!(admin_app.require(Permission::ViewProfile), Ok(()));
    }
}
