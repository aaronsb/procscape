//! Terminal classes (ADR-303 decisions 1, 6 and 7): which classes a process's ends hold,
//! the end-piece each class ends in and its size, and each terminal's label.

use bevy::prelude::*;
use procscape_protocol::{Ends, PortProto, PortScope};

use crate::routes::Kind;

/// A listening ball's diameter at one socket.
pub const BALL: f32 = 0.8;
/// An unpaired box's width, height and depth at one socket.
pub const BOX: Vec3 = Vec3::new(0.8, 1.2, 0.8);
/// An unplaced cloud's width, height and depth at one socket.
pub const CLOUD: Vec3 = Vec3::new(1.2, 0.7, 0.8);
/// Linux's default ephemeral port range: a UDP port in it is a client's and is never named
/// on a label, so a resolver's changing ports change only the `+N`.
pub const EPHEMERAL: std::ops::RangeInclusive<u16> = 32768..=60999;
/// Most ports a listening label names before `+N`.
const LABEL_PORTS: usize = 3;

/// A terminal class: a kind of socket that forms no bus (ADR-200 decision 9), in the order
/// terminals stand across the face from −x to +x.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Class {
    /// Waiting for connections.
    Listening,
    /// Its peer exists but no readable process holds it.
    Unpaired,
    /// Its network namespace could not be read.
    Unplaced,
}

impl Class {
    /// Every local class, in row order.
    pub const ALL: [Self; 3] = [Self::Listening, Self::Unpaired, Self::Unplaced];

    /// The class's name in the legend and the details panel.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Listening => "listening port",
            Self::Unpaired => "peer unseen",
            Self::Unplaced => "unplaced socket",
        }
    }

    /// The end-piece the class ends in.
    #[must_use]
    pub fn shape(self) -> Shape {
        match self {
            Self::Listening => Shape::Ball,
            Self::Unpaired => Shape::DashedBox,
            Self::Unplaced => Shape::Cloud,
        }
    }
}

/// An end-piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A faceted ball resting on the floor: UML's provided interface.
    Ball,
    /// A box drawn only in dashed edges: drafting's hidden line.
    DashedBox,
    /// A low grey translucent cloud of three spheres: a network not seen into.
    Cloud,
}

impl Shape {
    /// Width, height and depth at one socket.
    #[must_use]
    pub fn size(self) -> Vec3 {
        match self {
            Self::Ball => Vec3::splat(BALL),
            Self::DashedBox => BOX,
            Self::Cloud => CLOUD,
        }
    }
}

/// One terminal: its class, how many sockets it stands for, its stubs in tray order (`None`
/// for an unplaced socket of no known kind), and its label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terminal {
    /// The class.
    pub class: Class,
    /// Sockets in the class.
    pub count: u32,
    /// One stub per kind present.
    pub stubs: Vec<Option<Kind>>,
    /// The label's text.
    pub label: String,
}

/// The end-piece's scale for `count` sockets: a step for each doubling, at most twice its
/// size, so a count that moves within a power of two leaves it as it was.
#[must_use]
pub fn scale(count: u32) -> f32 {
    let steps = count.max(1).ilog2();
    (1.0 + SCALE_STEP * f32::from(u16::try_from(steps).unwrap_or(u16::MAX))).min(SCALE_MAX)
}

/// How much an end-piece grows with each doubling of its count.
const SCALE_STEP: f32 = 0.25;
/// The most an end-piece grows.
const SCALE_MAX: f32 = 2.0;

/// A process's terminals, one per class with sockets, in row order.
#[must_use]
pub fn terminals(ends: &Ends) -> Vec<Terminal> {
    let mut out = Vec::new();
    let present = |pairs: &[(Kind, u32)]| -> Vec<Option<Kind>> {
        pairs
            .iter()
            .filter(|(_, n)| *n > 0)
            .map(|(k, _)| Some(*k))
            .collect()
    };
    let listening = ends.listening.unix.saturating_add(ends.listening.inet);
    if listening > 0 {
        out.push(Terminal {
            class: Class::Listening,
            count: listening,
            stubs: present(&[
                (Kind::Unix, ends.listening.unix),
                (Kind::Inet, ends.listening.inet),
            ]),
            label: listening_label(ends),
        });
    }
    let u = &ends.unpaired;
    let unpaired = u.unix.saturating_add(u.pipe).saturating_add(u.inet);
    if unpaired > 0 {
        out.push(Terminal {
            class: Class::Unpaired,
            count: unpaired,
            stubs: present(&[
                (Kind::Unix, u.unix),
                (Kind::Pipe, u.pipe),
                (Kind::Inet, u.inet),
            ]),
            label: format!("unseen ×{unpaired}"),
        });
    }
    if ends.unplaced > 0 {
        out.push(Terminal {
            class: Class::Unplaced,
            count: ends.unplaced,
            stubs: vec![None],
            label: format!("unplaced ×{}", ends.unplaced),
        });
    }
    out
}

/// Whether a port is named on a label: every port but a UDP client's ephemeral one.
#[must_use]
pub fn named(proto: PortProto, port: u16) -> bool {
    !(matches!(proto, PortProto::Udp | PortProto::Udp6) && EPHEMERAL.contains(&port))
}

/// A listening terminal's label: up to three ports in the collector's order, a loopback
/// port followed by `local`, then `+N` for the rest and `unix ×n` for unix listeners.
#[must_use]
pub fn listening_label(ends: &Ends) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut shown = 0;
    let mut rest = u64::from(ends.ports_left);
    for port in &ends.ports {
        if shown < LABEL_PORTS && named(port.proto, port.port) {
            shown += 1;
            let local = if port.scope == PortScope::Loopback {
                " local"
            } else {
                ""
            };
            words.push(format!("{}/{}{local}", port.proto.label(), port.port));
        } else {
            rest += 1;
        }
    }
    if rest > 0 {
        words.push(format!("+{rest}"));
    }
    if ends.listening.unix > 0 {
        words.push(format!("unix ×{}", ends.listening.unix));
    }
    if words.is_empty() {
        words.push(format!("listening ×{}", ends.listening.inet));
    }
    words.join(" ")
}
