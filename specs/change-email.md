---
status: approved
capability: Change email
---

# Change email

## Goal

A signed-in user moves their account to a different email address. The new
address must prove it's theirs by opening a link, and nothing changes until
it does, so a typo or someone at an unlocked computer can't take the account
away.

## Behaviour

- R1. The Profile page's Email card shows the current address and a "Change
  email" button that opens a dialog headed "Change email" with "Current email"
  (read-only), "New email" and the current password, and a "Send confirmation
  link" button.
- R2. With a passkey, the dialog asks for the passkey by default and the
  password can be used instead. Without a passkey, it asks for the password and
  suggests adding a passkey.
- R3. A new address that isn't a valid email is refused on the "New email"
  field; the user's own current address is refused with "That's already your
  email address."; a wrong current password is refused on the password field
  with "Your current password is incorrect."
  Nothing is sent in any of these cases.
- R4. An accepted request shows "Check your new inbox for a link to confirm
  the change. Your email stays the same until you do." and records an "email
  change requested" activity entry. The answer and timing are the same whether
  or not the new address already has an account.
- R5. If the new address has no account, it gets "Confirm your new email" with
  a link that works once and expires after 24 hours. If it already has an
  account, it gets "This email already has an account" instead, and nothing can
  be changed.
- R6. Asking again sends a new link and the earlier one stops working. A
  request made before the user's password was changed or they signed out
  everywhere sends nothing, and a link already sent stops working when they
  change their password, sign out other devices or an admin signs them out.
- R7. Opening the link shows "Confirm your new email" with "From now on you'll
  sign in with <new address>." and a "Confirm email" button; opening it changes
  nothing. An invalid, used or expired link shows "This confirmation link is
  invalid or has already been used. Links work once and expire after 24
  hours." and how to get a new one.
- R8. Confirming switches the account to the new address, shows "Your email
  has been changed." on Profile, records an "email changed" activity entry,
  emails the old address "Your email was changed", cancels any unused password
  reset link, and updates the billing customer's email.
- R9. Confirming signs out every other device. The browser that confirms stays
  signed in if it's signed in to the same account.
- R10. If the new address was taken by another account between the request
  and the confirmation, confirming shows "This email address now belongs to
  another account, so your email wasn't changed." and nothing changes.
- R11. Everything in R1, R3 and R4 also works with JavaScript off. An accepted
  request lands on Profile (`/account`) with the R4 message. A refused one
  reloads Profile (`/account`)
  with the Change email dialog open, the error on its field and the typed new
  address kept (the password is never kept). Never a raw error page.
- R12. When the browser opening the link is signed in to a different account,
  the confirmation page also says "You're signed in as <that account's
  address>. This link changes the email of a different account; you'll stay
  signed in." It never shows the other account's current address. Confirming
  still works (R8, R9 apply to the link's account), the browser stays signed
  in as before, and Profile (`/account`) shows "The other account's email has been
  changed." instead of "Your email has been changed."

## Placement

Account › Profile, Email card and its dialog; the confirmation page at
`/confirm-email/<link>`. Browser only: there's no API or MCP equivalent.

## Security and abuse

- Re-authentication (password or passkey) for every request.
- The request never reveals whether the new address has an account (R4, R5).
- Limits: email requests 5 per 10 minutes per IP (refused with "Too many
  attempts"); at most 3 emails per hour to one address (over that, nothing is
  sent and the answer is the same).
- The link is stored hashed and single use; opening it doesn't use it.
- Otherwise nothing beyond the CLAUDE.md invariants.

## Not in this version

- Changing the email over the API or MCP.
- Undoing a change from the old address (the notice says to contact support).

## Open questions

None.

## Scenarios

R1–R10 are covered by `e2e/tests/change-email.spec.ts`, `verify-email.spec.ts`
and the Email change state machine (the captured behaviour).

- S1. Given a signed-in user with JavaScript off, when they open Change email,
  enter a new address and their password and press "Send confirmation link",
  then Profile shows "Check your new inbox for a link to confirm the change.
  Your email stays the same until you do." and the new address gets "Confirm
  your new email". (covers R11, R4)
- S2. Given a signed-in user with JavaScript off, when they submit Change email
  with a wrong password, then Profile shows the Change email dialog open with
  the error on the password field and the new address they typed still in
  "New email", and no email is sent. (covers R11, R3)
- S3. Given account A has asked to change its email and a browser is signed in
  as account B, when that browser opens A's link, then the page says "You're
  signed in as <B's address>. This link changes the email of a different
  account; you'll stay signed in." and doesn't show A's current address; when
  it presses "Confirm email", then Profile shows "The other account's email
  has been changed.", the browser is still signed in as B with B's address
  unchanged, and A can sign in only with the new address. (covers R12, R8)
- S4. Given account A has asked to change its email and is signed in, when it
  opens its own link, then the page has no "signed in as" note, and after
  "Confirm email" Profile shows "Your email has been changed." (covers R12, R8)

## Changes

- 2026-12-02: captured from the code and tests as they are today.
- 2026-12-02: capture approved.
- 2026-12-02: works without JavaScript (R11, found by the exploratory tester,
  fbk_WazUPenJzoJAX2bogUzQ); confirming another account's link says so (R12).
- 2026-12-02: change approved (R11, R12, S1–S4).
- 2026-12-09: signing out other devices or an admin's sign-out now cancels a
  link already sent, not only a password change (R6).
- 2026-12-11: (queue #11, a brief the user decided) the link is created when the email
  is sent, not when the request is queued, so no queued job holds a working link (R5, R6).
