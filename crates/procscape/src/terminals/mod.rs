//! Terminals (ADR-303, SPEC §9): sockets that form no bus, drawn as one shape per process
//! and class in front of the tower's +z face, a face buses never use.
//!
//! A process's [`Ends`] count its sockets by class. Each class with sockets gets one
//! terminal: a short stub band per kind, in that kind's bus pattern, out of the face at
//! mid-height, down to the floor and out to the class's end-piece. A listening port ends in
//! a faceted ball, a peer that exists out of sight in a box drawn only in dashed edges, and
//! sockets whose network namespace could not be read in a grey translucent cloud. An
//! end-piece grows a step with each doubling of its count, and a class that empties holds
//! its last count for [`LINGER_SECONDS`] so a socket gone for one scan does not blink.
//!
//! Off-host connections get no shape here: the details panel and the legend count them.
//! ADR-303 decision 5 sends them as buses to an edge gateway, which is about to be replaced
//! by a strata decision (draft, unaccepted) that sends off-host connections up to endpoints
//! in the sky; nothing is built for either until that record is decided.
//!
//! Terminals are placed after routing, in time linear in their number, and keep a band's
//! gap from every band and rail in front of the face: where one comes closer the floor run
//! shortens, and with no room on the floor the end-piece sits on the stub's end against the
//! face. They never enter the routing pass.

use std::collections::{BTreeMap, HashMap, HashSet};

use bevy::{
    gizmos::{config::GizmoLineStyle, retained::Gizmo},
    mesh::MeshTag,
    pbr::ExtendedMaterial,
    prelude::*,
};
use procscape_layout::FLOOR_HEIGHT;
use procscape_protocol::{Ends, PortProto, PortScope, ProcessId};

use crate::{
    buses::{self, Routed},
    faceted::{self, Faceted, FacetedMaterial, Facets, Pattern},
    routes::Kind,
    sweep::MeshData,
    towers::Tower,
};

mod ball;
mod place;

use ball::ball_mesh;
pub use place::{Face, Obstacles, Placed, place};

/// How long a terminal whose class empties keeps its last count before it goes.
pub const LINGER_SECONDS: f64 = 5.0;
/// A listening ball's diameter at one socket.
pub const BALL: f32 = 0.8;
/// An unpaired box's width, height and depth at one socket.
pub const BOX: Vec3 = Vec3::new(0.8, 1.2, 0.8);
/// An unplaced cloud's width, height and depth at one socket.
pub const CLOUD: Vec3 = Vec3::new(1.2, 0.7, 0.8);
/// The dashed box's line width, in pixels.
const DASH_WIDTH_PX: f32 = 1.5;
/// A dash's length, in pixels.
const DASH_PX: f32 = 6.0;
/// The gap between dashes, in pixels.
const DASH_GAP_PX: f32 = 4.0;
/// The neutral grey of an unplaced cloud, as sRGB bytes.
pub const CLOUD_GREY: [u8; 3] = [0x8a, 0x95, 0xa0];
/// An unplaced terminal's plain stub, as sRGB bytes: its sockets are of no known kind.
pub const UNPLACED_STUB: [u8; 3] = [0x5d, 0x68, 0x73];
/// How opaque the cloud is.
const CLOUD_ALPHA: f32 = 0.3;
/// Linux's default ephemeral port range: a UDP port in it is a client's and is never named
/// on a label, so a resolver's changing ports change only the `+N`.
pub const EPHEMERAL: std::ops::RangeInclusive<u16> = 32768..=60999;
/// Most ports a listening label names before `+N`.
const LABEL_PORTS: usize = 3;
/// A label's anchor over its end-piece.
const LABEL_LIFT: f32 = 0.3;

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

/// Every process's ends that have something to say; the feed sets them.
#[derive(Resource, Default, Debug, PartialEq)]
pub struct SocketEnds(pub HashMap<ProcessId, Ends>);

/// The off-host connections of every process, for the legend: ADR-303's gateway would have
/// carried this count, and its replacement is not decided yet.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffHost {
    /// Connections to other machines.
    pub connections: u64,
}

impl OffHost {
    fn of(ends: &HashMap<ProcessId, Ends>) -> Self {
        let mut out = Self::default();
        for e in ends.values() {
            out.connections += u64::from(e.off_host);
        }
        out
    }
}

/// A terminal kept for drawing: as it last stood, and since when its class has been empty.
#[derive(Clone, Debug, PartialEq)]
struct Held {
    terminal: Terminal,
    emptied: Option<f64>,
}

/// The terminals to draw, each class holding its last count for [`LINGER_SECONDS`] after it
/// empties.
#[derive(Resource, Default, Debug)]
pub struct Lingering {
    held: BTreeMap<(ProcessId, Class), Held>,
}

impl Lingering {
    /// Takes the current ends at time `now`: present classes take their counts; an absent
    /// one starts its linger. Whether anything drawn changed.
    pub fn update(&mut self, ends: &HashMap<ProcessId, Ends>, now: f64) -> bool {
        let mut seen = HashSet::new();
        let mut changed = false;
        for (&id, e) in ends {
            for terminal in terminals(e) {
                seen.insert((id, terminal.class));
                let next = Held {
                    terminal,
                    emptied: None,
                };
                let key = (id, next.terminal.class);
                if self.held.get(&key) != Some(&next) {
                    changed |= self.held.get(&key).map(|h| &h.terminal) != Some(&next.terminal);
                    self.held.insert(key, next);
                }
            }
        }
        for (key, held) in &mut self.held {
            if !seen.contains(key) && held.emptied.is_none() {
                held.emptied = Some(now);
            }
        }
        changed
    }

    /// Drops every terminal whose class has been empty for [`LINGER_SECONDS`]; whether any
    /// went.
    pub fn expire(&mut self, now: f64) -> bool {
        let before = self.held.len();
        self.held
            .retain(|_, h| h.emptied.is_none_or(|t| now - t < LINGER_SECONDS));
        self.held.len() != before
    }

    /// Drops at once the terminals of processes that are gone; whether any went.
    pub fn retain_processes(&mut self, alive: impl Fn(ProcessId) -> bool) -> bool {
        let before = self.held.len();
        self.held.retain(|(id, _), _| alive(*id));
        self.held.len() != before
    }

    /// Each terminal to draw, by process and in row order.
    pub fn shown(&self) -> impl Iterator<Item = (ProcessId, &Terminal)> {
        self.held.iter().map(|((id, _), h)| (*id, &h.terminal))
    }
}

/// A terminal's label, for [`crate::labels`].
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalLabel {
    /// The text.
    pub text: String,
    /// Where it stands: over its end-piece.
    pub anchor: Vec3,
    /// The process's category, which colours it.
    pub category: usize,
    /// The process.
    pub id: ProcessId,
}

/// Every drawn terminal's label.
#[derive(Resource, Default, Debug)]
pub struct TerminalLabels(pub Vec<TerminalLabel>);

/// Builds the terminals from the ends and draws them.
pub struct TerminalPlugin;

impl Plugin for TerminalPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SocketEnds>()
            .init_resource::<OffHost>()
            .init_resource::<Lingering>()
            .init_resource::<TerminalLabels>()
            .add_systems(Startup, setup)
            .add_systems(Update, (track, follow).chain().after(buses::BusesRouted));
    }
}

/// The meshes and materials terminals share.
#[derive(Resource)]
struct TerminalAssets {
    ball: Handle<Mesh>,
    /// The ball's material: matte, so a facet facing the key light (which follows the
    /// camera) shows no flat white highlight.
    matte: Handle<FacetedMaterial>,
    cloud: Handle<FacetedMaterial>,
    dashes: Handle<GizmoAsset>,
}

/// Marks an entity drawing terminals.
#[derive(Component)]
struct TerminalPart;

/// The entity drawing every dashed box.
#[derive(Component)]
struct DashedBoxes;

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<FacetedMaterial>>,
    mut gizmos: ResMut<Assets<GizmoAsset>>,
) {
    let assets = TerminalAssets {
        ball: meshes.add(ball_mesh()),
        matte: materials.add(ExtendedMaterial {
            base: StandardMaterial {
                perceptual_roughness: 0.9,
                reflectance: 0.2,
                ..default()
            },
            extension: Facets::default(),
        }),
        cloud: materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::srgba(1.0, 1.0, 1.0, CLOUD_ALPHA),
                alpha_mode: AlphaMode::Blend,
                perceptual_roughness: 0.9,
                reflectance: 0.2,
                ..default()
            },
            extension: Facets::default(),
        }),
        dashes: gizmos.add(GizmoAsset::default()),
    };
    commands.spawn((DashedBoxes, Transform::default()));
    commands.insert_resource(assets);
}

/// Keeps the terminals to draw in step with the ends, the clock and the towers.
fn track(
    time: Res<Time>,
    ends: Res<SocketEnds>,
    towers: Query<&Tower>,
    mut removed: RemovedComponents<Tower>,
    mut lingering: ResMut<Lingering>,
    mut off_host: ResMut<OffHost>,
) {
    let now = time.elapsed_secs_f64();
    let held = lingering.bypass_change_detection();
    let mut changed = false;
    if ends.is_changed() {
        changed |= held.update(&ends.0, now);
        off_host.set_if_neq(OffHost::of(&ends.0));
    }
    changed |= held.expire(now);
    if removed.read().count() > 0 || ends.is_changed() {
        let alive: HashSet<ProcessId> = towers.iter().map(|t| t.id).collect();
        changed |= held.retain_processes(|id| alive.contains(&id));
    }
    if changed {
        lingering.set_changed();
    }
}

/// Places and draws every terminal again when the terminals, the routing or a tower change.
#[allow(clippy::too_many_arguments)]
fn follow(
    mut commands: Commands,
    faceted: Res<Faceted>,
    assets: Res<TerminalAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut gizmo_assets: ResMut<Assets<GizmoAsset>>,
    lingering: Res<Lingering>,
    routed: Res<Routed>,
    towers: Query<&Tower>,
    changed: Query<(), Changed<Tower>>,
    existing: Query<Entity, With<TerminalPart>>,
    boxes: Query<(Entity, Has<Gizmo>), With<DashedBoxes>>,
    mut labels: ResMut<TerminalLabels>,
) {
    if !lingering.is_changed() && !routed.is_changed() && changed.is_empty() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let by_id: HashMap<ProcessId, &Tower> = towers.iter().map(|t| (t.id, t)).collect();
    let obstacles = Obstacles::new(&routed.0);
    let mut rows: BTreeMap<ProcessId, Vec<&Terminal>> = BTreeMap::new();
    for (id, terminal) in lingering.shown() {
        rows.entry(id).or_default().push(terminal);
    }
    let mut stubs: HashMap<(Option<Kind>, usize), MeshData> = HashMap::new();
    let mut dashes = GizmoAsset::default();
    let mut boxes_drawn = false;
    labels.0.clear();
    for (id, row) in rows {
        let Some(tower) = by_id.get(&id) else {
            continue;
        };
        let floor_y = tower.at.floor as f32 * FLOOR_HEIGHT;
        let face = Face {
            at: Vec3::new(tower.at.at.x, floor_y, tower.at.at.y),
            half: tower.width * 0.5 + buses::BOX_MARGIN,
            top: tower.height + buses::BOX_MARGIN,
        };
        let colour = buses::color(tower.category);
        for (terminal, placed) in row
            .iter()
            .zip(place(face, tower.at.floor, &row, &obstacles))
        {
            for (kind, line) in &placed.stubs {
                let data = stubs.entry((*kind, tower.category)).or_default();
                data.sweep(line, &vec![1; line.len() - 1], &[]);
            }
            let shape = terminal.class.shape();
            boxes_drawn |= shape == Shape::DashedBox;
            end_piece(&mut commands, &assets, &mut dashes, shape, &placed, colour);
            labels.0.push(TerminalLabel {
                text: terminal.label.clone(),
                anchor: placed.base + Vec3::Y * (placed.size.y + LABEL_LIFT),
                category: tower.category,
                id,
            });
        }
    }
    for ((kind, category), data) in stubs {
        let (colour, pattern) = match kind {
            Some(kind) => (buses::color(category), buses::pattern(kind)),
            None => (UNPLACED_STUB, Pattern::Solid),
        };
        commands.spawn((
            TerminalPart,
            Mesh3d(meshes.add(buses::mesh(data))),
            MeshMaterial3d(faceted.solid.clone()),
            MeshTag::new(faceted::tag_value(colour, pattern.bits())),
            Transform::IDENTITY,
        ));
    }
    let _ = gizmo_assets.insert(&assets.dashes, dashes);
    if let Ok((entity, drawn)) = boxes.single() {
        if boxes_drawn && !drawn {
            let (width, dash, gap) = (DASH_WIDTH_PX, DASH_PX, DASH_GAP_PX);
            commands.entity(entity).insert(Gizmo {
                handle: assets.dashes.clone(),
                line_config: GizmoLineConfig {
                    width,
                    style: GizmoLineStyle::Dashed {
                        gap_scale: gap / width,
                        line_scale: dash / width,
                    },
                    ..default()
                },
                ..default()
            });
        } else if !boxes_drawn && drawn {
            commands.entity(entity).remove::<Gizmo>();
        }
    }
}

/// Draws one end-piece: spawns a ball or a cloud's lobes, or adds a box's twelve edges to the
/// dashed boxes' gizmo.
fn end_piece(
    commands: &mut Commands,
    assets: &TerminalAssets,
    dashes: &mut GizmoAsset,
    shape: Shape,
    placed: &Placed,
    colour: [u8; 3],
) {
    let centre = placed.base + Vec3::Y * placed.size.y * 0.5;
    match shape {
        Shape::Ball => {
            commands.spawn((
                TerminalPart,
                Mesh3d(assets.ball.clone()),
                MeshMaterial3d(assets.matte.clone()),
                MeshTag::new(faceted::tag_value(colour, 0)),
                Transform::from_translation(centre).with_scale(placed.size),
            ));
        }
        Shape::DashedBox => {
            let [r, g, b] = buses::ink(colour);
            dashes.cube(
                Transform::from_translation(centre).with_scale(placed.size),
                Color::srgb_u8(r, g, b),
            );
        }
        Shape::Cloud => {
            let k = placed.size.x / CLOUD.x;
            for (offset, radius) in CLOUD_LOBES {
                commands.spawn((
                    TerminalPart,
                    Mesh3d(assets.ball.clone()),
                    MeshMaterial3d(assets.cloud.clone()),
                    MeshTag::new(faceted::tag_value(CLOUD_GREY, 0)),
                    Transform::from_translation(placed.base + Vec3::from_array(offset) * k)
                        .with_scale(Vec3::new(1.0, CLOUD_SQUASH, 1.0) * (radius * 2.0 * k)),
                ));
            }
        }
    }
}

/// The cloud's three spheres at one socket: each one's centre from the cloud's base centre
/// and its radius, overlapping into a low cloud about 1.2 across and 0.7 tall.
const CLOUD_LOBES: [([f32; 3], f32); 3] = [
    ([-0.3, 0.24, 0.05], 0.32),
    ([0.3, 0.26, -0.08], 0.32),
    ([0.0, 0.34, 0.12], 0.36),
];
/// How much the cloud's spheres are flattened, so they read as one low cloud rather than as
/// balls.
const CLOUD_SQUASH: f32 = 0.75;

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_protocol::{Listening, Port, Unpaired};

    fn id(pid: u32) -> ProcessId {
        ProcessId {
            pid,
            start_ticks: u64::from(pid),
        }
    }

    fn port(proto: PortProto, port: u16, scope: PortScope) -> Port {
        Port { proto, port, scope }
    }

    /// Ends with sockets in every local class and some off the host.
    fn busy() -> Ends {
        Ends {
            listening: Listening { unix: 2, inet: 5 },
            off_host: 9,
            unpaired: Unpaired {
                unix: 1,
                pipe: 0,
                inet: 3,
            },
            unplaced: 4,
            ports: vec![
                port(PortProto::Tcp, 22, PortScope::Any),
                port(PortProto::Tcp, 631, PortScope::Loopback),
                port(PortProto::Tcp6, 22, PortScope::Any),
                port(PortProto::Udp, 5353, PortScope::Any),
                port(PortProto::Udp, 45_811, PortScope::Any),
            ],
            ports_left: 2,
            ..Ends::default()
        }
    }

    #[test]
    fn should_shape_each_class_by_what_it_means() {
        assert_eq!(Class::Listening.shape(), Shape::Ball);
        assert_eq!(Class::Unpaired.shape(), Shape::DashedBox);
        assert_eq!(Class::Unplaced.shape(), Shape::Cloud);
        assert_eq!(Shape::Ball.size(), Vec3::new(0.8, 0.8, 0.8));
        assert_eq!(Shape::DashedBox.size(), Vec3::new(0.8, 1.2, 0.8));
        assert_eq!(Shape::Cloud.size(), Vec3::new(1.2, 0.7, 0.8));
    }

    #[test]
    fn should_give_one_terminal_per_class_with_a_stub_per_kind_in_row_order() {
        let t = terminals(&busy());
        let got: Vec<(Class, u32, Vec<Option<Kind>>)> = t
            .iter()
            .map(|t| (t.class, t.count, t.stubs.clone()))
            .collect();
        assert_eq!(
            got,
            [
                (
                    Class::Listening,
                    7,
                    vec![Some(Kind::Unix), Some(Kind::Inet)]
                ),
                (Class::Unpaired, 4, vec![Some(Kind::Unix), Some(Kind::Inet)]),
                (Class::Unplaced, 4, vec![None]),
            ],
            "off-host sockets make no local terminal"
        );
        assert_eq!(t[1].label, "unseen ×4");
        assert_eq!(t[2].label, "unplaced ×4");
        assert!(terminals(&Ends::default()).is_empty());
        assert!(terminals(&Ends::not_yet_read()).is_empty());
    }

    #[test]
    fn should_name_three_ports_and_never_an_ephemeral_udp_one() {
        // The fifth port is a UDP client's and joins the two left out in "+N".
        assert_eq!(
            listening_label(&busy()),
            "tcp/22 tcp/631 local tcp6/22 +4 unix ×2"
        );
        let resolver = Ends {
            listening: Listening { unix: 0, inet: 2 },
            ports: vec![
                port(PortProto::Udp, 32_768, PortScope::Any),
                port(PortProto::Udp6, 60_999, PortScope::Specific),
            ],
            ..Ends::default()
        };
        assert_eq!(listening_label(&resolver), "+2");
        let tcp_high = Ends {
            listening: Listening { unix: 0, inet: 1 },
            ports: vec![port(PortProto::Tcp, 45_000, PortScope::Loopback)],
            ..Ends::default()
        };
        assert_eq!(
            listening_label(&tcp_high),
            "tcp/45000 local",
            "only UDP is a client's"
        );
        assert!(named(PortProto::Udp, 32_767));
        assert!(named(PortProto::Udp6, 61_000));
        assert!(!named(PortProto::Udp, 40_000));
    }

    #[test]
    fn should_step_the_scale_with_each_doubling_up_to_twice() {
        let steps: Vec<f32> = [1, 2, 3, 4, 7, 8, 15, 16, 1000, 0]
            .into_iter()
            .map(scale)
            .collect();
        assert_eq!(
            steps,
            [1.0, 1.25, 1.25, 1.5, 1.5, 1.75, 1.75, 2.0, 2.0, 1.0]
        );
    }

    #[test]
    fn should_hold_an_emptied_class_for_five_seconds_then_drop_it() {
        let mut lingering = Lingering::default();
        let mut ends = HashMap::from([(id(7), busy())]);
        assert!(lingering.update(&ends, 0.0));
        assert_eq!(lingering.shown().count(), 3);
        // The unplaced sockets go, and the listening count moves.
        let mut next = busy();
        next.unplaced = 0;
        next.listening.inet = 6;
        ends.insert(id(7), next);
        assert!(lingering.update(&ends, 1.0), "the listening count moved");
        assert!(!lingering.expire(5.9), "still within its 5 s");
        let held: Vec<(Class, u32)> = lingering.shown().map(|(_, t)| (t.class, t.count)).collect();
        assert_eq!(
            held,
            [
                (Class::Listening, 8),
                (Class::Unpaired, 4),
                (Class::Unplaced, 4)
            ],
            "an emptied class keeps its last count"
        );
        // Back within the linger: it stays, and its clock stops.
        ends.insert(id(7), busy());
        lingering.update(&ends, 3.0);
        assert!(!lingering.expire(9.0));
        assert_eq!(lingering.shown().count(), 3);
        // Gone for good.
        ends.clear();
        assert!(!lingering.update(&ends, 10.0), "nothing drawn changes yet");
        assert!(!lingering.expire(14.9));
        assert!(lingering.expire(15.0));
        assert_eq!(lingering.shown().count(), 0);
    }

    #[test]
    fn should_drop_a_gone_processs_terminals_at_once() {
        let mut lingering = Lingering::default();
        lingering.update(&HashMap::from([(id(1), busy()), (id(2), busy())]), 0.0);
        assert!(lingering.retain_processes(|p| p == id(2)));
        let ids: HashSet<ProcessId> = lingering.shown().map(|(p, _)| p).collect();
        assert_eq!(ids, HashSet::from([id(2)]));
    }

    #[test]
    fn should_count_off_host_connections_for_the_legend() {
        let mut quiet = busy();
        quiet.off_host = 0;
        let ends = HashMap::from([(id(1), busy()), (id(2), busy()), (id(3), quiet)]);
        assert_eq!(OffHost::of(&ends), OffHost { connections: 18 });
    }
}
