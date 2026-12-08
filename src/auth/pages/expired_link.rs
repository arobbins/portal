use topcoat::{
    Result,
    context::Cx,
    router::StatusCode,
    view::{Child, View, component, view},
};

use crate::components::panel::{panel, panel_header};

#[component]
pub async fn expired_link(cx: &Cx, #[default] child: Child<'_>) -> Result<impl View> {
    Ok(view! {
        (StatusCode::BAD_REQUEST)
        <section class="l-contain">
            panel(panel_header(heading: "This link has expired", (child)))
        </section>
    })
}
