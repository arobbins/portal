use crate::routes::{ADMIN_FEEDBACK_PATH, ADMIN_LOG_PATH, ADMIN_USERS_PATH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminSection {
    Users,
    Log,
    Feedback,
}

impl AdminSection {
    pub const ALL: [Self; 3] = [Self::Users, Self::Log, Self::Feedback];

    pub fn label(self) -> &'static str {
        match self {
            Self::Users => "Users",
            Self::Log => "Admin log",
            Self::Feedback => "API feedback",
        }
    }

    pub fn path(self) -> &'static str {
        match self {
            Self::Users => ADMIN_USERS_PATH,
            Self::Log => ADMIN_LOG_PATH,
            Self::Feedback => ADMIN_FEEDBACK_PATH,
        }
    }
}
