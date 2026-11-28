use std::sync::Arc;

use crate::api::scope::{ApiScope, grants};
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denied {
    NotPermitted(Permission),
    MissingScope(ApiScope),
    BrowserOnly,
}

impl Caller {
    pub fn browser(user: Arc<User>) -> Self {
        Self {
            user,
            via: Channel::Browser,
            workspace: Workspace::Personal,
        }
    }

    pub fn api_token(user: Arc<User>, id: ApiTokenId, scopes: Vec<ApiScope>) -> Self {
        Self {
            user,
            via: Channel::ApiToken { id, scopes },
            workspace: Workspace::Personal,
        }
    }

    pub fn connected_app(user: Arc<User>, app: ConnectedApp) -> Self {
        Self {
            user,
            via: Channel::App(app),
            workspace: Workspace::Personal,
        }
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
        let Some(scopes) = self.via.scopes() else {
            return Ok(());
        };
        match permission.token_access() {
            TokenAccess::AnyToken | TokenAccess::Public => Ok(()),
            TokenAccess::BrowserOnly => Err(Denied::BrowserOnly),
            TokenAccess::Scope(scope) if grants(scopes, scope) => Ok(()),
            TokenAccess::Scope(scope) => Err(Denied::MissingScope(scope)),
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
        let browser = caller(Channel::Browser);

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
}
