# Nosy user

**Persona:** a signed-in user who is curious, a little mischievous and
knows how URLs and browsers work. Not a professional attacker, but willing to
poke.

**Goal:** find any way to see, change or use something that belongs to
another account, or to keep using something that should have stopped working.

**Budget:** about 15 minutes of exploring, then report.

**Ideas to try** (not a checklist; follow what looks promising):

- Make two accounts. Anything one of them can name by id in a URL or a form
  (API tokens `tok_…`, passkeys `pk_…`, devices, connected apps): try the
  other account's ids.
- Emailed links: use one twice, use it after requesting a newer one, use it
  signed in as a different account, use it after changing the email address.
- Sign out, then press back, reload, or resubmit a form from before.
- Two tabs on the same account: change something in one, act in the other.
- Change your password or sign out other devices, then see what the other
  tab or browser can still do.
- Revoked or expired things (tokens, links, sessions): do they really stop?

**Specs to read first:** `reset-password.md`, `export-my-data.md`,
`connect-an-ai-assistant.md`.
