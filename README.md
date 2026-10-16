# procscape

A native Linux process landscape: every running process is a tower of memory cards on a lit, structured floor plan, with its sockets and pipes routed as colored buses beneath the floor.

Two processes share the work. `procscape-collector` holds a few Linux capabilities, reads `/proc`, and streams binary snapshots and deltas over a user-only Unix socket. `procscape` is the unprivileged Bevy viewer that lays out and renders the scene. Nothing listens on the network.

The design lives in [docs/SPEC.md](docs/SPEC.md); [docs/HANDOFF.md](docs/HANDOFF.md) carries session-to-session state.

[docs/guide/visual-guide.md](docs/guide/visual-guide.md) shows what each thing the viewer draws means.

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

## Run

```sh
cargo run -p procscape-collector          # serves $XDG_RUNTIME_DIR/procscape/collector.sock
make preview                              # viewer in a window, connected to the collector
cargo run -p procscape-collector -- --dump --pid $$   # measured summary and one classified map
```

Unprivileged, the collector reads only your own processes' memory maps; other users' processes appear with their maps marked unreadable. It needs `cap_sys_ptrace` and `cap_dac_read_search` to read them all (SPEC §2). A privileged collector serves its view, every user's absolute addresses included, only to the viewer it was started for, running as you (ADR-402). Install the viewer root-owned first, then let the collector start it:

```sh
sudo install -m 711 target/release/procscape /usr/local/bin/procscape
sudo --preserve-env=WAYLAND_DISPLAY,DISPLAY,XAUTHORITY procscape-collector --viewer /usr/local/bin/procscape
```

`make run-system` (or `scripts/run --system`) does this for you: it asks for sudo, builds as you, installs both root-owned to `/usr/local/bin`, keeps your display variables, and starts the installed collector with the installed viewer. `make run` (`scripts/run`) runs both as you, seeing your own processes. Extra arguments go to the collector (`scripts/run --system --conceal`).

Mode `0711` keeps the binary unreadable to you, so the kernel starts the viewer non-dumpable from its first instruction. The collector must be installed the same way, root-owned outside your home, on a local filesystem.

A privileged collector started without `--viewer` serves one viewer started separately, admitted by a code it prints when you type `code` on its terminal. It refuses that unless its terminal is a known desktop terminal emulator or the console: not tmux, screen, zellij, an editor's terminal, an ssh session, kitty or WezTerm, and not under X11. That is best effort: desktop terminals still let other programs of yours read their text (accessibility, IPC, D-Bus), so `--viewer`, which prints no code, is the safe launch. A privileged run serves no dev socket. `--conceal` hides other users' layouts (ADR-400). The window title shows the link state and how many towers sit outside their block; `R` rearranges. `procscape --demo` lays out a synthetic machine of 1,040 processes instead.

## Preview and capture

```sh
make headless    # offscreen 1600x900, with the dev control socket
scripts/capture [--size WIDTHxHEIGHT] shot.png [orbit <yaw> <pitch> <distance> [<x> <y> <z>]]
```

Builds with the `dev` feature listen on `$PROCSCAPE_DEV_SOCKET`, or `$XDG_RUNTIME_DIR/procscape/viewer-dev.sock` when unset, inside a directory that must be yours with mode `0700`. They answer one-line requests: `ping`, `state`, `wait <frames>`, `screenshot <absolute path>`, `orbit ...`, `quit`. Send one with `procscape dev <request>`. A viewer that cannot claim its socket exits; `scripts/capture` uses a private socket per run so it never drives another viewer. Release builds leave the feature out.

Status: pre-alpha. Milestones 1 (collector) and 2 (viewer skeleton, without the fly camera) are in; towers are single solids until milestone 4.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
