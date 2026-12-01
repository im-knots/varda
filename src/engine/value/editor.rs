//! Stage editor preferences the engine persists on the GUI's behalf.
//!
//! The engine stores these in `stage.json` and returns them on load without
//! interpreting them.

/// Cosmetic stage editor state. Field names match `stage.json`.
// Independent persisted toggles, one per panel or editor mode.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct EditorPrefs {
    /// Stage editor grid size (normalized).
    pub grid_size: f32,
    /// Snap stage editor edits to the grid.
    pub snap: bool,
    pub library_panel_open: bool,
    pub right_panel_open: bool,
    pub stage_editor_open: bool,
    pub dome_preview_open: bool,
    /// Whether the stage editor shows its 3D dome view.
    pub dome_mode_active: bool,
    /// How the library panel orders shaders.
    #[serde(default)]
    pub library_sort: LibrarySort,
}

/// How the library panel orders shaders.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum LibrarySort {
    /// Under group headings, in group order.
    #[default]
    Groups,
    /// By name, without headings.
    Alphabetical,
}

impl LibrarySort {
    /// The other order.
    #[must_use]
    pub fn toggled(self) -> Self {
        match self {
            Self::Groups => Self::Alphabetical,
            Self::Alphabetical => Self::Groups,
        }
    }
}

impl Default for EditorPrefs {
    fn default() -> Self {
        Self {
            grid_size: 0.05,
            snap: true,
            library_panel_open: false,
            right_panel_open: true,
            stage_editor_open: false,
            dome_preview_open: false,
            dome_mode_active: false,
            library_sort: LibrarySort::Groups,
        }
    }
}
