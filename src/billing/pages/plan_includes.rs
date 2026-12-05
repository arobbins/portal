use topcoat::{
    Result,
    context::Cx,
    view::{View, component, view},
};

use crate::billing::plan_features;
use crate::components::icon::{IconName, icon};
use crate::components::label::{LabelSize, label};

pub const WHATS_INCLUDED: &str = "What's included";
pub const FREE_INCLUDES: &str = "Everything you need to get started";

#[component]
pub async fn plan_includes(
    cx: &Cx,
    plan: &str,
    #[default] always_titled: bool,
) -> Result<impl View> {
    let features = plan_features(plan);

    Ok(view! {
        <div class="p-billing__includes">
            if always_titled || !features.is_empty() {
                label(size: LabelSize::Sm, (WHATS_INCLUDED))
            }
            if features.is_empty() {
                <p>(FREE_INCLUDES)</p>
            } else {
                <ul class="p-billing__check-list">
                    for feature in features.iter() {
                        <li class="p-billing__check-item">
                            icon(name: IconName::Checkmark)
                            (feature.label())
                        </li>
                    }
                </ul>
            }
        </div>
    })
}
