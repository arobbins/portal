use topcoat::{
    Result,
    context::Cx,
    runtime::{Event, Signal, signal},
    view::{Attributes, View, attributes, component, view},
};

use super::layout::form_error;
use crate::action::ProblemSpec;
use crate::components::toaster::toaster;
use crate::components::tone::Tone;
use crate::flash::{Flash, flash_toast};
use crate::web::mark_toast_open;

const DIALOG_ERROR_TOAST: &str = "error";

pub struct DialogForm {
    pub error_field: Signal<String>,
    pub error_message: Signal<String>,
    pub is_submitting: Signal<bool>,
    pub blank: Signal<String>,
    pub error_id: String,
}

impl DialogForm {
    pub fn new(cx: &Cx, modal_id: &str, failure: Option<ProblemSpec>) -> Self {
        let field = failure.and_then(|spec| spec.field).unwrap_or_default();
        let message = failure.map_or("", |spec| spec.message);
        let (field, message) = (field.to_string(), message.to_string());
        Self {
            error_field: signal(cx, move || field),
            error_message: signal(cx, move || message),
            is_submitting: signal(cx, || false),
            blank: signal(cx, String::new),
            error_id: format!("{modal_id}-error"),
        }
    }
}

impl DialogForm {
    pub fn input(&self, cx: &Cx, field: &str, draft: &Signal<String>) -> Attributes {
        dialog_input(cx, self, field, &self.blank, draft)
    }
}

pub fn page_toast(cx: &Cx, form_failed: bool, flash: Option<Flash>) -> Signal<String> {
    if form_failed {
        mark_toast_open(cx);
        signal(cx, || DIALOG_ERROR_TOAST.to_string())
    } else {
        flash_toast(cx, flash)
    }
}

fn draft_slots(cx: &Cx, clear: &[&Signal<String>]) -> [Signal<String>; 4] {
    debug_assert!(
        clear.len() <= 4,
        "a dialog opener clears at most four drafts"
    );
    std::array::from_fn(|index| match clear.get(index) {
        Some(draft) => (*draft).clone(),
        None => signal(cx, String::new),
    })
}

pub fn dialog_opener(
    cx: &Cx,
    form: &DialogForm,
    modal_id: &str,
    clear: &[&Signal<String>],
) -> Attributes {
    let DialogForm {
        error_field,
        error_message,
        ..
    } = form;
    let [first, second, third, fourth] = draft_slots(cx, clear);

    attributes! {
        command="show-modal"
        commandfor=(modal_id)
        @click=$(|_e: Event| {
            first.set("".to_owned());
            second.set("".to_owned());
            third.set("".to_owned());
            fourth.set("".to_owned());
            error_field.set("".to_owned());
            error_message.set("".to_owned());
        })
    }
}

pub struct LinkOpener<'a> {
    pub modal_id: &'a str,
    pub closes: Option<&'a str>,
    pub clear: [&'a Signal<String>; 2],
    pub remember: Option<(&'a Signal<String>, &'a str)>,
}

pub fn dialog_link_opener(cx: &Cx, form: &DialogForm, opener: LinkOpener<'_>) -> Attributes {
    let DialogForm {
        error_field,
        error_message,
        ..
    } = form;
    let [first, second] = opener.clear.map(Signal::clone);
    let (remembered, value) = match opener.remember {
        Some((draft, value)) => (draft.clone(), value.to_string()),
        None => (error_field.clone(), String::new()),
    };
    let opens = opener.modal_id.to_string();
    let closes = opener.closes.unwrap_or_default().to_string();

    attributes! {
        @click=$(|e: Event| {
            e.prevent_default();
            remembered.set(value.clone());
            first.set("".to_owned());
            second.set("".to_owned());
            error_field.set("".to_owned());
            error_message.set("".to_owned());
            raw!(
                "const closes = String(${closes}); if (closes) document.getElementById(closes).close(); document.getElementById(String(${opens})).showModal()",
                (),
            );
        })
    }
}

pub fn dialog_input(
    cx: &Cx,
    form: &DialogForm,
    field: &str,
    value: &Signal<String>,
    draft: &Signal<String>,
) -> Attributes {
    let error_field = &form.error_field;
    let field = field.to_string();

    attributes! {
        :value=$(value.get())
        :aria-invalid=$(if error_field.get() == field { "true" } else { "false" })
        aria-describedby=(form.error_id.as_str())
        @input=$(|e: Event| draft.set(e.target.value))
    }
}

#[component]
pub async fn dialog_form_error(cx: &Cx, form: &DialogForm) -> Result<impl View> {
    let error_message = &form.error_message;

    Ok(view! {
        form_error(
            id: Some(&form.error_id),
            hidden: $(error_message.get().is_empty()),
            $(error_message.get())
        )
    })
}

#[component]
pub async fn dialog_error_toast(
    cx: &Cx,
    failure: Option<ProblemSpec>,
    toast: &Signal<String>,
) -> Result<impl View> {
    let message = failure.map_or("", |spec| spec.message);

    Ok(view! {
        toaster(toast: toast, name: DIALOG_ERROR_TOAST, tone: Tone::Error, (message))
    })
}
