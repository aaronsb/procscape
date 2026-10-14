//! `procscape-collector`: reads `/proc` and streams snapshots and deltas over a Unix socket.

fn main() {
    println!(
        "procscape-collector (protocol v{})",
        procscape_protocol::PROTOCOL_VERSION
    );
}
