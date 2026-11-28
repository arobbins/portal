macro_rules! row_id {
    ($name:ident) => {
        #[derive(
            Debug,
            Clone,
            Copy,
            PartialEq,
            Eq,
            Hash,
            PartialOrd,
            Ord,
            serde::Serialize,
            serde::Deserialize,
            sqlx::Type,
        )]
        #[serde(transparent)]
        #[sqlx(transparent)]
        pub struct $name(i32);

        impl $name {
            pub const fn get(self) -> i32 {
                self.0
            }

            #[cfg(test)]
            pub const fn new(id: i32) -> Self {
                Self(id)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                self.0.fmt(formatter)
            }
        }
    };
}

row_id!(UserId);
row_id!(ApiTokenId);
row_id!(ConnectionId);
row_id!(OAuthClientId);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_serialize_as_bare_integers() {
        assert_eq!(serde_json::to_string(&UserId::new(42)).unwrap(), "42");
        assert_eq!(
            serde_json::from_str::<UserId>("42").unwrap(),
            UserId::new(42)
        );
        assert_eq!(ConnectionId::new(7).to_string(), "7");
        assert_eq!(ApiTokenId::new(3).get(), 3);
        assert_eq!(serde_json::to_string(&OAuthClientId::new(9)).unwrap(), "9");
    }
}
