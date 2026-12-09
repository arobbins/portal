# Feedback triage

What we decided to do about each `api_feedback` row (`send_feedback`, from API
callers and the exploratory tester) and each API problem signal (errors the
API and MCP returned, counted per endpoint, code and field on
`/admin/problems`), one line each, written by the `triage-feedback` skill.
Rows are deleted after 90 days; the decision stays here; whether the work is
done shows in git and the spec. `python3 scripts/feedback_triage.py` lists
the rows not decided yet and every open signal, and refuses a malformed line.

Format: `- <fbk id> · <date decided> · <outcome> · <what was wrong, in our words>`

Signals: `- sig <endpoint> <code> <field> · <date decided> · <outcome> · <summary>`,
with `-` for an empty field. A signal needs a decision while none is dated on
or after its first seen, so one that comes back after Mark fixed comes up
again and gets a new line (earlier lines stay).

Outcomes:

- `spec <capability>`: a spec change or new spec in `specs/` covers it.
- `fix`: fix it without a spec (copy, docs, display); the summary says how.
- `duplicate <fbk id>`: the same problem as an earlier row.
- `deferred`: real, but not now; the summary says why.
- `declined`: not a problem, or one we won't change; the summary says why.
- `not-reproduced`: two tries from a fresh start didn't show it.

Summaries never quote the message or hold an email, a name or a token.

## Decisions

- fbk_WazUPenJzoJAX2bogUzQ · 2026-12-02 · spec change-email · Change email failed with a raw 400 when JavaScript was off.
- fbk_ae3F0EtHufTGLCxI7WLR · 2026-12-07 · fix · The Set up two-factor dialog ran past a 1280×720 window, hiding its buttons; tall dialogs will scroll inside the window.
- fbk_6H50KwDOjZHDjfYZ9bvo · 2026-12-07 · spec export-my-data · With JavaScript off, Delete account's export link left the dialog open (R11); simple fix with a Changes line.
- fbk_2knsNkpvs16wvVPi6nN5 · 2026-12-07 · fix · With JavaScript off, passkey sign-in showed and did nothing; hide it and say passkeys need JavaScript.
- fbk_lstQrzuwWlV4AbaOYTWT · 2026-12-07 · fix · With JavaScript off, Show password, Copy and the device time zone button did nothing; hide JavaScript-only controls.
- fbk_AhZSvWkXZ8hSKKJoSAiG · 2026-12-07 · deferred · No security or page category and no severity; revisit when outside agents send feedback. Read-back stays out (write-only).
- fbk_pdsa2xs5LnUHzZFkQ1i5 · 2026-12-09 · spec use-from-any-ai-assistant · MCP agents couldn't see the request id to cite in feedback; tool and server errors now carry it.
- fbk_173N3E6pwtOdYkt9w11d · 2026-12-09 · spec choose-a-plan · The plans list pointed to Start a checkout by its API id only and didn't say it needs billing:write; it now names the tool and the scope.
- sig update-profile name_missing name · 2026-12-09 · declined · Deliberate errors from two sessions checking MCP error logging; the error was clear.
- sig update-profile name_too_long name · 2026-12-09 · declined · Deliberate errors from two sessions checking MCP error logging; the error was clear.
