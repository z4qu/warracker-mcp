# warracker-mcp

An [MCP](https://modelcontextprotocol.io) server for a self-hosted [Warracker](https://github.com/sassanix/Warracker), written in Rust. Let an AI agent add warranties from receipts and manage everything about them. Unofficial add-on: it only uses Warracker's HTTP API, so no server changes are needed.

## Tools

| Read | Write |
|---|---|
| `list_warranties`, `get_warranty`, `get_statistics` | `add_warranty`, `update_warranty` (with files) |
| `list_tags` | `create_tag`, `update_tag` |
| `list_claim_documents` | `add_claim`, `update_claim`, `add_claim_document` |
| `scan_invoice` (Warracker's OCR, saves nothing) | `set_archived`, `set_voided`, `add_note` |
| `export_warranty`, `download_file` (into the files directory) | `delete_warranty`, `delete_tag` (need the exact name), `delete_claim`, `delete_note`, `delete_claim_document` |

Not covered on purpose: user and server administration, backup import/export, Paperless-ngx documents.

## Install

```bash
cargo install --path .
```

## Configure

| Variable | Meaning |
|---|---|
| `WARRACKER_URL` | e.g. `https://warracker.example.com` |
| `WARRACKER_USERNAME` | user name or e-mail |
| `WARRACKER_PASSWORD_FILE` | file holding the password (or `WARRACKER_PASSWORD`) |
| `WARRACKER_FILES_DIR` | the only directory files are uploaded from and saved to (optional) |

`.mcp.json` for Claude Code:

```json
{
  "mcpServers": {
    "warracker": {
      "command": "/home/you/.cargo/bin/warracker-mcp",
      "env": {
        "WARRACKER_URL": "https://warracker.example.com",
        "WARRACKER_USERNAME": "you",
        "WARRACKER_PASSWORD_FILE": "/home/you/.config/warracker.password",
        "WARRACKER_FILES_DIR": "/home/you/receipts"
      }
    }
  }
}
```

## Run as a container (HTTP)

Set `MCP_HTTP_ADDR` (the image sets `0.0.0.0:3000`) and `MCP_AUTH_TOKEN` (at least 16 characters) to serve MCP on `/mcp` instead of stdio. Every request except `/health` needs `Authorization: Bearer <token>`. Use it on a trusted network or behind a TLS proxy.

```bash
cp .env.example .env   # fill it in
docker compose up -d
```

```json
{"mcpServers": {"warracker": {"type": "http", "url": "http://192.168.1.10:3301/mcp",
  "headers": {"Authorization": "Bearer ${WARRACKER_MCP_TOKEN}"}}}}
```

Files live on the server in this mode. Upload a receipt and then pass its name to the tools:

```bash
curl -T receipt.jpg -H "Authorization: Bearer $WARRACKER_MCP_TOKEN" http://192.168.1.10:3301/files/receipt.jpg
```

Exports and downloads are fetched with `GET /files/<name>`.

A version tag such as `0.1.0` publishes the image `0.1.0` and `latest`, from GitHub Actions (to ghcr.io) or Forgejo Actions (needs the secret `REGISTRY_TOKEN`). See [docs/releasing.md](docs/releasing.md).

## Good to know

- Warracker has no API keys, so the server signs in with a password and holds a token in memory.
- Warranties belong to a user: use the account that should own the entries. SSO-only instances will not work.
- Transport is stdio by default, streamable HTTP when `MCP_HTTP_ADDR` is set.

## Documentation

- [Tools and their parameters](docs/tools.md)
- [Releasing and versioning](docs/releasing.md)
- [Changelog](CHANGELOG.md), [contributing](CONTRIBUTING.md), [security](SECURITY.md)

## License

[MIT](LICENSE). Warracker itself is a separate project under AGPL-3.0; this server only talks to its HTTP API and contains none of its code.

## Tests

```bash
cargo test                                  # against a fake API
tests/live.py target/release/warracker-mcp  # against your instance, cleans up after itself
```

`tests/live.py` needs the variables above (set `LIVE_OCR_IMAGE` to a receipt photo to include OCR). It creates temporary records and a tag, removes them, and fails if warranties or tags differ afterwards. It was run against a Warracker built in December 2026.
