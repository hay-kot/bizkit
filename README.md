# bizkit

bizkit v2 is a single Rust binary that serves the API, the web app and its feature modules: forms, feeds and scripts.

## Run locally

You need [mise](https://mise.jdx.dev) and [rustup](https://rustup.rs). mise installs bun and the other tools.

```sh
mise install
mise run dev
```

Then open http://localhost:8080 and choose "Sign in with Google". The fake issuer asks for an email. Use `admin-dev@bizkit.test` to sign in as the admin of the seeded workspace, or `member-dev@bizkit.test` for a plain member.

The first run builds the web app and the binary, so it takes a while. Set `PORT` to listen on another port, for example `PORT=9000 mise run dev`.

### Try the forms and feeds slices

Forms: create a form, then on its Scripts tab choose "Notify on Discord". The script reads the project secret `DISCORD_WEBHOOK_URL`. Set it on the Secrets page to a real Discord webhook URL, or to `http://localhost:8080/__test/sink/discord` to keep it local: the dev server lets scripts reach itself, and `curl http://localhost:8080/__test/sink/discord` lists what the script sent. Paste the snippet from the form's Embed tab into any HTML page and submit it. The submission shows on the form page, and the run shows on the script page.

Feeds: add a project secret such as `GITHUB_WEBHOOK_SECRET`, then create a feed with the GitHub verifier and that secret. Point a GitHub webhook (content type `application/json`) at the ingest URL on the feed's Setup tab, or sign a test delivery yourself:

```sh
body='{"zen":"hello"}'
sig="sha256=$(printf '%s' "$body" | openssl dgst -sha256 -hmac "<secret value>" | awk '{print $NF}')"
curl -i "<ingest URL>" -H 'content-type: application/json' -H "x-hub-signature-256: $sig" \
  -H "x-github-delivery: $(uuidgen)" -H 'x-github-event: ping' -d "$body"
```

Create a read token in the workspace settings, then poll the feed: `curl -H "Authorization: Bearer <token>" "http://localhost:8080/api/v1/feeds/<feed id>/events?after=0"`. The Consume tab shows the same command.

The data lives in `dev/data`, and the secrets key in `dev/secrets.key`. Both are ignored by git. To start over, stop the server and delete `dev/data`.

This setup uses a fake Google issuer that anyone who can reach the port can sign in through. It is for local work only, never for production. For a real deployment, start from `config.example.yaml`.
