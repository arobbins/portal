---
paths:
  - "src/components/form/dialog.rs"
  - "src/components/form/submit.rs"
  - "src/*/pages/**"
  - "src/pages/**"
---

# Modal forms

Forms in general: `forms.md`.

- Modal forms share one scaffold, one `DialogForm` per dialog (never
  shared between dialogs): `DialogForm::new(cx, MODAL_ID, failure)` takes
  the dialog's id (its error id is `{MODAL_ID}-error`) and its own no-JS
  failure (`Option<ProblemSpec>`) and holds the error field, error message
  and busy signals.
- Inputs spread `dialog_input(cx, &form, FIELD, &value, &draft)`
  (`form.input(cx, FIELD, &draft)` when it opens empty); the opening button
  takes `attrs: dialog_opener(cx, &form, MODAL_ID, &[drafts…])` (up to four
  drafts, and it always clears both error signals; a dialog-opening link
  uses `dialog_link_opener`, which makes no signals, so it works in a `for`
  loop).
- The page shows whichever dialog failed in one error toast,
  `dialog_error_toast(failure: page_failure, toast: &toast)`, with the toast
  signal from `page_toast(cx, page_failure.is_some(), flash)`.
- The dialog itself is `modal_form(…, submit: ModalSubmit { … }, args:
  $((…)))` (`form/submit.rs`), which owns the procedure call, busy state,
  catch, error, success toast and `on_success: ModalSuccess` (`Close` by
  default, `Navigate(path)`, `NavigateToResult`, `DownloadFile`, `KeepOpen`
  with `saved`; `clear: Some((blank, password))` empties them on success).
- A form inside a larger dialog (Create API token) uses
  `dialog_submit_form` with `SubmitSettings`. Never write a dialog's
  `@submit` by hand.
