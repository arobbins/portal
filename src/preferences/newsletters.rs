#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Newsletter {
    GeneralNewsletter,
    ProductUpdates,
}

impl Newsletter {
    pub const ALL: [Self; 2] = [Self::GeneralNewsletter, Self::ProductUpdates];

    pub fn as_str(self) -> &'static str {
        self.into()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::GeneralNewsletter => "General newsletter",
            Self::ProductUpdates => "Product updates",
        }
    }
}
