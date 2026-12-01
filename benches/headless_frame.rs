/// Per-frame cost of the engine's frame sequence with no window: timing,
/// notifications, the command drain, inputs, then rendering the mixer, the
/// outputs, and the interactive window.
///
///   `default_scene` — the default two-channel scene with one solid deck, so
///                     only the sequence's fixed costs are measured.
///   `syphon_output` — the default scene plus one live Syphon output showing
///                     the whole program (macOS only). Timed with the GPU
///                     drained between frames, untimed, as is the next.
///   `syphon_output_surface` — the same output with one surface assigned, so
///                     the output composes surfaces before delivering.
///   `inactive_outputs` — the default scene plus two stopped Syphon outputs:
///                     one with its own tonemap, one showing a surface whose
///                     source is a sub-mix of both channels. Timed with the GPU
///                     drained, since what they cost is GPU work (macOS only).
///   `heavy_modulation` — the same scene with 128 LFOs, each modulating the
///                     next one's frequency and all driving the channel's
///                     opacity.
///
/// Group `large_composition`: four visible channels of three shader decks each
/// (twelve decks), half of them with a deck effect, an effect on every channel
/// and on the master, mixed blend modes, and eight LFOs on deck opacities and
/// shader parameters.
///
///   `render_thread` — the frame sequence alone; the GPU is drained between
///                     iterations, untimed, so no back-pressure is measured.
///   `through_gpu`   — the frame sequence and the wait for the GPU to finish it,
///                     from an idle GPU: one frame's latency.
///   `burst_of_8`    — eight frames back to back, then the wait: throughput when
///                     frames queue behind each other.
///   `snapshot`      — `build_engine_state` on that scene, which a window or an
///                     API client pays on top of the frame.
///
/// Group `routed_composition` (macOS only): four visible channels of two shader
/// decks each with a channel effect, eight surfaces whose sources are the
/// program, single channels, a deck and four different sub-mixes, some warped,
/// and four live Syphon outputs: two showing four surfaces each, one showing
/// all eight, one showing the program under its own tonemap. Same four
/// measurements as `large_composition`.
///
/// Skipped without a GPU adapter.
use criterion::{Criterion, criterion_group, criterion_main};
use varda::app::VardaApp;
use varda::engine::{CommandResult, EffectTarget, EngineCommand};
use varda::modulation::LFOWaveform;

fn app() -> Option<VardaApp> {
    let mut app = varda::testing::headless_app()?;
    let channel = app.build_engine_state().mixer.channels[0].uuid.clone();
    let sender = app.command_sender();
    let _ = sender.send((
        EngineCommand::AddDeck {
            channel_uuid: channel,
            source: varda::solid_color::SolidColor::config_for([1.0, 0.5, 0.0, 1.0]),
        },
        None,
    ));
    frame(&mut app);
    Some(app)
}

/// The default scene plus 128 chained LFOs.
fn heavy_modulation_app() -> Option<VardaApp> {
    const SOURCES: usize = 128;
    let mut app = app()?;
    let sender = app.command_sender();
    for i in 0..SOURCES {
        let _ = sender.send((
            EngineCommand::AddLfo {
                waveform: LFOWaveform::Sine,
                frequency: 0.1 + i as f32 * 0.01,
            },
            None,
        ));
    }
    frame(&mut app);
    let state = app.build_engine_state();
    let opacity = format!("ch/{}/opacity", state.mixer.channels[0].uuid);
    let ids: Vec<String> = state
        .modulation
        .sources
        .iter()
        .map(|s| s.uuid.clone())
        .collect();
    assert_eq!(ids.len(), SOURCES);
    for (i, id) in ids.iter().enumerate() {
        let _ = sender.send((
            EngineCommand::AssignModulation {
                target: opacity.clone(),
                source_id: id.clone(),
                amount: 0.01,
            },
            None,
        ));
        if i > 0 {
            let _ = sender.send((
                EngineCommand::AssignModOnMod {
                    target_source_id: id.clone(),
                    param_name: "frequency".to_string(),
                    modulator_id: ids[i - 1].clone(),
                    amount: 0.1,
                },
                None,
            ));
        }
    }
    frame(&mut app);
    Some(app)
}

/// The default scene plus one live Syphon output, with one surface assigned
/// when `surface` is set. Syphon needs no extra hardware on a test machine.
#[cfg(target_os = "macos")]
fn output_app(surface: bool) -> Option<VardaApp> {
    use clap::Parser;
    let workspace = varda::testing::temp_workspace();
    let config = varda::app::AppConfig::parse_from([
        "varda",
        "--headless",
        "--no-osc",
        "--no-ndi",
        "--workspace",
        &workspace,
    ]);
    let mut app = varda::testing::headless_app_with(&config)?;
    let channel = app.build_engine_state().mixer.channels[0].uuid.clone();
    let sender = app.command_sender();
    let _ = sender.send((
        EngineCommand::AddDeck {
            channel_uuid: channel,
            source: varda::solid_color::SolidColor::config_for([1.0, 0.5, 0.0, 1.0]),
        },
        None,
    ));
    let _ = sender.send((
        EngineCommand::CreateOutput {
            sink: varda::engine::value::provider::ProviderConfig::new("syphon_server")
                .with("server_name", "Varda Bench"),
        },
        None,
    ));
    frame(&mut app);
    let outputs = app.build_engine_state().outputs;
    let output = outputs.windows.first()?.uuid.clone();
    let _ = sender.send((
        EngineCommand::StartOutput {
            output_uuid: output.clone(),
        },
        None,
    ));
    if surface {
        let _ = sender.send((
            EngineCommand::AddSurface {
                name: "Bench".to_string(),
                source: varda::engine::value::render::OutputSource::Master,
            },
            None,
        ));
        frame(&mut app);
        let surface = app
            .build_engine_state()
            .outputs
            .surfaces
            .first()?
            .uuid
            .clone();
        let _ = sender.send((
            EngineCommand::AssignSurfaceToOutput {
                output_uuid: output,
                surface_uuid: surface,
            },
            None,
        ));
    }
    frame(&mut app);
    assert!(
        app.build_engine_state().outputs.windows[0].is_active,
        "the output is delivering"
    );
    Some(app)
}

/// The default scene plus two stopped outputs whose preparation nothing shows.
#[cfg(target_os = "macos")]
fn inactive_outputs_app() -> Option<VardaApp> {
    use varda::engine::value::render::{OutputSource, TonemapMode};
    let mut app = output_app(false)?;
    let sender = app.command_sender();
    let _ = sender.send((
        EngineCommand::CreateOutput {
            sink: varda::engine::value::provider::ProviderConfig::new("syphon_server")
                .with("server_name", "Varda Bench 2"),
        },
        None,
    ));
    frame(&mut app);
    let state = app.build_engine_state();
    let channels: Vec<String> = state
        .mixer
        .channels
        .iter()
        .map(|c| c.uuid.clone())
        .collect();
    let outputs: Vec<String> = state
        .outputs
        .windows
        .iter()
        .map(|o| o.uuid.clone())
        .collect();
    let _ = sender.send((
        EngineCommand::AddSurface {
            name: "Sub-mix".to_string(),
            source: OutputSource::Channels(channels),
        },
        None,
    ));
    frame(&mut app);
    let surface = app
        .build_engine_state()
        .outputs
        .surfaces
        .first()?
        .uuid
        .clone();
    let _ = sender.send((
        EngineCommand::SetOutputTonemap {
            output_uuid: outputs[0].clone(),
            tonemap: Some(TonemapMode::Reinhard),
        },
        None,
    ));
    let _ = sender.send((
        EngineCommand::AssignSurfaceToOutput {
            output_uuid: outputs.get(1)?.clone(),
            surface_uuid: surface,
        },
        None,
    ));
    for output in outputs {
        let _ = sender.send((
            EngineCommand::StopOutput {
                output_uuid: output,
            },
            None,
        ));
    }
    frame(&mut app);
    let state = app.build_engine_state().outputs;
    assert_eq!(state.windows.len(), 2);
    assert!(
        state.windows.iter().all(|o| !o.is_active),
        "both outputs stopped"
    );
    Some(app)
}

/// One frame with the GPU drained.
#[cfg(target_os = "macos")]
fn drained_frame(app: &mut VardaApp) {
    frame(app);
    let _ = app
        .gpu_context()
        .device
        .poll(wgpu::PollType::wait_indefinitely());
}

fn frame(app: &mut VardaApp) {
    app.begin_frame();
    app.render_frame();
}

/// Run `cmd` now and return its result.
fn run(app: &mut VardaApp, cmd: EngineCommand) -> CommandResult {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.command_sender()
        .send((cmd, Some(tx)))
        .expect("the engine takes commands");
    app.process_commands();
    rx.blocking_recv().expect("the command answers")
}

fn drain(app: &VardaApp) {
    let _ = app
        .gpu_context()
        .device
        .poll(wgpu::PollType::wait_indefinitely());
}

/// The large composition's generators, each with a float input to modulate
/// (none for `plasma`).
const GENERATORS: [(&str, &str); 6] = [
    ("gradient", "angle"),
    ("lines", "line_width"),
    ("grid", "rotation"),
    ("checkerboard", "rotation"),
    ("bars", "angle"),
    ("plasma", ""),
];

/// Render frames until `ready` accepts the engine state.
fn settle(
    app: &mut VardaApp,
    what: &str,
    ready: impl Fn(&varda::engine::types::EngineState) -> bool,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
    loop {
        frame(app);
        drain(app);
        if ready(&app.build_engine_state()) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "{what}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Four channels of three shader decks, with an effect on every channel and
/// on the master. Returns the deck UUIDs in channel order.
fn large_composition_decks(app: &mut VardaApp) -> Vec<String> {
    const CHANNEL_EFFECTS: [&str; 4] = ["levels", "kaleidoscope", "hue_shift", "levels"];

    for _ in 0..2 {
        run(app, EngineCommand::AddChannel);
    }
    let channels: Vec<String> = app
        .build_engine_state()
        .mixer
        .channels
        .iter()
        .map(|c| c.uuid.clone())
        .collect();
    assert_eq!(channels.len(), 4);
    for (ci, channel) in channels.iter().enumerate() {
        for di in 0..3 {
            let (shader, _) = GENERATORS[(ci * 3 + di) % GENERATORS.len()];
            run(
                app,
                EngineCommand::AddDeck {
                    channel_uuid: channel.clone(),
                    source: varda::source::SourceConfig::new("Shader").with("name", shader),
                },
            );
        }
        run(
            app,
            EngineCommand::AddEffect {
                target: EffectTarget::Channel(channel.clone()),
                shader_name: CHANNEL_EFFECTS[ci].to_string(),
            },
        );
    }
    run(
        app,
        EngineCommand::AddEffect {
            target: EffectTarget::Master,
            shader_name: "brightness_contrast".to_string(),
        },
    );
    // Deck loads finish on their own thread.
    settle(app, "decks never loaded", |state| {
        let decks: usize = state.mixer.channels.iter().map(|c| c.decks.len()).sum();
        decks == 12 && state.deck_loads.is_empty()
    });
    app.build_engine_state()
        .mixer
        .channels
        .iter()
        .flat_map(|c| c.decks.iter().map(|d| d.uuid.clone()))
        .collect()
}

/// Twelve shader decks across four visible channels, with effects at every
/// level and modulation on decks and shader parameters.
fn large_composition_app() -> Option<VardaApp> {
    use varda::channel::BlendMode;
    const DECK_EFFECTS: [&str; 2] = ["hue_shift", "brightness_contrast"];
    const BLENDS: [BlendMode; 3] = [BlendMode::Normal, BlendMode::Add, BlendMode::Screen];
    const LFO_FREQUENCIES: [f32; 8] = [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9];

    let mut app = varda::testing::headless_app()?;
    let decks = large_composition_decks(&mut app);
    for (i, deck) in decks.iter().enumerate() {
        run(
            &mut app,
            EngineCommand::SetDeckBlendMode {
                deck_uuid: deck.clone(),
                mode: BLENDS[i % BLENDS.len()],
            },
        );
        if i % 2 == 0 {
            run(
                &mut app,
                EngineCommand::AddEffect {
                    target: EffectTarget::Deck(deck.clone()),
                    shader_name: DECK_EFFECTS[(i / 2) % DECK_EFFECTS.len()].to_string(),
                },
            );
        }
    }
    for frequency in LFO_FREQUENCIES {
        run(
            &mut app,
            EngineCommand::AddLfo {
                waveform: LFOWaveform::Sine,
                frequency,
            },
        );
    }
    let sources: Vec<String> = app
        .build_engine_state()
        .modulation
        .sources
        .iter()
        .map(|s| s.uuid.clone())
        .collect();
    assert_eq!(sources.len(), 8);
    for (i, deck) in decks.iter().enumerate() {
        let param = GENERATORS[i % GENERATORS.len()].1;
        let target = if i % 2 == 0 || param.is_empty() {
            format!("deck/{deck}/opacity")
        } else {
            format!("deck/{deck}/param/{param}")
        };
        run(
            &mut app,
            EngineCommand::AssignModulation {
                target,
                source_id: sources[i % sources.len()].clone(),
                amount: 0.2,
            },
        );
    }
    // Effects build off the render thread.
    settle(&mut app, "effects never became ready", |state| {
        let ready = |e: &varda::engine::types::EffectSnapshot| {
            matches!(e.status, varda::engine::value::effect::EffectStatus::Ready)
        };
        state.mixer.master_effects.iter().all(ready)
            && state.mixer.channels.iter().all(|c| {
                c.effects.iter().all(ready) && c.decks.iter().all(|d| d.effects.iter().all(ready))
            })
    });
    for _ in 0..30 {
        frame(&mut app);
        drain(&app);
    }
    Some(app)
}

/// Run `cmd` now and require it to succeed.
#[cfg(target_os = "macos")]
fn ok(app: &mut VardaApp, cmd: EngineCommand) {
    let what = format!("{cmd:?}");
    if let CommandResult::Err { message, .. } = run(app, cmd) {
        panic!("{what}: {message}");
    }
}

/// Two channels more, then two shader decks and one effect on each of the
/// four. Returns the channel UUIDs.
#[cfg(target_os = "macos")]
fn routed_channels(app: &mut VardaApp) -> Vec<String> {
    const CHANNEL_EFFECTS: [&str; 4] = ["levels", "hue_shift", "brightness_contrast", "levels"];

    for _ in 0..2 {
        ok(app, EngineCommand::AddChannel);
    }
    let channels: Vec<String> = app
        .build_engine_state()
        .mixer
        .channels
        .iter()
        .map(|c| c.uuid.clone())
        .collect();
    assert_eq!(channels.len(), 4);
    for (ci, channel) in channels.iter().enumerate() {
        for di in 0..2 {
            let (shader, _) = GENERATORS[(ci * 2 + di) % GENERATORS.len()];
            ok(
                app,
                EngineCommand::AddDeck {
                    channel_uuid: channel.clone(),
                    source: varda::source::SourceConfig::new("Shader").with("name", shader),
                },
            );
        }
        ok(
            app,
            EngineCommand::AddEffect {
                target: EffectTarget::Channel(channel.clone()),
                shader_name: CHANNEL_EFFECTS[ci].to_string(),
            },
        );
    }
    settle(app, "decks never loaded", |state| {
        let decks: usize = state.mixer.channels.iter().map(|c| c.decks.len()).sum();
        decks == 8 && state.deck_loads.is_empty()
    });
    channels
}

/// Eight quads in a four by two grid, fed by the program, two channels, a
/// deck and four sub-mixes, four of them warped. Returns the surface UUIDs.
#[cfg(target_os = "macos")]
fn routed_surfaces(app: &mut VardaApp, channels: &[String]) -> Vec<String> {
    use varda::engine::value::render::OutputSource;
    /// Top-left corner of each quad.
    const ORIGINS: [[f32; 2]; 8] = [
        [0.0, 0.0],
        [0.25, 0.0],
        [0.5, 0.0],
        [0.75, 0.0],
        [0.0, 0.5],
        [0.25, 0.5],
        [0.5, 0.5],
        [0.75, 0.5],
    ];

    let deck = app.build_engine_state().mixer.channels[0].decks[0]
        .uuid
        .clone();
    let pick = |indices: &[usize]| -> Vec<String> {
        indices.iter().map(|&i| channels[i].clone()).collect()
    };
    let sources = [
        OutputSource::Master,
        OutputSource::Channel(channels[0].clone()),
        OutputSource::Channel(channels[1].clone()),
        OutputSource::Channels(pick(&[0, 1])),
        OutputSource::Channels(pick(&[2, 3])),
        OutputSource::Channels(pick(&[0, 2, 3])),
        OutputSource::Deck(deck),
        OutputSource::Channels(pick(&[1, 3])),
    ];
    for (i, (source, [x, y])) in sources.into_iter().zip(ORIGINS).enumerate() {
        ok(
            app,
            EngineCommand::AddPolygonSurface {
                name: format!("Surface {i}"),
                vertices: vec![[x, y], [x + 0.25, y], [x + 0.25, y + 0.5], [x, y + 0.5]],
                source,
            },
        );
    }
    let surfaces: Vec<String> = app
        .build_engine_state()
        .outputs
        .surfaces
        .iter()
        .map(|s| s.uuid.clone())
        .collect();
    assert_eq!(surfaces.len(), 8);
    for i in [1, 5] {
        let [x, y] = ORIGINS[i];
        ok(
            app,
            EngineCommand::SetWarpCorner {
                surface_uuid: surfaces[i].clone(),
                corner_idx: 0,
                position: [x + 0.02, y + 0.03],
            },
        );
    }
    ok(
        app,
        EngineCommand::SetWarpSubdivisions {
            surface_uuid: surfaces[3].clone(),
            cols: 4,
            rows: 4,
        },
    );
    ok(
        app,
        EngineCommand::ConvertWarpToBezier {
            surface_uuid: surfaces[6].clone(),
        },
    );
    surfaces
}

/// Four live Syphon outputs: two showing four surfaces each, one showing all
/// eight, and one showing the program under its own tonemap.
#[cfg(target_os = "macos")]
fn routed_outputs(app: &mut VardaApp, surfaces: &[String]) {
    use varda::engine::value::provider::ProviderConfig;
    use varda::engine::value::render::TonemapMode;

    for i in 0..4 {
        ok(
            app,
            EngineCommand::CreateOutput {
                sink: ProviderConfig::new("syphon_server")
                    .with("server_name", format!("Varda Bench Routed {i}")),
            },
        );
    }
    let outputs: Vec<String> = app
        .build_engine_state()
        .outputs
        .windows
        .iter()
        .map(|o| o.uuid.clone())
        .collect();
    assert_eq!(outputs.len(), 4);
    let assignments: [&[usize]; 3] = [&[0, 1, 2, 3], &[4, 5, 6, 7], &[0, 1, 2, 3, 4, 5, 6, 7]];
    for (output, shown) in outputs.iter().zip(assignments) {
        for &si in shown {
            ok(
                app,
                EngineCommand::AssignSurfaceToOutput {
                    output_uuid: output.clone(),
                    surface_uuid: surfaces[si].clone(),
                },
            );
        }
    }
    ok(
        app,
        EngineCommand::SetOutputTonemap {
            output_uuid: outputs[3].clone(),
            tonemap: Some(TonemapMode::Reinhard),
        },
    );
    for output in &outputs {
        ok(
            app,
            EngineCommand::StartOutput {
                output_uuid: output.clone(),
            },
        );
    }
}

/// Four channels of two shader decks and one effect each, eight surfaces fed
/// by the program, channels, a deck and sub-mixes, and four live outputs.
#[cfg(target_os = "macos")]
fn routed_composition_app() -> Option<VardaApp> {
    use clap::Parser;

    let workspace = varda::testing::temp_workspace();
    let config = varda::app::AppConfig::parse_from([
        "varda",
        "--headless",
        "--no-osc",
        "--no-ndi",
        "--workspace",
        &workspace,
    ]);
    let mut app = varda::testing::headless_app_with(&config)?;
    let channels = routed_channels(&mut app);
    let surfaces = routed_surfaces(&mut app, &channels);
    routed_outputs(&mut app, &surfaces);
    settle(&mut app, "effects never became ready", |state| {
        state.mixer.channels.iter().all(|c| {
            c.effects
                .iter()
                .all(|e| matches!(e.status, varda::engine::value::effect::EffectStatus::Ready))
        })
    });
    for _ in 0..30 {
        frame(&mut app);
        drain(&app);
    }
    let state = app.build_engine_state().outputs;
    assert!(state.windows.iter().all(|o| o.is_active), "outputs live");
    Some(app)
}

/// Time the frame sequence alone, draining the GPU between iterations,
/// untimed. A Syphon output only draws once its last frame has completed, so
/// without the drain it refuses nearly every frame.
fn render_thread(b: &mut criterion::Bencher, app: &mut VardaApp) {
    b.iter_custom(|iters| {
        let mut total = std::time::Duration::ZERO;
        for _ in 0..iters {
            let start = std::time::Instant::now();
            frame(std::hint::black_box(app));
            total += start.elapsed();
            drain(app);
        }
        total
    });
}

/// The four measurements of a composition: render thread alone, one frame
/// through the GPU, eight queued frames, and the state snapshot.
fn bench_composition(c: &mut Criterion, group: &str, app: &mut VardaApp) {
    let mut g = c.benchmark_group(group);
    g.bench_function("render_thread", |b| render_thread(b, app));
    g.bench_function("through_gpu", |b| {
        b.iter(|| {
            frame(std::hint::black_box(app));
            drain(app);
        });
    });
    g.bench_function("burst_of_8", |b| {
        b.iter(|| {
            for _ in 0..8 {
                frame(std::hint::black_box(app));
            }
            drain(app);
        });
    });
    g.bench_function("snapshot", |b| {
        b.iter(|| std::hint::black_box(app.build_engine_state()));
    });
    g.finish();
}

fn bench_large_composition(c: &mut Criterion) {
    let Some(mut app) = large_composition_app() else {
        eprintln!("large_composition: no GPU adapter, skipping");
        return;
    };
    bench_composition(c, "large_composition", &mut app);
}

fn bench_routed_composition(c: &mut Criterion) {
    #[cfg(target_os = "macos")]
    {
        let Some(mut app) = routed_composition_app() else {
            eprintln!("routed_composition: no GPU adapter, skipping");
            return;
        };
        bench_composition(c, "routed_composition", &mut app);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = c;
}

fn bench_headless_frame(c: &mut Criterion) {
    let Some(mut app) = app() else {
        eprintln!("headless_frame: no GPU adapter, skipping");
        return;
    };
    let mut g = c.benchmark_group("headless_frame");
    g.bench_function("default_scene", |b| {
        b.iter(|| frame(std::hint::black_box(&mut app)));
    });
    #[cfg(target_os = "macos")]
    for (name, surface) in [("syphon_output", false), ("syphon_output_surface", true)] {
        if let Some(mut app) = output_app(surface) {
            g.bench_function(name, |b| render_thread(b, &mut app));
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(mut app) = inactive_outputs_app() {
        g.bench_function("inactive_outputs", |b| {
            b.iter(|| drained_frame(std::hint::black_box(&mut app)));
        });
    }
    if let Some(mut heavy) = heavy_modulation_app() {
        g.bench_function("heavy_modulation", |b| {
            b.iter(|| frame(std::hint::black_box(&mut heavy)));
        });
    }
    g.finish();
}

criterion_group!(
    benches,
    bench_headless_frame,
    bench_large_composition,
    bench_routed_composition
);
criterion_main!(benches);
