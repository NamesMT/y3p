# Build the Firefox extension from source

For Mozilla’s reviewers, and for everybody who wants to check that the extension comes from this source. The same source gives the same files, byte for byte.

## What you need

- **Linux on x86-64.** We build and compare there, with Ubuntu 24.04. We haven’t compared a build on ARM64. On an ARM64 computer, use a virtual machine or a container for x86-64, such as `docker run --platform linux/amd64 -it ubuntu:24.04`.
- **8 GB of memory and 10 GB of free disk space,** and a connection to the internet: the packages come from [npm](https://www.npmjs.com/) and [crates.io](https://crates.io/), in the versions of `pnpm-lock.yaml` and `Cargo.lock`.
- **[Node.js](https://nodejs.org/) 26.** Version 24 does not work.
- **[pnpm](https://pnpm.io/) 12.30.1.**
- **[Rust](https://rustup.rs/) 1.101.0** with the target `wasm32-unknown-unknown`, which `rustup` reads from `rust-toolchain.toml`.
- **A C compiler,** as the linker of Rust.

All of these are open source and run on your computer.

## Install the tools

On a clean Ubuntu 24.04, in the folder of the source, the one with `pnpm-lock.yaml`. Without `sudo` if you are root.

```sh
sudo apt-get update
sudo apt-get install -y build-essential ca-certificates curl unzip xz-utils

curl -fsSL https://nodejs.org/dist/latest-v26.x/SHASUMS256.txt | grep 'linux-x64.tar.xz$' > node.sha256
curl -fsSLO "https://nodejs.org/dist/latest-v26.x/$(cut -c67- node.sha256)"
sha256sum -c node.sha256
mkdir -p "$HOME/node"
tar -xJf "$(cut -c67- node.sha256)" -C "$HOME/node" --strip-components=1
export PATH="$HOME/node/bin:$PATH"
npm install -g pnpm@12.30.1

curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
. "$HOME/.cargo/env"
rustup toolchain install
```

## Build

```sh
sh apps/extension/scripts/build-firefox.sh
```

The extension is then in `apps/extension/dist-firefox`. The script runs these three commands:

1. `pnpm install --frozen-lockfile` gets the packages.
2. `pnpm exec turbo run build --force --filter=@local/extension^...` compiles the two WebAssembly modules from `crates`, then builds our own packages. The first time, it also compiles `wasm-bindgen`, in the version of `Cargo.lock`.
3. `pnpm -F @local/extension run build:firefox` bundles the extension with [WXT](https://wxt.dev/) and Vite, and checks the result.

If there is a file `client-ids.env`, the script reads it first. It has the public ids of y3p at Google and Microsoft, and the build is the same only with them.

## Compare

Unpack the extension that was uploaded into a folder `uploaded`. This must print nothing:

```sh
diff -r uploaded apps/extension/dist-firefox
```

## Where the code comes from

- `apps/extension/src`: what only an extension does.
- `locals/app/src` and `locals/ui/src`: the rest of the app and its screens, in TypeScript and Vue.
- `crates/y3p-core` and `crates/y3p-wasm`: the encryption, in `assets/core_bg-*.wasm`.
- `crates/y3p-import` and `crates/y3p-import-wasm`: the reader of QR codes and files, in `assets/import_bg-*.wasm`.
- `licenses.txt` of the build names every package from others in it, with its version and licence.

The JavaScript is bundled and minified by Vite, and nothing is obfuscated.
