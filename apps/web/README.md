# y3p web app

y3p in the browser, also on phones. It runs at [web.y3p.app](https://web.y3p.app), and [the guide](https://y3p.app/guide/web) says how to use it. `pnpm -F @local/web dev` starts it for development.

## Host it yourself

Use a dedicated HTTPS origin, such as `https://vault.example.org`. Whoever can change its files can read passwords on the next visit.

From the repository root, with Node 26, pnpm and [Rust](https://rustup.rs/):

```sh
pnpm install --frozen-lockfile
pnpm run build:core
pnpm -F @y3p/core -F @y3p/import run build
pnpm -F @local/web build
```

For Google Drive or OneDrive, set your own `VITE_GOOGLE_CLIENT_ID` or `VITE_MICROSOFT_CLIENT_ID` before the last step. Register `https://vault.example.org/signed-in.html` as the return address. These ids are public. Leave one out to omit that service.

Serve `apps/web/dist` at `/`. Apply **all** the response headers in the generated `_headers` at the paths it names. In particular, `/reader/*` has its own Content Security Policy. Keep the files unchanged.

On your [y3p server](../../crates/y3p-server/README.md), include your origin in `--origins`. For S3, replace the origin in the [bucket rule](../website/guide/web.md#sync).

## Check a deployment

Download and unpack the SHA256SUMS artifact from the [Web app run](https://github.com/NamesMT/y3p/actions/workflows/web.yml) that deployed it. In Bash with curl and sha256sum, run this beside `SHA256SUMS`. The host uses `_headers` as configuration, so check the headers separately. GitHub deletes the sums after 90 days: then build the same commit yourself, as above, with the public client ids of web.y3p.app.

```bash
(
  set -eo pipefail
  while read -r sum file; do
    [[ $file == ./_headers ]] && continue
    echo "$file"
    curl -fsSL "https://web.y3p.app/${file#./}" | sha256sum | grep -F "$sum"
  done < SHA256SUMS
)
```
