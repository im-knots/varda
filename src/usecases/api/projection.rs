//! Turns `EngineState` into API response DTOs. No HTTP or axum dependency;
//! the API's counterpart of `usecases::ui::build_ui_data()`.

use crate::app::publish::{PublishedState, StatePublication};
use crate::engine::types::{
    CameraId, ChannelSnapshot, DeckSnapshot, EffectSnapshot, EngineState, ModulationSnapshot,
    MonitorSnapshot, OutputWindowSnapshot, SequenceSnapshot, SurfaceSnapshot,
};
use serde::Serialize;
use std::sync::Arc;
use utoipa::ToSchema;

/// The latest published snapshot, shared rather than copied.
///
/// # Errors
///
/// Returns [`StateReadError::NotInitialized`] if the engine has not published a
/// snapshot yet.
pub fn read_state(publication: &StatePublication) -> Result<Arc<PublishedState>, StateReadError> {
    publication.latest().ok_or(StateReadError::NotInitialized)
}

/// Errors when reading engine state.
#[derive(Debug)]
pub enum StateReadError {
    NotInitialized,
}

// ── Performance projection ──────────────────────────────────────────

#[derive(Serialize, ToSchema)]
pub struct PerformanceResponse {
    pub fps: f32,
    pub frame_count: u64,
    pub target_fps: u32,
}

// ── Scene projections ───────────────────────────────────────────────

#[derive(Serialize)]
pub struct SceneResponse {
    pub channels: Vec<ChannelSnapshot>,
    pub crossfader: f32,
    pub master_effects: Vec<EffectSnapshot>,
    pub active_transition_name: Option<String>,
    pub modulation: ModulationSnapshot,
    pub macros: Vec<crate::macros::Macro>,
    pub sequences: Vec<SequenceSnapshot>,
}

pub fn project_scene(state: &EngineState) -> SceneResponse {
    SceneResponse {
        channels: state.mixer.channels.clone(),
        crossfader: state.mixer.crossfader,
        master_effects: state.mixer.master_effects.clone(),
        active_transition_name: state.mixer.active_transition_name.clone(),
        modulation: state.modulation.clone(),
        macros: state.macros.clone(),
        sequences: state.mixer.sequences.clone(),
    }
}

// ── Stage projections ───────────────────────────────────────────────

#[derive(Serialize)]
pub struct StageResponse {
    pub surfaces: Vec<SurfaceSnapshot>,
    pub outputs: Vec<OutputWindowSnapshot>,
    pub monitors: Vec<MonitorSnapshot>,
}

pub fn project_stage(state: &EngineState) -> StageResponse {
    StageResponse {
        surfaces: state.outputs.surfaces.clone(),
        outputs: state.outputs.windows.clone(),
        monitors: state.outputs.monitors.clone(),
    }
}

// ── Library projections ─────────────────────────────────────────────

#[derive(Serialize, ToSchema)]
pub struct ShaderEntry {
    pub name: String,
    pub index: usize,
    /// Description, credit, version, library group and tags.
    pub info: crate::engine::value::provider::ShaderInfo,
}

impl From<&crate::engine::types::ShaderListing> for ShaderEntry {
    fn from(listing: &crate::engine::types::ShaderListing) -> Self {
        Self {
            name: listing.name.clone(),
            index: listing.index,
            info: (*listing.info).clone(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct TransitionEntry {
    pub name: String,
}

#[derive(Serialize, ToSchema)]
pub struct CameraEntry {
    pub name: String,
    pub id: CameraId,
}

#[derive(Serialize, ToSchema)]
pub struct MonitorEntry {
    pub name: String,
    pub index: usize,
    pub width: u32,
    pub height: u32,
}

// ── Lookup helpers ──────────────────────────────────────────────────

pub fn find_channel<'a>(state: &'a EngineState, uuid: &str) -> Option<&'a ChannelSnapshot> {
    state.mixer.channels.iter().find(|c| c.uuid == uuid)
}

pub fn find_deck<'a>(channel: &'a ChannelSnapshot, uuid: &str) -> Option<&'a DeckSnapshot> {
    channel.decks.iter().find(|d| d.uuid == uuid)
}

pub fn find_surface<'a>(state: &'a EngineState, uuid: &str) -> Option<&'a SurfaceSnapshot> {
    state.outputs.surfaces.iter().find(|s| s.uuid == uuid)
}

pub fn find_output<'a>(state: &'a EngineState, uuid: &str) -> Option<&'a OutputWindowSnapshot> {
    state.outputs.windows.iter().find(|o| o.uuid == uuid)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::engine::types::{
        AudioPassthroughSnapshot, AudioSnapshot, BlendMode, CameraSnapshot, ClockSnapshot,
        ContentMapping, DeckRenderFps, MidiSnapshot, MixerSnapshot, OutputSnapshot, OutputSource,
        RegistrySnapshot, ShaderParamsSnapshot, SurfaceOutputType,
    };
    pub(crate) fn make_test_state() -> EngineState {
        EngineState {
            deck_loads: Vec::new(),
            dome: crate::engine::value::dome::DomeConfig::default(),
            mixer: MixerSnapshot {
                channels: vec![ChannelSnapshot {
                    idx: 0,
                    uuid: "ch-001".into(),
                    name: "Channel A".into(),
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    decks: vec![DeckSnapshot {
                        idx: 0,
                        uuid: "dk-001".into(),
                        name: "Sine".into(),
                        source: crate::engine::value::source::DeckSourceSnapshot {
                            source_type: "Shader".into(),
                            available: true,
                            owns_alpha: false,
                            status: crate::engine::value::provider::ControlStatus::default(),
                        },
                        is_interactive: false,
                        has_depth_prepro: false,
                        depth_prepro_params: None,
                        opacity: 1.0,
                        effective_opacity: 1.0,
                        blend_mode: BlendMode::Normal,
                        solo: false,
                        mute: false,
                        transparent: false,
                        generator: ShaderParamsSnapshot {
                            shader_name: "Sine".into(),
                            params: vec![],
                            columns: vec![],
                        },
                        effects: vec![],
                        auto_transition: None,
                        render_fps: DeckRenderFps::Auto,
                        effective_render_fps: 0.0,
                        render_cost_us: 0.0,
                        gpu_render_cost_us: 0.0,
                        fps: 60.0,
                        source_asleep: false,
                        source_pending: false,
                        running_analyzers: vec![],
                    }],
                    effects: vec![],
                    render_time_ms: 0.5,
                    active_deck_count: 1,
                }],
                crossfader: 0.5,
                auto_crossfade_active: false,
                auto_crossfade_progress: 0.0,
                master_effects: vec![],
                active_transition_name: None,
                transition_names: vec!["Dissolve".into()],
                sequences: vec![],
                tonemap_mode: crate::renderer::tonemap::TonemapMode::default(),
                active_lut: None,
                look_lut: None,
            },
            audio: AudioSnapshot {
                level: 0.0,
                bass: 0.0,
                mid: 0.0,
                treble: 0.0,
                bpm: Some(120.0),
                beat_phase: 0.0,
                enabled: true,
                devices: vec![],
                fft: vec![],
                sample_rate: 48000.0,
            },
            modulation: ModulationSnapshot {
                sources: vec![],
                current_values: std::collections::HashMap::default(),
                assignments: std::collections::HashMap::default(),
            },
            outputs: OutputSnapshot {
                windows: vec![OutputWindowSnapshot {
                    uuid: "out-001".into(),
                    name: "Output 1".into(),
                    sink: crate::engine::types::OutputSinkSnapshot {
                        type_id: "display".into(),
                        label: "HDMI-1".into(),
                        available: true,
                        startable: false,
                        status: crate::engine::value::provider::ControlStatus::default(),
                    },
                    is_active: false,
                    unassigned: crate::engine::value::render::Unassigned::Stage,
                    surface_assignments: vec![],
                    calibration_mode: crate::renderer::context::CalibrationMode::Off,
                    presentation_request:
                        crate::engine::value::render::PresentationRequest::default(),
                    tonemap_override: None,
                    edge_blend_mode: crate::engine::value::render::EdgeBlendMode::default(),
                    edge_blend: crate::engine::value::render::EdgeBlendConfig::default(),
                    rotation: crate::engine::value::render::OutputRotation::default(),
                    active_seconds: 0.0,
                    width: 1920,
                    height: 1080,

                    resolved_presentation:
                        crate::engine::value::render::ResolvedPresentation::default(),
                    mode_availability: vec![crate::engine::value::render::ModeAvailability {
                        mode: crate::engine::value::render::PresentationMode::Sdr8,
                        blocked: None,
                    }],
                    audio_passthrough: None,
                    delivery: None,
                }],
                surfaces: vec![SurfaceSnapshot {
                    uuid: "srf-001".into(),
                    name: "Main".into(),
                    vertices: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    extra_contours: vec![],
                    source: OutputSource::Master,
                    content_mapping: ContentMapping::Fill,
                    output_type: SurfaceOutputType::Projection,
                    circle_hint: None,
                    warp: None,
                    warp_bound: false,
                    path: None,
                    holes: Vec::new(),
                    hole_contours: Vec::new(),
                }],
                monitors: vec![MonitorSnapshot {
                    name: "HDMI-1".into(),
                    index: 0,
                    width: 1920,
                    height: 1080,
                }],
            },
            registry: RegistrySnapshot {
                generators: std::sync::Arc::new(vec![crate::engine::types::ShaderListing::bare(
                    "Sine", 0,
                )]),
                filters: std::sync::Arc::new(vec![crate::engine::types::ShaderListing::bare(
                    "Blur", 0,
                )]),
                shader_count: 2,
            },
            midi: MidiSnapshot {
                devices: vec![],
                mappings: vec![],
                learn_active: false,
                learn_target: None,
            },
            cameras: CameraSnapshot {
                devices: vec![("FaceTime".into(), 0u32)],
            },
            transport: crate::engine::types::TransportSnapshot::default(),
            timecode: crate::engine::types::TimecodeSnapshot::default(),
            arrangement: None,
            clock: ClockSnapshot {
                bpm: Some(120.0),
                beat_phase: 0.0,
                source_label: "Audio".into(),
                device_name: None,
                active: true,
                detected_midi_sources: vec![],
                osc_active: false,
                osc_bpm: None,
                audio_bpm: Some(120.0),
                preference_label: "Auto".into(),
                preference_force_device_id: None,
                manual_bpm: None,
                audio_tempo_range: crate::audio::TempoRange::default(),
                beat_followers: 0,
            },
            fps: 60.0,
            frame_count: 100,
            target_fps: 60,
            sinks: std::sync::Arc::default(),
            sources: std::sync::Arc::new(vec![
                crate::engine::value::provider::ProviderTypeSnapshot {
                    library_group: None,
                    type_id: "Ndi".into(),
                    label: "NDI".into(),
                    icon: String::new(),
                    available: true,
                    unavailable_reason: None,
                    listed: true,
                    params: vec![],
                    library: crate::engine::value::provider::LibrarySection {
                        entries: vec![crate::engine::value::provider::LibraryEntry::new(
                            "OBS",
                            crate::engine::value::source::SourceConfig::new("Ndi")
                                .with("name", "OBS"),
                        )],
                        rescan: true,
                        ..Default::default()
                    },
                },
            ]),
            analyzers: vec![],
            macros: vec![],
            can_undo: false,
            can_redo: false,
            keymap: crate::engine::types::KeymapSnapshot::default(),
            presets: crate::engine::types::PresetsSnapshot::default(),
            notifications: Vec::new(),
            clipboard: None,
            render: crate::engine::types::RenderSnapshot::default(),
            system: crate::engine::types::SystemSnapshot::default(),
        }
    }

    #[test]
    fn test_read_state_not_initialized() {
        assert!(matches!(
            read_state(&StatePublication::default()),
            Err(StateReadError::NotInitialized)
        ));
    }

    #[test]
    fn test_read_state_returns_the_published_snapshot() {
        let publication = StatePublication::with_state(make_test_state());
        let result = read_state(&publication).unwrap();
        assert!((result.fps - 60.0).abs() < 1e-5);
    }

    #[test]
    fn test_project_scene() {
        let state = make_test_state();
        let scene = project_scene(&state);
        assert_eq!(scene.channels.len(), 1);
        assert!((scene.crossfader - 0.5).abs() < 1e-5);
        assert_eq!(scene.channels[0].uuid, "ch-001");
    }

    #[test]
    fn test_project_stage() {
        let state = make_test_state();
        let projected = project_stage(&state);
        assert_eq!(projected.surfaces.len(), 1);
        assert_eq!(projected.outputs.len(), 1);
        assert_eq!(projected.monitors.len(), 1);
    }

    #[test]
    fn test_find_channel() {
        let state = make_test_state();
        assert!(find_channel(&state, "ch-001").is_some());
        assert!(find_channel(&state, "nonexistent").is_none());
    }

    #[test]
    fn test_find_deck() {
        let state = make_test_state();
        let ch = find_channel(&state, "ch-001").unwrap();
        assert!(find_deck(ch, "dk-001").is_some());
        assert!(find_deck(ch, "nonexistent").is_none());
    }

    #[test]
    fn test_find_surface() {
        let state = make_test_state();
        assert!(find_surface(&state, "srf-001").is_some());
        assert!(find_surface(&state, "nonexistent").is_none());
    }

    #[test]
    fn test_find_output() {
        let state = make_test_state();
        assert!(find_output(&state, "out-001").is_some());
        assert!(find_output(&state, "nonexistent").is_none());
    }

    /// The output snapshot exposes the audio device (via `target`) and
    /// passthrough health, as the GUI shows.
    #[test]
    fn test_output_snapshot_exposes_audio_passthrough() {
        let snap = OutputWindowSnapshot {
            uuid: "out-rec".into(),
            name: "Rec".into(),
            sink: crate::engine::types::OutputSinkSnapshot {
                type_id: "recording".into(),
                label: "/tmp/out.mp4 (H.264)".into(),
                available: true,
                startable: true,
                status: crate::engine::value::provider::ControlStatus::default(),
            },
            is_active: true,
            unassigned: crate::engine::value::render::Unassigned::Program,
            surface_assignments: vec![],
            calibration_mode: crate::renderer::context::CalibrationMode::Off,
            presentation_request: crate::engine::value::render::PresentationRequest::default(),
            resolved_presentation: crate::engine::value::render::ResolvedPresentation::default(),
            mode_availability: vec![crate::engine::value::render::ModeAvailability {
                mode: crate::engine::value::render::PresentationMode::Sdr8,
                blocked: None,
            }],
            tonemap_override: None,
            edge_blend_mode: crate::engine::value::render::EdgeBlendMode::default(),
            edge_blend: crate::engine::value::render::EdgeBlendConfig::default(),
            rotation: crate::engine::value::render::OutputRotation::default(),
            active_seconds: 0.0,
            width: 1920,
            height: 1080,

            audio_passthrough: Some(AudioPassthroughSnapshot {
                device: "Scarlett 2i2".into(),
                frames_written: 42,
                frames_dropped: 1,
                silence_spliced: 0,
            }),
            delivery: Some(crate::engine::types::DeliveryHealthSnapshot {
                frames_written: 100,
                frames_dropped: 3,
                frames_padded: 2,
            }),
        };
        let v = serde_json::to_value(&snap).unwrap();
        assert_eq!(v["sink"]["type"], "recording");
        assert_eq!(v["is_active"], true);
        assert_eq!(v["audio_passthrough"]["device"], "Scarlett 2i2");
        assert_eq!(v["audio_passthrough"]["frames_written"], 42);
        assert_eq!(v["audio_passthrough"]["frames_dropped"], 1);
        assert_eq!(v["delivery"]["frames_written"], 100);
        assert_eq!(v["delivery"]["frames_dropped"], 3);
        assert_eq!(v["delivery"]["frames_padded"], 2);
    }
}
