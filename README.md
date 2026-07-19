# BaoGTK

<p align="center">
  <img src="data/icons/org.openbao.baogtk.png" alt="BaoGTK icon" width="128" height="128">
</p>

A simple **GTK4 / libadwaita** desktop client for [OpenBao](https://openbao.org/) (Vault-compatible KV secrets).

## Features

- Connect with server URL + token (`BAO_ADDR` / `BAO_TOKEN` / `~/.vault-token` prefilled)
- Auto-detect KV mount (prefers `secret/`)
- Browse folders and secrets
- Read, create, edit, and permanently delete KV v2 secrets
- Mask / reveal secret values; copy path or values to clipboard
- Desktop entry + hicolor icons (`org.openbao.baogtk`)

## Build (Nix flake)

```bash
nix develop          # enter dev shell
cargo run --release

# or build/run the packaged app without entering a shell:
nix build
nix run
```

## Build (other systems)

Needs: Rust toolchain, GTK 4, libadwaita, pkg-config, OpenSSL (or rustls only — this project uses rustls).

```bash
# Debian/Ubuntu
sudo apt install libgtk-4-dev libadwaita-1-dev pkg-config

cargo run --release
```

## Usage

1. Start OpenBao (dev mode example):

   ```bash
   bao server -dev
   # note Root Token and export BAO_ADDR / BAO_TOKEN
   ```

2. Run BaoGTK and click **Connect**.

3. Browse the sidebar, open a secret to view/edit key-value pairs, or use **+** to create one.

## Environment

| Variable | Purpose |
|----------|---------|
| `BAO_ADDR` / `VAULT_ADDR` | Server URL (default `http://127.0.0.1:8200`) |
| `BAO_TOKEN` / `VAULT_TOKEN` | Auth token |
| `BAO_TOKEN_PATH` | Token file (default `~/.vault-token`) |

## License

MIT
