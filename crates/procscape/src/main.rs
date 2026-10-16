//! `procscape`: the unprivileged viewer that renders the process landscape.

// Bevy systems take their parameters by value, and scene math turns counts into f32 freely.
#![allow(clippy::needless_pass_by_value, clippy::cast_precision_loss)]

mod beams;
mod buses;
mod camera;
mod cards;
mod category;
mod cores;
mod demo;
mod details;
#[cfg(feature = "dev")]
mod dev;
mod faceted;
mod firmware;
mod hulls;
mod inspector;
mod labels;
mod legend;
mod link;
mod palette;
mod peer;
mod routes;
mod scene;
mod select;
mod sky;
mod skybox;
mod slabs;
mod slots;
mod storage;
mod strata;
mod sweep;
mod terminals;
mod tower_parts;
mod towers;

use std::time::Duration;

use bevy::{
    app::ScheduleRunnerPlugin,
    camera::RenderTarget,
    diagnostic::FrameTimeDiagnosticsPlugin,
    prelude::*,
    render::render_resource::TextureFormat,
    window::{ExitCondition, WindowRef},
    winit::WinitPlugin,
};
use clap::{Parser, Subcommand};

/// Command-line interface of the viewer.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    /// Render offscreen at the given size, e.g. 1600x900, with no window (for scripted capture).
    #[arg(long, value_name = "WIDTHxHEIGHT", value_parser = parse_size)]
    headless: Option<UVec2>,

    /// Show a synthetic field of 1,040 towers instead of connecting to the collector.
    #[arg(long)]
    demo: bool,

    /// Serve as the viewer a privileged collector started with `--viewer`: N is the socket
    /// pair it passed. Such a viewer links over it once, never opens its dev socket, and
    /// exits the collector when it exits (ADR-402).
    #[arg(long, value_name = "N", conflicts_with = "demo")]
    collector_fd: Option<i32>,

    /// Draw buses of one kind and category as one ruled trunk once this many share a port
    /// or a stretch of tray (at least 2).
    #[arg(long, value_name = "N", default_value_t = routes::TRUNK_AT, value_parser = parse_trunk_at)]
    trunk_at: usize,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Send one command to a running viewer's dev control socket and print the reply.
    #[cfg(feature = "dev")]
    Dev {
        /// The command and its arguments, e.g. `screenshot /tmp/shot.png`.
        #[arg(required = true, trailing_var_arg = true)]
        words: Vec<String>,
    },
}

fn parse_trunk_at(s: &str) -> Result<usize, String> {
    s.parse::<usize>()
        .ok()
        .filter(|&n| n >= 2)
        .ok_or_else(|| format!("{s:?} is not a count of 2 or more"))
}

fn parse_size(s: &str) -> Result<UVec2, String> {
    let (w, h) = s
        .split_once('x')
        .ok_or_else(|| format!("expected WIDTHxHEIGHT, got {s:?}"))?;
    let w: u32 = w.parse().map_err(|e| format!("width: {e}"))?;
    let h: u32 = h.parse().map_err(|e| format!("height: {e}"))?;
    if w == 0 || h == 0 {
        return Err("width and height must be non-zero".into());
    }
    Ok(UVec2::new(w, h))
}

/// Where the main camera draws, and so what a screenshot captures.
#[derive(Resource, Clone)]
pub struct ViewTarget(pub RenderTarget);

fn main() -> AppExit {
    // First (ADR-402): non-dumpable, so no process of this user can ptrace the viewer or
    // take its descriptors, the collector's socket pair among them.
    if let Err(e) =
        rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
    {
        eprintln!("procscape: cannot mark the process non-dumpable: {e}");
        return AppExit::error();
    }
    let cli = Cli::parse();
    // Next, as soon as it is read: the socket pair, close-on-exec.
    let launched = match cli.collector_fd.map(peer::adopt).transpose() {
        Ok(launched) => launched,
        Err(e) => {
            eprintln!("procscape: {e}");
            return AppExit::error();
        }
    };

    #[cfg(feature = "dev")]
    if let Some(Command::Dev { words }) = &cli.command {
        return dev::client(&words.join(" "));
    }

    let mut app = App::new();
    if let Some(size) = cli.headless {
        app.add_plugins((
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>(),
            ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(1.0 / 60.0)),
        ));
        let image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.insert_resource(ViewTarget(RenderTarget::Image(handle.into())));
    } else {
        app.add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "procscape".into(),
                ..default()
            }),
            ..default()
        }));
        app.insert_resource(ViewTarget(RenderTarget::Window(WindowRef::Primary)));
    }

    let (feed, link) = link::start(cli.demo, launched);
    // Offscreen there is no window to say which display system it uses.
    if cli.headless.is_some()
        && let Ok(mut display) = link.display.lock()
    {
        *display = Some(peer::Backend::Headless);
    }
    app.insert_resource(towers::Feed(std::sync::Mutex::new(feed)))
        .insert_resource(link)
        .insert_resource(buses::BusStyle(routes::Style {
            trunk_at: cli.trunk_at,
            ..default()
        }))
        .add_plugins((
            FrameTimeDiagnosticsPlugin::default(),
            faceted::FacetedPlugin,
            (scene::ScenePlugin, skybox::SkyboxPlugin),
            camera::OrbitCameraPlugin,
            towers::TowerPlugin,
            slabs::SlabPlugin,
            (
                strata::StrataPlugin,
                storage::StoragePlugin,
                firmware::FirmwarePlugin,
            ),
            buses::BusPlugin,
            (terminals::TerminalPlugin, sky::SkyPlugin, beams::BeamPlugin),
            hulls::HullPlugin,
            bevy_egui::EguiPlugin::default(),
            legend::LegendPlugin,
            labels::LabelPlugin,
            (
                select::SelectPlugin,
                details::DetailsPlugin,
                inspector::InspectorPlugin,
                cores::CorePlugin,
            ),
        ));
    if !cli.demo {
        app.add_plugins(link::LinkStatusPlugin);
    }

    #[cfg(feature = "dev")]
    app.add_plugins(dev::DevControlPlugin);

    app.run()
}

#[cfg(test)]
mod tests {
    use super::parse_size;
    use bevy::math::UVec2;

    #[test]
    fn should_parse_width_and_height() {
        assert_eq!(parse_size("1600x900"), Ok(UVec2::new(1600, 900)));
    }

    #[test]
    fn should_reject_malformed_or_zero_sizes() {
        for bad in [
            "",
            "1600",
            "1600x",
            "x900",
            "0x900",
            "1600x0",
            "-1x9",
            "16 00x900",
        ] {
            assert!(parse_size(bad).is_err(), "{bad:?} should be rejected");
        }
    }
}
