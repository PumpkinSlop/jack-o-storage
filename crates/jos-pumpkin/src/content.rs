//! v0.1 Jack O'Storage blocks and items.

use jos_core::EnergyConfig;
use jos_core::PumpkinFlux;
use jos_storage::ItemStorageVariant;

/// Fallback the vanilla client sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallback {
    /// `note_block` unused states.
    FullBlock,
    /// `chorus_plant` unused states (cables only).
    Cable,
}

/// Placeable machine / cable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockDef {
    /// Namespaced id, e.g. `jos:controller`.
    pub name: &'static str,
    /// Path after `jos:`.
    pub path: &'static str,
    /// Vanilla fallback kind.
    pub fallback: Fallback,
    /// Plugin block-entity type (`jos:controller`).
    pub be_type: &'static str,
    /// Tick this BE.
    pub ticking: bool,
    /// Vanilla item a companion-less client holds.
    pub vanilla_item: &'static str,
    /// RGB for generated 16×16 texture.
    pub color: [u8; 3],
}

/// Block that shows an occupied Disk Drive (`facing` x `disks` 1-8). It is registered last so every
/// earlier block state id stays stable. It is never placed by hand: the drive switches to it while
/// disks are inside, and back to `jos:disk_drive` when it is empty.
pub const DISK_DRIVE_DISKS: &str = "jos:disk_drive_disks";

/// Block that shows a powered Controller (energy_type nearly_off / on), appended last so every
/// earlier block state id stays stable. See DISK_DRIVE_DISKS.
pub const CONTROLLER_LIT: &str = "jos:controller_lit";

/// Controller energy shown by the block: jos:controller is off, the lit variant is nearly_off
/// (index 0) or on (index 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControllerLook {
    /// No energy, or the network could not be paid for.
    Off,
    /// Powered, but at most 10% of the capacity is stored (RS: stored <= 10%).
    NearlyOff,
    /// Powered with more than 10% stored.
    On,
}

/// RS thresholds: 0 = off, up to 10% = nearly_off, above that = on.
#[must_use]
pub fn controller_look(powered: bool, stored: i64, capacity: i64) -> ControllerLook {
    if !powered || stored <= 0 {
        ControllerLook::Off
    } else if stored.saturating_mul(100) <= capacity.max(1).saturating_mul(10) {
        ControllerLook::NearlyOff
    } else {
        ControllerLook::On
    }
}

impl BlockDef {
    /// True for a state variant of another block (shares its block entity, has no item).
    #[must_use]
    pub fn is_variant(&self) -> bool {
        self.be_type != self.name
    }
}

/// Registered item (not the block item when the block already covers it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemDef {
    /// Namespaced id.
    pub name: &'static str,
    /// Path after `jos:`.
    pub path: &'static str,
    /// Vanilla clone.
    pub vanilla_base: &'static str,
    /// `minecraft:item_model`.
    pub item_model: &'static str,
    /// RGB for generated texture.
    pub color: [u8; 3],
    /// True for 1k–64k disks (stack 1, typed disk payload).
    pub disk: bool,
}

const fn mac(name: &'static str, path: &'static str, color: [u8; 3], ticking: bool) -> BlockDef {
    BlockDef {
        name,
        path,
        fallback: Fallback::FullBlock,
        be_type: name,
        ticking,
        vanilla_item: "minecraft:stone",
        color,
    }
}

const fn it(
    name: &'static str,
    path: &'static str,
    vanilla_base: &'static str,
    color: [u8; 3],
    disk: bool,
) -> ItemDef {
    ItemDef {
        name,
        path,
        vanilla_base,
        item_model: name,
        color,
        disk,
    }
}

/// All v0.1 placeable blocks. Order is the registry order (and companion dummy order).
pub const BLOCKS: &[BlockDef] = &[
    mac("jos:controller", "controller", [0xE0, 0x7A, 0x1F], true),
    BlockDef {
        name: "jos:cable",
        path: "cable",
        fallback: Fallback::Cable,
        be_type: "jos:cable",
        ticking: false,
        vanilla_item: "minecraft:stick",
        color: [0x6A, 0x6A, 0x72],
    },
    mac("jos:disk_drive", "disk_drive", [0x3A, 0x3A, 0x48], true),
    mac("jos:grid", "grid", [0x2A, 0xA8, 0xC8], true),
    mac(
        "jos:crafting_grid",
        "crafting_grid",
        [0x4C, 0xC8, 0x9A],
        true,
    ),
    mac("jos:importer", "importer", [0x4C, 0xAF, 0x50], true),
    mac("jos:exporter", "exporter", [0xE5, 0x39, 0x35], true),
    mac("jos:interface", "interface", [0x7E, 0x57, 0xC2], true),
    mac(
        "jos:external_storage",
        "external_storage",
        [0x5D, 0x40, 0x37],
        true,
    ),
    mac("jos:detector", "detector", [0xFF, 0xC1, 0x07], true),
    mac("jos:constructor", "constructor", [0x8B, 0xC3, 0x4A], true),
    mac("jos:destructor", "destructor", [0x79, 0x55, 0x48], true),
    mac(
        "jos:storage_monitor",
        "storage_monitor",
        [0x03, 0xA9, 0xF4],
        true,
    ),
    mac(
        "jos:disk_interface",
        "disk_interface",
        [0x60, 0x7D, 0x8B],
        true,
    ),
    mac(
        "jos:1k_storage_block",
        "1k_storage_block",
        [0x90, 0xA4, 0xAE],
        true,
    ),
    mac(
        "jos:4k_storage_block",
        "4k_storage_block",
        [0x78, 0x90, 0x9C],
        true,
    ),
    mac(
        "jos:16k_storage_block",
        "16k_storage_block",
        [0x54, 0x6E, 0x7A],
        true,
    ),
    mac(
        "jos:64k_storage_block",
        "64k_storage_block",
        [0x37, 0x47, 0x4F],
        true,
    ),
    // Keep this last: new states append, so existing block state ids never move.
    BlockDef {
        name: DISK_DRIVE_DISKS,
        path: "disk_drive_disks",
        fallback: Fallback::FullBlock,
        be_type: "jos:disk_drive",
        ticking: true,
        vanilla_item: "minecraft:stone",
        color: [0x3A, 0x3A, 0x48],
    },
    // Survival batch: appended after the drive variant so earlier ids never move.
    mac(
        "jos:creative_controller",
        "creative_controller",
        [0xC0, 0x40, 0xC0],
        true,
    ),
    // Controller energy states: appended last so earlier block state ids never move. Never placed
    // by hand: a powered Controller switches to it (nearly_off / on) and back to jos:controller
    // (off) when unpowered.
    BlockDef {
        name: CONTROLLER_LIT,
        path: "controller_lit",
        fallback: Fallback::FullBlock,
        be_type: "jos:controller",
        ticking: true,
        vanilla_item: "minecraft:stone",
        color: [0xE0, 0x7A, 0x1F],
    },
    // Autocraft batch: append only. Worlds store raw block-state ids.
    mac("jos:pattern_grid", "pattern_grid", [0x4C, 0xC8, 0x9A], true),
    mac("jos:autocrafter", "autocrafter", [0x8D, 0x6E, 0x63], true),
];

/// Crafting ingredients, processors, disks.
pub const ITEMS: &[ItemDef] = &[
    it(
        "jos:silicon",
        "silicon",
        "minecraft:iron_ingot",
        [0xC0, 0xC8, 0xD0],
        false,
    ),
    it(
        "jos:raw_silicon",
        "raw_silicon",
        "minecraft:raw_iron",
        [0xB0, 0xA0, 0x90],
        false,
    ),
    it(
        "jos:quartz_enriched_iron",
        "quartz_enriched_iron",
        "minecraft:iron_ingot",
        [0xE8, 0xE0, 0xD8],
        false,
    ),
    it(
        "jos:processor_binding",
        "processor_binding",
        "minecraft:slime_ball",
        [0x8D, 0x6E, 0x63],
        false,
    ),
    it(
        "jos:basic_processor",
        "basic_processor",
        "minecraft:paper",
        [0x8B, 0xC3, 0x4A],
        false,
    ),
    it(
        "jos:improved_processor",
        "improved_processor",
        "minecraft:paper",
        [0x42, 0xA5, 0xF5],
        false,
    ),
    it(
        "jos:advanced_processor",
        "advanced_processor",
        "minecraft:paper",
        [0xAB, 0x47, 0xBC],
        false,
    ),
    it(
        "jos:1k_storage_part",
        "1k_storage_part",
        "minecraft:paper",
        [0xA5, 0xD6, 0xA7],
        false,
    ),
    it(
        "jos:4k_storage_part",
        "4k_storage_part",
        "minecraft:paper",
        [0x81, 0xC7, 0x84],
        false,
    ),
    it(
        "jos:16k_storage_part",
        "16k_storage_part",
        "minecraft:paper",
        [0x66, 0xBB, 0x6A],
        false,
    ),
    it(
        "jos:64k_storage_part",
        "64k_storage_part",
        "minecraft:paper",
        [0x43, 0xA0, 0x47],
        false,
    ),
    it(
        "jos:1k_storage_disk",
        "1k_storage_disk",
        "minecraft:music_disc_13",
        [0xA5, 0xD6, 0xA7],
        true,
    ),
    it(
        "jos:4k_storage_disk",
        "4k_storage_disk",
        "minecraft:music_disc_cat",
        [0x81, 0xC7, 0x84],
        true,
    ),
    it(
        "jos:16k_storage_disk",
        "16k_storage_disk",
        "minecraft:music_disc_blocks",
        [0x66, 0xBB, 0x6A],
        true,
    ),
    it(
        "jos:64k_storage_disk",
        "64k_storage_disk",
        "minecraft:music_disc_chirp",
        [0x43, 0xA0, 0x47],
        true,
    ),
    it(
        "jos:wrench",
        "wrench",
        "minecraft:stick",
        [0x90, 0xA4, 0xAE],
        false,
    ),
    it(
        "jos:construction_core",
        "construction_core",
        "minecraft:glowstone_dust",
        [0xFF, 0xEB, 0x3B],
        false,
    ),
    it(
        "jos:destruction_core",
        "destruction_core",
        "minecraft:redstone",
        [0xF4, 0x43, 0x36],
        false,
    ),
];

/// Items added for survival crafting. Registered after the block items so the
/// existing item ids stay where they are.
pub const ITEMS_V2: &[ItemDef] = &[
    it(
        "jos:quartz_enriched_copper",
        "quartz_enriched_copper",
        "minecraft:copper_ingot",
        [0xD8, 0x8A, 0x60],
        false,
    ),
    it(
        "jos:raw_basic_processor",
        "raw_basic_processor",
        "minecraft:iron_nugget",
        [0xB0, 0xB0, 0xB0],
        false,
    ),
    it(
        "jos:raw_improved_processor",
        "raw_improved_processor",
        "minecraft:gold_nugget",
        [0xE0, 0xC0, 0x40],
        false,
    ),
    it(
        "jos:raw_advanced_processor",
        "raw_advanced_processor",
        "minecraft:diamond",
        [0x60, 0xD0, 0xD0],
        false,
    ),
    it(
        "jos:machine_casing",
        "machine_casing",
        "minecraft:iron_block",
        [0x80, 0x80, 0x88],
        false,
    ),
    it(
        "jos:storage_housing",
        "storage_housing",
        "minecraft:glass_bottle",
        [0xA0, 0xA0, 0xB0],
        false,
    ),
    it(
        "jos:upgrade",
        "upgrade",
        "minecraft:paper",
        [0x90, 0xA4, 0xAE],
        false,
    ),
    it(
        "jos:speed_upgrade",
        "speed_upgrade",
        "minecraft:sugar",
        [0x4C, 0xAF, 0x50],
        false,
    ),
    it(
        "jos:stack_upgrade",
        "stack_upgrade",
        "minecraft:sticky_piston",
        [0x8D, 0x6E, 0x63],
        false,
    ),
    it(
        "jos:pattern",
        "pattern",
        "minecraft:paper",
        [0xFF, 0xEC, 0xB3],
        false,
    ),
];

/// All plugin items, in registration order of their lists.
pub fn all_items() -> impl Iterator<Item = &'static ItemDef> {
    ITEMS.iter().chain(ITEMS_V2.iter())
}

/// Path after `jos:` for a namespaced id.
#[must_use]
pub fn id_path(name: &str) -> &str {
    name.strip_prefix("jos:").unwrap_or(name)
}

/// Translation key for a jos item (`item.jos.controller`).
#[must_use]
pub fn item_translation_key(name: &str) -> String {
    format!("item.jos.{}", id_path(name))
}

/// Translation key for a jos block (`block.jos.controller`).
#[must_use]
pub fn block_translation_key(name: &str) -> String {
    format!("block.jos.{}", id_path(name))
}

/// Translation key for a jos GUI title (`gui.jos.grid`).
#[must_use]
pub fn gui_translation_key(path: &str) -> String {
    format!("gui.jos.{}", id_path(path))
}

/// `en_us` entries for companion Registry translations (blocks, items, GUI titles).
#[must_use]
pub fn translation_entries_en_us() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for b in BLOCKS.iter().filter(|b| !b.is_variant()) {
        let pretty = display_name(b.path);
        out.push((block_translation_key(b.name), pretty.to_string()));
        out.push((item_translation_key(b.name), pretty.to_string()));
    }
    for i in all_items() {
        out.push((
            item_translation_key(i.name),
            display_name(i.path).to_string(),
        ));
    }
    out.push((gui_translation_key("grid"), "Grid".into()));
    out.push((gui_translation_key("crafting_grid"), "Crafting Grid".into()));
    out.push((gui_translation_key("disk_drive"), "Disk Drive".into()));
    out.push((gui_translation_key("importer"), "Importer".into()));
    out.push((gui_translation_key("exporter"), "Exporter".into()));
    out.push((gui_translation_key("interface"), "Interface".into()));
    out.push((
        gui_translation_key("external_storage"),
        "External Storage".into(),
    ));
    out.push((gui_translation_key("detector"), "Detector".into()));
    out.push((gui_translation_key("constructor"), "Constructor".into()));
    out.push((gui_translation_key("destructor"), "Destructor".into()));
    out.push((
        gui_translation_key("disk_interface"),
        "Disk Interface".into(),
    ));
    out.push((gui_translation_key("pattern_grid"), "Pattern Grid".into()));
    out.push((gui_translation_key("autocrafter"), "Autocrafter".into()));
    out
}

/// Player-facing name for item_name, custom_name fallback, and pack lang.
#[must_use]
pub fn display_name(path: &str) -> &'static str {
    match id_path(path) {
        "controller" => "Controller",
        "cable" => "Cable",
        "disk_drive" => "Disk Drive",
        "grid" => "Grid",
        "crafting_grid" => "Crafting Grid",
        "importer" => "Importer",
        "exporter" => "Exporter",
        "interface" => "Interface",
        "external_storage" => "External Storage",
        "detector" => "Detector",
        "constructor" => "Constructor",
        "destructor" => "Destructor",
        "storage_monitor" => "Storage Monitor",
        "disk_interface" => "Disk Interface",
        "1k_storage_block" => "Storage Block (1k)",
        "4k_storage_block" => "Storage Block (4k)",
        "16k_storage_block" => "Storage Block (16k)",
        "64k_storage_block" => "Storage Block (64k)",
        "silicon" => "Silicon",
        "raw_silicon" => "Raw Silicon",
        "quartz_enriched_iron" => "Quartz Enriched Iron",
        "processor_binding" => "Processor Binding",
        "basic_processor" => "Basic Processor",
        "improved_processor" => "Improved Processor",
        "advanced_processor" => "Advanced Processor",
        "1k_storage_part" => "Storage Part (1k)",
        "4k_storage_part" => "Storage Part (4k)",
        "16k_storage_part" => "Storage Part (16k)",
        "64k_storage_part" => "Storage Part (64k)",
        "1k_storage_disk" => "Storage Disk (1k)",
        "4k_storage_disk" => "Storage Disk (4k)",
        "16k_storage_disk" => "Storage Disk (16k)",
        "64k_storage_disk" => "Storage Disk (64k)",
        "wrench" => "Wrench",
        "construction_core" => "Construction Core",
        "destruction_core" => "Destruction Core",
        "creative_controller" => "Creative Controller",
        "quartz_enriched_copper" => "Quartz Enriched Copper",
        "raw_basic_processor" => "Raw Basic Processor",
        "raw_improved_processor" => "Raw Improved Processor",
        "raw_advanced_processor" => "Raw Advanced Processor",
        "machine_casing" => "Machine Casing",
        "storage_housing" => "Storage Housing",
        "upgrade" => "Upgrade",
        "speed_upgrade" => "Speed Upgrade",
        "stack_upgrade" => "Stack Upgrade",
        "pattern" => "Pattern",
        "pattern_grid" => "Pattern Grid",
        "autocrafter" => "Autocrafter",
        _ => "Unknown",
    }
}

/// Readable label for any item id: the jos name, or the id path title-cased
/// (`minecraft:oak_log` becomes "Oak Log").
#[must_use]
pub fn label_name(name: &str) -> String {
    let known = display_name(name);
    if known != "Unknown" {
        return known.to_string();
    }
    let path = name.rsplit(':').next().unwrap_or(name);
    path.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next()
                .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// True when `name` is a registered jos block or item id.
#[must_use]
pub fn is_jos_id(name: &str) -> bool {
    block_by_name(name).is_some() || item_by_name(name).is_some()
}

/// Block by namespaced name or path.
#[must_use]
pub fn block_by_name(name: &str) -> Option<&'static BlockDef> {
    let name = name.strip_prefix("jos:").unwrap_or(name);
    BLOCKS
        .iter()
        .find(|b| b.path == name)
        .or_else(|| BLOCKS.iter().find(|b| b.name.ends_with(name)))
}

/// Item by namespaced name or path.
#[must_use]
pub fn item_by_name(name: &str) -> Option<&'static ItemDef> {
    let name = name.strip_prefix("jos:").unwrap_or(name);
    all_items()
        .find(|i| i.path == name)
        .or_else(|| all_items().find(|i| i.name.ends_with(name)))
}

/// Kit given by `/jos kit`.
#[must_use]
pub fn kit_names() -> Vec<&'static str> {
    vec![
        "jos:controller",
        "jos:cable",
        "jos:disk_drive",
        "jos:grid",
        "jos:crafting_grid",
        "jos:importer",
        "jos:exporter",
        "jos:interface",
        "jos:external_storage",
        "jos:detector",
        "jos:constructor",
        "jos:destructor",
        "jos:storage_monitor",
        "jos:disk_interface",
        "jos:1k_storage_disk",
        "jos:4k_storage_disk",
        "jos:silicon",
        "jos:basic_processor",
        "jos:upgrade",
        "jos:speed_upgrade",
        "jos:stack_upgrade",
        "jos:pattern",
        "jos:pattern_grid",
        "jos:autocrafter",
    ]
}

/// Per-tick PF for a machine, from data-driven config.
#[must_use]
pub fn usage_for(path: &str, config: &EnergyConfig) -> PumpkinFlux {
    match path {
        "cable" => config.usage.cable,
        "importer" => config.usage.importer,
        "exporter" => config.usage.exporter,
        "interface" => config.usage.interface,
        "external_storage" => config.usage.external_storage,
        "detector" => config.usage.detector,
        "grid" => config.usage.grid,
        "crafting_grid" => config.usage.crafting_grid,
        "pattern_grid" => config.usage.pattern_grid,
        "autocrafter" => config.usage.autocrafter,
        "disk_drive" => config.usage.disk_drive,
        "disk_interface" => config.usage.disk_interface,
        "constructor" => config.usage.constructor,
        "destructor" => config.usage.destructor,
        "storage_monitor" => config.usage.storage_monitor,
        "1k_storage_block" => config.usage.one_k_storage_block,
        "4k_storage_block" => config.usage.four_k_storage_block,
        "16k_storage_block" => config.usage.sixteen_k_storage_block,
        "64k_storage_block" => config.usage.sixty_four_k_storage_block,
        _ => PumpkinFlux::ZERO,
    }
}

/// Disk variant for a disk item or storage block.
#[must_use]
pub fn disk_variant(path: &str) -> Option<ItemStorageVariant> {
    match path {
        "1k_storage_disk" | "1k_storage_block" => Some(ItemStorageVariant::OneK),
        "4k_storage_disk" | "4k_storage_block" => Some(ItemStorageVariant::FourK),
        "16k_storage_disk" | "16k_storage_block" => Some(ItemStorageVariant::SixteenK),
        "64k_storage_disk" | "64k_storage_block" => Some(ItemStorageVariant::SixtyFourK),
        _ => None,
    }
}

/// Energy buffer size at a machine (controller uses config capacity).
#[must_use]
pub fn energy_capacity(path: &str, config: &EnergyConfig) -> PumpkinFlux {
    if path == "controller" || path == "creative_controller" {
        config.controller.capacity
    } else {
        let use_tick = usage_for(path, config);
        PumpkinFlux(use_tick.get().max(1) * 8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_look_follows_rs_thresholds() {
        let cap = 32_000;
        assert_eq!(controller_look(false, 30_000, cap), ControllerLook::Off);
        assert_eq!(controller_look(true, 0, cap), ControllerLook::Off);
        assert_eq!(controller_look(true, 1, cap), ControllerLook::NearlyOff);
        assert_eq!(controller_look(true, 3_200, cap), ControllerLook::NearlyOff);
        assert_eq!(controller_look(true, 3_201, cap), ControllerLook::On);
        assert_eq!(controller_look(true, cap, cap), ControllerLook::On);
    }

    #[test]
    fn v01_block_set_includes_crafting_grid_and_cables() {
        assert!(block_by_name("jos:controller").is_some());
        assert!(block_by_name("crafting_grid").is_some());
        assert_eq!(block_by_name("cable").unwrap().fallback, Fallback::Cable);
        assert_eq!(BLOCKS.len(), 23);
        assert_eq!(BLOCKS[18].name, DISK_DRIVE_DISKS);
        assert!(BLOCKS[18].is_variant());
        assert_eq!(BLOCKS[19].name, "jos:creative_controller");
        // Controller lit stays at this index so earlier ids never move.
        assert_eq!(BLOCKS[20].name, CONTROLLER_LIT);
        assert!(BLOCKS[20].is_variant());
        assert_eq!(BLOCKS[21].name, "jos:pattern_grid");
        assert_eq!(BLOCKS.last().unwrap().name, "jos:autocrafter");
        assert_eq!(ITEMS.len(), 18, "append new items to ITEMS_V2, not ITEMS");
        assert!(item_by_name("1k_storage_disk").unwrap().disk);
        assert_eq!(display_name("jos:controller"), "Controller");
        assert_eq!(display_name("1k_storage_disk"), "Storage Disk (1k)");
        assert_eq!(label_name("cobblestone"), "Cobblestone");
        assert_eq!(label_name("minecraft:oak_log"), "Oak Log");
        let keys = translation_entries_en_us();
        assert!(
            keys.iter()
                .any(|(k, v)| k == "item.jos.controller" && v == "Controller")
        );
        assert!(
            keys.iter()
                .any(|(k, v)| k == "gui.jos.disk_drive" && v == "Disk Drive")
        );
    }

    #[test]
    fn names_are_stable() {
        for b in BLOCKS {
            assert!(b.name.starts_with("jos:"));
            assert!(b.is_variant() || b.be_type == b.name);
        }
        for i in all_items() {
            assert_eq!(i.item_model, i.name);
        }
    }
}
