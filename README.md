# procscape

A native Linux process landscape: every running process is a tower of memory cards on a lit, structured floor plan, with its sockets and pipes routed as colored buses beneath the floor.

Two processes share the work. `procscape-collector` holds a few Linux capabilities, reads `/proc`, and streams binary snapshots and deltas over a user-only Unix socket. `procscape` is the unprivileged Bevy viewer that lays out and renders the scene. Nothing listens on the network.

The design lives in [docs/SPEC.md](docs/SPEC.md); [docs/HANDOFF.md](docs/HANDOFF.md) carries session-to-session state.

## Layout

| Crate | Role |
|---|---|
| `crates/procscape-protocol` | Wire types and framing shared by both binaries |
| `crates/procscape-collector` | Privileged `/proc` reader and socket server |
| `crates/procscape` | Viewer (Bevy + egui) |

## Build

```sh
cargo build --workspace
cargo clippy --workspace --all-targets
```

## Preview

The viewer currently draws a synthetic field of 1,040 towers (the reference process count) until it can read the collector.

```sh
make preview     # window, with the dev control socket
make headless    # offscreen 1600x900, with the dev control socket
scripts/capture shot.png [WIDTHxHEIGHT] [orbit <yaw> <pitch> <distance> [<x> <y> <z>]]
```

Builds with the `dev` feature listen on `$XDG_RUNTIME_DIR/procscape/viewer-dev.sock` (user-only) and answer one-line requests: `ping`, `state`, `wait <frames>`, `screenshot <absolute path>`, `orbit ...`, `quit`. Send one with `procscape dev <request>`. Release builds leave the feature out.

Status: pre-alpha. The collector is an empty binary; the viewer renders demo data.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
