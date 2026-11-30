use topcoat::{
    Result,
    context::Cx,
    metadata::Metadata,
    router::page,
    view::{View, view},
};

use crate::components::notice::notice;
use crate::components::tone::Tone;
use crate::layout::page_heading::page_heading;
use crate::site::page_title;

#[page("/webtransport", with(Metadata::new().title(page_title("WebTransport"))))]
pub async fn webtransport_page(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <section class="l-contain l-skinny">
            page_heading(text: "WebTransport")
            notice(
                tone: Tone::Info,
                "The WebTransport demo isn't connected to a server yet."
            )
        </section>
    })
}
