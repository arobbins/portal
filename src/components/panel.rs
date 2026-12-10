use topcoat::{
    Result,
    context::Cx,
    view::{Child, View, ViewExt, component, view},
};

use super::icon::{IconName, IconSize, icon};
use super::logo::logo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelMark<'a> {
    Connection(&'a str),
    Site,
    Icon(IconName),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PanelTextVariant {
    #[default]
    Body,
    Fine,
}

impl PanelTextVariant {
    fn class(self) -> &'static str {
        match self {
            Self::Body => "a-panel__text",
            Self::Fine => "a-panel__text a-panel__text--fine",
        }
    }
}

#[component]
pub async fn panel(cx: &Cx, #[default] child: Child<'_>) -> Result<impl View> {
    Ok(view! { <div class="a-panel">(child)</div> })
}

#[component]
pub async fn panel_header(
    cx: &Cx,
    heading: &str,
    #[default] mark: Option<PanelMark<'_>>,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! {
        <header class="a-panel__header">
            if let Some(mark) = mark {
                panel_marks(mark: mark)
            }
            <h1 class="a-panel__heading">(heading)</h1>
            (child)
        </header>
    })
}

#[component]
pub async fn panel_text(
    cx: &Cx,
    #[default] variant: PanelTextVariant,
    #[default] child: Child<'_>,
) -> Result<impl View> {
    Ok(view! { <p class=(variant.class())>(child)</p> })
}

#[component]
pub async fn panel_footer(cx: &Cx, #[default] child: Child<'_>) -> Result<impl View> {
    Ok(view! { <footer class="a-panel__footer">(child)</footer> })
}

fn initial_of(name: &str) -> Option<String> {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
}

#[component]
pub async fn panel_marks(cx: &Cx, mark: PanelMark<'_>) -> Result<impl View> {
    let app = match mark {
        PanelMark::Connection(name) => Some(initial_of(name)),
        PanelMark::Site | PanelMark::Icon(_) => None,
    };
    let only_icon = match mark {
        PanelMark::Icon(name) => Some(name),
        PanelMark::Connection(_) | PanelMark::Site => None,
    };

    Ok(view! {
        <div class="a-panel__marks" aria-hidden="true">
            if let Some(initial) = &app {
                <span class="a-panel__mark">
                    if let Some(initial) = initial {
                        (initial.as_str())
                    } else {
                        icon(name: IconName::Code, size: IconSize::Lg)
                    }
                </span>
                <span class="a-panel__connector"></span>
            }
            if let Some(name) = only_icon {
                <span class="a-panel__mark">icon(name: name, size: IconSize::Lg)</span>
            } else {
                <span class="a-panel__mark">logo()</span>
            }
        </div>
    }
    .boxed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_mark_is_the_first_letter_or_digit_of_its_name() {
        assert_eq!(initial_of("codex").as_deref(), Some("C"));
        assert_eq!(initial_of("  2fa helper").as_deref(), Some("2"));
        assert_eq!(initial_of("ärger").as_deref(), Some("Ä"));
        assert_eq!(initial_of("🙂 —"), None);
    }
}
