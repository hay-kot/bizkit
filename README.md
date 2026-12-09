# bizkit

bizkit v2 is a single Rust binary that serves the API, the web app and its feature modules: scripts now, forms and feeds next.

## Run locally

You need [mise](https://mise.jdx.dev) and [rustup](https://rustup.rs). mise installs bun and the other tools.

```sh
mise install
mise run dev
```

Then open http://localhost:8080 and choose "Sign in with Google". The fake issuer asks for an email. Use `admin-dev@bizkit.test` to sign in as the admin of the seeded workspace, or `member-dev@bizkit.test` for a plain member.

The first run builds the web app and the binary, so it takes a while. Set `PORT` to listen on another port, for example `PORT=9000 mise run dev`.

The data lives in `dev/data`, and the secrets key in `dev/secrets.key`. Both are ignored by git. To start over, stop the server and delete `dev/data`.

This setup uses a fake Google issuer that anyone who can reach the port can sign in through. It is for local work only, never for production. For a real deployment, start from `config.example.yaml`.
