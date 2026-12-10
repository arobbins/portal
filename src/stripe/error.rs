#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StripeError {
    Unreachable(String),
    Rejected {
        status: u16,
        code: Option<String>,
        message: String,
    },
}

impl StripeError {
    pub fn is_not_found(&self) -> bool {
        matches!(self, Self::Rejected { status: 404, .. })
    }

    pub fn is_already_cancelled(&self) -> bool {
        match self {
            Self::Rejected {
                status: 400,
                code,
                message,
            } => {
                code.as_deref() == Some("resource_missing")
                    || message.to_lowercase().contains("canceled subscription")
            }
            _ => false,
        }
    }

    pub fn has_code(&self, wanted: &str) -> bool {
        matches!(self, Self::Rejected { code: Some(code), .. } if code == wanted)
    }
}

impl std::fmt::Display for StripeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(reason) => write!(f, "Stripe can't be reached: {reason}"),
            Self::Rejected {
                status, message, ..
            } => {
                write!(f, "Stripe refused the request ({status}): {message}")
            }
        }
    }
}

impl std::error::Error for StripeError {}
