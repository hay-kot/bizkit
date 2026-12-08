# e2e

Playwright tests against a real `bizkit serve`. Run them with `mise run test:e2e` from the repo root; pass Playwright flags after `--`, for example `mise run test:e2e -- --project smoke`.

- `scripts/test-e2e.sh` owns the server: it builds the web app and the binary (with `test-hooks`), writes a config, starts `bizkit serve` on a free port and exports `BASE_URL` and `E2E_SEED_CMD`. The Playwright config has no `webServer`. The config points Google sign-in at the fake issuer the `test-hooks` build serves at `/__test/oidc`, allows only `bizkit.test`, and trusts `X-Forwarded-For` from loopback.
- Seed data per test with `test.use({ persona: 'team' })`. The fixture seeds a fresh namespace for each test and retry and signs the page in through the real sign-in flow as `admin` (change it with `test.use({ as: 'member' })`, or `'none'` to stay signed out). `world` holds the seed manifest: workspace, project, admin and member emails, token secrets and the invite URL.
- `signInAs(email)` opens another signed-in browser context, and `visitor()` a signed-out one. Both claim an address of their own through `X-Forwarded-For`, so the per-client sign-in and invite rate limits count each test apart. Use them instead of `browser.newContext`.
- Emails you make up go through the `namespace` fixture (`someone-${namespace}@bizkit.test`), so parallel tests never collide. Only `@bizkit.test` addresses pass the domain check. `@gmail.com` has no `hd` claim and `@other.example` has the wrong one: both are refused.
- Smoke tests call `expectCleanPage`: no horizontal overflow at 1440 and 390 px, no uncaught errors, no axe WCAG A/AA violations.
- Projects: `smoke` (every page renders clean, per role where it differs) and `workflows` (multi-step journeys and the admin actions). A module adds its pages to `smoke` and its journeys to `workflows`, or a `features` project when one module needs its own.
- No `waitForTimeout`. Wait on a locator or a URL.
