# Working on Kiln

Bug reports, ideas and pull requests are welcome. For something large, open an issue first so we can agree on the shape.

## Where things are

| Folder | What |
|---|---|
| `src-tauri/src` | The engine, in Rust. `run.rs` runs servers, `catalog.rs` lists the types, `install.rs` gets them |
| `src-tauri/phone` | The page phones open |
| `ui` | The window: plain JavaScript modules and CSS, with no build step |
| `dev` | The interface with pretend servers, README pictures, artwork and releases |

## Before a pull request

```sh
cd src-tauri
cargo build --examples
cargo test --lib --test engine
```

These need no internet and no Minecraft. `tests/internet.rs` uses the real download sites; run it only for what you changed, like `KINDS=paper cargo test --test internet -- --ignored --nocapture every_kind`. It never agrees to the Minecraft EULA, and neither should any test.

- Write what people read in plain words, and say what to do next when something fails.
- Never add tracking, ads or Mojang's artwork.
- Changed how something looks? Run `node dev/shots.mjs` to redo the README pictures.

## Releases (maintainer)

Raise the version in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, then:

```sh
node dev/release.mjs "First change" "Second change"
```

It builds and signs into `release/`, and uploads nothing. Make a GitHub release with the tag `v` and the version, and attach the installer and `latest.json`. Every Kiln finds it within about six hours. The signing key stays in `.kiln-signing` in the maintainer's home folder and must never be shared or committed.

## Google sign-in in your own build

The code has no Google client in it, so your build shows personal links only. To add sign-in, create an OAuth client of the type **TVs and Limited Input devices** in the Google Cloud console, and put this in `google.json` in Kiln's data folder:

```json
{ "clientId": "…", "clientSecret": "…" }
```

Don't commit it.
