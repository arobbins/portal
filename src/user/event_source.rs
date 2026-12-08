use crate::action::{Caller, Channel};
use crate::ids::{ApiTokenId, UserId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum EventChannel {
    Browser,
    ApiToken(ApiTokenId),
    App,
    Admin,
    Console,
    Stripe,
    Postmark,
    EmailLink,
}

impl EventChannel {
    pub fn as_str(self) -> &'static str {
        self.into()
    }

    pub fn api_token_id(self) -> Option<ApiTokenId> {
        match self {
            Self::ApiToken(id) => Some(id),
            _ => None,
        }
    }

    pub fn parse(channel: &str, api_token_id: Option<ApiTokenId>) -> Option<Self> {
        match (channel, api_token_id) {
            ("api_token", Some(id)) => Some(Self::ApiToken(id)),
            ("browser", None) => Some(Self::Browser),
            ("app", None) => Some(Self::App),
            ("admin", None) => Some(Self::Admin),
            ("console", None) => Some(Self::Console),
            ("stripe", None) => Some(Self::Stripe),
            ("postmark", None) => Some(Self::Postmark),
            ("email_link", None) => Some(Self::EmailLink),
            _ => None,
        }
    }
}

pub struct EventSource {
    pub user_id: UserId,
    pub channel: EventChannel,
    pub app: Option<String>,
    pub connection: Option<String>,
}

impl EventSource {
    pub fn of(caller: &Caller) -> Self {
        let channel = match caller.via {
            Channel::Browser => EventChannel::Browser,
            Channel::ApiToken { id, .. } => EventChannel::ApiToken(id),
            Channel::App(_) => EventChannel::App,
        };
        Self {
            user_id: caller.user.id,
            channel,
            app: caller.app().map(|app| app.label.clone()),
            connection: caller.app().map(|app| app.public_id.clone()),
        }
    }

    fn via(user_id: UserId, channel: EventChannel) -> Self {
        Self {
            user_id,
            channel,
            app: None,
            connection: None,
        }
    }

    pub fn browser(user_id: UserId) -> Self {
        Self::via(user_id, EventChannel::Browser)
    }

    pub fn app(user_id: UserId, label: String) -> Self {
        Self {
            app: Some(label),
            ..Self::via(user_id, EventChannel::App)
        }
    }

    pub fn admin(user_id: UserId) -> Self {
        Self::via(user_id, EventChannel::Admin)
    }

    pub fn stripe(user_id: UserId) -> Self {
        Self::via(user_id, EventChannel::Stripe)
    }

    pub fn postmark(user_id: UserId) -> Self {
        Self::via(user_id, EventChannel::Postmark)
    }

    pub fn email_link(user_id: UserId) -> Self {
        Self::via(user_id, EventChannel::EmailLink)
    }

    pub fn console(user_id: UserId) -> Self {
        Self::via(user_id, EventChannel::Console)
    }
}
