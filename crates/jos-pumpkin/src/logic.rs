//! Pure helpers for facing IO, item filters, and detector compare.
//!
//! Host-free so unit tests can lock RS2-ish rules without a World.

use jos_resource::FilterMode;

/// Filter ghost slots in importer / exporter / interface / constructor / destructor GUIs.
pub const FILTER_SLOTS: usize = 9;
/// Chest slot for allow/block paper (Generic9x3).
pub const FILTER_MODE_SLOT: usize = 9;
/// Disk Interface disk slots (RS2: 3).
pub const DISK_INTERFACE_SLOTS: usize = 3;

/// Detector compare (RS2 `DetectorMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompareMode {
    /// Stored == amount.
    Equal,
    /// Stored > amount.
    Greater,
    /// Stored < amount.
    Less,
    /// Stored >= amount.
    #[default]
    GreaterEqual,
    /// Stored <= amount.
    LessEqual,
}

impl CompareMode {
    /// Cycle order used by the detector GUI.
    pub const ALL: [Self; 5] = [
        Self::GreaterEqual,
        Self::Greater,
        Self::Equal,
        Self::Less,
        Self::LessEqual,
    ];

    /// Next mode in [`Self::ALL`].
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::GreaterEqual => Self::Greater,
            Self::Greater => Self::Equal,
            Self::Equal => Self::Less,
            Self::Less => Self::LessEqual,
            Self::LessEqual => Self::GreaterEqual,
        }
    }

    /// Stable token for NBT.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Equal => "=",
            Self::Greater => ">",
            Self::Less => "<",
            Self::GreaterEqual => ">=",
            Self::LessEqual => "<=",
        }
    }

    /// Parse [`Self::as_str`]; unknown → [`Self::GreaterEqual`].
    #[must_use]
    pub fn parse(s: &str) -> Self {
        match s {
            "=" => Self::Equal,
            ">" => Self::Greater,
            "<" => Self::Less,
            ">=" => Self::GreaterEqual,
            "<=" => Self::LessEqual,
            _ => Self::GreaterEqual,
        }
    }

    /// Whether `stored` satisfies this mode against `amount`.
    #[must_use]
    pub const fn matches(self, stored: i64, amount: i64) -> bool {
        match self {
            Self::Equal => stored == amount,
            Self::Greater => stored > amount,
            Self::Less => stored < amount,
            Self::GreaterEqual => stored >= amount,
            Self::LessEqual => stored <= amount,
        }
    }
}

/// Block-state `facing` → neighbour offset (Minecraft: north = -Z).
#[must_use]
pub fn facing_offset(facing: &str) -> Option<(i32, i32, i32)> {
    match facing {
        "down" => Some((0, -1, 0)),
        "up" => Some((0, 1, 0)),
        "north" => Some((0, 0, -1)),
        "south" => Some((0, 0, 1)),
        "west" => Some((-1, 0, 0)),
        "east" => Some((1, 0, 0)),
        _ => None,
    }
}

/// `facing` property from a block-state property list.
#[must_use]
pub fn facing_from_props(props: &[(String, String)]) -> Option<&str> {
    props
        .iter()
        .find(|(k, _)| k == "facing")
        .map(|(_, v)| v.as_str())
}

/// RS2 `Filter.isAllowed`: empty block-list = all; empty allow-list = none.
#[must_use]
pub fn filter_allows(filters: &[String], mode: FilterMode, resource: &str) -> bool {
    let listed = filters.iter().any(|f| f == resource);
    match mode {
        FilterMode::Block => !listed,
        FilterMode::Allow => listed,
    }
}

/// Cycle allow ↔ block (filter GUI paper).
#[must_use]
pub const fn next_filter_mode(mode: FilterMode) -> FilterMode {
    match mode {
        FilterMode::Block => FilterMode::Allow,
        FilterMode::Allow => FilterMode::Block,
    }
}

/// NBT token for [`FilterMode`].
#[must_use]
pub const fn filter_mode_token(mode: FilterMode) -> &'static str {
    match mode {
        FilterMode::Allow => "allow",
        FilterMode::Block => "block",
    }
}

/// Parse [`filter_mode_token`]; unknown → block (empty = all).
#[must_use]
pub fn parse_filter_mode(s: &str) -> FilterMode {
    match s {
        "allow" => FilterMode::Allow,
        _ => FilterMode::Block,
    }
}

/// Compact filter list (drop empty ghost slots) for [`filter_allows`].
#[must_use]
pub fn compact_filters(slots: &[Option<String>]) -> Vec<String> {
    slots.iter().filter_map(Clone::clone).collect()
}

/// True when `path` uses a 6-way cable-attachment `facing` (IO on that face only).
#[must_use]
pub fn is_attachment(path: &str) -> bool {
    matches!(
        path,
        "importer" | "exporter" | "external_storage" | "constructor" | "destructor"
    )
}

/// True when `path` has a filter GUI.
#[must_use]
pub fn has_filter_gui(path: &str) -> bool {
    matches!(
        path,
        "importer"
            | "exporter"
            | "interface"
            | "external_storage"
            | "constructor"
            | "destructor"
            | "detector"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_matches_minecraft_axes() {
        assert_eq!(facing_offset("north"), Some((0, 0, -1)));
        assert_eq!(facing_offset("south"), Some((0, 0, 1)));
        assert_eq!(facing_offset("west"), Some((-1, 0, 0)));
        assert_eq!(facing_offset("east"), Some((1, 0, 0)));
        assert_eq!(facing_offset("up"), Some((0, 1, 0)));
        assert_eq!(facing_offset("down"), Some((0, -1, 0)));
        assert_eq!(facing_offset("sideways"), None);
    }

    #[test]
    fn facing_from_props_reads_facing_only() {
        let props = vec![
            ("waterlogged".into(), "false".into()),
            ("facing".into(), "east".into()),
        ];
        assert_eq!(facing_from_props(&props), Some("east"));
        assert_eq!(facing_from_props(&[]), None);
    }

    #[test]
    fn empty_blocklist_allows_all_allowlist_is_exclusive() {
        assert!(filter_allows(&[], FilterMode::Block, "minecraft:dirt"));
        assert!(!filter_allows(&[], FilterMode::Allow, "minecraft:dirt"));
        assert!(filter_allows(
            &["minecraft:dirt".into()],
            FilterMode::Allow,
            "minecraft:dirt"
        ));
        assert!(!filter_allows(
            &["minecraft:dirt".into()],
            FilterMode::Allow,
            "minecraft:stone"
        ));
        assert!(!filter_allows(
            &["minecraft:dirt".into()],
            FilterMode::Block,
            "minecraft:dirt"
        ));
        assert!(filter_allows(
            &["minecraft:dirt".into()],
            FilterMode::Block,
            "minecraft:stone"
        ));
        assert_eq!(next_filter_mode(FilterMode::Block), FilterMode::Allow);
        assert_eq!(
            compact_filters(&[None, Some("minecraft:dirt".into()), None]),
            vec!["minecraft:dirt"]
        );
    }

    #[test]
    fn detector_compare_modes() {
        let m = CompareMode::GreaterEqual;
        assert!(m.matches(10, 10));
        assert!(m.matches(11, 10));
        assert!(!m.matches(9, 10));
        assert!(CompareMode::Equal.matches(3, 3));
        assert!(!CompareMode::Equal.matches(3, 4));
        assert!(CompareMode::Greater.matches(5, 4));
        assert!(CompareMode::Less.matches(1, 2));
        assert!(CompareMode::LessEqual.matches(2, 2));
        assert_eq!(CompareMode::parse(">="), CompareMode::GreaterEqual);
        assert_eq!(CompareMode::GreaterEqual.next(), CompareMode::Greater);
        assert_eq!(CompareMode::LessEqual.next(), CompareMode::GreaterEqual);
        assert_eq!(CompareMode::Equal.as_str(), "=");
    }
}
