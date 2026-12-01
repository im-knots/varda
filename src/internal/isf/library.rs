//! Where a shader is listed in the library: its kind, its group and its tags.
//!
//! `CATEGORIES` has no fixed vocabulary in ISF, so each kind has a fixed list
//! of groups, each with aliases for the names other shader packs use. A
//! shader's group is the first category, in list order, that names one;
//! names that match nothing (type words, provenance such as `Shadertoy`,
//! author tags) are skipped, because packs often put those first.

use super::metadata::ISFMetadata;
use std::borrow::Cow;

/// Which library list a shader belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderKind {
    Generator,
    Effect,
    Transition,
}

impl ShaderKind {
    /// The groups for this kind, in display order. Transitions are not grouped.
    #[must_use]
    pub fn groups(self) -> &'static [ShaderGroup] {
        match self {
            Self::Generator => GENERATOR_GROUPS,
            Self::Effect => EFFECT_GROUPS,
            Self::Transition => &[],
        }
    }
}

/// A named library group and the category names that map onto it.
#[derive(Debug, PartialEq, Eq)]
pub struct ShaderGroup {
    pub name: &'static str,
    /// Lowercase. The group name itself always matches too.
    aliases: &'static [&'static str],
}

impl ShaderGroup {
    fn matches(&self, category: &str) -> bool {
        self.name.eq_ignore_ascii_case(category)
            || self
                .aliases
                .iter()
                .any(|a| a.eq_ignore_ascii_case(category))
    }
}

const fn group(name: &'static str, aliases: &'static [&'static str]) -> ShaderGroup {
    ShaderGroup { name, aliases }
}

/// Effect groups in display order.
pub const EFFECT_GROUPS: &[ShaderGroup] = &[
    group(
        "Color",
        &["color effect", "color adjustment", "image control"],
    ),
    group("Key & Mask", &["keying", "key", "masking", "mask", "matte"]),
    group("Blur", &[]),
    group("Light", &["glow"]),
    group(
        "Distort",
        &[
            "distortion",
            "distortion effect",
            "warp",
            "displace",
            "twist",
            "ripple distortion effect",
        ],
    ),
    group(
        "Transform",
        &[
            "geometry adjustment",
            "geometry",
            "tile effect",
            "kaleidoscope",
            "mirror",
        ],
    ),
    group("Stylize", &["halftone effect", "sharpen", "noise", "edge"]),
    group("Retro", &["film", "vhs"]),
    group("Glitch", &["destruction", "signal", "datamosh"]),
    group("Time", &["feedback", "delay", "trails"]),
    group("Analysis", &["histogram"]),
];

/// Generator groups in display order.
pub const GENERATOR_GROUPS: &[ShaderGroup] = &[
    group(
        "Basic",
        &["color", "test pattern", "gradient", "gradients", "solid"],
    ),
    group(
        "Pattern",
        &[
            "patterns", "geometry", "shapes", "stripes", "grid", "tiles", "voronoi", "lines",
            "circles", "truchet",
        ],
    ),
    group(
        "Noise & Flow",
        &["noise", "perlin", "fbm", "waves", "plasma", "fire", "fluid"],
    ),
    group("Fractal", &["mandelbrot", "julia"]),
    group(
        "3D Worlds",
        &[
            "3d",
            "raymarching",
            "raymarch",
            "raytracing",
            "volumetric",
            "terrain",
            "sdf",
        ],
    ),
    group(
        "Space",
        &[
            "stars",
            "starfield",
            "galaxy",
            "nebula",
            "blackhole",
            "aurora",
        ],
    ),
    group(
        "Simulation",
        &[
            "particles",
            "cellular automata",
            "reaction diffusion",
            "physics",
        ],
    ),
    group(
        "Audio",
        &[
            "audio visualizer",
            "audio reactive",
            "midi visualizer",
            "visualizer",
        ],
    ),
    group("Depth Sensor", &["depth", "kinect"]),
];

/// Heading for shaders that match no group and sit at a library root.
pub const OTHER: &str = "Other";

/// Category names that say which list a shader is in, not what it does.
const TYPE_WORDS: &[&str] = &["generator", "filter", "transition"];

/// A shader's group and tags, resolved once from its header.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grouping {
    /// Index into the kind's group list; `None` for Other or a transition.
    pub group: Option<usize>,
    /// Every category except type words and names of the group itself.
    pub tags: Vec<String>,
}

impl Grouping {
    /// Resolves the group and tags for `categories` under `kind`.
    #[must_use]
    pub fn resolve(kind: ShaderKind, categories: &[String]) -> Self {
        let groups = kind.groups();
        let mut group: Option<usize> = None;
        let mut tags = Vec::new();
        for category in categories {
            let name = category.trim();
            if name.is_empty() || TYPE_WORDS.iter().any(|t| t.eq_ignore_ascii_case(name)) {
                continue;
            }
            match group {
                Some(g) if groups[g].matches(name) => continue,
                None => {
                    if let Some(i) = groups.iter().position(|g| g.matches(name)) {
                        group = Some(i);
                        continue;
                    }
                }
                Some(_) => {}
            }
            tags.push(name.to_string());
        }
        Self { group, tags }
    }
}

/// Where a shader is listed: a named group, plain Other, or a heading for the
/// pack folder it was installed in. Sorts in display order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placement<'a> {
    /// Index into the kind's group list.
    Group(usize),
    Other,
    Folder(&'a str),
}

impl Placement<'_> {
    /// The sub-heading text.
    #[must_use]
    pub fn heading(&self, kind: ShaderKind) -> Cow<'static, str> {
        match self {
            Self::Group(i) => Cow::Borrowed(kind.groups()[*i].name),
            Self::Other => Cow::Borrowed(OTHER),
            Self::Folder(name) => Cow::Owned(format!("📁 {name}")),
        }
    }

    /// Display order: groups, then Other, then folders by name ignoring case.
    #[must_use]
    pub fn sort_key(&self) -> (usize, usize, String) {
        match self {
            Self::Group(i) => (0, *i, String::new()),
            Self::Other => (1, 0, String::new()),
            Self::Folder(name) => (2, 0, name.to_lowercase()),
        }
    }
}

impl ISFMetadata {
    /// The library list this shader belongs to.
    #[must_use]
    pub fn kind(&self) -> ShaderKind {
        if self.is_transition() {
            ShaderKind::Transition
        } else if self.is_generator() {
            ShaderKind::Generator
        } else {
            ShaderKind::Effect
        }
    }

    /// Group and tags from `CATEGORIES`.
    #[must_use]
    pub fn grouping(&self) -> Grouping {
        Grouping::resolve(self.kind(), self.categories.as_deref().unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cats(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| (*s).to_string()).collect()
    }

    fn group_name(kind: ShaderKind, names: &[&str]) -> Option<&'static str> {
        Grouping::resolve(kind, &cats(names))
            .group
            .map(|i| kind.groups()[i].name)
    }

    #[test]
    fn group_comes_from_the_first_category_that_names_one() {
        assert_eq!(
            group_name(ShaderKind::Effect, &["Filter", "Key & Mask"]),
            Some("Key & Mask")
        );
        assert_eq!(
            group_name(ShaderKind::Effect, &["v002", "Blur", "Glitch"]),
            Some("Blur")
        );
        assert_eq!(
            group_name(
                ShaderKind::Generator,
                &["Automatically Converted", "Shadertoy", "Raymarching"]
            ),
            Some("3D Worlds")
        );
    }

    #[test]
    fn aliases_match_ignoring_case() {
        assert_eq!(
            group_name(ShaderKind::Effect, &["COLOR EFFECT"]),
            Some("Color")
        );
        assert_eq!(
            group_name(ShaderKind::Effect, &["masking"]),
            Some("Key & Mask")
        );
        assert_eq!(
            group_name(ShaderKind::Generator, &["kinect"]),
            Some("Depth Sensor")
        );
    }

    /// Vidvox uses the same names for both kinds with different meanings.
    #[test]
    fn aliases_depend_on_kind() {
        assert_eq!(group_name(ShaderKind::Generator, &["Color"]), Some("Basic"));
        assert_eq!(group_name(ShaderKind::Effect, &["Color"]), Some("Color"));
        assert_eq!(
            group_name(ShaderKind::Generator, &["Geometry"]),
            Some("Pattern")
        );
        assert_eq!(
            group_name(ShaderKind::Effect, &["Geometry"]),
            Some("Transform")
        );
    }

    #[test]
    fn unmatched_categories_are_other() {
        assert_eq!(
            group_name(ShaderKind::Effect, &["Utility", "Overlay"]),
            None
        );
        assert_eq!(group_name(ShaderKind::Generator, &[]), None);
        assert_eq!(group_name(ShaderKind::Transition, &["Blur"]), None);
    }

    #[test]
    fn tags_skip_type_words_and_the_group_category() {
        let g = Grouping::resolve(
            ShaderKind::Generator,
            &cats(&["Generator", "Fractal", "3D", " ", "Fractal"]),
        );
        assert_eq!(g.group, Some(3));
        assert_eq!(g.tags, cats(&["3D"]));
    }

    #[test]
    fn placements_sort_groups_then_other_then_folders() {
        let mut placements = vec![
            Placement::Folder("zeta"),
            Placement::Other,
            Placement::Group(4),
            Placement::Folder("Alpha"),
            Placement::Group(0),
        ];
        placements.sort_by_cached_key(Placement::sort_key);
        assert_eq!(
            placements,
            [
                Placement::Group(0),
                Placement::Group(4),
                Placement::Other,
                Placement::Folder("Alpha"),
                Placement::Folder("zeta"),
            ]
        );
    }

    #[test]
    fn headings_name_the_group_other_or_folder() {
        assert_eq!(
            Placement::Group(1).heading(ShaderKind::Effect),
            "Key & Mask"
        );
        assert_eq!(Placement::Other.heading(ShaderKind::Effect), "Other");
        assert_eq!(
            Placement::Folder("Blur").heading(ShaderKind::Effect),
            "📁 Blur"
        );
    }

    #[test]
    fn group_names_are_unique_and_never_other() {
        for kind in [ShaderKind::Generator, ShaderKind::Effect] {
            let groups = kind.groups();
            for (i, g) in groups.iter().enumerate() {
                assert_ne!(g.name, OTHER);
                assert!(
                    groups[..i].iter().all(|h| !h.matches(g.name)),
                    "{} is ambiguous",
                    g.name
                );
                assert!(g.aliases.iter().all(|a| *a == a.to_lowercase()));
            }
        }
    }
}
