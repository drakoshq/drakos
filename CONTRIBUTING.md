# Contributing

Drakos is source-available under [FSL-1.1-ALv2](LICENSE.md). You can read, build and change it; you can't use it to build a competing product. Each release becomes Apache-2.0 two years after it ships.

## Before your first pull request

Sign the [contributor licence agreement](CLA.md). The CLA bot asks on your first pull request; reply with the sentence it gives you.

## Build and test

You need Node 24 and Rust (the version in `rust-toolchain.toml`). Linux also needs the [Tauri system packages](https://v2.tauri.app/start/prerequisites/).

```sh
npm ci
npm run build -w ui
cargo test --workspace
npm test -w ui
npm exec -w ui -- playwright install --with-deps chromium webkit
npm run test:screens -w ui
```

Run the app with `npx tauri dev` from `crates/app`.

## Security issues

Don't open an issue. Report it privately from the repository's **Security** tab (see [SECURITY.md](SECURITY.md)).
