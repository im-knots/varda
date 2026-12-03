//! `--display [OUTPUT=]MONITOR`: point display outputs at monitors for this
//! session only.
//!
//! The override is applied after every workspace load and never saved. A
//! retargeted output is written back with the target it was loaded with, unless
//! someone moved it to another monitor during the session, and an output the
//! flag added is left out of the save.

use crate::output::SinkConfig;
use crate::output::window::DISPLAY;
use crate::scene::OutputConfig;

/// One `--display` flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayRequest {
    /// The output to point, by name. `None` means the stage's only display.
    pub output: Option<String>,
    pub monitor: String,
}

impl std::str::FromStr for DisplayRequest {
    type Err = String;

    /// `MONITOR` or `OUTPUT=MONITOR`. Split at the last `=`, since monitor
    /// names do not contain one.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (output, monitor) = match s.rsplit_once('=') {
            Some((output, monitor)) => (Some(output.trim()), monitor.trim()),
            None => (None, s.trim()),
        };
        if monitor.is_empty() {
            return Err("expected MONITOR or OUTPUT=MONITOR".into());
        }
        if output == Some("") {
            return Err("the output name before '=' is empty".into());
        }
        Ok(Self {
            output: output.map(str::to_string),
            monitor: monitor.to_string(),
        })
    }
}

/// What a set of requests does to the loaded stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// Point the output with this UUID at the monitor.
    Retarget { uuid: String, monitor: String },
    /// Add a display on the monitor; the stage has none.
    Add { monitor: String },
}

/// The facts about a loaded output the plan needs.
pub(crate) struct OutputFacts<'a> {
    pub uuid: &'a str,
    pub name: &'a str,
    pub is_display: bool,
}

/// Work out the steps, or why a request cannot be met. A request with an
/// error is skipped; the rest still apply.
pub(crate) fn plan(
    requests: &[DisplayRequest],
    outputs: &[OutputFacts],
) -> (Vec<Step>, Vec<String>) {
    let mut steps = Vec::new();
    let mut errors = Vec::new();
    let bare = requests.iter().filter(|r| r.output.is_none()).count();
    for request in requests {
        let step = match &request.output {
            Some(name) => named_step(name, &request.monitor, outputs),
            None if bare > 1 => Err(format!(
                "--display {}: only one --display may leave out the output name",
                request.monitor
            )),
            None => bare_step(&request.monitor, outputs),
        };
        match step {
            Ok(step) => steps.push(step),
            Err(e) => errors.push(e),
        }
    }
    let mut seen = std::collections::HashSet::new();
    steps.retain(|step| match step {
        Step::Retarget { uuid, monitor } if !seen.insert(uuid.clone()) => {
            errors.push(format!(
                "--display {monitor}: that output is already pointed by another --display"
            ));
            false
        }
        _ => true,
    });
    (steps, errors)
}

fn named_step(name: &str, monitor: &str, outputs: &[OutputFacts]) -> Result<Step, String> {
    let mut matches = outputs.iter().filter(|o| o.name == name);
    match (matches.next(), matches.next()) {
        (Some(output), None) => Ok(Step::Retarget {
            uuid: output.uuid.to_string(),
            monitor: monitor.to_string(),
        }),
        (Some(_), Some(_)) => Err(format!(
            "--display {name}={monitor}: more than one output is named '{name}'"
        )),
        (None, _) => Err(format!(
            "--display {name}={monitor}: no output is named '{name}' (outputs: {})",
            names(outputs.iter())
        )),
    }
}

fn bare_step(monitor: &str, outputs: &[OutputFacts]) -> Result<Step, String> {
    let displays: Vec<&OutputFacts> = outputs.iter().filter(|o| o.is_display).collect();
    match displays.as_slice() {
        [] => Ok(Step::Add {
            monitor: monitor.to_string(),
        }),
        [only] => Ok(Step::Retarget {
            uuid: only.uuid.to_string(),
            monitor: monitor.to_string(),
        }),
        several => Err(format!(
            "--display {monitor}: the stage has several displays ({}), so name one as OUTPUT={monitor}",
            names(several.iter().copied())
        )),
    }
}

fn names<'a>(outputs: impl Iterator<Item = &'a OutputFacts<'a>>) -> String {
    let list: Vec<String> = outputs.map(|o| format!("'{}'", o.name)).collect();
    if list.is_empty() {
        "none".into()
    } else {
        list.join(", ")
    }
}

/// The target that shows `monitor`, from an output's current target.
pub(crate) fn display_target(current: &SinkConfig, monitor: &str) -> SinkConfig {
    let mut target = if current.type_id() == DISPLAY {
        current.clone()
    } else {
        SinkConfig::new(DISPLAY)
    };
    target.set("name", monitor);
    target
}

/// What this session changed, so the save can undo it.
#[derive(Debug, Default)]
pub(crate) struct DisplayOverrides {
    requests: Vec<DisplayRequest>,
    /// Retargeted outputs: UUID, the target loaded from the file, and the
    /// monitor the flag chose.
    retargeted: Vec<(String, SinkConfig, String)>,
    /// UUIDs of outputs the flag added.
    added: Vec<String>,
}

impl DisplayOverrides {
    pub(crate) fn new(requests: Vec<DisplayRequest>) -> Self {
        Self {
            requests,
            ..Self::default()
        }
    }

    pub(crate) fn requests(&self) -> &[DisplayRequest] {
        &self.requests
    }

    /// Forget the last load's changes; the next load rebuilds them.
    pub(crate) fn reset(&mut self) {
        self.retargeted.clear();
        self.added.clear();
    }

    pub(crate) fn record_retarget(&mut self, uuid: String, loaded: SinkConfig, monitor: String) {
        self.retargeted.push((uuid, loaded, monitor));
    }

    pub(crate) fn record_added(&mut self, uuid: String) {
        self.added.push(uuid);
    }

    /// Rewrite the outputs about to be saved as if the flags were not given.
    pub(crate) fn restore_for_save(&self, outputs: &mut Vec<OutputConfig>) {
        outputs.retain(|o| !self.added.contains(&o.uuid));
        for output in outputs {
            let Some((_, loaded, monitor)) = self
                .retargeted
                .iter()
                .find(|(uuid, _, _)| *uuid == output.uuid)
            else {
                continue;
            };
            let still_on_flag_monitor = output.target.type_id() == DISPLAY
                && output.target.str("name") == Some(monitor.as_str());
            if still_on_flag_monitor {
                output.target = loaded.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(s: &str) -> DisplayRequest {
        s.parse().unwrap()
    }

    fn facts<'a>(list: &'a [(&'a str, &'a str, bool)]) -> Vec<OutputFacts<'a>> {
        list.iter()
            .map(|(uuid, name, is_display)| OutputFacts {
                uuid,
                name,
                is_display: *is_display,
            })
            .collect()
    }

    fn retarget(uuid: &str, monitor: &str) -> Step {
        Step::Retarget {
            uuid: uuid.into(),
            monitor: monitor.into(),
        }
    }

    #[test]
    fn a_request_names_a_monitor_and_maybe_an_output() {
        assert_eq!(
            req("DP-1"),
            DisplayRequest {
                output: None,
                monitor: "DP-1".into()
            }
        );
        assert_eq!(
            req("CRT wall=DP-1"),
            DisplayRequest {
                output: Some("CRT wall".into()),
                monitor: "DP-1".into()
            }
        );
        assert!("".parse::<DisplayRequest>().is_err());
        assert!("CRT wall=".parse::<DisplayRequest>().is_err());
        assert!("=DP-1".parse::<DisplayRequest>().is_err());
    }

    #[test]
    fn a_bare_request_points_the_only_display() {
        let outputs = facts(&[("a", "NDI", false), ("b", "Wall", true)]);
        let (steps, errors) = plan(&[req("DP-1")], &outputs);
        assert_eq!(steps, [retarget("b", "DP-1")]);
        assert_eq!(errors.len(), 0);
    }

    #[test]
    fn a_bare_request_adds_a_display_when_there_is_none() {
        let outputs = facts(&[("a", "NDI", false)]);
        let (steps, errors) = plan(&[req("DP-1")], &outputs);
        assert_eq!(
            steps,
            [Step::Add {
                monitor: "DP-1".into()
            }]
        );
        assert_eq!(errors.len(), 0);
    }

    #[test]
    fn a_bare_request_refuses_to_guess_between_displays() {
        let outputs = facts(&[("a", "Left", true), ("b", "Right", true)]);
        let (steps, errors) = plan(&[req("DP-1")], &outputs);
        assert_eq!(steps.len(), 0);
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("'Left', 'Right'"), "{}", errors[0]);
    }

    #[test]
    fn named_requests_point_each_output() {
        let outputs = facts(&[("a", "Left", true), ("b", "Right", false)]);
        let (steps, errors) = plan(&[req("Left=DP-1"), req("Right=DP-2")], &outputs);
        assert_eq!(steps, [retarget("a", "DP-1"), retarget("b", "DP-2")]);
        assert_eq!(errors.len(), 0);
    }

    #[test]
    fn bad_requests_are_reported_and_the_rest_apply() {
        let outputs = facts(&[
            ("a", "Left", true),
            ("b", "Left", true),
            ("c", "Right", true),
        ]);
        let (steps, errors) = plan(
            &[
                req("Left=DP-1"),
                req("Nope=DP-1"),
                req("Right=DP-2"),
                req("Right=DP-3"),
            ],
            &outputs,
        );
        assert_eq!(steps, [retarget("c", "DP-2")]);
        assert_eq!(errors.len(), 3, "{errors:?}");
    }

    #[test]
    fn two_bare_requests_are_both_refused() {
        let outputs = facts(&[("a", "Wall", true)]);
        let (steps, errors) = plan(&[req("DP-1"), req("DP-2")], &outputs);
        assert_eq!(steps.len(), 0);
        assert_eq!(errors.len(), 2);
    }

    #[test]
    fn a_window_becomes_a_display_and_a_display_keeps_its_other_settings() {
        let window = SinkConfig::new(crate::output::window::WINDOWED).with("size", [640, 480]);
        assert_eq!(
            display_target(&window, "DP-1"),
            SinkConfig::new(DISPLAY).with("name", "DP-1")
        );
        let display = SinkConfig::new(DISPLAY)
            .with("name", "HDMI-1")
            .with("size", [640, 480]);
        let target = display_target(&display, "DP-1");
        assert_eq!(target.str("name"), Some("DP-1"));
        assert!(target.get("size").is_some());
    }

    fn output(uuid: &str, target: SinkConfig) -> OutputConfig {
        let mut config = OutputConfig::for_sink(target);
        config.uuid = uuid.into();
        config
    }

    #[test]
    fn the_save_writes_the_stage_as_loaded() {
        let loaded = SinkConfig::new(DISPLAY).with("name", "HDMI-1");
        let mut overrides = DisplayOverrides::default();
        overrides.record_retarget("a".into(), loaded.clone(), "DP-1".into());
        overrides.record_added("b".into());
        let mut outputs = vec![
            output("a", SinkConfig::new(DISPLAY).with("name", "DP-1")),
            output("b", SinkConfig::new(DISPLAY).with("name", "DP-2")),
            output("c", SinkConfig::new("ndi")),
        ];
        overrides.restore_for_save(&mut outputs);
        let uuids: Vec<&str> = outputs.iter().map(|o| o.uuid.as_str()).collect();
        assert_eq!(uuids, ["a", "c"]);
        assert_eq!(outputs[0].target, loaded);
    }

    #[test]
    fn the_save_keeps_a_monitor_chosen_during_the_session() {
        let mut overrides = DisplayOverrides::default();
        overrides.record_retarget(
            "a".into(),
            SinkConfig::new(DISPLAY).with("name", "HDMI-1"),
            "DP-1".into(),
        );
        let moved = SinkConfig::new(DISPLAY).with("name", "DP-3");
        let mut outputs = vec![output("a", moved.clone())];
        overrides.restore_for_save(&mut outputs);
        assert_eq!(outputs[0].target, moved);
    }
}
