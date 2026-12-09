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

## Deploying

The release image is `ghcr.io/hay-kot/bizkit`, a single static binary on `scratch` for linux/amd64 and linux/arm64. It runs as uid 65532, listens on 8080 and keeps its data in `/data`. Tags are `vX.Y.Z` and `latest`.

Put a config file next to your compose file, based on `config.example.yaml`, and generate the secrets key once. Keep the key: it seals the secrets stored in the database, so a new key cannot read the old ones.

```sh
openssl rand -base64 32 > secrets.key
chmod 644 bizkit.yaml secrets.key
```

A compose file with Caddy as the reverse proxy on a VPS:

```yaml
services:
  bizkit:
    image: ghcr.io/hay-kot/bizkit:latest
    restart: unless-stopped
    environment:
      CONFIG_FILE: /etc/bizkit/bizkit.yaml
      GOOGLE_CLIENT_SECRET: "<the OAuth client secret from Google>"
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

## Releasing

Releases come from `main`. Run the "Build and Publish" workflow from the Actions tab and pick `patch`, `minor` or `major`. It runs the same tests as a pull request (`mise run check` and `mise run test:e2e`), pushes the next semver tag, then runs goreleaser twice:

- `.goreleaser.yml`: static linux musl binaries for amd64 and arm64 (built with cargo-zigbuild), tarballs with `checksums.txt`, a GitHub release, and the multi-arch image pushed to `ghcr.io/hay-kot/bizkit` as `vX.Y.Z` and `latest`. A tag with a pre-release suffix does not move `latest`. The image reuses the goreleaser binaries: `deploy/Dockerfile` has a `prebuilt` mode for that, and `mise run image` builds from source.
- `.goreleaser.provider.yml`: the Terraform and OpenTofu provider, as one zip per platform, `terraform-provider-bizkit_<version>_SHA256SUMS`, its detached GPG signature (`.sig`) and `terraform-registry-manifest.json`. They attach to the same GitHub release.

The version bump continues from the latest tag in the repo. The tag, `bizkit --version`, `/healthz` and the image labels all carry the version goreleaser derives from it.

To try the whole thing without publishing, run `mise run release-check` and `mise run snapshot`. They write `dist/` and `dist-provider/`, which git ignores. The provider snapshot signs the sums, so set `GPG_FINGERPRINT` and `GPG_PASSPHRASE` to a throwaway key first. The snapshot image is tagged `ghcr.io/hay-kot/bizkit:v<next>-next-<arch>` in the local Docker daemon only.

To push a pre-release image by hand, log in to ghcr.io and run `scripts/publish-prerelease.sh 2.0.0-alpha.1`. It builds both architectures with buildx from `deploy/Dockerfile`, pushes only that tag (it refuses a version without a `-` suffix and never pushes `latest`) and prints the digest. `--dry-run` builds for this machine and loads the image locally instead.

### One-time setup

Nothing here is done yet. The workflow cannot succeed until it is.

- GitHub Actions secrets `GPG_PRIVATE_KEY` (an armored private key: `gpg --armor --export-secret-keys <id>`) and `GPG_PASSPHRASE` for the provider signature. `GITHUB_TOKEN` covers the release and the ghcr.io push.
- The `hay-kot/bizkit` package on ghcr.io must allow this repo's workflows to write (package settings, "Manage Actions access"), and must be public for anonymous pulls.
- The Terraform and OpenTofu registries need a repository named `terraform-provider-bizkit` with the provider at its root, and their releases come from that repo. This repo keeps the provider in `terraform-provider-bizkit/`, so the zips from here cannot be registered as they are. Decide between a mirror repo that gets the directory on each release, or moving the provider out. The GPG key and `.goreleaser.provider.yml` carry over to either.
- OpenTofu registry: submit the provider at https://registry.opentofu.org (open an issue in `opentofu/registry` for the `hay-kot/bizkit` namespace) and register the GPG public key. `main.go` already uses the address `registry.opentofu.org/hay-kot/bizkit`.
- Terraform registry: sign in at https://registry.terraform.io with GitHub, publish the provider and add the same GPG public key under the namespace.
- Tag history: the bump starts from the latest tag. If the repo has none, push the first tag yourself.
