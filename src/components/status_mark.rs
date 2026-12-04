use topcoat::{
    Result,
    context::Cx,
    runtime::Expr,
    view::{View, component, view},
};

#[component]
pub async fn status_mark(cx: &Cx, #[into] done: Expr<bool>) -> Result<impl View> {
    Ok(view! {
        <span
            :class=$(if done {
                "a-status-mark a-status-mark--is-done"
            } else {
                "a-status-mark"
            })
            aria-hidden="true"
        >
            <span class="a-status-mark__glow"></span>
            <svg class="a-status-mark__figure" viewBox="0 0 48 48">
                <circle class="a-status-mark__track" cx="24" cy="24" r="21"></circle>
                <circle class="a-status-mark__disc" cx="24" cy="24" r="21"></circle>
                <circle
                    class="a-status-mark__arc"
                    cx="24"
                    cy="24"
                    r="21"
                    pathLength="100"
                ></circle>
                <path
                    class="a-status-mark__tick"
                    d="M15 24.5l6 6L33.5 18"
                    pathLength="1"
                ></path>
            </svg>
        </span>
    })
}
