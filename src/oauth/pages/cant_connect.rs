use topcoat::{
    Result,
    context::Cx,
    router::StatusCode,
    view::{View, component, view},
};

use crate::components::panel::{PanelMark, panel, panel_header, panel_text};
use crate::oauth::authorize::CantConnect;
use crate::routes::AI_ASSISTANTS_PATH;

impl CantConnect {
    pub fn heading(self) -> &'static str {
        match self {
            Self::UnregisteredRedirect | Self::UnknownClient | Self::Expired => {
                "Can't connect this app"
            }
            Self::TooManyRequests => "Too many sign-in requests",
        }
    }

    pub fn explanation(self) -> &'static str {
        match self {
            Self::UnregisteredRedirect => {
                "This app asked to return to an address it didn't register."
            }
            Self::UnknownClient => {
                "This app isn't registered here, or its registration has expired. Go back to the app and connect again."
            }
            Self::Expired => {
                "This request has expired or was already answered. Go back to the app and connect again."
            }
            Self::TooManyRequests => "Try again later.",
        }
    }

    fn links_to_the_guide(self) -> bool {
        self.status() == StatusCode::BAD_REQUEST
    }

    pub fn status(self) -> StatusCode {
        match self {
            Self::UnregisteredRedirect | Self::UnknownClient | Self::Expired => {
                StatusCode::BAD_REQUEST
            }
            Self::TooManyRequests => StatusCode::TOO_MANY_REQUESTS,
        }
    }
}

#[component]
pub async fn cant_connect(cx: &Cx, reason: CantConnect) -> Result<impl View> {
    Ok(view! {
        (reason.status())
        <section class="l-contain">
            panel(
                panel_header(
                    heading: reason.heading(),
                    mark: Some(PanelMark::Site),
                    panel_text((reason.explanation()))
                    if reason.links_to_the_guide() {
                        panel_text(
                            <a href=(AI_ASSISTANTS_PATH)>
                                "See which assistants work and how to connect them"
                            </a>
                        )
                    }
                )
            )
        </section>
    })
}
