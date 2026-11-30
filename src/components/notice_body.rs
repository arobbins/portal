use topcoat::{
    Result,
    context::Cx,
    view::{Child, View, component, view},
};

#[component]
pub async fn notice_body(cx: &Cx, message: &str, #[default] child: Child<'_>) -> Result<impl View> {
    Ok(view! {
        <div class="a-notice-body">
            <p class="a-notice-body__message">(message)</p>
            <div class="a-notice-body__actions">(child)</div>
        </div>
    })
}
