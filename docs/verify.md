# Check a download

Every [release](https://github.com/NamesMT/y3p/releases) from 0.3.0 on has two things to check its files with:

- **`SHA256SUMS`** shows that a file arrived whole. It can't show who made it: whoever replaces a file can replace this one too.
- **A signed build record** shows that GitHub built the file from this repository, and from which commit. It is signed, and kept in a [public list](https://github.com/NamesMT/y3p/attestations).

## The sums

In the folder with the downloaded files:

```sh
sha256sum --check --ignore-missing SHA256SUMS
```

On a Mac, use `shasum -a 256 --check --ignore-missing SHA256SUMS`. On Windows, compare the output of `Get-FileHash <file>` with the line in `SHA256SUMS`.

## The build record

With the [GitHub CLI](https://cli.github.com/). Put in the version that you downloaded, and the file: the extension, the web app or the server.

```sh
version=0.3.0
commit=$(git ls-remote https://github.com/NamesMT/y3p "refs/tags/v$version" | cut -f 1)
gh attestation verify "y3p-extension-$version.zip" --repo NamesMT/y3p \
  --signer-workflow NamesMT/y3p/.github/workflows/release-apps.yml \
  --source-ref refs/heads/main --source-digest "$commit"
```

For the image of the server, sign in with `docker login ghcr.io` first:

```sh
gh attestation verify "oci://ghcr.io/namesmt/y3p-server:$version" --repo NamesMT/y3p \
  --signer-workflow NamesMT/y3p/.github/workflows/release-image.yml \
  --source-ref "refs/tags/v$version" --source-digest "$commit"
```

It ends with an error if the file was changed, or was not built from the commit of that release. Leave out no option: without `--source-digest`, an old file under a new name passes too.

The packages on npm have a build record of their own, which `npm audit signatures` checks. Only the first version of each has none, because it was published by hand.

## What this doesn't show

- That the code is good. Nobody independent has [audited](../SECURITY.md) y3p yet.
- Anything about a copy from a browser's store. The store signs the extension again, so its package is another file.
