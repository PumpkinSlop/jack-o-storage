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
/// Upgrade slots (RS2: 4) on the third row of Generic9x3.
pub const UPGRADE_SLOTS: usize = 4;
/// First upgrade chest slot (18..21).
pub const UPGRADE_SLOT0: usize = 18;
/// Redstone Ignore/High/Low paper (Generic9x3 row 2).
pub const REDSTONE_SLOT: usize = 10;
/// Autocrafter pattern slots.
pub const PATTERN_SLOTS: usize = 9;

/// Speed upgrade item id.
pub const SPEED_UPGRADE: &str = "jos:speed_upgrade";
/// Stack upgrade item id.
pub const STACK_UPGRADE: &str = "jos:stack_upgrade";
/// Blank upgrade item id.
pub const BLANK_UPGRADE: &str = "jos:upgrade";
/// Encoded pattern item id.
pub const PATTERN_ITEM: &str = "jos:pattern";
/// Item model for an encoded crafting pattern (`items/pattern/crafting.json`).
pub const PATTERN_MODEL_CRAFTING: &str = "jos:pattern/crafting";
/// Item model for an encoded processing pattern (`items/pattern/processing.json`).
pub const PATTERN_MODEL_PROCESSING: &str = "jos:pattern/processing";

/// `minecraft:item_model` for an encoded pattern. Blank patterns keep [`PATTERN_ITEM`].
#[must_use]
pub const fn encoded_pattern_item_model(processing: bool) -> &'static str {
    if processing {
        PATTERN_MODEL_PROCESSING
    } else {
        PATTERN_MODEL_CRAFTING
    }
}

/// RS2 redstone control (importer / exporter / interface / constructor / destructor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RedstoneMode {
    /// Always work.
    #[default]
    Ignore,
    /// Work only when the block is powered.
    High,
    /// Work only when the block is unpowered.
    Low,
}

impl RedstoneMode {
    /// Cycle order used by the filter GUI.
    pub const ALL: [Self; 3] = [Self::Ignore, Self::High, Self::Low];

    /// Next mode in [`Self::ALL`].
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::Ignore => Self::High,
            Self::High => Self::Low,
            Self::Low => Self::Ignore,
        }
    }

    /// Stable token for NBT.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ignore => "ignore",
            Self::High => "high",
            Self::Low => "low",
        }
    }

    /// Parse [`Self::as_str`]; unknown → [`Self::Ignore`].
    #[must_use]
    pub fn parse(s: &str) -> Self {
        match s {
            "high" => Self::High,
            "low" => Self::Low,
            _ => Self::Ignore,
        }
    }

    /// High/Low need a neighbour power sample. Ignore never does.
    #[must_use]
    pub const fn needs_power_sample(self) -> bool {
        !matches!(self, Self::Ignore)
    }

    /// Whether the machine should run given current received power.
    #[must_use]
    pub const fn allows(self, powered: bool) -> bool {
        match self {
            Self::Ignore => true,
            Self::High => powered,
            Self::Low => !powered,
        }
    }
}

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

/// True when `path` has RS2 redstone Ignore/High/Low control.
#[must_use]
pub fn has_redstone_control(path: &str) -> bool {
    matches!(
        path,
        "importer" | "exporter" | "interface" | "constructor" | "destructor"
    )
}

/// True when `path` has upgrade slots (speed/stack).
#[must_use]
pub fn has_upgrade_gui(path: &str) -> bool {
    matches!(
        path,
        "importer"
            | "exporter"
            | "interface"
            | "constructor"
            | "destructor"
            | "external_storage"
            | "autocrafter"
    )
}

/// Compact upgrade list (drop empty slots).
#[must_use]
pub fn compact_upgrades(slots: &[Option<String>]) -> Vec<String> {
    slots.iter().filter_map(Clone::clone).collect()
}

/// Count of speed upgrades (capped at 4).
#[must_use]
pub fn speed_count(upgrades: &[String]) -> u32 {
    upgrades
        .iter()
        .filter(|u| *u == SPEED_UPGRADE)
        .count()
        .min(4) as u32
}

/// True when a stack upgrade is installed.
#[must_use]
pub fn has_stack(upgrades: &[String]) -> bool {
    upgrades.iter().any(|u| u == STACK_UPGRADE)
}

/// Items moved per IO operation: 64 with stack, else 1.
#[must_use]
pub fn transfer_qty(upgrades: &[String]) -> i64 {
    if has_stack(upgrades) { 64 } else { 1 }
}

/// IO / place / break attempts per tick: 1 + speed (max 5).
#[must_use]
pub fn work_ops(upgrades: &[String]) -> u32 {
    1 + speed_count(upgrades)
}

/// Extra PF from installed speed/stack upgrades.
#[must_use]
pub fn upgrade_energy(upgrades: &[String], speed_cost: i64, stack_cost: i64) -> i64 {
    i64::from(speed_count(upgrades)) * speed_cost + i64::from(has_stack(upgrades)) * stack_cost
}

/// Whether `new_id` can go in an upgrade slot given `existing`.
#[must_use]
pub fn can_accept_upgrade(existing: &[String], new_id: &str) -> bool {
    match new_id {
        SPEED_UPGRADE => speed_count(existing) < 4,
        STACK_UPGRADE => !has_stack(existing),
        _ => false,
    }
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

    #[test]
    fn speed_stack_upgrade_rules() {
        assert_eq!(transfer_qty(&[]), 1);
        assert_eq!(work_ops(&[]), 1);
        assert_eq!(transfer_qty(&[STACK_UPGRADE.into()]), 64);
        assert_eq!(
            work_ops(&[
                SPEED_UPGRADE.into(),
                SPEED_UPGRADE.into(),
                SPEED_UPGRADE.into()
            ]),
            4
        );
        assert!(can_accept_upgrade(&[], SPEED_UPGRADE));
        assert!(can_accept_upgrade(&[], STACK_UPGRADE));
        let four: Vec<String> = (0..4).map(|_| SPEED_UPGRADE.into()).collect();
        assert!(!can_accept_upgrade(&four, SPEED_UPGRADE));
        assert!(!can_accept_upgrade(&[STACK_UPGRADE.into()], STACK_UPGRADE));
        assert_eq!(upgrade_energy(&[SPEED_UPGRADE.into()], 4, 16), 4);
        assert_eq!(
            upgrade_energy(&[SPEED_UPGRADE.into(), STACK_UPGRADE.into()], 4, 16),
            20
        );
        assert!(has_upgrade_gui("importer"));
        assert!(!has_upgrade_gui("detector"));
    }

    #[test]
    fn redstone_mode_ignore_high_low() {
        assert_eq!(RedstoneMode::parse(""), RedstoneMode::Ignore);
        assert_eq!(RedstoneMode::parse("high"), RedstoneMode::High);
        assert_eq!(RedstoneMode::parse("low"), RedstoneMode::Low);
        assert_eq!(RedstoneMode::Ignore.next(), RedstoneMode::High);
        assert_eq!(RedstoneMode::High.next(), RedstoneMode::Low);
        assert_eq!(RedstoneMode::Low.next(), RedstoneMode::Ignore);
        assert!(!RedstoneMode::Ignore.needs_power_sample());
        assert!(RedstoneMode::High.needs_power_sample());
        assert!(RedstoneMode::Low.needs_power_sample());
        assert!(RedstoneMode::Ignore.allows(true));
        assert!(RedstoneMode::Ignore.allows(false));
        assert!(RedstoneMode::High.allows(true));
        assert!(!RedstoneMode::High.allows(false));
        assert!(!RedstoneMode::Low.allows(true));
        assert!(RedstoneMode::Low.allows(false));
        assert!(has_redstone_control("importer"));
        assert!(has_redstone_control("interface"));
        assert!(!has_redstone_control("detector"));
        assert!(!has_redstone_control("external_storage"));
    }

    #[test]
    fn encoded_pattern_item_models() {
        assert_eq!(encoded_pattern_item_model(false), PATTERN_MODEL_CRAFTING);
        assert_eq!(encoded_pattern_item_model(true), PATTERN_MODEL_PROCESSING);
        assert_eq!(PATTERN_ITEM, "jos:pattern");
    }
}
