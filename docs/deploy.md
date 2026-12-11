# Deploying

The app is one binary plus an `assets` folder, built into a container image
by the `Dockerfile`. It needs Postgres 19 and the settings in `.env.example`.

## Build

```sh
docker build -t webserver:$(git rev-parse --short HEAD) .
```

Tag every image with the commit it was built from; a rollback is running an
older tag. Build only from a commit whose `check` workflow passed.

## Settings

Set these in the host's environment (the image carries no settings file):

| Setting | Value in production |
|---|---|
| `DATABASE_URL` | The Postgres connection string for a role that owns the database but is not a superuser and can't create databases or roles: run `webserver database-role <role>` once as the superuser, then `ALTER ROLE <role> NOCREATEDB` (it allows creating databases for local tests). The password travels inside the `ALTER ROLE` statement, so run it with statement logging off |
| `APP_BASE_URL` | The site's public `https://` origin, with no path |
| `APP_SECRET` | A random value of at least 32 bytes (`openssl rand -base64 48`) that signs links in emails, such as "Turn off these alerts". Keep it secret and stable: changing it breaks every link already sent |
| `HOST`, `PORT` | Already `0.0.0.0` and `3000` in the image |
| `TRUSTED_PROXY_HOPS` | The number of proxies in front of the app (usually `1`). Without it every visitor shares the proxy's IP and rate limits block everyone |
| `MAIL_TRANSPORT` and `POSTMARK_*` | `postmark` with its token and sender |
| `POSTMARK_WEBHOOK_USER`, `POSTMARK_WEBHOOK_PASSWORD` | The Basic credentials set on Postmark's bounce and spam-complaint webhook (`https://<site>/webhooks/postmark`), or neither to turn it off |
| `STRIPE_*` | Both keys, or neither to turn billing off |
| `JOB_WORKERS` | `2`, or `0` on web containers when a separate worker runs |
| `DATABASE_MAX_CONNECTIONS` | Connections each container may hold (default `10`). Keep containers × this below Postgres's `max_connections` |
| `LOG_FORMAT` | Already `json` in the image: one JSON object per line for a log collector |

The server refuses to start and lists every problem when a setting is wrong.
Unless `APP_BASE_URL` is `localhost`, that includes an `http://` address,
`MAIL_TRANSPORT=log` or `file` and `RATE_LIMITS=relaxed`, which are only
for development and tests.
Never set `TOPCOAT_DEV_URL`; it belongs to `topcoat dev`, and an https site
won't start with it.
The proxy must forward the original `Host` header and terminate TLS.
Each container closes an HTTP/1 connection idle for 65 seconds and holds
at most 4096 at once, so keep the proxy's idle timeout for connections to
the app under 65 seconds (nginx's and AWS load balancers' 60 s defaults
fit), or it may reuse one the app just closed and answer `502`.

## Release

1. **Migrate.** Run the new image once with the `migrate` command before any
   container of that version starts:
   `docker run --rm --env-file production.env webserver:<tag> ./webserver migrate`.
   Migrations only add; write each one so the previous version keeps working
   against the new schema (add a column first, stop using the old one in a
   later release).
2. **Start the new containers.** Send traffic once `GET /readyz` answers
   `200` (`/healthz` says the process is up; `/readyz` also checks Postgres).
3. **Stop the old containers** with `SIGTERM`. Each one stops taking new
   requests and jobs, finishes the ones in progress and exits, within 30
   seconds. Give the orchestrator a stop timeout of at least 35 seconds.

To run jobs apart from the web server, start the same image with
`./webserver work` and set `JOB_WORKERS=0` on the web containers.

## Rollback

1. Start containers from the previous tag and move traffic back once
   `/readyz` is `200`.
2. Stop the bad version's containers.
3. Leave the database as it is. Because migrations only add, the previous
   version runs against the newer schema. Undo a migration only with a new
   migration in a later release, never by hand.

sqlx runs each migration in a transaction, so one that fails changes
nothing: fix it and release again.

## After a release

- `GET /readyz` is `200` on every container.
- Logs show no `ERROR` lines; every line carries the request's
  `x-request-id`, which the response also returns.
- Sign in, and if billing is on, open Pricing.
