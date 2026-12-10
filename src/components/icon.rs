use topcoat::{
    Result,
    context::Cx,
    view::{NodeViewParts, PartsWriter, View, component, view},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconName {
    Checkmark,
    ChevronDown,
    Code,
    CreditCard,
    Edit,
    ExternalLink,
    Logout,
    Menu,
    Monitor,
    Moon,
    Passkey,
    Plus,
    Settings,
    Shield,
    Sun,
    User,
    UserSquare,
}

impl IconName {
    pub const ALL: [Self; 17] = [
        Self::Checkmark,
        Self::ChevronDown,
        Self::Code,
        Self::CreditCard,
        Self::Edit,
        Self::ExternalLink,
        Self::Logout,
        Self::Menu,
        Self::Monitor,
        Self::Moon,
        Self::Passkey,
        Self::Plus,
        Self::Settings,
        Self::Shield,
        Self::Sun,
        Self::User,
        Self::UserSquare,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Checkmark => "Checkmark",
            Self::ChevronDown => "Chevron down",
            Self::Code => "Code",
            Self::CreditCard => "Credit card",
            Self::Edit => "Edit",
            Self::ExternalLink => "External link",
            Self::Logout => "Logout",
            Self::Menu => "Menu",
            Self::Monitor => "Monitor",
            Self::Moon => "Moon",
            Self::Passkey => "Passkey",
            Self::Plus => "Plus",
            Self::Settings => "Settings",
            Self::Shield => "Shield",
            Self::Sun => "Sun",
            Self::User => "User",
            Self::UserSquare => "User square",
        }
    }

    fn svg(self) -> &'static str {
        match self {
            Self::Checkmark => include_str!("../../assets/icons/checkmark.svg"),
            Self::ChevronDown => include_str!("../../assets/icons/chevron-down.svg"),
            Self::Code => include_str!("../../assets/icons/code.svg"),
            Self::CreditCard => include_str!("../../assets/icons/credit-card.svg"),
            Self::Edit => include_str!("../../assets/icons/edit.svg"),
            Self::ExternalLink => include_str!("../../assets/icons/external-link.svg"),
            Self::Menu => include_str!("../../assets/icons/menu.svg"),
            Self::Logout => include_str!("../../assets/icons/logout.svg"),
            Self::Monitor => include_str!("../../assets/icons/monitor.svg"),
            Self::Moon => include_str!("../../assets/icons/moon.svg"),
            Self::Passkey => include_str!("../../assets/icons/passkey.svg"),
            Self::Plus => include_str!("../../assets/icons/plus.svg"),
            Self::Settings => include_str!("../../assets/icons/settings.svg"),
            Self::Shield => include_str!("../../assets/icons/shield.svg"),
            Self::Sun => include_str!("../../assets/icons/sun.svg"),
            Self::User => include_str!("../../assets/icons/user.svg"),
            Self::UserSquare => include_str!("../../assets/icons/user-square.svg"),
        }
    }
}

impl NodeViewParts for IconName {
    fn into_view_parts(self, _cx: &Cx, parts: &mut PartsWriter<'_>) {
        parts.push_static_str_unescaped(self.svg());
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum IconSize {
    #[default]
    Md,
    Lg,
}

impl IconSize {
    fn class(self) -> &'static str {
        match self {
            Self::Md => "a-icon",
            Self::Lg => "a-icon a-icon--lg",
        }
    }
}

#[component]
pub async fn icon(cx: &Cx, name: IconName, #[default] size: IconSize) -> Result<impl View> {
    Ok(view! { <span class=(size.class())>(name)</span> })
}
