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

Status: pre-alpha; nothing runs yet beyond empty binaries.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
