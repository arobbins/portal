pub const HOME_PATH: &str = "/";
pub const ABOUT_PATH: &str = "/about";
pub const WEBTRANSPORT_PATH: &str = "/webtransport";
pub const STYLEGUIDE_PATH: &str = "/styleguide";
pub const TERMS_PATH: &str = "/terms";
pub const PRIVACY_PATH: &str = "/privacy";
pub const LOGIN_PATH: &str = "/login";
pub const LOGOUT_PATH: &str = "/logout";
pub const REGISTER_PATH: &str = "/register";
pub const ACCOUNT_PATH: &str = "/account";
pub const API_DOCS_PATH: &str = "/docs/api";
pub const AI_ASSISTANTS_PATH: &str = "/docs/ai-assistants";
pub const RESET_PASSWORD_PATH: &str = "/reset-password";
pub const PRICING_PATH: &str = "/pricing";
pub const PRICE_PARAM: &str = "price";
pub const APP_PARAM: &str = "app";
pub const CHECKOUT_PAID_PATH: &str = "/account/checkout/paid";
pub const CHECKOUT_CANCELLED_PATH: &str = "/account/checkout/cancelled";
pub const UNSUBSCRIBE_PATH: &str = "/unsubscribe";
pub const ADMIN_USERS_PATH: &str = "/admin/users";
pub const ADMIN_LOG_PATH: &str = "/admin/log";
pub const ADMIN_FEEDBACK_PATH: &str = "/admin/feedback";
pub const ADMIN_PROBLEMS_PATH: &str = "/admin/problems";
pub const ADMIN_CONFIRM_PATH: &str = "/admin/confirm";
pub const MCP_PATH: &str = "/mcp";
pub const OAUTH_AUTHORIZE_PATH: &str = "/oauth/authorize";
pub const PROTECTED_RESOURCE_METADATA_PATH: &str = "/.well-known/oauth-protected-resource/mcp";

#[cfg(test)]
pub const PAGE_PATHS: [&str; 12] = [
    HOME_PATH,
    ABOUT_PATH,
    WEBTRANSPORT_PATH,
    STYLEGUIDE_PATH,
    TERMS_PATH,
    PRIVACY_PATH,
    LOGIN_PATH,
    REGISTER_PATH,
    ACCOUNT_PATH,
    API_DOCS_PATH,
    AI_ASSISTANTS_PATH,
    PRICING_PATH,
];
