# bizkit

bizkit v2 is a small self-hosted hub. One Rust binary serves the web app, a REST API, an MCP endpoint for agents, and three feature modules:

- **Forms**: a public endpoint your pages post to, with typed fields, a honeypot or ALTCHA proof-of-work check, an inbox and spam folder, and CSV export.
- **Feeds**: an ingest URL that takes webhooks, checks their signature (GitHub, Stripe, Slack, Standard Webhooks, Discord and more, or a script of your own) and keeps each delivery as an event that tokens read with a long-poll. A feed can also mirror a form's submissions.
- **Scripts**: small JavaScript functions (QuickJS) that run on a form's or feed's hooks, for example to post to a Discord webhook. Each script belongs to one form or feed.

People sign in with Google, limited to the Google Workspace domains in the config, or with a one-time key that bizkit emails to them, limited by email policies. Configure either method, or both. Data lives in one SQLite database. The design is in `docs/design/2026-12-08-bizkit-v2.md`.

## Run locally

You need [mise](https://mise.jdx.dev) and [rustup](https://rustup.rs). mise installs bun and the other tools.

```sh
mise install
mise run dev
```

Then open http://localhost:8080 and choose "Sign in with Google". The fake issuer asks for an email. Use `admin-dev@bizkit.test` to sign in as the admin of the seeded workspace, or `member-dev@bizkit.test` for a plain member.

To try email sign-in, type one of those addresses in the email form instead. The dev server sends no real mail: open http://localhost:8080/__test/mail/admin-dev@bizkit.test to read the link and the code.

The first run builds the web app and the binary, so it takes a while. Set `PORT` to listen on another port, for example `PORT=9000 mise run dev`.

The seed is the `demo` persona: the workspace `team-dev` has a `Contact` form and a `Webhooks` feed. Each has scripts that post to the local test sink (`/__test/sink/seed-dev-form` and `/__test/sink/seed-dev-feed`), and the form also has a `forms.pre_validate` script that rejects the words "casino" and "crypto". The seed prints the form's submit URL and the feed's ingest URL under `modules` in `dev/data/seed.json`. The sample data does not exist in a data dir that an earlier version seeded: delete `dev/data` to seed again.

### Try the forms and feeds slices

Forms: create a form, then on its Scripts tab choose "Notify on Discord". The script reads the project secret `DISCORD_WEBHOOK_URL`. Set it on the Secrets page to a real Discord webhook URL, or to `http://localhost:8080/__test/sink/discord` to keep it local: the dev server lets scripts reach itself, and `curl http://localhost:8080/__test/sink/discord` lists what the script sent. Paste the snippet from the form's Embed tab into any HTML page and submit it. The submission shows on the form page, and the run shows on the script page.

Feeds: add a project secret such as `GITHUB_WEBHOOK_SECRET`, then create a feed with the GitHub verifier and that secret. Point a GitHub webhook (content type `application/json`) at the ingest URL on the feed's Setup tab, or sign a test delivery yourself:

```sh
body='{"zen":"hello"}'
sig="sha256=$(printf '%s' "$body" | openssl dgst -sha256 -hmac "<secret value>" | awk '{print $NF}')"
curl -i "<ingest URL>" -H 'content-type: application/json' -H "x-hub-signature-256: $sig" \
  -H "x-github-delivery: $(uuidgen)" -H 'x-github-event: ping' -d "$body"
```

The Setup tab edits preset verifiers only. A feed with a custom verifier config (a full `config` rather than a preset) is managed through the API or Terraform only, so its "Change verifier" button stays disabled.

Create a read token in the workspace settings, then poll the feed: `curl -H "Authorization: Bearer <token>" "http://localhost:8080/api/v1/feeds/<feed id>/events?after=0"`. The Consume tab shows the same command.

The data lives in `dev/data`, and the secrets key in `dev/secrets.key`. Both are ignored by git. To start over, stop the server and delete `dev/data`.

This setup uses a fake Google issuer and a fake mailbox that anyone who can reach the port can sign in through. It is for local work only, never for production. For a real deployment, start from `config.example.yaml`.

## Deploying

The release image is `ghcr.io/hay-kot/bizkit`, a single static binary on `scratch` for linux/amd64 and linux/arm64. It runs as uid 65532, listens on 8080 and keeps its data in `/data`. Releases are tagged `vX.Y.Z` and `latest`. Until the first release, only pre-release tags such as `2.0.0-alpha.1` exist: use one of those in place of `latest` below.

### Sign-in

bizkit has no passwords. It offers Google sign-in, email sign-in, or both, depending on which sections of `auth` the config has. With neither, nobody can sign in. One email address is one account: a person who signs in with Google and later by email (or the reverse) gets the same account.

#### Email sign-in

A person types their email and bizkit mails them a link and an 8-character code. Either one signs them in once, within 15 minutes. The link only works in the browser that asked for it; the code works on any device.

`auth.email.policies` decide who may create an account. Each policy has `matches`, a list of case-insensitive globs such as `*@example.com`, and `sign_up` (default `true`). The first policy that matches decides. A match with `sign_up: true` lets a new address create an account. With `sign_up: false`, or with no match, only people who already have an account can sign in. The sign-in form answers the same way for every address, so it does not tell anyone which addresses have accounts.

bizkit sends the mail over SMTP. Set `auth.email.transport.smtp.url` to `smtps://user@host:465`, or to `smtp://user@host:587?tls=required` for STARTTLS. Percent-encode an `@` in the user name (`signin%40example.com`). Plain `smtp://` without TLS only works for a relay on loopback. Pass the password in the `SMTP_PASSWORD` environment variable.

#### Google sign-in

Only accounts from the Google Workspace domains in `auth.google.allowed_domains` get in. The server checks the `hd` claim of the ID token, so a personal `@gmail.com` account is refused.

1. In the Google Cloud console, open "APIs & Services", then "Credentials", and create an OAuth client ID of type "Web application".
2. Add the authorized redirect URI `<public_url>/auth/google/callback`, for example `https://bizkit.example.com/auth/google/callback`.
3. Put the client ID in the config as `auth.google.client_id`, and pass the client secret in the `GOOGLE_CLIENT_SECRET` environment variable.

### Run it

Put a config file next to your compose file, based on `config.example.yaml`, and generate the secrets key once. Keep the key: it seals the secrets stored in the database, so a new key cannot read the old ones.

```sh
openssl rand -base64 32 > secrets.key
chmod 644 bizkit.yaml   # the container user (uid 65532) reads it
chmod 600 secrets.key
```

A compose file with Caddy as the reverse proxy on a VPS:

```yaml
services:
  bizkit:
    image: ghcr.io/hay-kot/bizkit:latest
    restart: unless-stopped
    environment:
      CONFIG_FILE: /etc/bizkit/bizkit.yaml
      GOOGLE_CLIENT_SECRET: "<the OAuth client secret from Google>"   # with auth.google
      SMTP_PASSWORD: "<the SMTP password>"                             # with auth.email
    # BIZKIT_SECRETS_KEY holds the key itself, so read it from the file.
    env_file: [secrets.env]
    volumes:
      - bizkit-data:/data
      - ./bizkit.yaml:/etc/bizkit/bizkit.yaml:ro
    expose: ["8080"]

  caddy:
    image: caddy:2
    restart: unless-stopped
    ports: ["80:80", "443:443"]
    command: caddy reverse-proxy --from bizkit.example.com --to bizkit:8080
    volumes:
      - caddy-data:/data

volumes:
  bizkit-data:
  caddy-data:
```

Write `secrets.env` as one line, `BIZKIT_SECRETS_KEY=<the base64 key>`. In `bizkit.yaml`, set `public_url` to the HTTPS address, `data_dir: /data`, `listen: 0.0.0.0:8080`, and `trusted_proxies` to the Docker network that Caddy uses, so the server trusts its `X-Forwarded-For`. Find the range with `docker network inspect <project>_default`.

Without compose, the same thing is one command:

```sh
docker run -d --name bizkit --restart unless-stopped -p 127.0.0.1:8080:8080 \
  -v bizkit-data:/data \
  -v "$PWD/bizkit.yaml:/etc/bizkit/bizkit.yaml:ro" -e CONFIG_FILE=/etc/bizkit/bizkit.yaml \
  -e BIZKIT_SECRETS_KEY="$(cat secrets.key)" -e GOOGLE_CLIENT_SECRET=... \
  ghcr.io/hay-kot/bizkit:latest
```

Check it with `curl http://127.0.0.1:8080/healthz`. The reply names the running version, commit and build date, and so does `docker run --rm ghcr.io/hay-kot/bizkit:latest --version` for the version. To update, pull the new tag and recreate the container. The volume keeps the database.

### First sign-in

Open the public URL and sign in with a Google account from an allowed domain, or with an email address that a `sign_up` policy matches. A new account has no workspace: create one from the home page, and you become its admin. Under the workspace's Settings, "Invites" makes a link to copy and send to a colleague (bizkit only mails sign-in keys), "Members" sets roles, "API tokens" makes tokens for scripts and agents, and "Features" turns forms and feeds on or off. Projects hold the forms, feeds and secrets.

### Configuration

The config file is YAML and rejects unknown keys. `config.example.yaml` has every key with comments. The server reads the file named by `--config` or `CONFIG_FILE` (the image sets `/data/bizkit.yaml`), and a missing file gives the defaults.

| Key | Default | Meaning |
| --- | --- | --- |
| `listen` | `127.0.0.1:8080` | The address to listen on. Use `0.0.0.0:8080` in a container. `--listen` or `BIZKIT_LISTEN` overrides it. |
| `public_url` | none | The URL people reach the server at. It builds links, the Google redirect URI and invite links, and the CSRF origin check compares against it. Must be https unless the host is loopback. Invites need it. |
| `data_dir` | `./data` | Where the database lives. `--data-dir` or `BIZKIT_DATA_DIR` overrides it. |
| `trusted_proxies` | `[]` | CIDR ranges or addresses whose `X-Forwarded-For` the server trusts: your reverse proxy. Rate limits and logs use the client address it gives. |
| `secrets_key_env` | `BIZKIT_SECRETS_KEY` | The environment variable that holds the secrets key: 32 random bytes in base64. The server does not start without it. |
| `auth.google.client_id` | none | The OAuth client ID. Without the `auth.google` section, Google sign-in is off. |
| `auth.google.client_secret_env` | `GOOGLE_CLIENT_SECRET` | The environment variable that holds the OAuth client secret. |
| `auth.google.allowed_domains` | none | The Google Workspace domains that may sign in. Must not be empty. |
| `auth.email.from` | none | The sender of sign-in mail, such as `bizkit <signin@example.com>`. Without the `auth.email` section, email sign-in is off. Needs `public_url`. |
| `auth.email.transport.smtp.url` | none | The SMTP server: `smtps://` or `smtp://...?tls=required`. Plain `smtp://` only on loopback. |
| `auth.email.transport.smtp.password_env` | `SMTP_PASSWORD` | The environment variable that holds the SMTP password. Not needed when the URL has no user name. |
| `auth.email.key_ttl_minutes` | `15` | How long an emailed key works, 10 to 15 minutes. |
| `auth.email.policies` | `[]` | Who may create an account by email: a list of `{name, matches, sign_up}`. First match wins. With none, only existing users can sign in by email. |
| `modules.<name>` | none | A module's own settings. No module needs any today. |

Other environment variables: `LOG_LEVEL` (`trace` to `error`, default `info`) and `NO_COLOR`.

Back up the volume (the SQLite database) and the secrets key together. A database without its key still has its forms, feeds and events, but its stored secrets can no longer be opened.

## Using the API

Everything the web app does is also an API operation. Each one is a REST route under `/api/v1`, an entry in `openapi.json` (in the repo, or `bizkit openapi` prints it) and a tool on the MCP endpoint at `/mcp`.

- **Tokens**: make one under the workspace's Settings, "API tokens". A token starts with `bk_`, is stored hashed, belongs to one workspace and has the read or write scope. Send it as `Authorization: Bearer <token>`.
- **Reading a feed**: `GET /api/v1/feeds/<feed id>/events?after=<cursor>&wait=25` holds the request until new events arrive or 25 seconds pass, and answers with the events and a `next_cursor` for the next call. The feed's Consume tab has a ready loop and an MCP config.
- **Agents**: point an MCP client at `<public_url>/mcp` with the same bearer token.
- **Terraform and OpenTofu**: the provider in `terraform-provider-bizkit/` manages projects, secrets, forms, feeds and scripts. Its docs are in `terraform-provider-bizkit/docs/` and its examples in `terraform-provider-bizkit/examples/`. It is not in the Terraform or OpenTofu registry, so install it as below.

### Installing the Terraform provider

From a release: download the zip for your platform from the GitHub release, check it against `terraform-provider-bizkit_<version>_SHA256SUMS` (and the sums against the `.sig`), then unzip it into the local plugin mirror under the registry host your tool uses:

```sh
v=2.0.0 platform=darwin_arm64
host=registry.opentofu.org   # registry.terraform.io for Terraform
dir=~/.terraform.d/plugins/$host/hay-kot/bizkit/$v/$platform
mkdir -p "$dir" && unzip "terraform-provider-bizkit_${v}_${platform}.zip" -d "$dir"
```

Then require `source = "hay-kot/bizkit"` with that `version`, and `tofu init` (or `terraform init`) finds it in the mirror.

From source: run `go install` in `terraform-provider-bizkit/` and point a `dev_overrides` block in `~/.tofurc` (or `~/.terraformrc`) at your Go bin directory. Skip `init` for this provider and run `plan` and `apply` directly.

```hcl
provider_installation {
  dev_overrides {
    "hay-kot/bizkit" = "/Users/you/go/bin"
  }
  direct {}
}
```

## Development

`AGENTS.md` has the conventions. The main `mise` tasks:

| Task | What it does |
| --- | --- |
| `mise run dev` | Runs the app with a fake Google issuer and sample data (see "Run locally"). |
| `mise run check` | Every local check: formatting, clippy, Rust tests, docs, cargo-deny, unused dependencies, typos, file size, sqlx data, generated files, the web app and the provider. |
| `mise run test:e2e` | The Playwright suite against a fresh server. |
| `mise run test:tofu` | The provider's acceptance tests and an OpenTofu apply against a fresh server. |
| `mise run gen` | Regenerates `openapi.json` and `web/src/api/schema.d.ts` after an operation changes. |
| `mise run db:prepare` | Refreshes the sqlx query data in `.sqlx/` after a query changes. |
| `mise run image` | Builds the Docker image from source as `bizkit:dev`. |

## Releasing

Releases come from `main`. Run the "Build and Publish" workflow from the Actions tab and pick `patch`, `minor` or `major`, or type an exact `version` such as `2.0.0`. It runs the same tests as a pull request (`mise run check` and `mise run test:e2e`), pushes the tag, then runs goreleaser twice on the tagged commit:

- `.goreleaser.yml`: static linux musl binaries for amd64 and arm64 (built with cargo-zigbuild), tarballs with `checksums.txt`, a GitHub release, and the multi-arch image pushed to `ghcr.io/hay-kot/bizkit` as `vX.Y.Z` and `latest`. A tag with a pre-release suffix does not move `latest`. The image reuses the goreleaser binaries: `deploy/Dockerfile` has a `prebuilt` mode for that, and `mise run image` builds from source.
- `.goreleaser.provider.yml`: the Terraform and OpenTofu provider, as one zip per platform, `terraform-provider-bizkit_<version>_SHA256SUMS`, its detached GPG signature (`.sig`, only when the repo has a signing key, see below) and `terraform-registry-manifest.json`. They attach to the same GitHub release. The provider is not published to the Terraform or OpenTofu registry: users install it from these files (see "Installing the Terraform provider").

`scripts/next-tag.sh` picks the tag. An exact `version` wins over the bump. Otherwise it bumps the latest `v*` tag. It refuses to bump when there is no tag yet or when the latest tag is a pre-release: give the version then. The first v2 release is `version: 2.0.0`. The tag, `bizkit --version`, `/healthz` and the image labels all carry the version goreleaser derives from it.

To try the whole thing without publishing, run `mise run release-check` and `mise run snapshot`. They write `dist/` and `dist-provider/`, which git ignores. The provider snapshot signs the sums only when `GPG_FINGERPRINT` (and `GPG_PASSPHRASE`) name a key; without them it skips the signature. The snapshot image is tagged `ghcr.io/hay-kot/bizkit:v<next>-next-<arch>` in the local Docker daemon only.

To push a pre-release image by hand, log in to ghcr.io and run `scripts/publish-prerelease.sh 2.0.0-alpha.1`. It builds both architectures with buildx from `deploy/Dockerfile`, pushes only that tag (it refuses a version without a `-` suffix and never pushes `latest`) and prints the digest. `--dry-run` builds for this machine and loads the image locally instead.

### One-time setup

- `GITHUB_TOKEN` covers the release and the ghcr.io push. The `hay-kot/bizkit` package on ghcr.io must allow this repo's workflows to write (package settings, "Manage Actions access"), and must be public for anonymous pulls.
- Optional: GitHub Actions secrets `GPG_PRIVATE_KEY` (an armored private key: `gpg --armor --export-secret-keys <id>`) and `GPG_PASSPHRASE`. With them the workflow signs the provider's SHA256SUMS. Without them it releases the provider unsigned and notes that in the run. Only a registry needs the signature.
