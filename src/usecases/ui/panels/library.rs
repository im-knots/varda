//! Library panel.
//!
//! Every deck source type is drawn from the section it publishes: entries,
//! notices, and how to create a deck no entry lists. The panel names no source
//! type.

use super::super::{LibraryDrag, UIActions, UIData};
use crate::engine::EngineCommand;
use crate::engine::types::ShaderListing;
use crate::engine::value::editor::LibrarySort;
use crate::engine::value::provider::{
    ControlKind, LibraryCreate, LibraryEntry, LibraryGroup, LibraryNotice, ProviderTypeSnapshot,
    ShaderInfo,
};
use crate::engine::value::source::SourceConfig;

/// egui memory key carrying the dragged source from the library panel to the
/// deferred drop handler in `panels/dnd.rs`.
pub(crate) const SOURCE_DND_KEY: &str = "__lib_dnd_source";

/// egui memory key holding the search field's text.
const SEARCH_QUERY_KEY: &str = "lib_search_query";

/// egui memory key holding the shader shown in the details footer.
const SELECTED_KEY: &str = "lib_selected_shader";

/// The shader whose details the footer shows. UI-local, like the query.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SelectedShader {
    Generator(String),
    Effect(String),
}

fn selected(ctx: &egui::Context) -> Option<SelectedShader> {
    ctx.data(|d| d.get_temp(egui::Id::new(SELECTED_KEY)))
}

/// Selects `shader`, or closes the footer when it is already selected.
fn toggle_selected(ctx: &egui::Context, shader: SelectedShader) {
    let id = egui::Id::new(SELECTED_KEY);
    ctx.data_mut(|d| {
        if d.get_temp::<SelectedShader>(id).as_ref() == Some(&shader) {
            d.remove::<SelectedShader>(id);
        } else {
            d.insert_temp(id, shader);
        }
    });
    // The footer is laid out before the list, so show the change next frame.
    ctx.request_repaint();
}

/// Adds click sensing to a drag source's row. A drag-only widget starts
/// dragging on press, which swallows clicks; sensing both makes egui wait for
/// movement before it starts the drag.
///
/// While the row is dragged its response belongs to the floating copy on the
/// tooltip layer, and sensing clicks there would put a widget over the drop
/// targets, so a dragged row gets none.
fn row_clicks(ui: &egui::Ui, item_id: egui::Id, drag: &egui::Response) -> Option<egui::Response> {
    (!ui.ctx().is_being_dragged(item_id)).then(|| drag.interact(egui::Sense::click()))
}

/// Toggles the selection on a single click. The second click of a
/// double-click is skipped so a double-click leaves the shader selected.
fn select_on_click(ui: &egui::Ui, clicks: Option<&egui::Response>, shader: SelectedShader) {
    if let Some(clicks) = clicks
        && clicks.clicked()
        && !clicks.double_clicked()
    {
        toggle_selected(ui.ctx(), shader);
    }
}

fn clear_selected(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<SelectedShader>(egui::Id::new(SELECTED_KEY)));
}

/// The selected shader's details, if it is still in the library.
fn selected_info<'a>(
    data: &'a UIData,
    shader: &SelectedShader,
) -> Option<(&'a str, &'a ShaderInfo)> {
    match shader {
        SelectedShader::Effect(name) => data
            .filters
            .iter()
            .find(|f| &f.name == name)
            .map(|f| (f.name.as_str(), &*f.info)),
        SelectedShader::Generator(name) => data
            .sources
            .iter()
            .flat_map(|t| &t.library.entries)
            .find(|e| &e.label == name)
            .and_then(|e| e.info.as_deref().map(|i| (e.label.as_str(), i))),
    }
}

/// The library search query, applied to every section.
///
/// An empty query is inactive and matches everything.
struct LibrarySearch {
    /// Trimmed, lowercased query.
    needle: String,
}

impl LibrarySearch {
    fn new(query: &str) -> Self {
        Self {
            needle: query.trim().to_lowercase(),
        }
    }

    fn is_active(&self) -> bool {
        !self.needle.is_empty()
    }

    /// Case-insensitive substring match.
    fn matches(&self, text: &str) -> bool {
        if !self.is_active() {
            return true;
        }
        if self.needle.is_ascii() {
            // UTF-8 continuation bytes never equal an ASCII byte, so a byte
            // scan is exact for an ASCII needle.
            text.as_bytes()
                .windows(self.needle.len())
                .any(|w| w.eq_ignore_ascii_case(self.needle.as_bytes()))
        } else {
            text.to_lowercase().contains(&self.needle)
        }
    }

    /// A source entry matches on its label, detail line, group heading or,
    /// for a shader, its header details.
    fn matches_entry(&self, entry: &LibraryEntry) -> bool {
        self.matches(&entry.label)
            || entry.detail.as_deref().is_some_and(|d| self.matches(d))
            || entry.group.as_deref().is_some_and(|g| self.matches(g))
            || entry.info.as_deref().is_some_and(|i| self.matches_info(i))
    }

    /// A shader matches on its group, tags, description and credit.
    fn matches_info(&self, info: &ShaderInfo) -> bool {
        self.matches(&info.group)
            || info.tags.iter().any(|t| self.matches(t))
            || info.description.as_deref().is_some_and(|d| self.matches(d))
            || info.credit.as_deref().is_some_and(|c| self.matches(c))
    }

    fn matches_listing(&self, listing: &ShaderListing) -> bool {
        self.matches(&listing.name) || self.matches_info(&listing.info)
    }

    fn match_count(&self, ty: &ProviderTypeSnapshot) -> usize {
        ty.library
            .entries
            .iter()
            .filter(|e| self.matches_entry(e))
            .count()
    }

    /// A section header. While searching, headers open by default under a
    /// separate id, so the user's own open state returns when the query is
    /// cleared.
    fn header(
        &self,
        text: egui::RichText,
        salt: impl std::hash::Hash + std::fmt::Debug,
    ) -> egui::CollapsingHeader {
        let header = egui::CollapsingHeader::new(text);
        if self.is_active() {
            header.id_salt((salt, "search")).default_open(true)
        } else {
            header.id_salt(salt).default_open(false)
        }
    }
}

/// Whether any section has a result for an active search.
fn has_any_match(data: &UIData, search: &LibrarySearch) -> bool {
    data.sources
        .iter()
        .filter(|t| t.listed)
        .any(|t| search.match_count(t) > 0)
        || data.filters.iter().any(|f| search.matches_listing(f))
        || data.deck_presets.iter().any(|n| search.matches(n))
        || data.channel_presets.iter().any(|n| search.matches(n))
}

/// The search field with its clear button. Returns the query.
fn search_bar(ui: &mut egui::Ui, sort: LibrarySort, actions: &mut UIActions) -> String {
    let id = egui::Id::new(SEARCH_QUERY_KEY);
    let mut query: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let alphabetical = sort == LibrarySort::Alphabetical;
            let hover = if alphabetical {
                "Sorted A-Z. Click to sort by group"
            } else {
                "Sorted by group. Click to sort A-Z"
            };
            if ui
                .selectable_label(alphabetical, "A-Z")
                .on_hover_text(hover)
                .clicked()
            {
                actions.session.toggle_library_sort = true;
            }
            if !query.is_empty() && ui.small_button("✕").on_hover_text("Clear search").clicked() {
                query.clear();
            }
            // A fixed id keeps focus when the clear button appears in front
            // of the field and shifts automatic ids.
            let response = ui.add(
                egui::TextEdit::singleline(&mut query)
                    .id(egui::Id::new("lib_search_field"))
                    .hint_text("🔍 Search library")
                    .desired_width(f32::INFINITY),
            );
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                query.clear();
            }
        });
    });
    ui.data_mut(|d| d.insert_temp(id, query.clone()));
    query
}

/// One draggable library row.
///
/// The remove button sits on the right and the label truncates to the
/// remaining width, so a long URL cannot widen the panel. Double-click adds
/// the deck to the first channel.
fn entry_row(
    ui: &mut egui::Ui,
    source_type: &str,
    idx: usize,
    entry: &LibraryEntry,
    data: &UIData,
    actions: &mut UIActions,
) {
    let item_id = egui::Id::new(("lib_source", source_type, idx));
    let shader = entry
        .info
        .is_some()
        .then(|| SelectedShader::Generator(entry.label.clone()));
    let is_selected = shader.is_some() && selected(ui.ctx()) == shader;
    let mut remove = false;
    let mut double_clicked = false;
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if entry.removable {
                remove = ui
                    .small_button("✕")
                    .on_hover_text("Remove from library")
                    .clicked();
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let response = ui
                    .dnd_drag_source(item_id, LibraryDrag::Source(entry.config.clone()), |ui| {
                        if let Some(connected) = entry.connected {
                            let color = if connected {
                                egui::Color32::from_rgb(100, 220, 100)
                            } else {
                                egui::Color32::from_rgb(160, 160, 160)
                            };
                            ui.label(egui::RichText::new("●").color(color));
                        }
                        let mut text = egui::RichText::new(format!("  {}", entry.label)).size(12.0);
                        // Highlights externally credited shaders. If credit does not contain Varda, it is highlighted in blue.
                        let has_varda_credit = entry.info
                            .as_ref()
                            .and_then(|info| info.credit.as_deref())
                            .is_some_and(|credit| credit.contains("Varda VJ"));
                        if !has_varda_credit {
                            if entry.highlight {
                                // Varda's own windows are highlighted so feedback loops are deliberate.
                                text = text.color(egui::Color32::from_rgb(255, 102, 255));
                            }
                            else {
                                if entry.highlight {
                                    // Varda's own windows are highlighted so feedback loops are deliberate.
                                    text = text.color(egui::Color32::from_rgb(255, 102, 255));
                                }
                                text = text.color(egui::Color32::from_rgb(0, 128, 255));
                            }
                        }
                        else {
                            if entry.highlight {
                                // Varda's own windows are highlighted so feedback loops are deliberate.
                                text = text.color(egui::Color32::from_rgb(200, 170, 240));
                            }
                        }
                        if is_selected {
                            text = text.strong();
                            text = text.color(egui::Color32::from_rgb(255, 255, 255));
                        }
                        ui.add(egui::Label::new(text).truncate().selectable(false))
                    })
                    .response;
                if let Some(shader) = shader.clone() {
                    let clicks = row_clicks(ui, item_id, &response);
                    select_on_click(ui, clicks.as_ref(), shader);
                    double_clicked = clicks.is_some_and(|c| c.double_clicked());
                }
                double_clicked |= response.double_clicked();
                let hover = entry.hover.clone().unwrap_or_else(|| {
                    "Drag to a channel to create a deck, or double-click to add to the first channel"
                        .to_string()
                });
                response.on_hover_text(hover);
            });
        });
    });
    if let Some(detail) = &entry.detail {
        ui.label(egui::RichText::new(format!("  {detail}")).size(10.0).weak());
    }
    if ui.ctx().is_being_dragged(item_id) {
        ui.ctx().memory_mut(|mem| {
            mem.data
                .insert_temp(egui::Id::new(SOURCE_DND_KEY), entry.config.clone());
        });
    }
    if double_clicked && let Some(ch) = data.channels.first() {
        actions.commands.push(EngineCommand::AddDeck {
            channel_uuid: ch.uuid.clone(),
            source: entry.config.clone(),
        });
    }
    if remove {
        actions
            .commands
            .push(EngineCommand::RemoveSourceLibraryEntry {
                entry: entry.config.clone(),
            });
    }
}

/// A notice above a section's entries, with the action it offers.
fn notice(ui: &mut egui::Ui, source_type: &str, notice: &LibraryNotice, actions: &mut UIActions) {
    let color = match notice.level.as_str() {
        "error" => egui::Color32::from_rgb(220, 120, 120),
        "warning" => egui::Color32::from_rgb(220, 180, 120),
        _ => ui.visuals().weak_text_color(),
    };
    ui.label(egui::RichText::new(&notice.text).small().color(color));
    if let (Some(label), Some(action)) = (&notice.action_label, &notice.action)
        && ui.small_button(label).clicked()
    {
        actions.commands.push(EngineCommand::SourceLibraryAction {
            source_type: source_type.to_string(),
            action: action.clone(),
        });
    }
}

/// How a user creates a deck that no entry lists: a file picker per channel,
/// or a form whose values become a library entry to drag.
fn create(
    ui: &mut egui::Ui,
    source_type: &str,
    create: &LibraryCreate,
    data: &UIData,
    actions: &mut UIActions,
) {
    match create {
        LibraryCreate::File {
            field,
            extensions,
            label,
        } => {
            ui.label(egui::RichText::new(label).small().weak());
            for ch in &data.channels {
                if ui.button(format!("📁 Load to {}", ch.name)).clicked() {
                    actions.session.open_file_dialog =
                        Some(crate::app::render::FileDialogRequest {
                            target: crate::app::render::FileDialogTarget::AddDecks {
                                source_type: source_type.to_string(),
                                field: field.clone(),
                                channel_uuid: ch.uuid.clone(),
                            },
                            label: label.clone(),
                            extensions: extensions.clone(),
                        });
                }
            }
        }
        LibraryCreate::Entry {
            fields,
            defaults,
            label,
            hint,
        } => {
            let adding_id = ui.id().with(("lib_adding", source_type));
            let values_id = ui.id().with(("lib_form", source_type));
            let adding: bool = ui.data(|d| d.get_temp(adding_id)).unwrap_or(false);
            if !adding {
                if ui.small_button(label).clicked() {
                    ui.data_mut(|d| d.insert_temp(adding_id, true));
                }
                return;
            }
            let mut values: Vec<String> = ui.data(|d| d.get_temp(values_id)).unwrap_or_else(|| {
                fields
                    .iter()
                    .map(|f| {
                        defaults
                            .get(&f.name)
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or_default()
                            .to_string()
                    })
                    .collect()
            });
            for (field, value) in fields.iter().zip(values.iter_mut()) {
                ui.horizontal(|ui| {
                    ui.label(format!("{}:", field.label));
                    match &field.kind {
                        ControlKind::Choice { options } => {
                            egui::ComboBox::from_id_salt((
                                "lib_form_choice",
                                source_type,
                                &field.name,
                            ))
                            .selected_text(
                                options
                                    .iter()
                                    .find(|o| o.eq_ignore_ascii_case(value))
                                    .cloned()
                                    .unwrap_or_else(|| value.clone()),
                            )
                            .width(90.0)
                            .show_ui(ui, |ui| {
                                for option in options {
                                    if ui
                                        .selectable_label(
                                            option.eq_ignore_ascii_case(value),
                                            option,
                                        )
                                        .clicked()
                                    {
                                        value.clone_from(option);
                                    }
                                }
                            });
                        }
                        _ => {
                            ui.add(egui::TextEdit::singleline(value).desired_width(200.0));
                        }
                    }
                });
            }
            if let Some(hint) = hint {
                ui.label(egui::RichText::new(hint).weak().small());
            }
            ui.horizontal(|ui| {
                if ui.small_button("✓ Add").clicked() {
                    let mut entry = SourceConfig::new(source_type);
                    for (field, value) in fields.iter().zip(&values) {
                        entry.set(&field.name, value);
                    }
                    actions
                        .commands
                        .push(EngineCommand::AddSourceLibraryEntry { entry });
                    ui.data_mut(|d| {
                        d.insert_temp(adding_id, false);
                        d.remove::<Vec<String>>(values_id);
                    });
                    return;
                }
                if ui.small_button("✕ Cancel").clicked() {
                    ui.data_mut(|d| {
                        d.insert_temp(adding_id, false);
                        d.remove::<Vec<String>>(values_id);
                    });
                }
            });
            ui.data_mut(|d| d.insert_temp(values_id, values));
        }
    }
}

/// A section's tools above its entries: availability, Rescan, notices and
/// the create form. Returns `false` when the type is unavailable.
fn section_tools(
    ui: &mut egui::Ui,
    ty: &ProviderTypeSnapshot,
    data: &UIData,
    actions: &mut UIActions,
) -> bool {
    let section = &ty.library;
    if !ty.available {
        let reason = ty.unavailable_reason.as_deref().unwrap_or("Unavailable");
        ui.label(egui::RichText::new(reason).small().weak());
        return false;
    }
    if section.rescan || section.note.is_some() {
        ui.horizontal(|ui| {
            if section.rescan && ui.small_button("🔄 Rescan").clicked() {
                actions.commands.push(EngineCommand::SourceLibraryAction {
                    source_type: ty.type_id.clone(),
                    action: "rescan".into(),
                });
            }
            if let Some(note) = &section.note {
                ui.label(egui::RichText::new(note).small().weak());
            }
        });
    }
    for n in &section.notices {
        notice(ui, &ty.type_id, n, actions);
    }
    if let Some(how) = &section.create {
        create(ui, &ty.type_id, how, data, actions);
    }
    if section.entries.is_empty() && section.create.is_none() {
        let hint = if section.rescan {
            "Nothing found — press Rescan"
        } else {
            "Nothing to show"
        };
        ui.label(egui::RichText::new(hint).small().weak());
    }
    true
}

/// One source type's collapsible section. While searching it lists only the
/// matching entries and is skipped when none match.
fn source_section(
    ui: &mut egui::Ui,
    ty: &ProviderTypeSnapshot,
    search: &LibrarySearch,
    data: &UIData,
    actions: &mut UIActions,
) {
    let section = &ty.library;
    let sort = data.library_sort;
    let mut entries: Vec<(usize, &LibraryEntry)> = section
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| search.matches_entry(e))
        .collect();
    // Only shaders change order; other providers keep the order they chose.
    if sort == LibrarySort::Alphabetical && entries.iter().any(|(_, e)| e.info.is_some()) {
        entries.sort_by(|(_, a), (_, b)| by_name(&a.label, &b.label));
    }
    if search.is_active() && entries.is_empty() {
        return;
    }
    let header = if !search.is_active() && entries.is_empty() && section.create.is_some() {
        format!("{} {}", ty.icon, ty.label)
    } else {
        format!("{} {} ({})", ty.icon, ty.label, entries.len())
    };
    search
        .header(
            egui::RichText::new(header).strong(),
            ("lib_source_section", &ty.type_id),
        )
        .show(ui, |ui| {
            if !search.is_active() && !section_tools(ui, ty, data, actions) {
                return;
            }
            // Ungrouped entries first, then each group under its heading, in
            // the order the provider listed them.
            let mut groups: Vec<Option<&str>> = Vec::new();
            for (_, entry) in &entries {
                let group = entry_group(entry, sort);
                if !groups.contains(&group) {
                    groups.push(group);
                }
            }
            groups.sort_by_key(Option::is_some);
            for group in groups {
                let members = entries
                    .iter()
                    .filter(|(_, e)| entry_group(e, sort) == group);
                let Some(heading) = group else {
                    for (idx, entry) in members {
                        entry_row(ui, &ty.type_id, *idx, entry, data, actions);
                    }
                    continue;
                };
                let count = members.clone().count();
                group_heading(ui, search, (&ty.type_id, heading), heading, count, |ui| {
                    for (idx, entry) in members {
                        entry_row(ui, &ty.type_id, *idx, entry, data, actions);
                    }
                });
            }
        });
    ui.add_space(4.0);
}

/// The sub-heading an entry is listed under: its own group, or a shader's
/// library group when sorting by group.
fn entry_group(entry: &LibraryEntry, sort: LibrarySort) -> Option<&str> {
    let shader_group = || {
        entry
            .info
            .as_deref()
            .filter(|_| sort == LibrarySort::Groups)
            .map(|i| i.group.as_str())
    };
    entry
        .group
        .as_deref()
        .or_else(shader_group)
        .filter(|g| !g.is_empty())
}

/// A group sub-heading with its entry count. Starts folded and opens while
/// searching, like the section headers.
fn group_heading(
    ui: &mut egui::Ui,
    search: &LibrarySearch,
    salt: (&str, &str),
    label: &str,
    count: usize,
    body: impl FnOnce(&mut egui::Ui),
) {
    let text = egui::RichText::new(format!("{label} ({count})")).size(12.0);
    search
        .header(text, ("lib_group_heading", salt))
        .show(ui, body);
}

/// Orders names ignoring case, without allocating.
fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    a.chars()
        .flat_map(char::to_lowercase)
        .cmp(b.chars().flat_map(char::to_lowercase))
}

/// One top-level item in the library panel.
#[derive(Debug)]
enum LibraryItem<'a> {
    Source(&'a ProviderTypeSnapshot),
    Effects,
    /// Neighboring types that share a group, under one header.
    Group(&'a LibraryGroup, Vec<&'a ProviderTypeSnapshot>),
}

/// The panel's top level: the first listed type, which registration makes the
/// generators, then effects, then every other listed type in order. Neighbors
/// with the same group share one header.
fn library_layout(sources: &[ProviderTypeSnapshot]) -> Vec<LibraryItem<'_>> {
    let mut items = Vec::new();
    for (i, ty) in sources.iter().filter(|t| t.listed).enumerate() {
        match (&ty.library_group, items.last_mut()) {
            (Some(group), Some(LibraryItem::Group(current, members))) if *current == group => {
                members.push(ty);
            }
            (Some(group), _) => items.push(LibraryItem::Group(group, vec![ty])),
            (None, _) => items.push(LibraryItem::Source(ty)),
        }
        if i == 0 {
            items.push(LibraryItem::Effects);
        }
    }
    if items.is_empty() {
        items.push(LibraryItem::Effects);
    }
    items
}

/// The effects section: every filter shader under its group heading, in
/// library order.
fn effects_section(ui: &mut egui::Ui, search: &LibrarySearch, data: &UIData) {
    let grouped = data.library_sort == LibrarySort::Groups;
    let mut filters: Vec<&ShaderListing> = data
        .filters
        .iter()
        .filter(|f| search.matches_listing(f))
        .collect();
    if !grouped {
        filters.sort_by(|a, b| by_name(&a.name, &b.name));
    }
    if search.is_active() && filters.is_empty() {
        return;
    }
    let selection = selected(ui.ctx());
    let fx_header = egui::RichText::new(format!("🔮 Effects ({})", filters.len())).strong();
    search.header(fx_header, "lib_effects").show(ui, |ui| {
        if !grouped {
            for listing in filters {
                effect_row(ui, listing, selection.as_ref());
            }
            return;
        }
        // Filters arrive in library order, so each group is one run.
        for run in filters.chunk_by(|a, b| a.info.group == b.info.group) {
            let group = run[0].info.group.as_str();
            if group.is_empty() {
                for listing in run {
                    effect_row(ui, listing, selection.as_ref());
                }
                continue;
            }
            group_heading(ui, search, ("effects", group), group, run.len(), |ui| {
                for listing in run {
                    effect_row(ui, listing, selection.as_ref());
                }
            });
        }
    });
    ui.add_space(4.0);
}

/// One effect, dragged onto a deck or channel and clicked for its details.
fn effect_row(ui: &mut egui::Ui, listing: &ShaderListing, selection: Option<&SelectedShader>) {
    let shader = SelectedShader::Effect(listing.name.clone());
    let mut text = egui::RichText::new(format!("  ◇ {}", listing.name)).size(12.0);
    if selection == Some(&shader) {
        text = text.strong();
    }
    let item_id = egui::Id::new(("lib_fx", listing.index));
    let response = ui
        .dnd_drag_source(item_id, LibraryDrag::Effect(listing.index), |ui| {
            ui.add(egui::Label::new(text).selectable(false));
        })
        .response;
    select_on_click(ui, row_clicks(ui, item_id, &response).as_ref(), shader);
    // Store the effect filter index for the deferred drop handler.
    if ui.ctx().is_being_dragged(item_id) {
        ui.ctx().memory_mut(|mem| {
            mem.data
                .insert_temp(egui::Id::new("__lib_dnd_fx_idx"), listing.index);
        });
    }
}

/// The selected shader's details, pinned under the list. Closes itself when
/// the shader leaves the library.
fn details_footer(ui: &mut egui::Ui, data: &UIData) {
    let Some(shader) = selected(ui.ctx()) else {
        return;
    };
    let Some((name, info)) = selected_info(data, &shader) else {
        clear_selected(ui.ctx());
        return;
    };
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(name).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("✕")
                    .on_hover_text("Close details")
                    .clicked()
                {
                    clear_selected(ui.ctx());
                }
            });
        });
        egui::ScrollArea::vertical()
            .id_salt("lib_details")
            .max_height(DETAILS_MAX_HEIGHT)
            .show(ui, |ui| {
                if let Some(description) = &info.description {
                    ui.label(egui::RichText::new(description).size(11.0));
                }
                let line = |ui: &mut egui::Ui, label: &str, value: &str| {
                    ui.label(
                        egui::RichText::new(format!("{label}: {value}"))
                            .size(10.0)
                            .weak(),
                    );
                };
                if let Some(credit) = &info.credit {
                    line(ui, "By", credit);
                }
                if let Some(version) = &info.version {
                    line(ui, "Version", version);
                }
                if !info.group.is_empty() {
                    line(ui, "Group", &info.group);
                }
                if !info.tags.is_empty() {
                    line(ui, "Tags", &info.tags.join(", "));
                }
            });
    });
}

/// Tallest the details footer grows before it scrolls, so a long credit
/// never pushes the list off screen.
const DETAILS_MAX_HEIGHT: f32 = 140.0;

/// A group's header, holding each member type's section. Skipped while
/// searching when no member matches.
fn group_section(
    ui: &mut egui::Ui,
    group: &LibraryGroup,
    members: &[&ProviderTypeSnapshot],
    search: &LibrarySearch,
    data: &UIData,
    actions: &mut UIActions,
) {
    let total: usize = members.iter().map(|t| search.match_count(t)).sum();
    if search.is_active() && total == 0 {
        return;
    }
    let header = egui::RichText::new(format!("{} {} ({total})", group.icon, group.label)).strong();
    search
        .header(header, ("lib_group", &group.label))
        .show(ui, |ui| {
            for ty in members {
                source_section(ui, ty, search, data, actions);
            }
        });
    ui.add_space(4.0);
}

/// Saved deck presets matching the search.
fn deck_presets_section(
    ui: &mut egui::Ui,
    search: &LibrarySearch,
    data: &UIData,
    actions: &mut UIActions,
) {
    let presets: Vec<(usize, &String)> = data
        .deck_presets
        .iter()
        .enumerate()
        .filter(|(_, name)| search.matches(name))
        .collect();
    if presets.is_empty() {
        return;
    }
    let header = egui::RichText::new(format!("💾 Deck Presets ({})", presets.len())).strong();
    search.header(header, "lib_deck_presets").show(ui, |ui| {
        for (idx, name) in presets {
            let item_id = egui::Id::new(("lib_deck_preset", idx));
            let resp = ui
                .dnd_drag_source(item_id, LibraryDrag::DeckPreset(idx), |ui| {
                    ui.label(egui::RichText::new(format!("  ◈ {name}")).size(12.0));
                })
                .response;
            if ui.ctx().is_being_dragged(item_id) {
                ui.ctx().memory_mut(|mem| {
                    mem.data
                        .insert_temp(egui::Id::new("__lib_dnd_deck_preset_idx"), idx);
                });
            }
            if resp.double_clicked()
                && let Some(ch) = data.channels.first()
            {
                actions.commands.push(EngineCommand::LoadDeckPreset {
                    channel_uuid: ch.uuid.clone(),
                    preset_name: name.clone(),
                });
            }
            resp.on_hover_text("Drag to a channel to load this deck preset");
        }
    });
    ui.add_space(4.0);
}

/// Saved channel presets matching the search.
fn channel_presets_section(
    ui: &mut egui::Ui,
    search: &LibrarySearch,
    data: &UIData,
    actions: &mut UIActions,
) {
    let presets: Vec<(usize, &String)> = data
        .channel_presets
        .iter()
        .enumerate()
        .filter(|(_, name)| search.matches(name))
        .collect();
    if presets.is_empty() {
        return;
    }
    let header = egui::RichText::new(format!("💾 Channel Presets ({})", presets.len())).strong();
    search.header(header, "lib_ch_presets").show(ui, |ui| {
        for (idx, name) in presets {
            let item_id = egui::Id::new(("lib_ch_preset", idx));
            let resp = ui
                .dnd_drag_source(item_id, LibraryDrag::ChannelPreset(idx), |ui| {
                    ui.label(egui::RichText::new(format!("  ◈ {name}")).size(12.0));
                })
                .response;
            if ui.ctx().is_being_dragged(item_id) {
                ui.ctx().memory_mut(|mem| {
                    mem.data
                        .insert_temp(egui::Id::new("__lib_dnd_ch_preset_idx"), idx);
                });
            }
            if resp.double_clicked() {
                actions.commands.push(EngineCommand::LoadChannelPreset {
                    target_channel_uuid: None,
                    preset_name: name.clone(),
                });
            }
            resp.on_hover_text("Double-click to add this channel to the mixer");
        }
    });
}

pub(super) fn render_library_panel(ui: &mut egui::Ui, data: &UIData, actions: &mut UIActions) {
    ui.horizontal(|ui| {
        ui.heading("📚 Library");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button("◀")
                .on_hover_text("Close library (L)")
                .clicked()
            {
                actions.session.toggle_library_panel = true;
            }
        });
    });
    let search = LibrarySearch::new(&search_bar(ui, data.library_sort, actions));
    ui.separator();

    // The footer panel reserves its height first, so the list fills the rest.
    if selected(ui.ctx()).is_some() {
        egui::Panel::bottom("library_details")
            .resizable(false)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(0, 4)))
            .show(ui, |ui| details_footer(ui, data));
    }
    library_list(ui, &search, data, actions);
}

fn library_list(ui: &mut egui::Ui, search: &LibrarySearch, data: &UIData, actions: &mut UIActions) {
    egui::ScrollArea::vertical()
        .scroll_source(egui::scroll_area::ScrollSource {
            scroll_bar: true,
            drag: egui::scroll_area::DragScroll::Never,
            mouse_wheel: true,
        })
        .show(ui, |ui| {
            if search.is_active() && !has_any_match(data, search) {
                ui.label(egui::RichText::new("No matches").weak());
                return;
            }
            for item in library_layout(&data.sources) {
                match item {
                    LibraryItem::Source(ty) => source_section(ui, ty, search, data, actions),
                    LibraryItem::Effects => effects_section(ui, search, data),
                    LibraryItem::Group(group, members) => {
                        group_section(ui, group, &members, search, data, actions);
                    }
                }
            }
            deck_presets_section(ui, search, data, actions);
            channel_presets_section(ui, search, data, actions);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::value::provider::LibrarySection;
    use egui_kittest::kittest::Queryable;

    fn source_type(id: &str, group: Option<LibraryGroup>) -> ProviderTypeSnapshot {
        ProviderTypeSnapshot {
            type_id: id.into(),
            label: id.into(),
            icon: String::new(),
            available: true,
            unavailable_reason: None,
            listed: true,
            params: vec![],
            library: LibrarySection::default(),
            library_group: group,
        }
    }

    /// The first type (generators, by registration), then effects, then the
    /// rest in order, with grouped types under one header where their group
    /// starts. Unlisted types are left out.
    #[test]
    fn generators_and_effects_come_first_and_streams_share_a_header() {
        let streams = Some(LibraryGroup::streams());
        let sources = vec![
            source_type("Shader", None),
            source_type("Image", None),
            source_type("Ndi", streams.clone()),
            source_type("Srt", streams.clone()),
            source_type("Html", None),
            source_type("Hidden", None),
        ];
        let mut hidden = sources.clone();
        hidden[5].listed = false;
        let layout: Vec<String> = library_layout(&hidden)
            .iter()
            .map(|item| match item {
                LibraryItem::Source(ty) => ty.type_id.clone(),
                LibraryItem::Effects => "Effects".into(),
                LibraryItem::Group(group, members) => format!(
                    "{}[{}]",
                    group.label,
                    members
                        .iter()
                        .map(|m| m.type_id.as_str())
                        .collect::<Vec<_>>()
                        .join(",")
                ),
            })
            .collect();
        assert_eq!(
            layout,
            [
                "Shader",
                "Effects",
                "Image",
                "Stream Sources[Ndi,Srt]",
                "Html"
            ]
        );
    }

    #[test]
    fn search_matches_case_insensitive_substrings() {
        let search = LibrarySearch::new("  PLas ");
        assert!(search.is_active());
        assert!(search.matches("plasma_wave"));
        assert!(search.matches("Neon Plasma"));
        assert!(!search.matches("tunnel"));
        assert!(!search.matches("pla"));
        assert!(LibrarySearch::new("ÉCRAN").matches("mon écran"));
        assert!(LibrarySearch::new("ab").matches("ü ab"));
    }

    #[test]
    fn empty_search_matches_everything() {
        let search = LibrarySearch::new("   ");
        assert!(!search.is_active());
        assert!(search.matches(""));
        assert!(search.matches("anything"));
    }

    #[test]
    fn entries_match_on_label_detail_or_group() {
        let config = SourceConfig::new("Srt");
        let mut entry = LibraryEntry::new("Main stage", config);
        entry.detail = Some("srt://10.0.0.5:9000".into());
        entry.group = Some("Displays".into());
        assert!(LibrarySearch::new("stage").matches_entry(&entry));
        assert!(LibrarySearch::new("10.0.0").matches_entry(&entry));
        assert!(LibrarySearch::new("display").matches_entry(&entry));
        assert!(!LibrarySearch::new("windows").matches_entry(&entry));
    }

    fn search_fixture() -> UIData {
        let mut data = UIData::test_fixture();
        data.deck_presets = vec!["bass drop".into(), "intro".into()];
        data.channel_presets = vec!["ambient".into()];
        data
    }

    fn search_harness(data: UIData) -> egui_kittest::Harness<'static> {
        let mut actions = UIActions::new();
        egui_kittest::Harness::new_ui(move |ui| {
            render_library_panel(ui, &data, &mut actions);
        })
    }

    fn type_query(harness: &mut egui_kittest::Harness<'static>, query: &str) {
        harness
            .get_by_role(egui::accesskit::Role::TextInput)
            .focus();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::TextInput)
            .type_text(query);
        harness.run();
    }

    /// Typing narrows each section to its matches, opens it, and hides the
    /// sections without one.
    #[test]
    fn search_shows_only_matching_entries_per_section() {
        let mut harness = search_harness(search_fixture());
        harness.run();
        assert!(
            harness
                .query_by_label_contains("test_generator_a")
                .is_none()
        );

        type_query(&mut harness, "generator_b");
        assert!(
            harness
                .query_by_label_contains("test_generator_b")
                .is_some()
        );
        assert!(
            harness
                .query_by_label_contains("test_generator_a")
                .is_none()
        );
        assert!(harness.query_by_label_contains("(1)").is_some());
        assert!(harness.query_by_label_contains("Effects").is_none());
        assert!(harness.query_by_label_contains("Deck Presets").is_none());
    }

    #[test]
    fn search_covers_effects_and_presets() {
        let mut harness = search_harness(search_fixture());
        type_query(&mut harness, "effect");
        assert!(harness.query_by_label_contains("test_effect").is_some());
        assert!(harness.query_by_label_contains("ch_effect").is_some());
        assert!(harness.query_by_label_contains("test_generator").is_none());

        let mut harness = search_harness(search_fixture());
        type_query(&mut harness, "drop");
        assert!(harness.query_by_label_contains("bass drop").is_some());
        assert!(harness.query_by_label_contains("intro").is_none());
        assert!(harness.query_by_label_contains("Channel Presets").is_none());
    }

    #[test]
    fn search_without_results_says_so() {
        let mut harness = search_harness(search_fixture());
        type_query(&mut harness, "zzz");
        assert!(harness.query_by_label("No matches").is_some());
    }

    /// Clearing the query restores the collapsed layout the user had.
    #[test]
    fn clearing_search_restores_closed_sections() {
        let mut harness = search_harness(search_fixture());
        type_query(&mut harness, "generator_b");
        harness.get_by_label("✕").click();
        harness.run();
        assert!(harness.query_by_label("No matches").is_none());
        assert!(
            harness
                .query_by_label_contains("test_generator_b")
                .is_none()
        );
        assert!(harness.query_by_label_contains("Effects").is_some());
    }

    #[test]
    fn escape_clears_search() {
        let mut harness = search_harness(search_fixture());
        type_query(&mut harness, "zzz");
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert!(harness.query_by_label("No matches").is_none());
    }

    fn listing(name: &str, index: usize, group: &str, credit: &str) -> ShaderListing {
        ShaderListing {
            name: name.into(),
            index,
            info: std::sync::Arc::new(ShaderInfo {
                description: Some(format!("{name} does a thing")),
                credit: Some(credit.into()),
                version: None,
                group: group.into(),
                tags: vec!["3D".into()],
            }),
        }
    }

    fn grouped_fixture() -> UIData {
        let mut data = search_fixture();
        data.filters = std::sync::Arc::new(vec![
            listing("curves", 0, "Color", "Varda VJ"),
            listing("chroma_key", 1, "Key & Mask", "Varda VJ"),
            listing("biomine_fx", 2, "Stylize", "ported from Shane"),
        ]);
        data
    }

    /// Effects sit under their group heading, and a group name finds them.
    #[test]
    fn effects_list_under_group_headings() {
        let mut harness = search_harness(grouped_fixture());
        type_query(&mut harness, "key & m");
        assert!(harness.query_by_label("Key & Mask (1)").is_some());
        assert!(harness.query_by_label_contains("chroma_key").is_some());
        assert!(harness.query_by_label_contains("Color (").is_none());
        assert!(harness.query_by_label_contains("curves").is_none());
    }

    /// Groups start folded, open on a click, and fold back after a search.
    #[test]
    fn effect_groups_start_folded() {
        let mut harness = search_harness(grouped_fixture());
        harness.run();
        harness.get_by_label_contains("Effects (").click();
        harness.run();
        assert!(harness.query_by_label("Color (1)").is_some());
        assert!(harness.query_by_label_contains("◇ curves").is_none());

        harness.get_by_label("Color (1)").click();
        harness.run();
        assert!(harness.query_by_label_contains("◇ curves").is_some());
        assert!(harness.query_by_label_contains("◇ chroma_key").is_none());

        type_query(&mut harness, "chroma");
        assert!(harness.query_by_label_contains("◇ chroma_key").is_some());
        harness.get_by_label("✕").click();
        harness.run();
        assert!(harness.query_by_label_contains("◇ chroma_key").is_none());
        assert!(harness.query_by_label_contains("◇ curves").is_some());
    }

    /// Generator rows take their sub-heading from the shader's info.
    #[test]
    fn generators_list_under_their_group() {
        let mut data = grouped_fixture();
        let mut sources = (*data.sources).clone();
        let entry = sources
            .iter_mut()
            .flat_map(|t| t.library.entries.iter_mut())
            .find(|e| e.label == "test_generator_b")
            .expect("fixture generator");
        entry.info = Some(listing("test_generator_b", 0, "Fractal", "Varda VJ").info);
        data.sources = std::sync::Arc::new(sources);
        assert_eq!(
            entry_group(
                data.sources
                    .iter()
                    .flat_map(|t| &t.library.entries)
                    .find(|e| e.label == "test_generator_b")
                    .unwrap(),
                LibrarySort::Groups
            ),
            Some("Fractal")
        );
        let mut harness = search_harness(data);
        type_query(&mut harness, "fractal");
        assert!(harness.query_by_label("Fractal (1)").is_some());
        assert!(
            harness
                .query_by_label_contains("test_generator_b")
                .is_some()
        );
        assert!(
            harness
                .query_by_label_contains("test_generator_a")
                .is_none()
        );
    }

    /// Sorted A-Z, effects list by name with no group headings.
    #[test]
    fn alphabetical_sort_drops_group_headings() {
        let mut data = grouped_fixture();
        data.library_sort = LibrarySort::Alphabetical;
        let mut harness = search_harness(data);
        harness.run();
        harness.get_by_label_contains("Effects (").click();
        harness.run();
        assert!(harness.query_by_label_contains("Color (").is_none());
        assert!(harness.query_by_label_contains("Key & Mask (").is_none());
        let y = |name: &str| harness.get_by_label_contains(name).rect().top();
        assert!(y("◇ biomine_fx") < y("◇ chroma_key"));
        assert!(y("◇ chroma_key") < y("◇ curves"));
    }

    /// A generator keeps no shader heading when sorted A-Z.
    #[test]
    fn alphabetical_sort_ignores_shader_groups() {
        let mut entry = LibraryEntry::new("x", SourceConfig::new("Shader"));
        entry.info = Some(listing("x", 0, "Fractal", "").info);
        assert_eq!(entry_group(&entry, LibrarySort::Groups), Some("Fractal"));
        assert_eq!(entry_group(&entry, LibrarySort::Alphabetical), None);
        entry.group = Some("Devices".into());
        assert_eq!(
            entry_group(&entry, LibrarySort::Alphabetical),
            Some("Devices")
        );
    }

    #[test]
    fn names_order_ignoring_case() {
        assert_eq!(by_name("apple", "Banana"), std::cmp::Ordering::Less);
        assert_eq!(by_name("Zed", "alpha"), std::cmp::Ordering::Greater);
        assert_eq!(by_name("Same", "same"), std::cmp::Ordering::Equal);
    }

    /// The A-Z button beside the search field asks to switch the order.
    #[test]
    fn sort_button_requests_the_other_order() {
        let data = grouped_fixture();
        let mut harness = egui_kittest::Harness::new_ui_state(
            move |ui, toggled: &mut bool| {
                let mut actions = UIActions::new();
                render_library_panel(ui, &data, &mut actions);
                *toggled |= actions.session.toggle_library_sort;
            },
            false,
        );
        harness.run();
        assert!(!*harness.state());
        harness.get_by_label("A-Z").click();
        harness.run();
        assert!(*harness.state());
    }

    #[test]
    fn search_matches_credit_tags_and_description() {
        let mut harness = search_harness(grouped_fixture());
        type_query(&mut harness, "shane");
        assert!(harness.query_by_label_contains("biomine_fx").is_some());
        assert!(harness.query_by_label_contains("curves").is_none());

        let mut harness = search_harness(grouped_fixture());
        type_query(&mut harness, "does a thing");
        assert!(harness.query_by_label_contains("curves").is_some());
    }

    /// A click opens the details footer; a second click on the same shader
    /// closes it.
    #[test]
    fn clicking_a_shader_toggles_its_details() {
        let mut harness = search_harness(grouped_fixture());
        type_query(&mut harness, "curves");
        harness.get_by_label_contains("◇ curves").click();
        harness.run();
        assert!(harness.query_by_label("curves does a thing").is_some());
        assert!(harness.query_by_label("By: Varda VJ").is_some());
        assert!(harness.query_by_label("Group: Color").is_some());
        assert!(harness.query_by_label("Tags: 3D").is_some());
        assert!(harness.query_by_label_contains("Version").is_none());

        harness.get_by_label_contains("◇ curves").click();
        harness.run();
        assert!(harness.query_by_label("curves does a thing").is_none());
    }

    /// Open Effects, then its Color group, which holds `curves`.
    fn open_color_group(harness: &mut egui_kittest::Harness<'static>) {
        harness.get_by_label_contains("Effects (").click();
        harness.run();
        harness.get_by_label("Color (1)").click();
        harness.run();
    }

    #[test]
    fn details_close_button_closes_the_footer() {
        let mut harness = search_harness(grouped_fixture());
        harness.run();
        open_color_group(&mut harness);
        harness.get_by_label_contains("◇ curves").click();
        harness.run();
        assert!(harness.query_by_label("curves does a thing").is_some());
        harness.get_by_label("✕").click();
        harness.run();
        assert!(harness.query_by_label("curves does a thing").is_none());
    }

    /// Rows sense clicks for the details footer, and dragging one still
    /// picks up the effect.
    #[test]
    fn dragging_a_row_still_carries_the_effect() {
        let mut harness = search_harness(grouped_fixture());
        harness.run();
        open_color_group(&mut harness);
        let start = harness.get_by_label_contains("◇ curves").rect().center();
        harness.event(egui::Event::PointerMoved(start));
        harness.event(egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::default(),
        });
        harness.run();
        for dy in [10.0, 20.0, 30.0, 40.0] {
            harness.event(egui::Event::PointerMoved(start + egui::vec2(0.0, dy)));
            harness.run();
        }
        let payload = egui::DragAndDrop::payload::<LibraryDrag>(&harness.ctx);
        assert!(matches!(payload.as_deref(), Some(LibraryDrag::Effect(0))));
        assert!(selected(&harness.ctx).is_none());
    }

    /// A selection whose shader left the library resolves to nothing, which
    /// closes the footer.
    #[test]
    fn selection_of_a_removed_shader_finds_nothing() {
        let data = grouped_fixture();
        assert!(selected_info(&data, &SelectedShader::Effect("curves".into())).is_some());
        assert!(selected_info(&data, &SelectedShader::Effect("gone".into())).is_none());
        assert!(selected_info(&data, &SelectedShader::Generator("curves".into())).is_none());
    }

    #[test]
    fn render_library_panel_smoke() {
        let data = UIData::test_fixture();
        let mut actions = UIActions::new();
        let _harness = egui_kittest::Harness::new_ui(|ui| {
            render_library_panel(ui, &data, &mut actions);
        });
    }

    #[test]
    fn render_library_panel_smoke_empty() {
        let mut data = UIData::test_fixture();
        data.sources = std::sync::Arc::default();
        data.filters = std::sync::Arc::default();
        let mut actions = UIActions::new();
        let _harness = egui_kittest::Harness::new_ui(|ui| {
            render_library_panel(ui, &data, &mut actions);
        });
    }
}
