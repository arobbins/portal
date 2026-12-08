---
paths:
  - "e2e/playwright.config.ts"
  - "e2e/support/environment.ts"
  - "e2e/support/serve.ts"
  - "scripts/scratch-databases.sh"
---

# The e2e server and its databases

Playwright runs its own server on **:3100**: it builds into `target/e2e` (so
a running `topcoat dev` can never rebuild or re-bundle under a test run),
runs `webserver seed` against `<dev DATABASE_URL>_test`, and uses the file
mailer (`e2e/.mail`, cleared each run), so it never touches the dev server
or dev data. A git worktree gets its own port, `…_<worktree>_test` database
and 25% of the cores (main 75%; `support/environment.ts`), so parallel
agents never collide or overload the machine; override with `E2E_PORT` /
`TEST_DATABASE_URL` / `E2E_WORKERS`. A scratch database is always `<dev
db>_<slug>_test` or `_build` (slug: lowercase letters, digits, `_`), so
`scripts/scratch-databases.sh drop` can remove it; two e2e servers never
share one test database (emailed links name whichever server sent them).
