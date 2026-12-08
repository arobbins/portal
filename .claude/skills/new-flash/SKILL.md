---
name: new-flash
description: Add a success message shown after a redirect (a session flash rendered as a toast) in this app. Use whenever a POST route or procedure should show "Saved", "Sent", etc. on the page it redirects to.
---

# New flash message

Success messages after a redirect are session flashes (`src/flash.rs`), rendered as toasts.
Never put message flags in the URL.

## 1. Add the variant — `src/flash.rs`

Add a variant to `enum Flash` with its sentence on it:

```rust
#[strum(message = "Invoice sent.")]
InvoiceSent,
```

- `name()` is the variant in kebab case (`"invoice-sent"`), from
  `strum::IntoStaticStr`; never write it by hand.
- `message()` is the user-facing sentence from `#[strum(message = …)]`;
  the test in `flash.rs` fails if a variant has none.

## 2. Set it before redirecting (POST route)

```rust
set_flash(&session(cx)?, Flash::InvoiceSent).await?;
Ok(see_other(TARGET_URL))
```

## 3. Accept and show it on the target page

The target page lists what it accepts in a page `const` and takes it once:

```rust
const FLASHES: &[Flash] = &[Flash::InvoiceSent];

let flash = take_flash(cx, FLASHES).await?;
let toast = flash_toast(cx, flash);
```

and renders `flash_toasts(toast: &toast, flashes: FLASHES)` in the view
(see `src/auth/pages/register.rs`; a page with a modal form uses
`page_toast(cx, failed.is_some(), flash)` instead, as `profile_tab.rs` does). If the page already has a `FLASHES` list, add the
variant to it; there's only one `toast` signal per page.

## 4. JS path (procedure inside a modal)

When a `#[procedure]` succeeds without a redirect, show the same toast: pass
`success_toast: Flash::InvoiceSent.name()` in the dialog's `ModalSubmit` (`modal_form`
shows it and closes the dialog; see `profile/pages/email_card.rs`).
Errors from the procedure render inside the dialog, not as a toast.

## 5. Finish

- Add or extend an e2e test that asserts the toast text is visible after the action, and that
  it does not reappear on refresh.
- Run `./check.sh`.
