use schemars::JsonSchema;
use serde::Serialize;

use crate::user::model::Role;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub enum Feature {
    #[serde(rename = "connected_apps")]
    ConnectedApps,
}

impl Feature {
    pub const ALL: [Self; 1] = [Self::ConnectedApps];

    pub fn key(self) -> &'static str {
        match self {
            Self::ConnectedApps => "connected_apps",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ConnectedApps => "Connected AI apps",
        }
    }

    pub fn upgrade_notice(self) -> &'static str {
        match self {
            Self::ConnectedApps => "Connected apps need the Pro plan.",
        }
    }

    fn bit(self) -> u32 {
        1 << (self as u32)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Features(u32);

impl Features {
    pub const NONE: Self = Self(0);

    pub fn all() -> Self {
        Self::of(&Feature::ALL)
    }

    pub fn of(features: &[Feature]) -> Self {
        Self(
            features
                .iter()
                .fold(0, |bits, feature| bits | feature.bit()),
        )
    }

    pub fn baseline(role: Role) -> Self {
        match role {
            Role::Admin => Self::all(),
            Role::Subscriber => Self::NONE,
        }
    }

    pub fn has(self, feature: Feature) -> bool {
        self.0 & feature.bit() != 0
    }

    pub fn list(self) -> Vec<Feature> {
        Feature::ALL
            .into_iter()
            .filter(|feature| self.has(*feature))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_holds_only_what_it_was_given() {
        let pro = Features::of(&[Feature::ConnectedApps]);

        assert!(pro.has(Feature::ConnectedApps));
        assert!(!Features::NONE.has(Feature::ConnectedApps));
        assert_eq!(pro.list(), vec![Feature::ConnectedApps]);
        assert_eq!(Features::NONE.list(), Vec::<Feature>::new());
    }

    #[test]
    fn admins_start_with_every_feature() {
        assert_eq!(Features::baseline(Role::Admin), Features::all());
        assert_eq!(Features::baseline(Role::Subscriber), Features::NONE);
    }

    #[test]
    fn a_feature_is_named_by_its_key_in_json() {
        assert_eq!(Feature::ConnectedApps.key(), "connected_apps");
        for feature in Feature::ALL {
            assert_eq!(serde_json::to_value(feature).unwrap(), feature.key());
        }
    }
}
