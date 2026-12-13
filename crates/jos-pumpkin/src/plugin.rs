//! Host wiring. Native tests compile this module; `register_plugin!` is wasm-only.
#![allow(dead_code, clippy::collapsible_if)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use jos_core::CoreValidations;
use jos_core::{Action, EnergyConfig, PumpkinFlux};
use jos_network::{
    ConnectionProvider, Connections, ContainerHandle, NetworkBuilder, NetworkBuilderImpl,
    NetworkHandle, NetworkNode, SimpleContainer, StorageNetworkComponentImpl,
};
use jos_resource::FilterMode;
use jos_storage::{
    CompositeStorage, CompositeStorageImpl, EmptyActor, ExternalStorage, ItemStorageDisk,
    ItemStorageVariant, NoopExternalListener, Storage, StorageHandle, handle as storage_handle,
};
use pumpkin_plugin_api::commands::CommandHandler;
use pumpkin_plugin_api::config_phase;
use pumpkin_plugin_api::data_components::DataComponent;
use pumpkin_plugin_api::events::{
    BlockBreakEvent, BlockPlaceEvent, EventHandler, EventRef, InventoryClickEvent,
    InventoryCloseEvent, PlayerConfigureEvent, PlayerCustomPayloadEvent, PlayerInteractEvent,
    PlayerJoinEvent, PlayerResourcePackStatusEvent, PluginBlockEntityTickEvent,
    PluginBlockNeighborUpdateEvent,
};
use pumpkin_plugin_api::gui::Gui;
use pumpkin_plugin_api::host::block_content::{
    self, BlockBox, BlockDefinition, BlockDrops, BlockProperty, BlockShape, ConnectDirection,
    ConnectRule, ConnectTarget, PropertyKind, PropertyValue, ShapePart,
};
use pumpkin_plugin_api::host::block_placement::{self, PlacementRule, PlacementSource};
use pumpkin_plugin_api::host::command::{
    Arg, ArgumentType, Command, CommandError, CommandNode, CommandSender, ConsumedArgs, StringType,
};
use pumpkin_plugin_api::host::event::EventPriority;
use pumpkin_plugin_api::host::item_content::{self, ItemDefinition};
use pumpkin_plugin_api::inventory::Inventory;
use pumpkin_plugin_api::inventory_wit::ContainerFace;
use pumpkin_plugin_api::item_stack::TypedComponent;
use pumpkin_plugin_api::permissions;
use pumpkin_plugin_api::player::Player;
use pumpkin_plugin_api::player::PlayerInventory;
use pumpkin_plugin_api::plugin_block_entity;
use pumpkin_plugin_api::recipe::RecipeManager;
use pumpkin_plugin_api::resource_pack;
use pumpkin_plugin_api::world::{Block, BlockDirection, BlockFlags, BlockPos, World};
use pumpkin_plugin_api::{
    Context, ItemStack, PersistentDataHolder, Plugin, PluginMetadata, Result, Screen, Server,
    TextComponent, block_entity::BlockEntityType, common::ClickType, events_wit::InteractAction,
};

use crate::content::{self, BlockDef, Fallback};
use crate::external::{self, ChestBoundStorage, ChestSim, ChestSlot};
use crate::logic::{self, CompareMode, RedstoneMode};
use crate::nbt;
use crate::pack;
use crate::pf;
use crate::protocol::{self, RegistryBlock, RegistryItem, RegistrySync};
use crate::redstone::{self, Face, NeighborState};

const ENERGY_TOML: &str = include_str!("../../../config/energy.toml");

crate::global_state! {
    static STATE: RefCell<PluginState> = RefCell::new(PluginState::new());
}

/// A registered Jack O'Storage block: its default state and state range.
#[derive(Clone, Copy)]
struct JosBlock {
    id: u16,
    base: u16,
    count: u16,
}

impl JosBlock {
    const fn contains(&self, state: u16) -> bool {
        state >= self.base && state < self.base + self.count
    }
}

/// True when `state` belongs to `def`'s block, or for the Disk Drive to its occupied variant.
fn owns_state(blocks: &HashMap<String, JosBlock>, def: &BlockDef, state: u16) -> bool {
    blocks.get(def.name).is_some_and(|b| b.contains(state))
        || (def.path == "disk_drive"
            && blocks
                .get(content::DISK_DRIVE_DISKS)
                .is_some_and(|b| b.contains(state)))
        || (def.path == "controller"
            && blocks
                .get(content::CONTROLLER_LIT)
                .is_some_and(|b| b.contains(state)))
}

struct PluginState {
    config: EnergyConfig,
    builder: NetworkBuilderImpl,
    blocks: HashMap<String, JosBlock>,
    registry: RegistrySync,
    machines: HashMap<PosKey, Machine>,
    sessions: HashMap<SessionKey, Session>,
    /// Controller -> paid for its network last tick.
    powered: HashMap<PosKey, bool>,
    /// Energy read back from a saved controller, applied on its next tick.
    pending_energy: HashMap<PosKey, i64>,
    /// Controller -> (ticks since last save, last saved energy).
    saved_energy: HashMap<PosKey, (u32, i64)>,
    companions: HashSet<(u64, u64)>,
    /// Players whose client draws the native storage screens (CAP_STORAGE).
    storage_ui: HashSet<(u64, u64)>,
    /// Server recipe manager, captured from the first GUI event; used to match the crafting matrix.
    recipes: Option<Rc<RecipeManager>>,
    /// Last GUI open per player: (pos, when). Dedupes the per-hand / held-click repeats.
    recent_opens: HashMap<(u64, u64), (PosKey, std::time::Instant)>,
    /// Last machine placed per player: (pos, when). Suppresses the auto-open on place.
    recent_places: HashMap<(u64, u64), (PosKey, std::time::Instant)>,
}

impl PluginState {
    fn new() -> Self {
        let config = EnergyConfig::from_toml_str(ENERGY_TOML).unwrap_or_default();
        Self {
            config,
            builder: NetworkBuilderImpl::standard(),
            blocks: HashMap::new(),
            registry: RegistrySync {
                blocks: Vec::new(),
                items: Vec::new(),
                pack_sha1: String::new(),
                pack_url: String::new(),
                translations: Vec::new(),
            },
            machines: HashMap::new(),
            sessions: HashMap::new(),
            powered: HashMap::new(),
            pending_energy: HashMap::new(),
            saved_energy: HashMap::new(),
            companions: HashSet::new(),
            storage_ui: HashSet::new(),
            recipes: None,
            recent_opens: HashMap::new(),
            recent_places: HashMap::new(),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct PosKey {
    world: String,
    x: i32,
    y: i32,
    z: i32,
}

impl PosKey {
    fn new(world: &World, pos: BlockPos) -> Self {
        Self {
            world: world.get_id(),
            x: pos.x,
            y: pos.y,
            z: pos.z,
        }
    }

    fn neighbors(&self) -> [PosKey; 6] {
        [
            PosKey {
                y: self.y - 1,
                ..self.clone()
            },
            PosKey {
                y: self.y + 1,
                ..self.clone()
            },
            PosKey {
                z: self.z - 1,
                ..self.clone()
            },
            PosKey {
                z: self.z + 1,
                ..self.clone()
            },
            PosKey {
                x: self.x - 1,
                ..self.clone()
            },
            PosKey {
                x: self.x + 1,
                ..self.clone()
            },
        ]
    }

    fn pos(&self) -> BlockPos {
        BlockPos {
            x: self.x,
            y: self.y,
            z: self.z,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct SessionKey {
    high: u64,
    low: u64,
    screen: u8,
}

struct Session {
    pos: PosKey,
    kind: SessionKind,
    inv: Inventory,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SessionKind {
    Grid,
    Crafting,
    DiskDrive,
    Filter,
    Detector,
    Pattern,
    Crafter,
}

struct Machine {
    path: &'static str,
    state_id: u16,
    container: ContainerHandle,
    composite: Option<CompositeStorageImpl<String>>,
    storage: Option<StorageHandle<String>>,
    disks: Vec<Option<DiskSlot>>,
    /// Crafting Grid matrix (9 slots, item id + count); empty for other blocks.
    matrix: Vec<Option<(String, u8)>>,
    usage: PumpkinFlux,
    /// Ghost filter slots.
    filters: Vec<Option<String>>,
    /// RS2 allow vs block. Empty block-list = all.
    filter_mode: FilterMode,
    /// Detector compare amount.
    amount: i64,
    /// Detector compare mode.
    compare: CompareMode,
    /// Storage monitor locked resource.
    monitor: Option<String>,
    /// Speed/stack upgrade item ids (4 slots).
    upgrades: Vec<Option<String>>,
    /// Last external-storage flush (name, amount) written to the facing chest.
    external_flush: Vec<(String, i64)>,
    /// Shared chest layout that caps [`ChestBoundStorage`] insert.
    external_layout: Option<Rc<RefCell<ChestSim>>>,
    /// Autocrafter encoded pattern JSON (9 slots).
    patterns: Vec<Option<String>>,
    /// RS2 redstone control. Default Ignore.
    redstone: RedstoneMode,
    /// Last neighbour-derived powered bit. None = not sampled yet. Not saved.
    redstone_powered: Option<bool>,
    /// Hash of last written machine NBT JSON. Skip host write when unchanged. Not saved.
    persist_hash: Option<u64>,
}

#[derive(Clone)]
struct DiskSlot {
    variant: ItemStorageVariant,
    handle: StorageHandle<String>,
    item_name: String,
}

struct JosNode {
    network: RefCell<Option<NetworkHandle>>,
    storage: Option<StorageHandle<String>>,
}

impl NetworkNode for JosNode {
    fn network(&self) -> Option<NetworkHandle> {
        self.network.borrow().clone()
    }
    fn set_network(&self, network: Option<NetworkHandle>) {
        *self.network.borrow_mut() = network;
    }
    fn storage_provider(&self) -> Option<StorageHandle<String>> {
        self.storage.clone()
    }
}

struct GraphConnections<'a> {
    machines: &'a HashMap<PosKey, Machine>,
}

impl ConnectionProvider for GraphConnections<'_> {
    fn find_connections(
        &self,
        pivot: &ContainerHandle,
        existing: &[ContainerHandle],
    ) -> Connections {
        let Some(start) = self.key_of(pivot) else {
            return Connections {
                found_entries: vec![pivot.clone()],
                new_entries: vec![pivot.clone()],
                removed_entries: Vec::new(),
            };
        };
        let mut seen = HashSet::new();
        let mut q = VecDeque::new();
        q.push_back(start.clone());
        seen.insert(start);
        let mut found = Vec::new();
        while let Some(k) = q.pop_front() {
            if let Some(m) = self.machines.get(&k) {
                found.push(m.container.clone());
            }
            for n in k.neighbors() {
                if self.machines.contains_key(&n) && seen.insert(n.clone()) {
                    q.push_back(n);
                }
            }
        }
        let mut new_entries = Vec::new();
        for f in &found {
            if !existing.iter().any(|e| Rc::ptr_eq(e, f)) {
                new_entries.push(f.clone());
            }
        }
        let mut removed_entries = Vec::new();
        for e in existing {
            if !found.iter().any(|f| Rc::ptr_eq(f, e)) {
                removed_entries.push(e.clone());
            }
        }
        Connections {
            found_entries: found,
            new_entries,
            removed_entries,
        }
    }

    fn sort_deterministically(&self, containers: &[ContainerHandle]) -> Vec<ContainerHandle> {
        let mut v = containers.to_vec();
        v.sort_by_key(|c| {
            self.key_of(c)
                .map(|k| (k.world, k.x, k.y, k.z))
                .unwrap_or_default()
        });
        v
    }
}

impl GraphConnections<'_> {
    fn key_of(&self, c: &ContainerHandle) -> Option<PosKey> {
        self.machines.iter().find_map(|(k, m)| {
            if Rc::ptr_eq(&m.container, c) {
                Some(k.clone())
            } else {
                None
            }
        })
    }
}

/// Plugin entry.
pub struct JosPlugin;

impl Plugin for JosPlugin {
    fn new() -> Self {
        Self
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            name: "jos".into(),
            version: crate::VERSION.into(),
            authors: vec!["PumpkinSlop".into()],
            description: "Jack O'Storage storage network.".into(),
            dependencies: vec![pf::PLUGIN_ID.into()],
            permissions: vec![
                permissions::FS_READ_DATA.into(),
                permissions::FS_WRITE_DATA.into(),
                "registry.blocks".into(),
                "registry.items".into(),
            ],
        }
    }

    async fn on_load(&self, context: Context) -> Result<()> {
        register_content()?;
        let recipes = crate::recipes::register(&context).await;
        tracing::info!(
            recipes,
            ipc = pf::PLUGIN_ID,
            modkit = pf::MODKIT_REV,
            "jos recipes registered"
        );
        build_pack().await?;
        context.register_event_handler::<PlayerConfigureEvent, _>(
            OnConfigure,
            EventPriority::Highest,
            true,
        );
        context.register_event_handler::<PlayerCustomPayloadEvent, _>(
            OnPayload,
            EventPriority::Normal,
            true,
        );
        context.register_event_handler::<PlayerJoinEvent, _>(OnJoin, EventPriority::Normal, false);
        context.register_event_handler::<PlayerResourcePackStatusEvent, _>(
            OnPackStatus,
            EventPriority::Normal,
            false,
        );
        context.register_event_handler::<BlockPlaceEvent, _>(OnPlace, EventPriority::High, true);
        context.register_event_handler::<PlayerInteractEvent, _>(
            OnInteract,
            EventPriority::Highest,
            true,
        );
        // Pumpkin EventPriority: lower Ord runs first (Highest → … → Lowest). Teams claim
        // protection is High; Lowest is after that so we see `cancelled`.
        context.register_event_handler::<BlockBreakEvent, _>(OnBreak, ON_BREAK_PRIORITY, true);
        context.register_event_handler::<PluginBlockEntityTickEvent, _>(
            OnTick,
            EventPriority::Normal,
            false,
        );
        context.register_event_handler::<PluginBlockNeighborUpdateEvent, _>(
            OnNeighbor,
            EventPriority::Normal,
            false,
        );
        context.register_event_handler::<InventoryClickEvent, _>(
            OnClick,
            EventPriority::High,
            true,
        );
        context.register_event_handler::<InventoryCloseEvent, _>(
            OnClose,
            EventPriority::Normal,
            false,
        );
        let jos = Command::new(&["jos".to_string()], "Jack O'Storage")
            .then(CommandNode::literal("kit").execute(KitCmd))
            .then(CommandNode::literal("give").execute(KitCmd))
            .then(CommandNode::literal("pf").execute(PfCmd))
            .then(CommandNode::literal("energy").execute(PfCmd))
            .then(
                CommandNode::literal("search").then(
                    CommandNode::argument("query", &ArgumentType::String(StringType::Greedy))
                        .execute(SearchCmd),
                ),
            );
        // The host gates commands on `<plugin>:<perm>`; it must be registered or nobody has it.
        if let Err(e) = context.register_permission(&pumpkin_plugin_api::permission::Permission {
            node: "jos:jos.command".to_owned(),
            description: "Use /jos (play-test kit)".to_owned(),
            default: pumpkin_plugin_api::permission::PermissionDefault::Op(
                pumpkin_plugin_api::permission::PermissionLevel::Two,
            ),
            children: Vec::new(),
        }) {
            tracing::warn!("jos register permission failed: {e}");
        }
        context
            .register_command(jos, "jos.command".to_owned())
            .await;
        tracing::info!("jos plugin loaded");
        Ok(())
    }
}

/// Block tag every Jack O'Storage block joins; cables connect to it.
const NETWORK_TAG: &str = "jos:network";
const CORE_MIN: f64 = 6.0 / 16.0;
const CORE_MAX: f64 = 10.0 / 16.0;
const SIDES: [(&str, ConnectDirection); 6] = [
    ("north", ConnectDirection::North),
    ("south", ConnectDirection::South),
    ("east", ConnectDirection::East),
    ("west", ConnectDirection::West),
    ("up", ConnectDirection::Up),
    ("down", ConnectDirection::Down),
];

const fn bx(a: [f64; 6]) -> BlockBox {
    BlockBox {
        min_x: a[0],
        min_y: a[1],
        min_z: a[2],
        max_x: a[3],
        max_y: a[4],
        max_z: a[5],
    }
}

/// RS2 `CableShapes`: 4/16 core plus one arm per connected side.
fn cable_arm(side: &str) -> [f64; 6] {
    let (l, h) = (CORE_MIN, CORE_MAX);
    match side {
        "north" => [l, l, 0.0, h, h, l],
        "south" => [l, l, h, h, h, 1.0],
        "east" => [h, l, l, 1.0, h, h],
        "west" => [0.0, l, l, l, h, h],
        "up" => [l, h, l, h, 1.0, h],
        _ => [l, 0.0, l, h, l, h],
    }
}

/// Block definition with RS2 `BlockProperties` values: machines strength 2.0/6.0 stone sound,
/// cables 0.35/0.35 glass sound.
fn block_definition(b: &BlockDef) -> BlockDefinition {
    let cable = b.fallback == Fallback::Cable;
    let mut def = BlockDefinition {
        key: b.name.into(),
        properties: vec![],
        default_state: vec![],
        hardness: if cable { 0.35 } else { 2.0 },
        blast_resistance: if cable { 0.35 } else { 6.0 },
        requires_correct_tool: false,
        sound_type: if cable { "glass" } else { "stone" }.into(),
        luminance: 0,
        can_occlude: !cable,
        replaceable: false,
        map_color: 0,
        collision_shape: BlockShape::FullCube,
        selection_shape: BlockShape::FullCube,
        shape_parts: vec![],
        connect_rules: vec![],
        drops: BlockDrops::Nothing,
        tags: vec!["minecraft:mineable/pickaxe".into()],
    };
    if b.name == content::CONTROLLER_LIT {
        // Powered Controller: energy_type nearly_off (0) / on (1).
        def.properties = vec![BlockProperty {
            name: "energy_type".into(),
            kind: PropertyKind::Enumeration(vec!["nearly_off".into(), "on".into()]),
        }];
    } else if b.is_variant() {
        // Occupied Disk Drive: same `facing` as the drive, plus how many disks are inside.
        def.properties = vec![
            BlockProperty {
                name: "facing".into(),
                kind: PropertyKind::Enumeration(
                    DIRECTIONS[..4].iter().map(|d| (*d).into()).collect(),
                ),
            },
            BlockProperty {
                name: "disks".into(),
                kind: PropertyKind::Enumeration((1..=DRIVE_SLOTS).map(|n| n.to_string()).collect()),
            },
        ];
    } else if HORIZONTAL.contains(&b.path) {
        def.properties = vec![BlockProperty {
            name: "facing".into(),
            kind: PropertyKind::Enumeration(DIRECTIONS[..4].iter().map(|d| (*d).into()).collect()),
        }];
    }
    if b.path == "detector" {
        // The model is a low slab with a pole, not a cube: a full-cube shape that occludes
        // would make every neighbouring face disappear.
        def.can_occlude = false;
        let shape = BlockShape::Boxes(vec![
            bx([0.0, 0.0, 0.0, 1.0, 5.0 / 16.0, 1.0]),
            bx([
                6.0 / 16.0,
                5.0 / 16.0,
                6.0 / 16.0,
                10.0 / 16.0,
                11.0 / 16.0,
                10.0 / 16.0,
            ]),
        ]);
        def.collision_shape = shape.clone();
        def.selection_shape = shape;
    }
    if ATTACHMENTS.contains(&b.path) {
        let inset = if matches!(b.path, "constructor" | "destructor") {
            2.0
        } else {
            3.0
        };
        def.properties = vec![BlockProperty {
            name: "facing".into(),
            kind: PropertyKind::Enumeration(DIRECTIONS.iter().map(|d| (*d).into()).collect()),
        }];
        def.can_occlude = false;
        let core = BlockShape::Boxes(vec![bx([
            CORE_MIN, CORE_MIN, CORE_MIN, CORE_MAX, CORE_MAX, CORE_MAX,
        ])]);
        def.collision_shape = core.clone();
        def.selection_shape = core;
        def.shape_parts = DIRECTIONS
            .iter()
            .map(|d| ShapePart {
                when: vec![PropertyValue {
                    name: "facing".into(),
                    value: (*d).into(),
                }],
                boxes: vec![bx(attachment_box(d, inset))],
            })
            .collect();
    }
    if cable {
        def.properties = SIDES
            .iter()
            .map(|(name, _)| BlockProperty {
                name: (*name).into(),
                kind: PropertyKind::Boolean,
            })
            .collect();
        def.default_state = SIDES
            .iter()
            .map(|(name, _)| PropertyValue {
                name: (*name).into(),
                value: "false".into(),
            })
            .collect();
        def.connect_rules = SIDES
            .iter()
            .map(|(name, dir)| ConnectRule {
                property: (*name).into(),
                direction: *dir,
                target: ConnectTarget::Tag(NETWORK_TAG.into()),
            })
            .collect();
        let core = BlockShape::Boxes(vec![bx([
            CORE_MIN, CORE_MIN, CORE_MIN, CORE_MAX, CORE_MAX, CORE_MAX,
        ])]);
        def.collision_shape = core.clone();
        def.selection_shape = core;
        def.shape_parts = SIDES
            .iter()
            .map(|(name, _)| ShapePart {
                when: vec![PropertyValue {
                    name: (*name).into(),
                    value: "true".into(),
                }],
                boxes: vec![bx(cable_arm(name))],
            })
            .collect();
    }
    def
}

/// Blocks with a horizontal `facing` (front towards the placer), RS2 `BaseBlock` directional.
const HORIZONTAL: &[&str] = &[
    "disk_drive",
    "grid",
    "crafting_grid",
    "disk_interface",
    "storage_monitor",
    "pattern_grid",
];
/// Cable attachments: 6-way `facing` = the side the part sits on, cable core in the middle.
const ATTACHMENTS: &[&str] = &[
    "importer",
    "exporter",
    "external_storage",
    "constructor",
    "destructor",
];
/// Disk slots in a Disk Drive (RS2: 8).
const DRIVE_SLOTS: usize = 8;
const DIRECTIONS: [&str; 6] = ["north", "south", "east", "west", "up", "down"];

/// RS2 attachment box (`from 3,3,0 to 13,13,6`; constructor/destructor 2..14) on `side`.
fn attachment_box(side: &str, inset: f64) -> [f64; 6] {
    let (l, h, d) = (inset / 16.0, 1.0 - inset / 16.0, 6.0 / 16.0);
    match side {
        "north" => [l, l, 0.0, h, h, d],
        "south" => [l, l, 1.0 - d, h, h, 1.0],
        "east" => [1.0 - d, l, l, 1.0, h, h],
        "west" => [0.0, l, l, d, h, h],
        "up" => [l, 1.0 - d, l, h, 1.0, h],
        _ => [l, 0.0, l, h, d, h],
    }
}

fn property_values(kind: &PropertyKind) -> Vec<String> {
    match kind {
        PropertyKind::Boolean => vec!["true".into(), "false".into()],
        PropertyKind::IntRange(b) => (b.min..=b.max).map(|i| i.to_string()).collect(),
        PropertyKind::Enumeration(values) => values.clone(),
    }
}

/// Default state of a block: the state whose properties all equal the default values (first
/// property most significant, unlisted properties take their first value).
fn default_state(def: &BlockDefinition, base: u32) -> u32 {
    let mut index = 0u32;
    for property in &def.properties {
        let values = property_values(&property.kind);
        let position = def
            .default_state
            .iter()
            .find(|v| v.name == property.name)
            .and_then(|v| values.iter().position(|x| *x == v.value))
            .unwrap_or(0);
        index = index * values.len() as u32 + position as u32;
    }
    base + index
}

/// Placement rules: `facing` from the player (horizontal) or the clicked face (attachments).
fn placement_rules(path: &str) -> Vec<PlacementRule> {
    if HORIZONTAL.contains(&path) {
        vec![PlacementRule {
            property: "facing".into(),
            source: PlacementSource::HorizontalFacing,
            opposite: true,
        }]
    } else if ATTACHMENTS.contains(&path) {
        vec![PlacementRule {
            property: "facing".into(),
            source: PlacementSource::ClickedFace,
            opposite: true,
        }]
    } else {
        vec![]
    }
}

fn register_content() -> Result<()> {
    let mut defs = Vec::new();
    for b in content::BLOCKS {
        let def = block_definition(b);
        block_content::register_block(&def).map_err(|e| format!("block {}: {e}", b.name))?;
        let rules = placement_rules(b.path);
        if !rules.is_empty() {
            block_placement::set_block_placement_rules(b.name, &rules)
                .map_err(|e| format!("placement {}: {e}", b.name))?;
        }
        if !b.is_variant() {
            plugin_block_entity::register_type(b.be_type, b.ticking)
                .map_err(|e| format!("be {}: {e}", b.be_type))?;
        }
        defs.push((b, def));
    }
    let members: Vec<String> = content::BLOCKS.iter().map(|b| b.name.to_string()).collect();
    block_content::register_block_tag(NETWORK_TAG, &members)
        .map_err(|e| format!("tag {NETWORK_TAG}: {e}"))?;
    for i in content::ITEMS {
        item_content::register_item(&ItemDefinition {
            key: i.name.into(),
            components: vec![],
            max_stack_size: i.disk.then_some(1),
        })
        .map_err(|e| format!("item {}: {e}", i.name))?;
    }
    for b in content::BLOCKS {
        if b.is_variant() {
            // No item of its own: the drive's drops are custom (OnBreak) and its item stays linked
            // to `jos:disk_drive`.
            continue;
        }
        item_content::register_item(&ItemDefinition {
            key: b.name.into(),
            components: vec![],
            max_stack_size: None,
        })
        .map_err(|e| format!("block-item {}: {e}", b.name))?;
        block_content::set_block_item(b.name, b.name)
            .map_err(|e| format!("block-item link {}: {e}", b.name))?;
    }
    // Survival items: after the block items so the earlier item ids stay put.
    for i in content::ITEMS_V2 {
        item_content::register_item(&ItemDefinition {
            key: i.name.into(),
            components: vec![],
            max_stack_size: i.disk.then_some(1),
        })
        .map_err(|e| format!("item {}: {e}", i.name))?;
    }
    let entries = block_content::get_registered_blocks();
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        for (b, def) in &defs {
            let entry = entries
                .iter()
                .find(|e| e.key == b.name)
                .ok_or_else(|| format!("{} missing after registration", b.name))?;
            let id = default_state(def, entry.base_state_id) as u16;
            st.blocks.insert(
                b.name.to_string(),
                JosBlock {
                    id,
                    base: entry.base_state_id as u16,
                    count: entry.state_count as u16,
                },
            );
            st.registry.blocks.push(RegistryBlock {
                id,
                fallback_id: id,
                name: b.name.to_string(),
                properties: vec![],
            });
        }
        for name in content::ITEMS
            .iter()
            .map(|i| i.name)
            .chain(
                content::BLOCKS
                    .iter()
                    .filter(|b| !b.is_variant())
                    .map(|b| b.name),
            )
            .chain(content::ITEMS_V2.iter().map(|i| i.name))
        {
            st.registry.items.push(RegistryItem {
                name: name.to_string(),
                vanilla_base: name.to_string(),
                item_model: name.to_string(),
            });
        }
        st.registry.translations = vec![protocol::RegistryLocale {
            locale: "en_us".into(),
            entries: content::translation_entries_en_us(),
        }];
        Ok::<(), String>(())
    })?;
    Ok(())
}

async fn build_pack() -> Result<()> {
    let builder = resource_pack::create_builder();
    for a in pack::assets() {
        builder
            .add_asset(&a.path, &a.data)
            .map_err(|e| format!("pack {}: {e}", a.path))?;
    }
    let built = builder
        .build()
        .await
        .map_err(|e| format!("pack build: {e}"))?;
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.registry.pack_sha1 = built.sha1.clone();
        st.registry.pack_url = built.url.clone();
    });
    tracing::info!(
        sha1 = %built.sha1,
        url = %built.url,
        size = built.size,
        assets = built.assets.len(),
        "jos resource pack built"
    );
    Ok(())
}

async fn offer_pack(player: &Player, reason: &str) {
    let (sha1, url) = STATE.with(|s| {
        let st = s.borrow();
        (st.registry.pack_sha1.clone(), st.registry.pack_url.clone())
    });
    if sha1.is_empty() || url.is_empty() {
        tracing::warn!(
            reason,
            "jos pack not offered: empty sha1/url (build failed?)"
        );
        return;
    }
    let Some(java) = player.as_java() else {
        tracing::info!(reason, "jos pack skip: not a java player");
        return;
    };
    let id = player.get_id();
    tracing::info!(reason, sha1 = %sha1, url = %url, "jos sending resource pack");
    java.send_resource_pack(pumpkin_plugin_api::player::JavaResourcePack {
        id,
        url,
        hash: sha1,
        forced: false,
        prompt_message: Some(TextComponent::text("Jack O'Storage textures")),
    })
    .await;
}

/// Amount that is safe to pass into RS2 storage insert/extract (`> 0`).
#[must_use]
fn transfer_amount(amount: i64) -> Option<i64> {
    CoreValidations::try_larger_than_zero(amount, "Amount must be larger than 0").ok()
}

fn offset_face(pos: BlockPos, face: BlockDirection) -> BlockPos {
    match face {
        BlockDirection::Down => BlockPos {
            y: pos.y - 1,
            ..pos
        },
        BlockDirection::Up => BlockPos {
            y: pos.y + 1,
            ..pos
        },
        BlockDirection::North => BlockPos {
            z: pos.z - 1,
            ..pos
        },
        BlockDirection::South => BlockPos {
            z: pos.z + 1,
            ..pos
        },
        BlockDirection::West => BlockPos {
            x: pos.x - 1,
            ..pos
        },
        BlockDirection::East => BlockPos {
            x: pos.x + 1,
            ..pos
        },
    }
}

fn translatable(key: &str, fallback: &str) -> TextComponent {
    let json = format!(r#"{{"translate":{key:?},"fallback":{fallback:?},"italic":false}}"#);
    TextComponent::from_json(&json).unwrap_or_else(|_| TextComponent::text(fallback))
}

async fn set_item_model(stack: &ItemStack, model: &str) {
    let _ = stack
        .set_typed_component(
            DataComponent::ItemModel,
            TypedComponent::StringValue(model.to_string()),
        )
        .await;
}

async fn jos_stack(name: &str, count: u8) -> ItemStack {
    let count = count.max(1);
    let stack = ItemStack::new(name, count);
    set_item_model(&stack, name).await;
    // The host encodes item_name as {"translate": value}, so pass the key; the
    // client resolves it from the server pack lang / companion translations.
    let _ = stack
        .set_typed_component(
            DataComponent::ItemName,
            TypedComponent::StringValue(content::item_translation_key(name)),
        )
        .await;
    stack.set_string("jos", "id", name).await;
    stack
}

/// Stacks made before the name fix carry item_name = display text (sent as a
/// bogus translate key) and custom_name = the raw key as plain text. Repairs
/// them in place; returns true when anything changed.
async fn repair_name(item: &ItemStack) -> bool {
    let id = plugin_item_id(item).await;
    if !content::is_jos_id(&id) {
        return false;
    }
    let key = content::item_translation_key(&id);
    let mut changed = false;
    if let Some(name) = item.get_custom_name().await {
        let text = name.get_text();
        if text.starts_with("item.jos.") || text.starts_with("block.jos.") || text == key {
            item.set_custom_name(None).await;
            changed = true;
        }
    }
    let current = item.get_typed_component(DataComponent::ItemName).await;
    if !matches!(&current, Some(TypedComponent::StringValue(v)) if *v == key) {
        let _ = item
            .set_typed_component(DataComponent::ItemName, TypedComponent::StringValue(key))
            .await;
        changed = true;
    }
    changed
}

async fn repair_player_names(player: &Player) -> u32 {
    let inv = player.get_inventory();
    let mut items = inv.get_storage_contents();
    let mut fixed = 0;
    for item in items.iter_mut().flatten() {
        if repair_name(item).await {
            fixed += 1;
        }
    }
    if fixed > 0 {
        inv.set_storage_contents(items).await;
        inv.sync();
    }
    fixed
}

async fn plugin_item_id(item: &ItemStack) -> String {
    if let Some(id) = item.get_string("jos", "id").await {
        if content::is_jos_id(&id) {
            return id;
        }
    }
    if let Some(TypedComponent::StringValue(model)) =
        item.get_typed_component(DataComponent::ItemModel).await
    {
        if content::is_jos_id(&model) {
            return model;
        }
    }
    item.get_registry_key().await
}

async fn named_stack(name: &str, count: u8) -> ItemStack {
    if content::is_jos_id(name) {
        jos_stack(name, count).await
    } else {
        ItemStack::new(name, count)
    }
}

fn disk_items_json(handle: &StorageHandle<String>) -> String {
    let items: serde_json::Map<String, serde_json::Value> = handle
        .borrow()
        .get_all()
        .into_iter()
        .filter(|a| a.amount > 0)
        .map(|a| (a.resource, serde_json::json!(a.amount)))
        .collect();
    serde_json::json!({ "items": items }).to_string()
}

fn insert_stored_items(handle: &StorageHandle<String>, items: &serde_json::Value) {
    if let Some(map) = items.as_object() {
        for (name, amt) in map {
            if let Some(amt) = amt.as_i64() {
                insert_stored_amount(handle, name, amt);
            }
        }
        return;
    }
    let Some(arr) = items.as_array() else {
        return;
    };
    for el in arr {
        if let Some(pair) = el.as_array()
            && pair.len() >= 2
            && let (Some(name), Some(amt)) = (pair[0].as_str(), pair[1].as_i64())
        {
            insert_stored_amount(handle, name, amt);
            continue;
        }
        if let (Some(name), Some(amt)) = (
            el.get("item").and_then(|x| x.as_str()),
            el.get("amount").and_then(|x| x.as_i64()),
        ) {
            insert_stored_amount(handle, name, amt);
        }
    }
}

fn insert_stored_amount(handle: &StorageHandle<String>, name: &str, amt: i64) {
    let Some(amt) = transfer_amount(amt) else {
        return;
    };
    handle
        .borrow_mut()
        .insert(&name.to_string(), amt, Action::Execute, &EmptyActor);
}

async fn disk_stack_from_slot(slot: &DiskSlot) -> ItemStack {
    let json = disk_items_json(&slot.handle);
    let stack = jos_stack(&slot.item_name, 1).await;
    stack.set_string("jos", "disk", &json).await;
    stack
}

async fn load_disk_contents(item: &ItemStack, handle: &StorageHandle<String>) {
    if let Some(json) = item.get_string("jos", "disk").await
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&json)
        && let Some(items) = v.get("items")
    {
        insert_stored_items(handle, items);
    }
}

struct OnConfigure;
impl EventHandler<PlayerConfigureEvent> for OnConfigure {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerConfigureEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        let uuid = ev.player_uuid;
        let (payload, n_blocks, n_items, sha1, url) = STATE.with(|s| {
            let st = s.borrow();
            (
                protocol::encode_registry(&st.registry),
                st.registry.blocks.len(),
                st.registry.items.len(),
                st.registry.pack_sha1.clone(),
                st.registry.pack_url.clone(),
            )
        });
        // hold must run before any await; EventRef::get and these WIT funcs are sync.
        match config_phase::hold(uuid) {
            Ok(()) => tracing::info!(
                player = %ev.player_name,
                protocol = ev.protocol_version,
                "jos configure hold"
            ),
            Err(e) => {
                tracing::warn!(player = %ev.player_name, error = %e, "jos configure hold failed");
                return;
            }
        }
        match config_phase::send_custom_payload(uuid, protocol::CHANNEL_S2C, &payload) {
            Ok(()) => tracing::info!(
                player = %ev.player_name,
                blocks = n_blocks,
                items = n_items,
                sha1 = %sha1,
                url = %url,
                bytes = payload.len(),
                "jos configure Registry sent"
            ),
            Err(e) => {
                tracing::warn!(player = %ev.player_name, error = %e, "jos configure Registry send failed")
            }
        }
        match config_phase::complete(uuid) {
            Ok(()) => tracing::info!(player = %ev.player_name, "jos configure complete"),
            Err(e) => {
                tracing::warn!(player = %ev.player_name, error = %e, "jos configure complete failed")
            }
        }
    }
}

struct OnPayload;
impl EventHandler<PlayerCustomPayloadEvent> for OnPayload {
    async fn handle(&self, server: Server, event: EventRef<'_, PlayerCustomPayloadEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        if ev.channel != protocol::CHANNEL_C2S {
            tracing::debug!(channel = %ev.channel, "jos custom payload ignored");
            return;
        }
        if let Some(action) = protocol::decode_storage_action(&ev.data) {
            handle_storage_action(&ev.player, action).await;
            return;
        }
        if let Some(action) = protocol::decode_craft_action(&ev.data) {
            ensure_recipes(&server);
            handle_craft_action(&ev.player, action).await;
            return;
        }
        let Some(hello) = protocol::decode_hello(&ev.data) else {
            tracing::info!(
                channel = %ev.channel,
                bytes = ev.data.len(),
                "jos c2s payload is not Hello"
            );
            return;
        };
        if hello.protocol_version != protocol::PROTOCOL_VERSION {
            tracing::warn!(
                version = hello.protocol_version,
                "jos Hello protocol mismatch"
            );
            return;
        }
        tracing::info!(
            mod_version = %hello.mod_version,
            caps = hello.capabilities,
            "jos Hello received"
        );
        let id = ev.player.get_id();
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.companions.insert((id.high, id.low));
            if hello.capabilities & protocol::CAP_STORAGE != 0 {
                st.storage_ui.insert((id.high, id.low));
            } else {
                st.storage_ui.remove(&(id.high, id.low));
            }
        });
        ev.player.set_sees_plugin_block_ids(true);
        tracing::info!("jos set-sees-plugin-block-ids(true)");
        let welcome = protocol::encode_welcome(&["jos"]);
        let registry = STATE.with(|s| protocol::encode_registry(&s.borrow().registry));
        if let Some(java) = ev.player.as_java() {
            java.send_custom_payload(protocol::CHANNEL_S2C.to_string(), welcome)
                .await;
            tracing::info!("jos Welcome sent");
            java.send_custom_payload(protocol::CHANNEL_S2C.to_string(), registry)
                .await;
            tracing::info!("jos play Registry sent");
        }
        offer_pack(&ev.player, "hello").await;
    }
}

struct OnJoin;
impl EventHandler<PlayerJoinEvent> for OnJoin {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerJoinEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        tracing::info!("jos player join; offering pack to vanilla and companion");
        offer_pack(&ev.player, "join").await;
        let fixed = repair_player_names(&ev.player).await;
        if fixed > 0 {
            tracing::info!(fixed, "jos repaired item names");
        }
    }
}

struct OnPackStatus;
impl EventHandler<PlayerResourcePackStatusEvent> for OnPackStatus {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerResourcePackStatusEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        tracing::info!(
            pack_id = %ev.pack_id,
            status = %ev.status,
            "jos resource pack status"
        );
    }
}

struct OnPlace;
impl EventHandler<BlockPlaceEvent> for OnPlace {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockPlaceEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        let Some(def) = held_block(&ev.player).await else {
            return;
        };
        let pos = ev.block_pos;
        let key = PosKey::new(&ev.target_world, pos);
        let already = STATE.with(|s| s.borrow().machines.contains_key(&key));
        if already {
            // Already a machine here.
            let _ = event.update(|e| e.cancelled = true);
            return;
        }
        place_machine(&ev.target_world, pos, def).await;
        prime_energy_from_place(&event, pos, def).await;
        // Bring back any not-yet-restored neighbours (after a restart) so they join.
        restore_around(&ev.target_world, pos).await;
        let pid = ev.player.get_id();
        STATE.with(|s| {
            s.borrow_mut().recent_places.insert(
                (pid.high, pid.low),
                (key.clone(), std::time::Instant::now()),
            );
        });
        tracing::info!(
            path = def.path,
            x = pos.x,
            y = pos.y,
            z = pos.z,
            "jos placed"
        );
        // Do not cancel: the real block item places the plugin block (cable connections included).
    }
}

struct OnInteract;
impl EventHandler<PlayerInteractEvent> for OnInteract {
    async fn handle(&self, server: Server, event: EventRef<'_, PlayerInteractEvent>) {
        ensure_recipes(&server);
        let Ok(ev) = event.get() else {
            return;
        };
        if ev.action != InteractAction::RightClickBlock {
            return;
        }
        let Some(pos) = ev.clicked_pos else {
            return;
        };
        let key = PosKey::new(&ev.target_world, pos);
        let mut path = STATE.with(|s| s.borrow().machines.get(&key).map(|m| m.path));
        if def_at(&ev.target_world, pos).is_some() {
            // Also when this block is already live: its cables may not be (they never tick).
            restore_around(&ev.target_world, pos).await;
            path = STATE.with(|s| s.borrow().machines.get(&key).map(|m| m.path));
        }
        if let Some(path) = path {
            if path == "storage_monitor" {
                handle_monitor(&ev.player, &key).await;
                let _ = event.update(|e| e.cancelled = true);
                return;
            }
            let opens_gui = matches!(
                path,
                "grid"
                    | "crafting_grid"
                    | "disk_drive"
                    | "disk_interface"
                    | "importer"
                    | "exporter"
                    | "interface"
                    | "external_storage"
                    | "constructor"
                    | "destructor"
                    | "detector"
                    | "pattern_grid"
                    | "autocrafter"
            );
            if opens_gui && !ev.player.is_sneaking() {
                // Always swallow the interact (vanilla would also try to use the held item),
                // but open at most once per click: the event fires per hand, held right-click
                // repeats every 4 ticks, and the click that placed the block lands on it too.
                if should_open(&ev.player, &key) {
                    if !matches!(path, "disk_drive" | "disk_interface") && !is_online(&key) {
                        offline_hint(&ev.player, &key);
                    } else {
                        open_gui(&ev.player, key, path).await;
                    }
                }
                let _ = event.update(|e| e.cancelled = true);
                return;
            }
        }
        // Real block items: vanilla placement fires BlockPlaceEvent (OnPlace).
        if held_block(&ev.player).await.is_none() {
            if let Some(hand) = ev.player.get_inventory().get_main_hand() {
                let id = plugin_item_id(&hand).await;
                if content::is_jos_id(&id) {
                    // Jos non-block (disk, silicon): do not let vanilla use the clone item.
                    let _ = event.update(|e| e.cancelled = true);
                }
            }
        }
    }
}

/// After teams (High). Highest runs first; Lowest last.
const ON_BREAK_PRIORITY: EventPriority = EventPriority::Lowest;

/// Host fires the event, then keeps the block if `cancelled`. Teardown would drop
/// items while NBT reloads them on the next tick (dupes).
fn break_teardown_allowed(cancelled: bool) -> bool {
    !cancelled
}

struct OnBreak;
impl EventHandler<BlockBreakEvent> for OnBreak {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockBreakEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        if !break_teardown_allowed(ev.cancelled) {
            return;
        }
        let pos = ev.block_pos;
        let drop_items = ev.should_drop;
        let key = PosKey::new(&ev.target_world, pos);
        let known = STATE.with(|s| s.borrow().machines.contains_key(&key));
        if !known && def_at(&ev.target_world, pos).is_some() {
            restore_around(&ev.target_world, pos).await;
        }
        let machine = STATE.with(|s| {
            let mut st = s.borrow_mut();
            let m = st.machines.remove(&key);
            if m.is_some() {
                st.powered.remove(&key);
                st.saved_energy.remove(&key);
                st.pending_energy.remove(&key);
            }
            m
        });
        let Some(machine) = machine else {
            return;
        };
        STATE.with(|s| {
            let st = s.borrow();
            let conns = GraphConnections {
                machines: &st.machines,
            };
            st.builder.remove(&machine.container, &conns);
        });
        relink(&ev.target_world);
        if drop_items {
            let drop_pos = (
                f64::from(pos.x) + 0.5,
                f64::from(pos.y) + 0.5,
                f64::from(pos.z) + 0.5,
            );
            let block_id = format!("jos:{}", machine.path);
            let _ = ev
                .target_world
                .drop_item_naturally(drop_pos, jos_stack(&block_id, 1).await)
                .await;
            drop_disks(&ev.target_world, pos, &machine).await;
            for (n, c) in machine.matrix.iter().flatten() {
                let _ = ev
                    .target_world
                    .drop_item_naturally(drop_pos, named_stack(n, *c).await)
                    .await;
            }
        }
        ev.target_world
            .set_block_state(
                pos,
                0,
                BlockFlags::NOTIFY_NEIGHBORS
                    | BlockFlags::NOTIFY_LISTENERS
                    | BlockFlags::FORCE_STATE
                    | BlockFlags::SKIP_DROPS,
            )
            .await;
        pf::remove(ev.target_world, pos).await;
        let _ = event.update(|e| e.should_drop = false);
        tracing::info!(
            path = machine.path,
            x = pos.x,
            y = pos.y,
            z = pos.z,
            "jos broke"
        );
    }
}

struct OnTick;
impl EventHandler<PluginBlockEntityTickEvent> for OnTick {
    async fn handle(&self, _server: Server, event: EventRef<'_, PluginBlockEntityTickEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        let key = PosKey::new(&ev.target_world, ev.position);
        let existed = STATE.with(|s| s.borrow().machines.contains_key(&key));
        maybe_restore(&ev.target_world, ev.position, &ev.type_name).await;
        if !existed && STATE.with(|s| s.borrow().machines.contains_key(&key)) {
            // Cables never tick, so bring back the blocks connected to this one.
            restore_around(&ev.target_world, ev.position).await;
        }
        tick_machine(&event, &key).await;
    }
}

struct OnNeighbor;
impl EventHandler<PluginBlockNeighborUpdateEvent> for OnNeighbor {
    async fn handle(&self, _server: Server, event: EventRef<'_, PluginBlockNeighborUpdateEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        let key = PosKey::new(&ev.target_world, ev.position);
        let mode = STATE.with(|s| {
            s.borrow()
                .machines
                .get(&key)
                .and_then(|m| logic::has_redstone_control(m.path).then_some(m.redstone))
        });
        let Some(mode) = mode else {
            return;
        };
        if !mode.needs_power_sample() {
            return;
        }
        let powered = world_is_powered(&ev.target_world, key.pos());
        STATE.with(|s| {
            if let Some(m) = s.borrow_mut().machines.get_mut(&key) {
                m.redstone_powered = Some(powered);
            }
        });
    }
}

struct OnClick;
impl EventHandler<InventoryClickEvent> for OnClick {
    async fn handle(&self, server: Server, event: EventRef<'_, InventoryClickEvent>) {
        ensure_recipes(&server);
        let Ok(ev) = event.get() else {
            return;
        };
        let id = ev.player.get_id();
        let key = SessionKey {
            high: id.high,
            low: id.low,
            screen: ev.screen_id,
        };
        let top = STATE.with(|s| s.borrow().sessions.get(&key).map(|x| top_size(x.kind)));
        let Some(top) = top else {
            return;
        };
        let in_top = ev.slot >= 0 && (ev.slot as u32) < top;
        let shift = matches!(ev.click_type, ClickType::ShiftLeft | ClickType::ShiftRight);
        if !in_top {
            // Player-inventory section. Plain clicks are vanilla (that is how a disk
            // gets onto the cursor). Shift-click would move into the fake top slots, and
            // double-click would collect from them, so those are ours.
            if matches!(ev.click_type, ClickType::DoubleClick) {
                let _ = event.update(|e| e.cancelled = true);
                return;
            }
            if !shift || ev.slot < 0 {
                return;
            }
        }
        let session = STATE.with(|s| s.borrow_mut().sessions.remove(&key));
        let Some(session) = session else {
            return;
        };
        // The host reports an empty cursor as an air stack.
        let cursor = non_empty(ev.cursor).await;
        let clicked_item = non_empty(ev.clicked_item).await;
        if !in_top {
            shift_from_player(
                &ev.player,
                &session.inv,
                &session.pos,
                session.kind,
                ev.slot as u32 - top,
                clicked_item,
            )
            .await;
            if session.kind == SessionKind::DiskDrive {
                update_drive_visual(&ev.player.get_world(), session.pos.pos()).await;
            }
            STATE.with(|s| {
                s.borrow_mut().sessions.insert(key, session);
            });
            let _ = event.update(|e| e.cancelled = true);
            send_storage_view(&ev.player, ev.screen_id).await;
            return;
        }
        // Inventory WIT only. Never open_gui/close_screen here: this handler is
        // High+blocking, and a nested screen close traps the store
        // (LegacySyncReentry) the same way OnClose used to.
        handle_click(
            &ev.player,
            &session.inv,
            session.pos.clone(),
            session.kind,
            ev.slot,
            ev.click_type,
            cursor,
        )
        .await;
        if session.kind == SessionKind::DiskDrive {
            update_drive_visual(&ev.player.get_world(), session.pos.pos()).await;
        }
        STATE.with(|s| {
            s.borrow_mut().sessions.insert(key, session);
        });
        let _ = event.update(|e| e.cancelled = true);
        send_storage_view(&ev.player, ev.screen_id).await;
    }
}

struct OnClose;
impl EventHandler<InventoryCloseEvent> for OnClose {
    async fn handle(&self, _server: Server, event: EventRef<'_, InventoryCloseEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        let id = ev.player.get_id();
        STATE.with(|s| {
            s.borrow_mut().sessions.remove(&SessionKey {
                high: id.high,
                low: id.low,
                screen: ev.screen_id,
            });
        });
        // Do not call player.close_screen here: the host is already closing
        // this screen. A nested close re-enters the store and traps
        // (LegacySyncReentry), killing every later event handler.
    }
}

struct KitCmd;
impl CommandHandler for KitCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        _server: Server,
        _args: ConsumedArgs,
    ) -> core::result::Result<i32, CommandError> {
        let Some(player) = sender.as_player() else {
            return Err(CommandError::CommandFailed(TextComponent::text(
                "players only",
            )));
        };
        let inv = player.get_inventory();
        for name in content::kit_names() {
            let _ = inv.give_item(jos_stack(name, 1).await, true).await;
        }
        sender.send_message(TextComponent::text(
            "Jack O'Storage kit: controller, cable, drives, grids, IO machines, disks.",
        ));
        Ok(1)
    }
}

struct PfCmd;
impl CommandHandler for PfCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        _server: Server,
        _args: ConsumedArgs,
    ) -> core::result::Result<i32, CommandError> {
        let Some(player) = sender.as_player() else {
            return Err(CommandError::CommandFailed(TextComponent::text(
                "players only",
            )));
        };
        let world = player.get_world();
        let world_key = world.get_id();
        let uuid = pf::world_id(&world);
        let controllers: Vec<(PosKey, &'static str)> = STATE.with(|s| {
            s.borrow()
                .machines
                .iter()
                .filter(|(k, m)| k.world == world_key && is_controller(m.path))
                .map(|(k, m)| (k.clone(), m.path))
                .collect()
        });
        let mut reports = Vec::new();
        for (k, path) in controllers {
            let buf = pf::get_at(&uuid, k.pos()).await;
            reports.push(match buf {
                Some(b) => format!(
                    "{} @ {},{},{}: {} / {} PF",
                    path, k.x, k.y, k.z, b.stored, b.capacity
                ),
                None => format!(
                    "{} @ {},{},{}: no buffer (is modkit-core.wasm loaded?)",
                    path, k.x, k.y, k.z
                ),
            });
        }
        if reports.is_empty() {
            sender.send_message(TextComponent::text(
                "No Controller in this world. Place one, then /jos pf.",
            ));
        } else {
            for line in reports {
                sender.send_message(TextComponent::text(&line));
            }
        }
        Ok(1)
    }
}

struct SearchCmd;
impl CommandHandler for SearchCmd {
    async fn handle(
        &self,
        sender: CommandSender,
        _server: Server,
        args: ConsumedArgs,
    ) -> core::result::Result<i32, CommandError> {
        let Some(player) = sender.as_player() else {
            return Err(CommandError::CommandFailed(TextComponent::text(
                "players only",
            )));
        };
        let query = match args.get_value("query") {
            Arg::Simple(s) | Arg::Msg(s) => s,
            _ => String::new(),
        };
        let world_key = player.get_world().get_id();
        let pivot = STATE.with(|s| {
            s.borrow()
                .machines
                .iter()
                .find(|(k, m)| {
                    k.world == world_key && m.container.borrow().node.network().is_some()
                })
                .map(|(k, _)| k.clone())
        });
        let Some(pivot) = pivot else {
            sender.send_message(TextComponent::text(
                "No online network in this world. Place a Controller.",
            ));
            return Ok(0);
        };
        let items = network_items(&pivot);
        let mut hits = Vec::new();
        for (name, amount) in items {
            let hay = format!("{} {}", name, content::label_name(&name));
            match jos_query::matches_item(&query, &hay, amount) {
                Ok(true) => hits.push(format!("{} x{amount}", content::label_name(&name))),
                Ok(false) => {}
                Err(e) => {
                    sender.send_message(TextComponent::text(&format!("Query error: {e}")));
                    return Ok(0);
                }
            }
        }
        if hits.is_empty() {
            sender.send_message(TextComponent::text(&format!("No matches for `{query}`")));
        } else {
            sender.send_message(TextComponent::text(&format!(
                "{} match(es) for `{query}`:",
                hits.len()
            )));
            for line in hits.into_iter().take(20) {
                sender.send_message(TextComponent::text(&line));
            }
        }
        Ok(1)
    }
}

async fn held_block(player: &Player) -> Option<&'static BlockDef> {
    let inv = player.get_inventory();
    let item = inv.get_main_hand()?;
    item_to_block(&item).await
}

async fn item_to_block(item: &ItemStack) -> Option<&'static BlockDef> {
    let id = plugin_item_id(item).await;
    content::block_by_name(&id)
}

async fn place_machine(world: &World, pos: BlockPos, def: &'static BlockDef) {
    let (block, config) = STATE.with(|s| {
        let st = s.borrow();
        (st.blocks.get(def.name).copied(), st.config.clone())
    });
    let state_id = block.map_or(0, |b| b.id);
    // Vanilla placement (real block item) sets the state itself, with cable connections.
    let current = world.get_block_state_id(pos);
    if !STATE.with(|s| owns_state(&s.borrow().blocks, def, current)) {
        world
            .set_block_state(
                pos,
                state_id,
                BlockFlags::NOTIFY_NEIGHBORS
                    | BlockFlags::NOTIFY_LISTENERS
                    | BlockFlags::FORCE_STATE,
            )
            .await;
    }
    let _ = world.set_plugin_block_entity(pos, def.be_type);
    let usage = content::usage_for(def.path, &config);
    let (composite, storage, external_layout) = storage_for(def.path, &config);
    let node = JosNode {
        network: RefCell::new(None),
        storage: storage.clone(),
    };
    let container = SimpleContainer::new(Rc::new(node));
    container.borrow_mut().key = Some(format!("{}:{}:{}:{}", world.get_id(), pos.x, pos.y, pos.z));
    let mut machine = Machine {
        path: def.path,
        state_id,
        container,
        composite,
        storage,
        disks: match def.path {
            "disk_drive" => vec![None; 8],
            "disk_interface" => vec![None; logic::DISK_INTERFACE_SLOTS],
            _ => Vec::new(),
        },
        matrix: if matches!(def.path, "crafting_grid" | "pattern_grid") {
            vec![None; MATRIX_SIZE]
        } else {
            Vec::new()
        },
        usage,
        filters: vec![None; logic::FILTER_SLOTS],
        filter_mode: FilterMode::Block,
        amount: 1,
        compare: CompareMode::GreaterEqual,
        monitor: None,
        upgrades: vec![None; logic::UPGRADE_SLOTS],
        external_flush: Vec::new(),
        external_layout,
        patterns: if def.path == "autocrafter" {
            vec![None; logic::PATTERN_SLOTS]
        } else {
            Vec::new()
        },
        redstone: RedstoneMode::Ignore,
        redstone_powered: None,
        persist_hash: None,
    };
    persist_machine(world, pos, &mut machine);
    let key = PosKey::new(world, pos);
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.machines.insert(key, machine);
    });
    relink(world);
}

async fn prime_energy_from_place(
    event: &EventRef<'_, BlockPlaceEvent>,
    pos: BlockPos,
    def: &BlockDef,
) {
    // RS2 rules: only the controller holds energy; machines draw from it each tick.
    if !is_controller(def.path) {
        return;
    }
    let cap = STATE.with(|s| content::energy_capacity(def.path, &s.borrow().config));
    if let Ok(ev) = event.get() {
        let _ = pf::create(ev.target_world, pos, cap.get()).await;
    }
    if def.path == "creative_controller" {
        if let Ok(ev) = event.get() {
            let _ = pf::give(ev.target_world, pos, cap.get()).await;
        }
    }
}

fn is_controller(path: &str) -> bool {
    matches!(path, "controller" | "creative_controller")
}

/// Per-tick energy the controller's network needs (RS2: every node draws from the controller).
fn network_usage(ctrl: &PosKey) -> i64 {
    STATE.with(|s| {
        let st = s.borrow();
        let Some(net) = st
            .machines
            .get(ctrl)
            .and_then(|m| m.container.borrow().node.network())
        else {
            return 0;
        };
        let drive_per = st.config.usage.disk_drive_per_disk.get();
        let iface_per = st.config.usage.disk_interface_per_disk.get();
        st.machines
            .iter()
            .filter(|(k, m)| {
                *k != ctrl
                    && !is_controller(m.path)
                    && m.container
                        .borrow()
                        .node
                        .network()
                        .is_some_and(|n| n.ptr_eq(&net))
            })
            .map(|(_, m)| {
                let disks = m.disks.iter().filter(|d| d.is_some()).count() as i64;
                let per = if m.path == "disk_interface" {
                    iface_per
                } else {
                    drive_per
                };
                let patterns = m.patterns.iter().filter(|p| p.is_some()).count() as i64;
                let extra = if m.path == "autocrafter" {
                    patterns * st.config.usage.autocrafter_per_pattern.get()
                } else {
                    0
                };
                let ups = logic::compact_upgrades(&m.upgrades);
                m.usage.get()
                    + disks * per
                    + extra
                    + logic::upgrade_energy(
                        &ups,
                        st.config.usage.speed_upgrade.get(),
                        st.config.usage.stack_upgrade.get(),
                    )
            })
            .sum()
    })
}

/// Controller tick: pay for the network out of the buffer; empty buffer = offline network.
/// Returns stored PF after pay (glow used to `get` again). `World` is owned per IPC call.
async fn controller_tick(
    event: &EventRef<'_, PluginBlockEntityTickEvent>,
    key: &PosKey,
    creative: bool,
) -> i64 {
    let cap = STATE.with(|s| s.borrow().config.controller.capacity.get());
    let pos = key.pos();
    let buf = match event.get() {
        Ok(ev) => pf::get(ev.target_world, pos).await,
        Err(_) => None,
    };
    if buf.is_none() {
        // Recreate after a restart if modkit-core has no row yet (NBT restore fills it).
        if let Ok(ev) = event.get() {
            let _ = pf::create(ev.target_world, pos, cap).await;
        }
    }
    let pending = STATE.with(|s| s.borrow_mut().pending_energy.remove(key));
    let mut stored = buf.map(|s| s.stored).unwrap_or(0);
    if let Some(e) = pending {
        if let Ok(ev) = event.get() {
            let _ = pf::give(ev.target_world, pos, e).await;
        }
        stored = stored.saturating_add(e).min(cap);
    }
    save_controller_energy(event, key, stored, creative);
    let powered = if creative {
        if let Ok(ev) = event.get() {
            let _ = pf::give(ev.target_world, pos, cap).await;
        }
        stored = cap;
        true
    } else {
        let usage = network_usage(key);
        if usage > 0 {
            let taken = match event.get() {
                Ok(ev) => pf::take(ev.target_world, pos, usage).await,
                Err(_) => 0,
            };
            stored = stored.saturating_sub(taken);
            taken >= usage
        } else {
            stored > 0
        }
    };
    STATE.with(|s| {
        s.borrow_mut().powered.insert(key.clone(), powered);
    });
    stored
}

/// Saves the controller's buffer into its block entity every 100 ticks when it changed, so a
/// restart keeps the energy.
fn save_controller_energy(
    event: &EventRef<'_, PluginBlockEntityTickEvent>,
    key: &PosKey,
    stored: i64,
    creative: bool,
) {
    if creative {
        return;
    }
    let due = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let e = st.saved_energy.entry(key.clone()).or_insert((0, -1));
        e.0 += 1;
        if e.0 >= 100 && e.1 != stored {
            *e = (0, stored);
            true
        } else {
            if e.0 >= 100 {
                e.0 = 0;
            }
            false
        }
    });
    if !due {
        return;
    }
    let Ok(ev) = event.get() else {
        return;
    };
    let json = serde_json::json!({ "kind": "controller", "energy": stored });
    let bytes = nbt::write_be("jos:controller", &json.to_string());
    if let Err(e) = ev.target_world.set_block_entity_nbt(key.pos(), &bytes) {
        tracing::warn!(error = %e, "jos controller energy save failed");
    }
}

/// State a Controller should show for the look; None when current is not a Controller.
fn controller_target(
    off: JosBlock,
    lit: JosBlock,
    current: u16,
    look: content::ControllerLook,
) -> Option<u16> {
    if !off.contains(current) && !lit.contains(current) {
        return None;
    }
    Some(match look {
        content::ControllerLook::Off => off.base,
        content::ControllerLook::NearlyOff => lit.base,
        content::ControllerLook::On => lit.base + 1,
    })
}

/// Shows the Controller's energy like RS2: off (dark), nearly_off (low, at most 10%) or on.
/// Only changes the block when the look changed, so there is no per-tick block churn.
async fn update_controller_visual(
    event: &EventRef<'_, PluginBlockEntityTickEvent>,
    key: &PosKey,
    stored: i64,
) {
    let Ok(ev) = event.get() else {
        return;
    };
    let pos = key.pos();
    let cap = STATE.with(|s| s.borrow().config.controller.capacity.get());
    let world = ev.target_world;
    let powered = STATE.with(|s| s.borrow().powered.get(key).copied().unwrap_or(false));
    let look = content::controller_look(powered, stored, cap);
    let (off, lit) = STATE.with(|s| {
        let st = s.borrow();
        (
            st.blocks.get("jos:controller").copied(),
            st.blocks.get(content::CONTROLLER_LIT).copied(),
        )
    });
    let (Some(off), Some(lit)) = (off, lit) else {
        return;
    };
    let current = world.get_block_state_id(pos);
    let Some(target) = controller_target(off, lit, current, look) else {
        return;
    };
    if target == current {
        return;
    }
    world
        .set_block_state(
            pos,
            target,
            BlockFlags::NOTIFY_LISTENERS | BlockFlags::FORCE_STATE,
        )
        .await;
    // Switching between the two blocks must keep the block entity and its saved energy.
    let _ = world.set_plugin_block_entity(pos, "jos:controller");
    let bytes = nbt::write_be(
        "jos:controller",
        &serde_json::json!({ "kind": "controller", "energy": stored }).to_string(),
    );
    if let Err(e) = world.set_block_entity_nbt(pos, &bytes) {
        tracing::warn!(error = %e, "jos controller energy save failed");
    }
    tracing::info!(
        ?look,
        stored,
        from = current,
        to = target,
        x = pos.x,
        y = pos.y,
        z = pos.z,
        "jos controller state"
    );
}

/// True when this block's network has a powered controller.
fn is_online(key: &PosKey) -> bool {
    STATE.with(|s| {
        let st = s.borrow();
        let Some(net) = st
            .machines
            .get(key)
            .and_then(|m| m.container.borrow().node.network())
        else {
            return false;
        };
        st.powered.iter().any(|(k, on)| {
            *on && st.machines.get(k).is_some_and(|m| {
                is_controller(m.path)
                    && m.container
                        .borrow()
                        .node
                        .network()
                        .is_some_and(|n| n.ptr_eq(&net))
            })
        })
    })
}

fn offline_hint(player: &Player, key: &PosKey) {
    let msg = if has_network(key) {
        "Network offline: the Controller has no energy (feed it with a Stirling Dynamo)"
    } else {
        "No network: connect this block to a Controller with Cable"
    };
    player.send_system_message(TextComponent::text(msg), true);
}

fn relink(_world: &World) {
    STATE.with(|s| {
        let st = s.borrow();
        let keys: Vec<PosKey> = st.machines.keys().cloned().collect();
        drop(st);
        for k in keys {
            let st = s.borrow();
            let Some(m) = st.machines.get(&k) else {
                continue;
            };
            let c = m.container.clone();
            if c.borrow().node.network().is_some() {
                continue;
            }
            let conns = GraphConnections {
                machines: &st.machines,
            };
            st.builder.initialize(&c, &conns);
        }
    });
}

fn storage_for(
    path: &str,
    config: &EnergyConfig,
) -> (
    Option<CompositeStorageImpl<String>>,
    Option<StorageHandle<String>>,
    Option<Rc<RefCell<ChestSim>>>,
) {
    match path {
        "disk_drive" | "disk_interface" => {
            let exposed = CompositeStorageImpl::new();
            let handle = exposed.handle();
            (Some(exposed), Some(handle), None)
        }
        "1k_storage_block" => (
            None,
            Some(ItemStorageDisk::create(ItemStorageVariant::OneK, config)),
            None,
        ),
        "4k_storage_block" => (
            None,
            Some(ItemStorageDisk::create(ItemStorageVariant::FourK, config)),
            None,
        ),
        "16k_storage_block" => (
            None,
            Some(ItemStorageDisk::create(
                ItemStorageVariant::SixteenK,
                config,
            )),
            None,
        ),
        "64k_storage_block" => (
            None,
            Some(ItemStorageDisk::create(
                ItemStorageVariant::SixtyFourK,
                config,
            )),
            None,
        ),
        "external_storage" => {
            let layout = Rc::new(RefCell::new(ChestSim::vanilla_chest()));
            let bound = ChestBoundStorage::new(layout.clone());
            (
                None,
                Some(storage_handle(ExternalStorage::wrapping(
                    storage_handle(bound),
                    Box::new(NoopExternalListener),
                ))),
                Some(layout),
            )
        }
        _ => (None, None, None),
    }
}

fn persist_json_hash(json: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    json.hash(&mut h);
    h.finish()
}

fn machine_persist_json(machine: &Machine) -> String {
    let disks: Vec<serde_json::Value> = machine
        .disks
        .iter()
        .map(|d| match d {
            None => serde_json::Value::Null,
            Some(s) => {
                let items: serde_json::Map<String, serde_json::Value> = s
                    .handle
                    .borrow()
                    .get_all()
                    .into_iter()
                    .filter(|a| a.amount > 0)
                    .map(|a| (a.resource, serde_json::json!(a.amount)))
                    .collect();
                serde_json::json!({
                    "variant": s.variant.name(),
                    "item": s.item_name,
                    "items": items,
                })
            }
        })
        .collect();
    let matrix: Vec<serde_json::Value> = machine
        .matrix
        .iter()
        .map(|m| match m {
            None => serde_json::Value::Null,
            Some((n, c)) => serde_json::json!([n, c]),
        })
        .collect();
    let filters: Vec<serde_json::Value> = machine
        .filters
        .iter()
        .map(|f| match f {
            Some(n) => serde_json::Value::String(n.clone()),
            None => serde_json::Value::Null,
        })
        .collect();
    serde_json::json!({
        "kind": machine.path,
        "disks": disks,
        "matrix": matrix,
        "filters": filters,
        "filter_mode": logic::filter_mode_token(machine.filter_mode),
        "redstone": machine.redstone.as_str(),
        "amount": machine.amount,
        "compare": machine.compare.as_str(),
        "monitor": machine.monitor,
        "upgrades": machine
            .upgrades
            .iter()
            .map(|u| match u {
                Some(n) => serde_json::Value::String(n.clone()),
                None => serde_json::Value::Null,
            })
            .collect::<Vec<_>>(),
        "patterns": machine
            .patterns
            .iter()
            .map(|p| match p {
                Some(n) => serde_json::Value::String(n.clone()),
                None => serde_json::Value::Null,
            })
            .collect::<Vec<_>>(),
    })
    .to_string()
}

fn persist_machine(world: &World, pos: BlockPos, machine: &mut Machine) {
    let json = machine_persist_json(machine);
    let hash = persist_json_hash(&json);
    if machine.persist_hash == Some(hash) {
        return;
    }
    let be_type = format!("jos:{}", machine.path);
    let bytes = nbt::write_be(&be_type, &json);
    match world.set_block_entity_nbt(pos, &bytes) {
        Ok(()) => machine.persist_hash = Some(hash),
        Err(e) => tracing::warn!(
            error = %e,
            kind = machine.path,
            x = pos.x,
            y = pos.y,
            z = pos.z,
            "jos persist failed"
        ),
    }
}

async fn maybe_restore(world: &World, pos: BlockPos, type_name: &str) {
    let key = PosKey::new(world, pos);
    let exists = STATE.with(|s| s.borrow().machines.contains_key(&key));
    if exists {
        return;
    }
    let logical = world.get_block_state_id(pos);
    if logical == 0 {
        return;
    }
    let Some(def) = content::block_by_name(type_name) else {
        return;
    };
    if !STATE.with(|s| owns_state(&s.borrow().blocks, def, logical)) {
        return;
    }
    let raw = world.get_block_entity_nbt(pos);
    let raw_len = raw.as_ref().map_or(0, Vec::len);
    let json = raw.and_then(|b| nbt::read_jos_data(&b));
    tracing::info!(
        path = def.path,
        raw_len,
        has_data = json.is_some(),
        x = pos.x,
        y = pos.y,
        z = pos.z,
        "jos restore"
    );
    place_machine(world, pos, def).await;
    if let Some(json) = json {
        restore_disks(world, pos, &json);
        // place_machine wrote an empty record; save the restored disks back.
        persist_pos(world, &key);
        update_drive_visual(world, pos).await;
    }
}

/// The Jack O'Storage block at `pos`, judged by its block state.
fn def_at(world: &World, pos: BlockPos) -> Option<&'static BlockDef> {
    let state = world.get_block_state_id(pos);
    if state == 0 {
        return None;
    }
    STATE.with(|s| {
        let st = s.borrow();
        content::BLOCKS
            .iter()
            .filter(|d| !d.is_variant())
            .find(|d| owns_state(&st.blocks, d, state))
    })
}

/// Block states are numbered with properties sorted by name (`disks` before `facing`), so the
/// index is `(disks - 1) * 4 + facing`.
/// State a drive with `count` disks should have, keeping `facing`; `None` when `current` is not a drive.
fn drive_target(empty: JosBlock, full: JosBlock, current: u16, count: usize) -> Option<u16> {
    let facing = if empty.contains(current) {
        current - empty.base
    } else if full.contains(current) {
        (current - full.base) % 4
    } else {
        return None;
    };
    Some(if count == 0 {
        empty.base + facing
    } else {
        full.base + (count.min(DRIVE_SLOTS) as u16 - 1) * 4 + facing
    })
}

/// `facing` index of a drive state (either block).
fn target_facing(empty: JosBlock, full: JosBlock, state: u16) -> u16 {
    if empty.contains(state) {
        state - empty.base
    } else {
        (state - full.base) % 4
    }
}

/// Switches a Disk Drive between its empty block and the occupied variant so its front shows one
/// disk per inserted disk. Keeps `facing`; does nothing for other blocks or when already right.
async fn update_drive_visual(world: &World, pos: BlockPos) {
    let key = PosKey::new(world, pos);
    let count = STATE.with(|s| {
        s.borrow()
            .machines
            .get(&key)
            .filter(|m| m.path == "disk_drive")
            .map(|m| m.disks.iter().filter(|d| d.is_some()).count())
    });
    let Some(count) = count else {
        return;
    };
    let (empty, full) = STATE.with(|s| {
        let st = s.borrow();
        (
            st.blocks.get("jos:disk_drive").copied(),
            st.blocks.get(content::DISK_DRIVE_DISKS).copied(),
        )
    });
    let (Some(empty), Some(full)) = (empty, full) else {
        return;
    };
    let current = world.get_block_state_id(pos);
    let Some(target) = drive_target(empty, full, current, count) else {
        return;
    };
    let facing = target_facing(empty, full, target);
    if target == current {
        return;
    }
    world
        .set_block_state(
            pos,
            target,
            BlockFlags::NOTIFY_LISTENERS | BlockFlags::FORCE_STATE,
        )
        .await;
    // A state change inside the same block keeps the block entity; make sure it survived.
    let _ = world.set_plugin_block_entity(pos, "jos:disk_drive");
    persist_pos(world, &key);
    tracing::info!(
        disks = count,
        facing,
        from = current,
        to = target,
        x = pos.x,
        y = pos.y,
        z = pos.z,
        "jos drive state"
    );
}

/// Rebuilds machines after a restart. Block-entity ticks only restore ticking types
/// (never cables), so flood-fill the connected jos blocks from `start`.
async fn restore_around(world: &World, start: BlockPos) {
    const LIMIT: usize = 4096;
    let mut queue = std::collections::VecDeque::from([start]);
    let mut seen = std::collections::HashSet::new();
    let mut restored = 0u32;
    while let Some(pos) = queue.pop_front() {
        if seen.len() >= LIMIT {
            break;
        }
        if !seen.insert((pos.x, pos.y, pos.z)) {
            continue;
        }
        let Some(def) = def_at(world, pos) else {
            continue;
        };
        let key = PosKey::new(world, pos);
        let exists = STATE.with(|s| s.borrow().machines.contains_key(&key));
        if !exists {
            maybe_restore(world, pos, def.be_type).await;
            restored += 1;
        }
        for n in key.neighbors() {
            queue.push_back(n.pos());
        }
    }
    if restored > 0 {
        tracing::info!(
            restored,
            x = start.x,
            y = start.y,
            z = start.z,
            "jos restored network blocks"
        );
    }
}

fn restore_disks(world: &World, pos: BlockPos, json: &str) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
        return;
    };
    let key = PosKey::new(world, pos);
    if let Some(e) = v.get("energy").and_then(serde_json::Value::as_i64) {
        if e > 0 {
            STATE.with(|s| {
                s.borrow_mut().pending_energy.insert(key.clone(), e);
            });
        }
    }
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let config = st.config.clone();
        let Some(machine) = st.machines.get_mut(&key) else {
            return;
        };
        if let Some(arr) = v.get("matrix").and_then(|x| x.as_array()) {
            for (i, m) in arr.iter().enumerate().take(machine.matrix.len()) {
                machine.matrix[i] = m.as_array().and_then(|a| {
                    let n = a.first()?.as_str()?.to_string();
                    let c = u8::try_from(a.get(1)?.as_u64()?).ok()?;
                    (c > 0).then_some((n, c))
                });
            }
        }
        if let Some(arr) = v.get("filters").and_then(|x| x.as_array()) {
            for (i, f) in arr.iter().enumerate().take(machine.filters.len()) {
                machine.filters[i] = f.as_str().map(str::to_string);
            }
        }
        if let Some(mode) = v.get("filter_mode").and_then(serde_json::Value::as_str) {
            machine.filter_mode = logic::parse_filter_mode(mode);
        }
        if let Some(mode) = v.get("redstone").and_then(serde_json::Value::as_str) {
            machine.redstone = RedstoneMode::parse(mode);
        }
        if let Some(a) = v.get("amount").and_then(serde_json::Value::as_i64) {
            machine.amount = a.max(0);
        }
        if let Some(c) = v.get("compare").and_then(serde_json::Value::as_str) {
            machine.compare = CompareMode::parse(c);
        }
        machine.monitor = v
            .get("monitor")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);
        if let Some(arr) = v.get("upgrades").and_then(|x| x.as_array()) {
            for (i, u) in arr.iter().enumerate().take(machine.upgrades.len()) {
                machine.upgrades[i] = u.as_str().map(str::to_string);
            }
        }
        if let Some(arr) = v.get("patterns").and_then(|x| x.as_array()) {
            for (i, p) in arr.iter().enumerate().take(machine.patterns.len()) {
                machine.patterns[i] = p.as_str().map(str::to_string);
            }
        }
        let Some(arr) = v.get("disks").and_then(|x| x.as_array()) else {
            return;
        };
        for (i, d) in arr.iter().enumerate() {
            if d.is_null() {
                continue;
            }
            let variant = d
                .get("variant")
                .and_then(|x| x.as_str())
                .and_then(|n| match n {
                    "1k" => Some(ItemStorageVariant::OneK),
                    "4k" => Some(ItemStorageVariant::FourK),
                    "16k" => Some(ItemStorageVariant::SixteenK),
                    "64k" => Some(ItemStorageVariant::SixtyFourK),
                    _ => None,
                });
            let Some(variant) = variant else {
                continue;
            };
            let h = ItemStorageDisk::create::<String>(variant, &config);
            if let Some(items) = d.get("items") {
                insert_stored_items(&h, items);
            }
            tracing::info!(
                slot = i,
                restored_total = h.borrow().get_all().iter().map(|a| a.amount).sum::<i64>(),
                "jos restore disk"
            );
            let item_name = d
                .get("item")
                .and_then(|x| x.as_str())
                .unwrap_or("jos:1k_storage_disk")
                .to_string();
            if i < machine.disks.len() {
                if let Some(comp) = &mut machine.composite {
                    comp.add_source(h.clone());
                }
                machine.disks[i] = Some(DiskSlot {
                    variant,
                    handle: h,
                    item_name,
                });
            }
        }
    });
}

async fn tick_machine(event: &EventRef<'_, PluginBlockEntityTickEvent>, key: &PosKey) {
    let path = STATE.with(|s| s.borrow().machines.get(key).map(|m| m.path));
    let Some(path) = path else {
        return;
    };
    if is_controller(path) {
        let stored = controller_tick(event, key, path == "creative_controller").await;
        if path == "controller" {
            update_controller_visual(event, key, stored).await;
        }
        return;
    }
    if !is_online(key) {
        return;
    }
    let Ok(ev) = event.get() else {
        return;
    };
    let world = &ev.target_world;
    if logic::has_redstone_control(path) && !redstone_work_allowed(world, key) {
        return;
    }
    match path {
        "importer" => io_import(world, key).await,
        "exporter" => io_export(world, key).await,
        "interface" => {
            io_import(world, key).await;
            io_export(world, key).await;
        }
        "external_storage" => tick_external(world, key).await,
        "constructor" => tick_constructor(world, key).await,
        "destructor" => tick_destructor(world, key).await,
        "detector" => tick_detector(key),
        "autocrafter" => tick_autocrafter(key).await,
        _ => {}
    }
}

fn machine_allows(key: &PosKey, resource: &str) -> bool {
    STATE.with(|s| {
        s.borrow()
            .machines
            .get(key)
            .map(|m| {
                logic::filter_allows(&logic::compact_filters(&m.filters), m.filter_mode, resource)
            })
            .unwrap_or(true)
    })
}

fn world_is_powered(world: &World, pos: BlockPos) -> bool {
    let neighbors: [(Face, NeighborState); 6] = Face::ALL.map(|face| {
        let (dx, dy, dz) = face.offset();
        let np = BlockPos {
            x: pos.x + dx,
            y: pos.y + dy,
            z: pos.z + dz,
        };
        let state = world.get_block_state(np);
        (
            face,
            NeighborState {
                name: state.block_name,
                properties: state.properties,
            },
        )
    });
    redstone::is_powered_from(&neighbors)
}

/// Ignore never samples. High/Low sample only until a neighbour update caches the bit.
fn redstone_needs_world_sample(mode: RedstoneMode, cached: Option<bool>) -> bool {
    mode.needs_power_sample() && cached.is_none()
}

fn redstone_work_allowed(world: &World, key: &PosKey) -> bool {
    let (mode, cached) = STATE.with(|s| {
        s.borrow()
            .machines
            .get(key)
            .map(|m| (m.redstone, m.redstone_powered))
            .unwrap_or((RedstoneMode::Ignore, None))
    });
    if !redstone_needs_world_sample(mode, cached) {
        return cached.map(|p| mode.allows(p)).unwrap_or(true);
    }
    let powered = world_is_powered(world, key.pos());
    STATE.with(|s| {
        if let Some(m) = s.borrow_mut().machines.get_mut(key) {
            m.redstone_powered = Some(powered);
        }
    });
    mode.allows(powered)
}

fn facing_neighbor(world: &World, key: &PosKey) -> Option<PosKey> {
    let state = world.get_block_state(key.pos());
    let facing = logic::facing_from_props(&state.properties)?;
    let (dx, dy, dz) = logic::facing_offset(facing)?;
    Some(PosKey {
        world: key.world.clone(),
        x: key.x + dx,
        y: key.y + dy,
        z: key.z + dz,
    })
}

fn io_neighbors(world: &World, key: &PosKey) -> Vec<PosKey> {
    let path = STATE.with(|s| s.borrow().machines.get(key).map(|m| m.path));
    match path {
        Some(p) if logic::is_attachment(p) => facing_neighbor(world, key).into_iter().collect(),
        _ => key.neighbors().to_vec(),
    }
}

fn amount_in(items: &[(String, i64)], name: &str) -> i64 {
    items
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, a)| *a)
        .unwrap_or(0)
}

fn network_count(key: &PosKey, name: &str) -> i64 {
    amount_in(&network_items(key), name)
}

async fn tick_constructor(world: &World, key: &PosKey) {
    let ops = logic::work_ops(&machine_upgrades(key));
    let mut items = network_items(key);
    let mut dirty = false;
    for _ in 0..ops {
        let Some(dest) = facing_neighbor(world, key) else {
            break;
        };
        let state = world.get_block_state(dest.pos());
        if !state.is_air {
            break;
        }
        let Some(idx) = items
            .iter()
            .position(|(n, a)| *a > 0 && machine_allows(key, n))
        else {
            break;
        };
        let name = items[idx].0.clone();
        let Some(block) = Block::from_name(&name) else {
            break;
        };
        let place = block.get_default_state();
        if extract_from_network(key, &name, 1) != 1 {
            break;
        }
        items[idx].1 -= 1;
        world
            .set_block_state(
                dest.pos(),
                place.id,
                BlockFlags::NOTIFY_NEIGHBORS | BlockFlags::NOTIFY_LISTENERS,
            )
            .await;
        dirty = true;
    }
    if dirty {
        persist_world_disks(world);
    }
}

async fn tick_destructor(world: &World, key: &PosKey) {
    let ops = logic::work_ops(&machine_upgrades(key));
    let mut dirty = false;
    for _ in 0..ops {
        let Some(target) = facing_neighbor(world, key) else {
            break;
        };
        let pos = target.pos();
        if def_at(world, pos).is_some() {
            break;
        }
        let state = world.get_block_state(pos);
        if state.is_air || state.is_liquid {
            break;
        }
        let name = namespaced(&state.block_name);
        if !machine_allows(key, &name) {
            break;
        }
        if take_from_network_insert(key, &name, 1) != 1 {
            break;
        }
        let _ = world
            .break_block(
                pos,
                false,
                BlockFlags::NOTIFY_NEIGHBORS
                    | BlockFlags::NOTIFY_LISTENERS
                    | BlockFlags::SKIP_DROPS,
            )
            .await;
        dirty = true;
    }
    if dirty {
        persist_world_disks(world);
    }
}

fn tick_detector(key: &PosKey) {
    let (filters, amount, compare) = STATE.with(|s| {
        s.borrow()
            .machines
            .get(key)
            .map(|m| (logic::compact_filters(&m.filters), m.amount, m.compare))
            .unwrap_or((Vec::new(), 1, CompareMode::GreaterEqual))
    });
    let items = network_items(key);
    let stored = if filters.is_empty() {
        items.iter().map(|(_, a)| a).sum()
    } else {
        filters.iter().map(|n| amount_in(&items, n)).sum()
    };
    let on = compare.matches(stored, amount);
    tracing::debug!(stored, amount, on, "jos detector");
}

fn storage_snapshot(key: &PosKey) -> Vec<(String, i64)> {
    STATE.with(|s| {
        s.borrow()
            .machines
            .get(key)
            .and_then(|m| m.storage.as_ref())
            .map(|h| {
                h.borrow()
                    .get_all()
                    .into_iter()
                    .filter(|a| a.amount > 0)
                    .map(|a| (a.resource, a.amount))
                    .collect()
            })
            .unwrap_or_default()
    })
}

fn sync_storage_to(key: &PosKey, items: &[(String, i64)]) {
    STATE.with(|s| {
        let st = s.borrow();
        let Some(h) = st.machines.get(key).and_then(|m| m.storage.clone()) else {
            return;
        };
        drop(st);
        let current: HashMap<String, i64> = h
            .borrow()
            .get_all()
            .into_iter()
            .filter(|ra| ra.amount > 0)
            .map(|ra| (ra.resource, ra.amount))
            .collect();
        let wanted: HashMap<String, i64> = items.iter().filter(|(_, a)| *a > 0).cloned().collect();
        for (n, old) in &current {
            let new = wanted.get(n).copied().unwrap_or(0);
            if old > &new {
                if let Some(d) = transfer_amount(old - new) {
                    h.borrow_mut().extract(n, d, Action::Execute, &EmptyActor);
                }
            }
        }
        for (n, new) in items {
            let old = current.get(n).copied().unwrap_or(0);
            if *new > old {
                if let Some(d) = transfer_amount(*new - old) {
                    h.borrow_mut().insert(n, d, Action::Execute, &EmptyActor);
                }
            }
        }
    });
}

async fn read_chest_sim(inv: &Inventory, key: &PosKey) -> ChestSim {
    let size = inv.get_size() as usize;
    let mut sim = ChestSim::empty(size, external::DEFAULT_MAX_STACK);
    for (i, slot) in sim.slots.iter_mut().enumerate() {
        let Some(item) = inv.get_item(i as u32) else {
            continue;
        };
        let name = plugin_item_id(&item).await;
        let count = i64::from(item.get_count().await);
        if count <= 0 {
            continue;
        }
        let max = i64::from(item.get_max_count().await).max(1);
        let blocked = !machine_allows(key, &name);
        *slot = ChestSlot {
            item: Some(name),
            count,
            max_stack: max,
            blocked,
        };
    }
    sim
}

async fn write_chest_from_sim(inv: &Inventory, sim: &ChestSim) {
    let size = (inv.get_size() as usize).min(sim.slots.len());
    for (i, slot) in sim.slots.iter().enumerate().take(size) {
        if slot.blocked {
            continue;
        }
        let stack = match (&slot.item, slot.count) {
            (Some(name), n) if n > 0 => {
                let n = n.min(slot.max_stack).clamp(1, 255) as u8;
                Some(named_stack(name, n).await)
            }
            _ => None,
        };
        inv.set_item(i as u32, stack).await;
    }
}

/// Facing chest is a live network source: grid insert/extract hits the cache
/// (insert capped by simulated free slots). This tick merges cache Δ and chest Δ
/// vs last, writes the fitted result, and routes overflow to other storage.
async fn tick_external(world: &World, key: &PosKey) {
    let Some(dest) = facing_neighbor(world, key) else {
        return;
    };
    let be = world.get_block_entity(dest.pos());
    let Some(inv) = be.and_then(container_inv) else {
        return;
    };
    let world_sim = read_chest_sim(&inv, key).await;
    let chest = world_sim.allowed_totals();
    let cache = external::amounts_from_pairs(&storage_snapshot(key));
    let last = STATE.with(|s| {
        s.borrow()
            .machines
            .get(key)
            .map(|m| external::amounts_from_pairs(&m.external_flush))
            .unwrap_or_default()
    });
    let merged = external::reconcile_external(&last, &cache, &chest);
    let (write_sim, fitted, overflow) = external::fit_into_chest(&world_sim, &merged);
    let fitted_pairs = external::pairs_from_amounts(&fitted);
    sync_storage_to(key, &fitted_pairs);
    STATE.with(|s| {
        if let Some(m) = s.borrow_mut().machines.get_mut(key) {
            if let Some(layout) = &m.external_layout {
                *layout.borrow_mut() = write_sim.clone();
            }
            m.external_flush = fitted_pairs;
        }
    });
    write_chest_from_sim(&inv, &write_sim).await;
    for (name, amt) in overflow {
        take_from_network_insert(key, &name, amt);
    }
}

fn parse_pattern(json: &str) -> Option<(Vec<Option<String>>, String, u8)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let ins = v.get("in")?.as_array()?;
    if ins.len() != MATRIX_SIZE {
        return None;
    }
    let mut grid = Vec::with_capacity(MATRIX_SIZE);
    for e in ins {
        grid.push(if e.is_null() {
            None
        } else {
            Some(e.as_str()?.to_string())
        });
    }
    let out = v.get("out")?.as_str()?.to_string();
    let count = u8::try_from(v.get("count")?.as_u64()?).ok()?;
    (count > 0).then_some((grid, out, count))
}

async fn tick_autocrafter(key: &PosKey) {
    let patterns: Vec<String> = STATE.with(|s| {
        s.borrow()
            .machines
            .get(key)
            .map(|m| m.patterns.iter().filter_map(Clone::clone).collect())
            .unwrap_or_default()
    });
    let ops = logic::work_ops(&machine_upgrades(key)).max(1);
    let mut crafted = 0u32;
    for json in patterns {
        if crafted >= ops {
            break;
        }
        let Some((grid, out, count)) = parse_pattern(&json) else {
            continue;
        };
        let mut need: HashMap<String, i64> = HashMap::new();
        for n in grid.into_iter().flatten() {
            *need.entry(n).or_insert(0) += 1;
        }
        if need.is_empty() {
            continue;
        }
        let items = network_items(key);
        if need.iter().any(|(n, a)| amount_in(&items, n) < *a) {
            continue;
        }
        for (n, a) in &need {
            if extract_from_network(key, n, *a) != *a {
                return;
            }
        }
        take_from_network_insert(key, &out, i64::from(count));
        crafted += 1;
    }
}

async fn handle_monitor(player: &Player, key: &PosKey) {
    if !is_online(key) {
        offline_hint(player, key);
        return;
    }
    let sneak = player.is_sneaking();
    let inv = player.get_inventory();
    let held = non_empty(inv.get_main_hand()).await;
    if let Some(item) = held {
        let name = plugin_item_id(&item).await;
        if sneak {
            let count = i64::from(item.get_count().await);
            let inserted = take_from_network_insert(key, &name, count);
            persist_network(&player.get_world(), key);
            let remain = count - inserted;
            if remain <= 0 {
                inv.set_main_hand(None).await;
            } else {
                item.set_count(remain as u8).await;
                inv.set_main_hand(Some(item)).await;
            }
            player.send_system_message(
                TextComponent::text(&format!(
                    "Inserted {inserted} {}",
                    content::label_name(&name)
                )),
                true,
            );
        } else {
            STATE.with(|s| {
                if let Some(m) = s.borrow_mut().machines.get_mut(key) {
                    m.monitor = Some(name.clone());
                }
            });
            persist_at(player, key);
            player.send_system_message(
                TextComponent::text(&format!("Monitoring {}", content::label_name(&name))),
                true,
            );
        }
        return;
    }
    let monitor = STATE.with(|s| s.borrow().machines.get(key).and_then(|m| m.monitor.clone()));
    let Some(name) = monitor else {
        player.send_system_message(
            TextComponent::text("Right-click with an item to set the Storage Monitor"),
            true,
        );
        return;
    };
    let take = if sneak { 1 } else { 64 };
    let got = extract_from_network(key, &name, take);
    persist_network(&player.get_world(), key);
    if got > 0 {
        let _ = inv
            .give_item(named_stack(&name, got as u8).await, true)
            .await;
    }
    let stored = network_count(key, &name);
    player.send_system_message(
        TextComponent::text(&format!(
            "{} x{stored} (took {got})",
            content::label_name(&name)
        )),
        true,
    );
}

fn machine_upgrades(key: &PosKey) -> Vec<String> {
    STATE.with(|s| {
        s.borrow()
            .machines
            .get(key)
            .map(|m| logic::compact_upgrades(&m.upgrades))
            .unwrap_or_default()
    })
}

async fn io_import(world: &World, key: &PosKey) {
    let ups = machine_upgrades(key);
    let qty = logic::transfer_qty(&ups);
    let ops = logic::work_ops(&ups);
    let mut dirty = false;
    for _ in 0..ops {
        let mut moved = false;
        for n in io_neighbors(world, key) {
            let be = world.get_block_entity(n.pos());
            let Some(inv) = be.and_then(container_inv) else {
                continue;
            };
            let size = inv.get_size();
            let sided = inv.is_sided();
            let face = ContainerFace::Down;
            let slots: Vec<u32> = if sided {
                inv.slots_for_face(face)
            } else {
                (0..size).collect()
            };
            for slot in slots {
                let Some(item) = inv.get_item(slot) else {
                    continue;
                };
                if sided
                    && !inv
                        .can_take_item_through_face(slot, item.clone().await, face)
                        .await
                {
                    continue;
                }
                let name = item.get_registry_key().await;
                if !machine_allows(key, &name) {
                    continue;
                }
                let have = i64::from(item.get_count().await);
                let count = have.min(qty);
                let taken = take_from_network_insert(key, &name, count);
                if taken <= 0 {
                    continue;
                }
                let remain = have - taken;
                if remain <= 0 {
                    inv.set_item(slot, None).await;
                } else {
                    item.set_count(remain as u8).await;
                    inv.set_item(slot, Some(item)).await;
                }
                dirty = true;
                moved = true;
                break;
            }
            if moved {
                break;
            }
        }
        if !moved {
            break;
        }
    }
    if dirty {
        persist_world_disks(world);
    }
}

async fn io_export(world: &World, key: &PosKey) {
    let ups = machine_upgrades(key);
    let qty = logic::transfer_qty(&ups);
    let ops = logic::work_ops(&ups);
    let mut items = network_items(key);
    let mut dirty = false;
    for _ in 0..ops {
        let Some(idx) = items
            .iter()
            .position(|(n, a)| *a > 0 && machine_allows(key, n))
        else {
            break;
        };
        let name = items[idx].0.clone();
        let amount = items[idx].1;
        let Some(want) = transfer_amount(amount.min(qty)) else {
            break;
        };
        let mut moved_any = false;
        for n in io_neighbors(world, key) {
            let be = world.get_block_entity(n.pos());
            let Some(inv) = be.and_then(container_inv) else {
                continue;
            };
            let stack = named_stack(&name, want as u8).await;
            let face = ContainerFace::Up;
            if inv.is_sided() {
                let slots = inv.slots_for_face(face);
                let mut ok = false;
                for slot in slots {
                    if inv
                        .can_place_item_through_face(slot, Some(stack.clone().await), Some(face))
                        .await
                    {
                        ok = true;
                        break;
                    }
                }
                if !ok {
                    continue;
                }
            }
            let leftover = inv.add_item(stack).await;
            let left = match leftover {
                Some(s) => i64::from(s.get_count().await),
                None => 0,
            };
            let moved = want - left;
            if moved > 0 {
                extract_from_network(key, &name, moved);
                items[idx].1 -= moved;
                dirty = true;
                moved_any = true;
                break;
            }
        }
        if !moved_any {
            break;
        }
    }
    if dirty {
        persist_world_disks(world);
    }
}

fn container_inv(be: BlockEntityType) -> Option<Inventory> {
    match be {
        BlockEntityType::ChestBlockEntity(c) => Some(c.get_container().get_inventory()),
        BlockEntityType::TrappedChestBlockEntity(c) => Some(c.get_container().get_inventory()),
        BlockEntityType::BarrelBlockEntity(c) => Some(c.get_container().get_inventory()),
        BlockEntityType::HopperBlockEntity(c) => Some(c.get_container().get_inventory()),
        BlockEntityType::DispenserBlockEntity(c) => Some(c.get_container().get_inventory()),
        BlockEntityType::DropperBlockEntity(c) => Some(c.get_container().get_inventory()),
        BlockEntityType::ShulkerBoxBlockEntity(c) => Some(c.get_container().get_inventory()),
        BlockEntityType::FurnaceBlockEntity(c) => Some(c.get_container().get_inventory()),
        BlockEntityType::ContainerBlockEntity(c) => Some(c.get_inventory()),
        _ => None,
    }
}

fn has_network(key: &PosKey) -> bool {
    STATE.with(|s| {
        s.borrow()
            .machines
            .get(key)
            .is_some_and(|m| m.container.borrow().node.network().is_some())
    })
}

/// Action-bar hint when an insert stored nothing: no network, or nowhere to put it.
async fn hint_insert_failed(player: &Player, pos: &PosKey) {
    let msg = if has_network(pos) {
        "Storage full, or no disk: put a Storage Disk in a Disk Drive on this network"
    } else {
        "No network: connect this block to a Controller with Cable"
    };
    tracing::info!(msg, "jos hint");
    player.send_system_message(TextComponent::text(msg), true);
}

fn take_from_network_insert(key: &PosKey, name: &str, amount: i64) -> i64 {
    let Some(amount) = transfer_amount(amount) else {
        return 0;
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        STATE.with(|s| {
            let st = s.borrow();
            let Some(m) = st.machines.get(key) else {
                return 0;
            };
            let Some(net) = m.container.borrow().node.network() else {
                return 0;
            };
            net.with_component_mut(|stor: &mut StorageNetworkComponentImpl| {
                stor.insert(&name.to_string(), amount, Action::Execute, &EmptyActor)
            })
        })
    }));
    match result {
        Ok(n) => n,
        Err(_) => {
            tracing::error!(amount, resource = name, "jos insert panicked; skipped");
            0
        }
    }
}

fn extract_from_network(key: &PosKey, name: &str, amount: i64) -> i64 {
    let Some(amount) = transfer_amount(amount) else {
        return 0;
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        STATE.with(|s| {
            let st = s.borrow();
            let Some(m) = st.machines.get(key) else {
                return 0;
            };
            let Some(net) = m.container.borrow().node.network() else {
                return 0;
            };
            net.with_component_mut(|stor: &mut StorageNetworkComponentImpl| {
                stor.extract(&name.to_string(), amount, Action::Execute, &EmptyActor)
            })
        })
    }));
    match result {
        Ok(n) => n,
        Err(_) => {
            tracing::error!(amount, resource = name, "jos extract panicked; skipped");
            0
        }
    }
}

fn network_items(key: &PosKey) -> Vec<(String, i64)> {
    STATE.with(|s| {
        let st = s.borrow();
        let Some(m) = st.machines.get(key) else {
            return Vec::new();
        };
        if let Some(net) = m.container.borrow().node.network() {
            return net.with_component(|stor: &StorageNetworkComponentImpl| {
                stor.get_all()
                    .into_iter()
                    .map(|a| (a.resource, a.amount))
                    .collect()
            });
        }
        if let Some(comp) = &m.composite {
            return comp
                .get_all()
                .into_iter()
                .map(|a| (a.resource, a.amount))
                .collect();
        }
        let mut items = Vec::new();
        for d in m.disks.iter().flatten() {
            for a in d.handle.borrow().get_all() {
                items.push((a.resource, a.amount));
            }
        }
        items
    })
}

async fn drop_disks(world: &World, pos: BlockPos, machine: &Machine) {
    let drop_pos = (
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    );
    for d in machine.disks.iter().flatten() {
        let stack = disk_stack_from_slot(d).await;
        let _ = world.drop_item_naturally(drop_pos, stack).await;
    }
}

const OPEN_DEDUPE: std::time::Duration = std::time::Duration::from_millis(600);
const PLACE_COOLDOWN: std::time::Duration = std::time::Duration::from_millis(600);

/// False for repeat interacts on the same block (other hand, held click) and for
/// the interact right after this player placed the block.
fn should_open(player: &Player, pos: &PosKey) -> bool {
    let id = player.get_id();
    let pid = (id.high, id.low);
    let now = std::time::Instant::now();
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        if let Some((p, at)) = st.recent_places.get(&pid)
            && p == pos
            && now.duration_since(*at) < PLACE_COOLDOWN
        {
            return false;
        }
        if let Some((p, at)) = st.recent_opens.get(&pid)
            && p == pos
            && now.duration_since(*at) < OPEN_DEDUPE
        {
            st.recent_opens.insert(pid, (pos.clone(), now));
            return false;
        }
        // Already viewing this block's GUI (e.g. a lagging duplicate packet).
        let viewing = st
            .sessions
            .iter()
            .any(|(k, sess)| k.high == id.high && k.low == id.low && sess.pos == *pos);
        st.recent_opens.insert(pid, (pos.clone(), now));
        !viewing
    })
}

async fn open_gui(player: &Player, pos: PosKey, path: &str) {
    let (screen, fallback, kind) = match path {
        "crafting_grid" => (Screen::Generic9x4, "Crafting Grid", SessionKind::Crafting),
        "pattern_grid" => (Screen::Generic9x4, "Pattern Grid", SessionKind::Pattern),
        "autocrafter" => (Screen::Generic9x3, "Autocrafter", SessionKind::Crafter),
        "disk_drive" => (Screen::Generic9x3, "Disk Drive", SessionKind::DiskDrive),
        "disk_interface" => (Screen::Generic9x3, "Disk Interface", SessionKind::DiskDrive),
        "detector" => (Screen::Generic9x3, "Detector", SessionKind::Detector),
        p if logic::has_filter_gui(p) => (
            Screen::Generic9x3,
            content::display_name(p),
            SessionKind::Filter,
        ),
        _ => (Screen::Generic9x6, "Grid", SessionKind::Grid),
    };
    let gui = Gui::new(
        screen,
        translatable(&content::gui_translation_key(path), fallback),
    );
    // Clicks are cancelled and applied in OnClick. Allow put/grab so the host
    // still delivers InventoryClickEvent with a cursor; we never close_screen.
    gui.set_allow_grab_items(true).await;
    gui.set_allow_put_items(true).await;
    let inv = gui.get_inventory().await;
    fill_gui(&inv, &pos, kind).await;
    let id = player.get_id();
    // Opening replaces whatever screen the player had; forget their old sessions.
    STATE.with(|s| {
        s.borrow_mut()
            .sessions
            .retain(|k, _| !(k.high == id.high && k.low == id.low));
    });
    let screen_id = player.open_gui(gui).await;
    if kind != SessionKind::DiskDrive && !has_network(&pos) {
        hint_insert_failed(player, &pos).await;
    }
    STATE.with(|s| {
        s.borrow_mut().sessions.insert(
            SessionKey {
                high: id.high,
                low: id.low,
                screen: screen_id,
            },
            Session { pos, kind, inv },
        );
    });
    send_storage_view(player, screen_id).await;
    tracing::info!(path, screen_id, "jos gui open");
}

async fn fill_gui(inv: &Inventory, pos: &PosKey, kind: SessionKind) {
    inv.clear().await;
    match kind {
        SessionKind::DiskDrive => {
            let disks: Vec<Option<String>> = STATE.with(|s| {
                s.borrow()
                    .machines
                    .get(pos)
                    .map(|m| {
                        m.disks
                            .iter()
                            .map(|d| d.as_ref().map(|x| x.item_name.clone()))
                            .collect()
                    })
                    .unwrap_or_default()
            });
            for (i, d) in disks.into_iter().enumerate() {
                if let Some(name) = d {
                    inv.set_item(i as u32, Some(jos_stack(&name, 1).await))
                        .await;
                }
            }
            // The drive screen shows only its disk slots; the rest stays empty.
        }
        SessionKind::Crafting => {
            for (i, m) in matrix_snapshot(pos).into_iter().enumerate() {
                if let Some((n, c)) = m {
                    inv.set_item(i as u32, Some(named_stack(&n, c).await)).await;
                }
            }
            if let Some(out) = craft_preview(pos).await {
                let stack = named_stack(&out.name, out.count).await;
                stack
                    .set_lore(vec![TextComponent::text(
                        "Click: craft. Shift-click: craft many",
                    )])
                    .await;
                inv.set_item(9, Some(stack)).await;
            }
            paint_network(inv, pos, 10, 26).await;
        }
        SessionKind::Grid => {
            paint_network(inv, pos, 0, 54).await;
        }
        SessionKind::Filter => {
            paint_filters(inv, pos).await;
        }
        SessionKind::Detector => {
            paint_detector(inv, pos).await;
        }
        SessionKind::Pattern => {
            for (i, m) in matrix_snapshot(pos).into_iter().enumerate() {
                if let Some((n, c)) = m {
                    inv.set_item(i as u32, Some(named_stack(&n, c).await)).await;
                }
            }
            if let Some(out) = craft_preview(pos).await {
                let stack = jos_stack(logic::PATTERN_ITEM, 1).await;
                let _ = stack
                    .set_typed_component(
                        DataComponent::CustomName,
                        TypedComponent::TextValue(TextComponent::text(&format!(
                            "Encode {} x{}",
                            content::label_name(&out.name),
                            out.count
                        ))),
                    )
                    .await;
                stack
                    .set_lore(vec![TextComponent::text(
                        "Click: encode this recipe onto a Pattern",
                    )])
                    .await;
                inv.set_item(9, Some(stack)).await;
            }
            paint_network(inv, pos, 10, 26).await;
        }
        SessionKind::Crafter => {
            let patterns: Vec<Option<String>> = STATE.with(|s| {
                s.borrow()
                    .machines
                    .get(pos)
                    .map(|m| m.patterns.clone())
                    .unwrap_or_default()
            });
            for (i, p) in patterns.into_iter().enumerate() {
                if let Some(json) = p {
                    let stack = jos_stack(logic::PATTERN_ITEM, 1).await;
                    stack.set_string("jos", "pattern", &json).await;
                    if let Some((_, out, count)) = parse_pattern(&json) {
                        let _ = stack
                            .set_typed_component(
                                DataComponent::CustomName,
                                TypedComponent::TextValue(TextComponent::text(&format!(
                                    "Pattern {} x{count}",
                                    content::label_name(&out)
                                ))),
                            )
                            .await;
                    }
                    inv.set_item(i as u32, Some(stack)).await;
                }
            }
            paint_upgrades(inv, pos).await;
        }
    }
}

async fn paint_filters(inv: &Inventory, pos: &PosKey) {
    let (filters, mode) = STATE.with(|s| {
        s.borrow()
            .machines
            .get(pos)
            .map(|m| (m.filters.clone(), m.filter_mode))
            .unwrap_or((Vec::new(), FilterMode::Block))
    });
    for (i, f) in filters.into_iter().take(logic::FILTER_SLOTS).enumerate() {
        if let Some(name) = f {
            let stack = named_stack(&name, 1).await;
            stack
                .set_lore(vec![TextComponent::text(
                    "Filter ghost. Click with item to set. Right-click: clear",
                )])
                .await;
            inv.set_item(i as u32, Some(stack)).await;
        }
    }
    let mode_stack = named_stack("minecraft:paper", 1).await;
    let label = match mode {
        FilterMode::Allow => "Mode ALLOW (only listed)",
        FilterMode::Block => "Mode BLOCK (all except listed)",
    };
    let _ = mode_stack
        .set_typed_component(
            DataComponent::CustomName,
            TypedComponent::TextValue(TextComponent::text(label)),
        )
        .await;
    mode_stack
        .set_lore(vec![TextComponent::text("Click to toggle allow/block")])
        .await;
    inv.set_item(logic::FILTER_MODE_SLOT as u32, Some(mode_stack))
        .await;
    paint_redstone(inv, pos).await;
    paint_upgrades(inv, pos).await;
}

async fn paint_redstone(inv: &Inventory, pos: &PosKey) {
    let Some((path, mode)) =
        STATE.with(|s| s.borrow().machines.get(pos).map(|m| (m.path, m.redstone)))
    else {
        return;
    };
    if !logic::has_redstone_control(path) {
        return;
    }
    let item = match mode {
        RedstoneMode::Ignore => "minecraft:gunpowder",
        RedstoneMode::High => "minecraft:redstone_torch",
        RedstoneMode::Low => "minecraft:redstone",
    };
    let stack = named_stack(item, 1).await;
    let label = match mode {
        RedstoneMode::Ignore => "Redstone IGNORE (always on)",
        RedstoneMode::High => "Redstone HIGH (needs signal)",
        RedstoneMode::Low => "Redstone LOW (needs no signal)",
    };
    let _ = stack
        .set_typed_component(
            DataComponent::CustomName,
            TypedComponent::TextValue(TextComponent::text(label)),
        )
        .await;
    stack
        .set_lore(vec![TextComponent::text(
            "Click to cycle Ignore / High / Low",
        )])
        .await;
    inv.set_item(logic::REDSTONE_SLOT as u32, Some(stack)).await;
}

async fn paint_upgrades(inv: &Inventory, pos: &PosKey) {
    let path = STATE.with(|s| s.borrow().machines.get(pos).map(|m| m.path));
    if !path.is_some_and(logic::has_upgrade_gui) {
        return;
    }
    let upgrades: Vec<Option<String>> = STATE.with(|s| {
        s.borrow()
            .machines
            .get(pos)
            .map(|m| m.upgrades.clone())
            .unwrap_or_default()
    });
    for (i, u) in upgrades.into_iter().take(logic::UPGRADE_SLOTS).enumerate() {
        if let Some(name) = u {
            let stack = jos_stack(&name, 1).await;
            stack
                .set_lore(vec![TextComponent::text(
                    "Upgrade. Click with speed/stack to set. Right-click: clear",
                )])
                .await;
            inv.set_item((logic::UPGRADE_SLOT0 + i) as u32, Some(stack))
                .await;
        }
    }
}

async fn paint_detector(inv: &Inventory, pos: &PosKey) {
    let (filters, amount, compare) = STATE.with(|s| {
        s.borrow()
            .machines
            .get(pos)
            .map(|m| (m.filters.clone(), m.amount, m.compare))
            .unwrap_or((
                vec![None; logic::FILTER_SLOTS],
                1,
                CompareMode::GreaterEqual,
            ))
    });
    if let Some(Some(name)) = filters.first() {
        let stack = named_stack(name, 1).await;
        stack
            .set_lore(vec![TextComponent::text(
                "Resource. Click with item to set. Right-click: clear",
            )])
            .await;
        inv.set_item(0, Some(stack)).await;
    }
    let mode = named_stack("minecraft:paper", 1).await;
    let _ = mode
        .set_typed_component(
            DataComponent::CustomName,
            TypedComponent::TextValue(TextComponent::text(&format!("Mode {}", compare.as_str()))),
        )
        .await;
    mode.set_lore(vec![TextComponent::text("Click to cycle compare mode")])
        .await;
    inv.set_item(1, Some(mode)).await;
    let amt = named_stack("minecraft:paper", amount.clamp(1, 64) as u8).await;
    let _ = amt
        .set_typed_component(
            DataComponent::CustomName,
            TypedComponent::TextValue(TextComponent::text(&format!("Amount {amount}"))),
        )
        .await;
    amt.set_lore(vec![TextComponent::text(
        "Click with a stack: amount = that count. Empty: +1 / right: -1",
    )])
    .await;
    inv.set_item(2, Some(amt)).await;
}

async fn paint_network(inv: &Inventory, pos: &PosKey, start: u32, count: u32) {
    let items = network_items(pos);
    tracing::debug!(kinds = items.len(), "jos paint network");
    for (i, (name, amount)) in items.into_iter().take(count as usize).enumerate() {
        let n = amount.clamp(1, 64) as u8;
        let stack = named_stack(&name, n).await;
        let label = format!("{} x{amount}", content::label_name(&name));
        let _ = stack
            .set_typed_component(
                DataComponent::CustomName,
                TypedComponent::TextValue(TextComponent::text(&label)),
            )
            .await;
        // The stack count caps at 64; the real total lives in the name and lore.
        stack
            .set_lore(vec![
                TextComponent::text(&format!("Stored: {amount}")),
                TextComponent::text("Click: take a stack. Right-click: take 1"),
            ])
            .await;
        inv.set_item(start + i as u32, Some(stack)).await;
    }
}

async fn handle_click(
    player: &Player,
    gui_inv: &Inventory,
    pos: PosKey,
    kind: SessionKind,
    slot: i16,
    click: ClickType,
    cursor: Option<ItemStack>,
) {
    let inv = player.get_inventory();
    if kind == SessionKind::DiskDrive && (0..9).contains(&slot) {
        let shift = matches!(click, ClickType::ShiftLeft | ClickType::ShiftRight);
        handle_disk_slot(player, gui_inv, &pos, slot as usize, cursor, shift).await;
        return;
    }
    if kind == SessionKind::DiskDrive {
        // Slots 9..27 are padding in the drive screen: nothing to insert or take there.
        fill_gui(gui_inv, &pos, kind).await;
        inv.sync();
        return;
    }
    if kind == SessionKind::Filter {
        handle_filter_click(&pos, slot, click, cursor).await;
        persist_pos(&player.get_world(), &pos);
        fill_gui(gui_inv, &pos, kind).await;
        inv.sync();
        return;
    }
    if kind == SessionKind::Crafter {
        handle_crafter_click(&pos, slot, click, cursor).await;
        persist_pos(&player.get_world(), &pos);
        fill_gui(gui_inv, &pos, kind).await;
        inv.sync();
        return;
    }
    if kind == SessionKind::Detector {
        handle_detector_click(&pos, slot, click, cursor).await;
        persist_pos(&player.get_world(), &pos);
        fill_gui(gui_inv, &pos, kind).await;
        inv.sync();
        return;
    }
    if kind == SessionKind::Pattern && (0..10).contains(&slot) {
        let shift = matches!(click, ClickType::ShiftLeft | ClickType::ShiftRight);
        let button = u8::from(matches!(click, ClickType::Right | ClickType::ShiftRight));
        if slot == 9 {
            encode_pattern(player, &pos).await;
        } else {
            matrix_click(player, &pos, slot as usize, button, shift).await;
        }
        persist_pos(&player.get_world(), &pos);
        persist_network(&player.get_world(), &pos);
        fill_gui(gui_inv, &pos, kind).await;
        inv.sync();
        return;
    }
    if kind == SessionKind::Crafting && (0..10).contains(&slot) {
        let shift = matches!(click, ClickType::ShiftLeft | ClickType::ShiftRight);
        let button = u8::from(matches!(click, ClickType::Right | ClickType::ShiftRight));
        if slot == 9 {
            craft_take(player, &pos, shift).await;
        } else {
            matrix_click(player, &pos, slot as usize, button, shift).await;
        }
        persist_pos(&player.get_world(), &pos);
        persist_network(&player.get_world(), &pos);
        fill_gui(gui_inv, &pos, kind).await;
        inv.sync();
        return;
    }
    match click {
        ClickType::Left | ClickType::Right | ClickType::ShiftLeft | ClickType::ShiftRight => {
            let cursor_count = match &cursor {
                Some(item) => i64::from(item.get_count().await),
                None => 0,
            };
            if let Some(amount) = transfer_amount(cursor_count) {
                let Some(item) = cursor else {
                    fill_gui(gui_inv, &pos, kind).await;
                    inv.sync();
                    return;
                };
                let name = plugin_item_id(&item).await;
                // RS2: left click inserts the whole held stack, right click one item.
                let amount = if matches!(click, ClickType::Right) {
                    1
                } else {
                    amount
                };
                let inserted = take_from_network_insert(&pos, &name, amount);
                tracing::info!(resource = %name, amount, inserted, "jos grid insert");
                if inserted <= 0 {
                    hint_insert_failed(player, &pos).await;
                }
                // Keep the rest of the held stack on the cursor (right click inserts only one).
                let remain = cursor_count - inserted.max(0);
                if remain <= 0 {
                    inv.set_cursor_item(None).await;
                } else {
                    item.set_count(remain as u8).await;
                    inv.set_cursor_item(Some(item)).await;
                }
            } else {
                let items = network_items(&pos);
                let idx = match kind {
                    SessionKind::Grid => slot as usize,
                    SessionKind::Crafting | SessionKind::Pattern => {
                        slot.saturating_sub(10) as usize
                    }
                    SessionKind::DiskDrive
                    | SessionKind::Filter
                    | SessionKind::Detector
                    | SessionKind::Crafter => slot.saturating_sub(9) as usize,
                };
                if let Some((name, amount)) = items.get(idx) {
                    let take = if matches!(click, ClickType::Right) {
                        1
                    } else {
                        (*amount).min(64)
                    };
                    let Some(take) = transfer_amount(take) else {
                        fill_gui(gui_inv, &pos, kind).await;
                        inv.sync();
                        return;
                    };
                    let got = extract_from_network(&pos, name, take);
                    tracing::info!(resource = %name, take, got, "jos grid extract");
                    if got > 0 {
                        inv.set_cursor_item(Some(named_stack(name, got as u8).await))
                            .await;
                    }
                }
            }
        }
        _ => {}
    }
    persist_network(&player.get_world(), &pos);
    fill_gui(gui_inv, &pos, kind).await;
    inv.sync();
}

async fn non_empty(item: Option<ItemStack>) -> Option<ItemStack> {
    let item = item?;
    if item.get_count().await == 0 || item.get_registry_key().await == "minecraft:air" {
        None
    } else {
        Some(item)
    }
}

fn top_size(kind: SessionKind) -> u32 {
    match kind {
        SessionKind::DiskDrive
        | SessionKind::Filter
        | SessionKind::Detector
        | SessionKind::Crafter => 27,
        SessionKind::Crafting | SessionKind::Pattern => 36,
        SessionKind::Grid => 54,
    }
}

async fn handle_filter_click(pos: &PosKey, slot: i16, click: ClickType, cursor: Option<ItemStack>) {
    let i = slot as usize;
    if (logic::UPGRADE_SLOT0..logic::UPGRADE_SLOT0 + logic::UPGRADE_SLOTS).contains(&i) {
        handle_upgrade_click(pos, i - logic::UPGRADE_SLOT0, click, cursor).await;
        return;
    }
    if i == logic::FILTER_MODE_SLOT {
        STATE.with(|s| {
            if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
                m.filter_mode = logic::next_filter_mode(m.filter_mode);
            }
        });
        return;
    }
    if i == logic::REDSTONE_SLOT {
        STATE.with(|s| {
            if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
                if logic::has_redstone_control(m.path) {
                    m.redstone = m.redstone.next();
                    m.redstone_powered = None;
                }
            }
        });
        return;
    }
    if i >= logic::FILTER_SLOTS {
        return;
    }
    let clear = matches!(click, ClickType::Right | ClickType::ShiftRight) && cursor.is_none();
    let name = if clear {
        None
    } else if let Some(item) = cursor {
        Some(plugin_item_id(&item).await)
    } else {
        None
    };
    if name.is_none() && !clear {
        return;
    }
    STATE.with(|s| {
        if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
            if i < m.filters.len() {
                m.filters[i] = name;
            }
        }
    });
}

async fn handle_upgrade_click(
    pos: &PosKey,
    slot: usize,
    click: ClickType,
    cursor: Option<ItemStack>,
) {
    if slot >= logic::UPGRADE_SLOTS {
        return;
    }
    let clear = matches!(click, ClickType::Right | ClickType::ShiftRight) && cursor.is_none();
    if clear {
        STATE.with(|s| {
            if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
                if slot < m.upgrades.len() {
                    m.upgrades[slot] = None;
                }
            }
        });
        return;
    }
    let Some(item) = cursor else {
        return;
    };
    let name = plugin_item_id(&item).await;
    let existing = machine_upgrades(pos);
    if !logic::can_accept_upgrade(&existing, &name) {
        return;
    }
    STATE.with(|s| {
        if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
            if slot < m.upgrades.len() {
                m.upgrades[slot] = Some(name);
            }
        }
    });
}

async fn handle_detector_click(
    pos: &PosKey,
    slot: i16,
    click: ClickType,
    cursor: Option<ItemStack>,
) {
    match slot {
        0 => handle_filter_click(pos, 0, click, cursor).await,
        1 => {
            STATE.with(|s| {
                if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
                    m.compare = m.compare.next();
                }
            });
        }
        2 => {
            if let Some(item) = cursor {
                let n = i64::from(item.get_count().await);
                STATE.with(|s| {
                    if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
                        m.amount = n.max(1);
                    }
                });
            } else {
                let delta = if matches!(click, ClickType::Right | ClickType::ShiftRight) {
                    -1
                } else if matches!(click, ClickType::ShiftLeft) {
                    10
                } else {
                    1
                };
                STATE.with(|s| {
                    if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
                        m.amount = (m.amount + delta).max(0);
                    }
                });
            }
        }
        _ => {}
    }
}

/// Shift-click from the player section: a disk goes into the first free drive
/// slot; in a grid any item goes into the network. `rel` is the index within the
/// player section (0-26 main inventory, 27-35 hotbar).
async fn shift_from_player(
    player: &Player,
    gui_inv: &Inventory,
    pos: &PosKey,
    kind: SessionKind,
    rel: u32,
    clicked: Option<ItemStack>,
) {
    let inv = player.get_inventory();
    let storage_index = if rel < 27 {
        rel as usize + 9
    } else {
        rel as usize - 27
    };
    let Some(item) = clicked else {
        inv.sync();
        return;
    };
    let name = plugin_item_id(&item).await;
    let count = i64::from(item.get_count().await);
    let mut contents = inv.get_storage_contents();
    if storage_index >= contents.len() {
        inv.sync();
        return;
    }
    match kind {
        SessionKind::DiskDrive => {
            if content::disk_variant(content::id_path(&name)).is_none() {
                inv.sync();
                return;
            }
            let free = STATE.with(|s| {
                s.borrow()
                    .machines
                    .get(pos)
                    .and_then(|m| m.disks.iter().position(Option::is_none))
            });
            let Some(free) = free else {
                inv.sync();
                return;
            };
            if insert_disk(pos, free, &item).await {
                contents[storage_index] = None;
                inv.set_storage_contents(contents).await;
                persist_at(player, pos);
                tracing::info!(slot = free, item = %name, "jos disk insert (shift)");
            }
        }
        SessionKind::Filter | SessionKind::Detector | SessionKind::Crafter => {}
        SessionKind::Grid | SessionKind::Crafting | SessionKind::Pattern => {
            if let Some(amount) = transfer_amount(count) {
                let inserted = take_from_network_insert(pos, &name, amount);
                tracing::info!(resource = %name, amount, inserted, "jos grid insert (shift)");
                if inserted <= 0 {
                    hint_insert_failed(player, pos).await;
                }
                let remain = amount - inserted;
                if remain <= 0 {
                    contents[storage_index] = None;
                } else {
                    item.set_count(remain as u8).await;
                    contents[storage_index] = Some(item);
                }
                inv.set_storage_contents(contents).await;
                persist_network(&player.get_world(), pos);
            }
        }
    }
    fill_gui(gui_inv, pos, kind).await;
    inv.sync();
}

/// Puts a disk item into drive slot `slot` (which must be empty). Returns true on success.
async fn insert_disk(pos: &PosKey, slot: usize, item: &ItemStack) -> bool {
    let name = plugin_item_id(item).await;
    let Some(variant) = content::disk_variant(content::id_path(&name)) else {
        return false;
    };
    let config = STATE.with(|s| s.borrow().config.clone());
    let handle = ItemStorageDisk::create::<String>(variant, &config);
    load_disk_contents(item, &handle).await;
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let Some(m) = st.machines.get_mut(pos) else {
            return false;
        };
        if slot >= m.disks.len() || m.disks[slot].is_some() {
            return false;
        }
        if let Some(comp) = &mut m.composite {
            comp.add_source(handle.clone());
        }
        m.disks[slot] = Some(DiskSlot {
            variant,
            handle,
            item_name: name.clone(),
        });
        true
    })
}

/// Persists drive contents after a network change (all drives with disks in this world).
fn persist_network(world: &World, _pos: &PosKey) {
    persist_world_disks(world);
}

async fn handle_disk_slot(
    player: &Player,
    gui_inv: &Inventory,
    pos: &PosKey,
    slot: usize,
    cursor: Option<ItemStack>,
    shift: bool,
) {
    let inv = player.get_inventory();
    if shift {
        shift_disk_out(player, gui_inv, pos, slot, cursor.is_some()).await;
        return;
    }
    let existing = STATE.with(|s| {
        s.borrow()
            .machines
            .get(pos)
            .and_then(|m| m.disks.get(slot).cloned())
            .flatten()
    });
    if let Some(item) = cursor {
        let name = plugin_item_id(&item).await;
        let path = content::id_path(&name);
        let Some(variant) = content::disk_variant(path) else {
            fill_gui(gui_inv, pos, SessionKind::DiskDrive).await;
            inv.sync();
            return;
        };
        let config = STATE.with(|s| s.borrow().config.clone());
        let handle = ItemStorageDisk::create::<String>(variant, &config);
        load_disk_contents(&item, &handle).await;
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            if let Some(m) = st.machines.get_mut(pos) {
                if slot < m.disks.len() {
                    if let Some(old) = m.disks[slot].take()
                        && let Some(comp) = &mut m.composite
                    {
                        comp.remove_source(&old.handle);
                    }
                    if let Some(comp) = &mut m.composite {
                        comp.add_source(handle.clone());
                    }
                    m.disks[slot] = Some(DiskSlot {
                        variant,
                        handle,
                        item_name: name.clone(),
                    });
                }
            }
        });
        persist_at(player, pos);
        tracing::info!(slot, item = %name, "jos disk insert");
        if let Some(old) = existing {
            inv.set_cursor_item(Some(disk_stack_from_slot(&old).await))
                .await;
        } else {
            inv.set_cursor_item(None).await;
        }
    } else if let Some(old) = existing {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            if let Some(m) = st.machines.get_mut(pos) {
                if slot < m.disks.len() {
                    if let Some(removed) = m.disks[slot].take()
                        && let Some(comp) = &mut m.composite
                    {
                        comp.remove_source(&removed.handle);
                    }
                }
            }
        });
        persist_at(player, pos);
        tracing::info!(slot, item = %old.item_name, "jos disk remove");
        inv.set_cursor_item(Some(disk_stack_from_slot(&old).await))
            .await;
    }
    fill_gui(gui_inv, pos, SessionKind::DiskDrive).await;
    inv.sync();
}

/// Removes the disk in `slot` from the drive and takes it out of the drive.
/// Only these two steps share state, so they are a single helper.
fn take_disk(pos: &PosKey, slot: usize) -> Option<DiskSlot> {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let m = st.machines.get_mut(pos)?;
        let removed = m.disks.get_mut(slot)?.take()?;
        if let Some(comp) = &mut m.composite {
            comp.remove_source(&removed.handle);
        }
        Some(removed)
    })
}

/// Shift-click on a filled drive slot: the disk goes straight into the player
/// inventory; if that is full it goes on the (empty) cursor, else it is dropped.
async fn shift_disk_out(
    player: &Player,
    gui_inv: &Inventory,
    pos: &PosKey,
    slot: usize,
    cursor_busy: bool,
) {
    let inv = player.get_inventory();
    if let Some(old) = take_disk(pos, slot) {
        persist_at(player, pos);
        let stack = disk_stack_from_slot(&old).await;
        let leftover = inv.give_item(stack, false).await;
        let placed = match leftover {
            None => "inventory",
            Some(rest) if !cursor_busy => {
                inv.set_cursor_item(Some(rest)).await;
                "cursor"
            }
            Some(rest) => {
                let _ = inv.give_item(rest, true).await;
                "dropped"
            }
        };
        tracing::info!(slot, item = %old.item_name, placed, "jos disk remove (shift)");
    }
    fill_gui(gui_inv, pos, SessionKind::DiskDrive).await;
    inv.sync();
}

fn persist_at(player: &Player, pos: &PosKey) {
    persist_pos(&player.get_world(), pos);
}

fn persist_pos(world: &World, pos: &PosKey) {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        if let Some(m) = st.machines.get_mut(pos) {
            persist_machine(world, pos.pos(), m);
        }
    });
}

fn persist_world_disks(world: &World) {
    let wid = world.get_id();
    let keys: Vec<PosKey> = STATE.with(|s| {
        s.borrow()
            .machines
            .iter()
            .filter(|(k, m)| k.world == wid && m.disks.iter().any(Option::is_some))
            .map(|(k, _)| k.clone())
            .collect()
    });
    for k in keys {
        persist_pos(world, &k);
    }
}

#[cfg(target_family = "wasm")]
pumpkin_plugin_api::register_plugin!(JosPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controller_states_map_look_to_blocks() {
        let off = JosBlock {
            id: 10,
            base: 10,
            count: 1,
        };
        let lit = JosBlock {
            id: 900,
            base: 900,
            count: 2,
        };
        use content::ControllerLook::*;
        for current in [10, 900, 901] {
            assert_eq!(controller_target(off, lit, current, Off), Some(10));
            assert_eq!(controller_target(off, lit, current, NearlyOff), Some(900));
            assert_eq!(controller_target(off, lit, current, On), Some(901));
        }
        assert_eq!(controller_target(off, lit, 11, On), None);
        assert_eq!(controller_target(off, lit, 902, On), None);
    }

    #[test]
    fn drive_states_keep_facing_and_count_disks() {
        let empty = JosBlock {
            id: 100,
            base: 100,
            count: 4,
        };
        let full = JosBlock {
            id: 500,
            base: 500,
            count: 32,
        };
        for facing in 0..4u16 {
            let e = empty.base + facing;
            assert_eq!(drive_target(empty, full, e, 0), Some(e));
            for n in 1..=8usize {
                let t = drive_target(empty, full, e, n).unwrap();
                assert!(full.contains(t));
                assert_eq!(target_facing(empty, full, t), facing);
                assert_eq!(t, full.base + (n as u16 - 1) * 4 + facing);
                // From the occupied block to any other count and back to empty.
                assert_eq!(drive_target(empty, full, t, 0), Some(e));
                assert_eq!(drive_target(empty, full, t, n), Some(t));
            }
            // More disks than slots clamps to a full drive.
            assert_eq!(
                drive_target(empty, full, e, 99),
                drive_target(empty, full, e, 8)
            );
        }
        assert_eq!(drive_target(empty, full, 9, 3), None);
    }

    #[test]
    fn plugin_metadata() {
        let p = JosPlugin::new();
        let meta = p.metadata();
        assert_eq!(meta.name, "jos");
        assert_eq!(meta.dependencies, vec![pf::PLUGIN_ID]);
        assert_eq!(pf::PLUGIN_ID, "modkit-core");
        assert_eq!(pf::MODKIT_REV, "1d5fb13ff13d28b8efff783c6b97cba1d11fa0e8");
    }

    #[test]
    fn break_skips_teardown_when_cancelled() {
        assert!(!break_teardown_allowed(true));
        assert!(break_teardown_allowed(false));
    }

    #[test]
    fn on_break_priority_is_after_protection_high() {
        // pumpkin-core EventPriority: "lower priority values are executed first".
        // Highest first, Lowest last. Teams protect registers High.
        fn rank(p: EventPriority) -> u8 {
            match p {
                EventPriority::Highest => 0,
                EventPriority::High => 1,
                EventPriority::Normal => 2,
                EventPriority::Low => 3,
                EventPriority::Lowest => 4,
            }
        }
        assert!(rank(EventPriority::Highest) < rank(EventPriority::High));
        assert!(rank(EventPriority::High) < rank(ON_BREAK_PRIORITY));
        assert_eq!(ON_BREAK_PRIORITY, EventPriority::Lowest);
    }

    #[test]
    fn transfer_amount_rejects_zero() {
        assert_eq!(transfer_amount(0), None);
        assert_eq!(transfer_amount(-1), None);
        assert_eq!(transfer_amount(1), Some(1));
    }

    #[test]
    fn redstone_ignore_skips_world_sample() {
        assert!(!redstone_needs_world_sample(RedstoneMode::Ignore, None));
        assert!(!redstone_needs_world_sample(
            RedstoneMode::Ignore,
            Some(true)
        ));
        assert!(redstone_needs_world_sample(RedstoneMode::High, None));
        assert!(!redstone_needs_world_sample(
            RedstoneMode::High,
            Some(false)
        ));
        assert!(redstone_needs_world_sample(RedstoneMode::Low, None));
    }

    #[test]
    fn persist_json_hash_is_stable_and_changes() {
        assert_eq!(persist_json_hash("abc"), persist_json_hash("abc"));
        assert_ne!(persist_json_hash("abc"), persist_json_hash("abd"));
    }

    #[test]
    fn amount_in_finds_named_count() {
        let items = vec![("minecraft:dirt".into(), 3), ("minecraft:stone".into(), 0)];
        assert_eq!(amount_in(&items, "minecraft:dirt"), 3);
        assert_eq!(amount_in(&items, "minecraft:stone"), 0);
        assert_eq!(amount_in(&items, "minecraft:oak_log"), 0);
    }

    #[test]
    fn disk_items_json_roundtrip() {
        let h = ItemStorageDisk::create_default::<String>(ItemStorageVariant::OneK);
        h.borrow_mut()
            .insert(&"minecraft:dirt".into(), 12, Action::Execute, &EmptyActor);
        let v: serde_json::Value = serde_json::from_str(&disk_items_json(&h)).unwrap();
        let h2 = ItemStorageDisk::create_default::<String>(ItemStorageVariant::OneK);
        insert_stored_items(&h2, v.get("items").unwrap());
        assert_eq!(h2.borrow().get_stored(), 12);
    }

    #[test]
    fn disk_items_legacy_array_still_loads() {
        let h = ItemStorageDisk::create_default::<String>(ItemStorageVariant::OneK);
        insert_stored_items(&h, &serde_json::json!([["minecraft:dirt", 3]]));
        assert_eq!(h.borrow().get_stored(), 3);
        insert_stored_items(&h, &serde_json::json!([]));
        insert_stored_items(
            &h,
            &serde_json::json!([{"item": "minecraft:stone", "amount": 2}]),
        );
        assert_eq!(h.borrow().get_stored(), 5);
    }

    /// Stacking identity encode_pattern writes. ItemModel stays [`logic::PATTERN_ITEM`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    struct EncodedPatternStack {
        item_model: &'static str,
        jos_id: &'static str,
        pattern: String,
    }

    fn encoded_pattern_stack(recipe_json: &str) -> EncodedPatternStack {
        EncodedPatternStack {
            item_model: logic::PATTERN_ITEM,
            jos_id: logic::PATTERN_ITEM,
            pattern: recipe_json.to_string(),
        }
    }

    #[test]
    fn old_and_new_encoded_pattern_stacks_compare_equal() {
        let recipe = r#"{"in":[null,null,null,null,null,null,null,null,null],"out":"minecraft:stick","count":4}"#;
        let old = EncodedPatternStack {
            item_model: "jos:pattern",
            jos_id: "jos:pattern",
            pattern: recipe.into(),
        };
        let new = encoded_pattern_stack(recipe);
        assert_eq!(old, new);
        let split_item_model = EncodedPatternStack {
            item_model: "jos:pattern/crafting",
            jos_id: "jos:pattern",
            pattern: recipe.into(),
        };
        assert_ne!(old, split_item_model);
    }
}

// ---------------------------------------------------------------------------
// Native storage screens (companion clients with CAP_STORAGE).
//
// The chest menu stays the real container: vanilla clients use it as before, and the
// companion client draws its own screen over the same menu (player inventory and cursor
// keep their vanilla sync). The client gets the full item list here, with no 54-type cap,
// and sends storage actions for clicks in its item view.
// ---------------------------------------------------------------------------

fn session_key(player: &Player, screen_id: u8) -> SessionKey {
    let id = player.get_id();
    SessionKey {
        high: id.high,
        low: id.low,
        screen: screen_id,
    }
}

fn session_for(player: &Player, screen_id: u8) -> Option<(PosKey, SessionKind)> {
    let key = session_key(player, screen_id);
    STATE.with(|s| {
        s.borrow()
            .sessions
            .get(&key)
            .map(|x| (x.pos.clone(), x.kind))
    })
}

fn namespaced(name: &str) -> String {
    if name.contains(':') {
        name.to_string()
    } else {
        format!("minecraft:{name}")
    }
}

/// Used and capacity over every disk reachable from `key` (its network, else its own disks).
fn storage_totals(key: &PosKey) -> (i64, i64, bool) {
    STATE.with(|s| {
        let st = s.borrow();
        let Some(m) = st.machines.get(key) else {
            return (0, 0, false);
        };
        let net = m.container.borrow().node.network();
        let mut used = 0i64;
        let mut cap = 0i64;
        let mut any = false;
        for other in st.machines.values() {
            let same = match (&net, other.container.borrow().node.network()) {
                (Some(a), Some(b)) => a.same(&b),
                (None, _) => std::ptr::eq(other, m),
                _ => false,
            };
            if !same {
                continue;
            }
            for d in other.disks.iter().flatten() {
                any = true;
                let h = d.handle.borrow();
                used += h.get_stored();
                cap += h.capacity().unwrap_or(0);
            }
        }
        (used, cap, any)
    })
}

fn drive_disks(key: &PosKey) -> Vec<protocol::ViewDisk> {
    STATE.with(|s| {
        let st = s.borrow();
        let Some(m) = st.machines.get(key) else {
            return Vec::new();
        };
        m.disks
            .iter()
            .enumerate()
            .filter_map(|(i, d)| {
                d.as_ref().map(|d| {
                    let h = d.handle.borrow();
                    protocol::ViewDisk {
                        slot: i as u8,
                        used: h.get_stored(),
                        capacity: h.capacity().unwrap_or(0),
                    }
                })
            })
            .collect()
    })
}

async fn send_storage_view(player: &Player, screen_id: u8) {
    let id = player.get_id();
    let enabled = STATE.with(|s| s.borrow().storage_ui.contains(&(id.high, id.low)));
    if !enabled {
        return;
    }
    let Some((pos, kind)) = session_for(player, screen_id) else {
        return;
    };
    let (used, capacity, any) = storage_totals(&pos);
    let view = match kind {
        SessionKind::DiskDrive
        | SessionKind::Filter
        | SessionKind::Detector
        | SessionKind::Crafter => protocol::StorageView {
            container_id: u32::from(screen_id),
            kind: protocol::VIEW_DRIVE,
            connected: has_network(&pos),
            used,
            capacity,
            entries: Vec::new(),
            disks: drive_disks(&pos),
            matrix: Vec::new(),
            output: protocol::ViewStack::default(),
        },
        SessionKind::Grid | SessionKind::Crafting | SessionKind::Pattern => protocol::StorageView {
            container_id: u32::from(screen_id),
            kind: if kind == SessionKind::Grid {
                protocol::VIEW_GRID
            } else {
                protocol::VIEW_CRAFTING
            },
            connected: has_network(&pos) && any,
            used,
            capacity,
            entries: network_items(&pos)
                .into_iter()
                .filter(|(_, a)| *a > 0)
                .map(|(item, amount)| protocol::ViewEntry {
                    item: namespaced(&item),
                    amount,
                })
                .collect(),
            disks: Vec::new(),
            matrix: if matches!(kind, SessionKind::Crafting | SessionKind::Pattern) {
                matrix_snapshot(&pos)
                    .into_iter()
                    .map(|m| match m {
                        Some((n, c)) => protocol::ViewStack {
                            item: namespaced(&n),
                            count: c,
                        },
                        None => protocol::ViewStack::default(),
                    })
                    .collect()
            } else {
                Vec::new()
            },
            output: if kind == SessionKind::Crafting {
                craft_preview(&pos)
                    .await
                    .map(|o| protocol::ViewStack {
                        item: namespaced(&o.name),
                        count: o.count,
                    })
                    .unwrap_or_default()
            } else {
                protocol::ViewStack::default()
            },
        },
    };
    if let Some(java) = player.as_java() {
        java.send_custom_payload(
            protocol::CHANNEL_S2C.to_string(),
            protocol::encode_storage_view(&view),
        )
        .await;
    }
}

/// How many to take for an extract click, RS style: left = up to a stack,
/// right = half a stack (rounded up), shift = up to a stack into the inventory.
fn extract_amount(stored: i64, max_stack: i64, button: u8) -> i64 {
    let stack = stored.min(max_stack.max(1));
    if button == 1 { (stack + 1) / 2 } else { stack }
}

async fn handle_storage_action(player: &Player, a: protocol::StorageAction) {
    let Ok(screen_id) = u8::try_from(a.container_id) else {
        return;
    };
    let Some((pos, kind)) = session_for(player, screen_id) else {
        tracing::debug!(
            container = a.container_id,
            "jos storage action without session"
        );
        return;
    };
    if kind == SessionKind::DiskDrive {
        return;
    }
    if !is_online(&pos) {
        offline_hint(player, &pos);
        return;
    }
    let inv = player.get_inventory();
    let cursor = non_empty(inv.get_cursor_item()).await;
    match a.action {
        protocol::ACTION_INSERT => {
            let Some(item) = cursor else {
                return;
            };
            let name = plugin_item_id(&item).await;
            let count = i64::from(item.get_count().await);
            let want = if a.button == 1 { 1 } else { count };
            let inserted = take_from_network_insert(&pos, &name, want);
            tracing::info!(resource = %name, want, inserted, "jos view insert");
            if inserted <= 0 {
                hint_insert_failed(player, &pos).await;
            }
            let remain = count - inserted.max(0);
            if remain <= 0 {
                inv.set_cursor_item(None).await;
            } else {
                item.set_count(remain as u8).await;
                inv.set_cursor_item(Some(item)).await;
            }
        }
        protocol::ACTION_EXTRACT => {
            let name = a
                .item
                .strip_prefix("minecraft:")
                .unwrap_or(&a.item)
                .to_string();
            let stored = network_items(&pos)
                .into_iter()
                .find(|(n, _)| *n == name || namespaced(n) == a.item);
            let Some((name, stored)) = stored else {
                send_storage_view(player, screen_id).await;
                return;
            };
            let probe = named_stack(&name, 1).await;
            let max_stack = i64::from(probe.get_max_count().await);
            if a.shift {
                let take = extract_amount(stored, max_stack, 0);
                let got = extract_from_network(&pos, &name, take);
                if got > 0 {
                    let leftover = inv
                        .give_item(named_stack(&name, got as u8).await, false)
                        .await;
                    if let Some(rest) = leftover {
                        let back = i64::from(rest.get_count().await);
                        if back > 0 {
                            take_from_network_insert(&pos, &name, back);
                        }
                    }
                }
                tracing::info!(resource = %name, take, got, "jos view extract to inventory");
            } else {
                if let Some(held) = cursor {
                    // Clicking the view with an item inserts it, as in RS2.
                    let hname = plugin_item_id(&held).await;
                    let count = i64::from(held.get_count().await);
                    let want = if a.button == 1 { 1 } else { count };
                    let inserted = take_from_network_insert(&pos, &hname, want);
                    let remain = count - inserted.max(0);
                    if remain <= 0 {
                        inv.set_cursor_item(None).await;
                    } else {
                        held.set_count(remain as u8).await;
                        inv.set_cursor_item(Some(held)).await;
                    }
                } else {
                    let take = extract_amount(stored, max_stack, a.button);
                    let got = extract_from_network(&pos, &name, take);
                    if got > 0 {
                        inv.set_cursor_item(Some(named_stack(&name, got as u8).await))
                            .await;
                    }
                    tracing::info!(resource = %name, take, got, "jos view extract");
                }
            }
        }
        _ => return,
    }
    persist_network(&player.get_world(), &pos);
    // Repaint the chest slots too (vanilla view of the same session).
    let key = session_key(player, screen_id);
    let session = STATE.with(|s| s.borrow_mut().sessions.remove(&key));
    if let Some(session) = session {
        fill_gui(&session.inv, &pos, kind).await;
        STATE.with(|s| {
            s.borrow_mut().sessions.insert(key, session);
        });
    }
    inv.sync();
    send_storage_view(player, screen_id).await;
}

// ---------------------------------------------------------------------------
// Crafting Grid: a persistent 3x3 matrix per block, matched against the server's real
// recipes (fork WIT `recipe-manager.match-crafting`), with ingredients pulled from the
// network after each craft.

const MATRIX_SIZE: usize = 9;

fn ensure_recipes(server: &Server) {
    if STATE.with(|s| s.borrow().recipes.is_some()) {
        return;
    }
    let rm = Rc::new(server.get_recipe_manager());
    STATE.with(|s| s.borrow_mut().recipes = Some(rm));
}

fn matrix_snapshot(pos: &PosKey) -> Vec<Option<(String, u8)>> {
    STATE.with(|s| {
        s.borrow()
            .machines
            .get(pos)
            .map(|m| m.matrix.clone())
            .unwrap_or_default()
    })
}

fn matrix_set(pos: &PosKey, i: usize, v: Option<(String, u8)>) {
    STATE.with(|s| {
        if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
            if i < m.matrix.len() {
                m.matrix[i] = v;
            }
        }
    });
}

/// What the current matrix would craft.
struct CraftOut {
    name: String,
    count: u8,
    remainders: Vec<Option<(String, u8)>>,
}

async fn craft_preview(pos: &PosKey) -> Option<CraftOut> {
    let snap = matrix_snapshot(pos);
    if snap.len() != MATRIX_SIZE || snap.iter().all(Option::is_none) {
        return None;
    }
    let rm = STATE.with(|s| s.borrow().recipes.clone())?;
    let mut grid = Vec::with_capacity(MATRIX_SIZE);
    for e in &snap {
        grid.push(match e {
            Some((n, _)) => Some(named_stack(n, 1).await),
            None => None,
        });
    }
    let m = rm.match_crafting(3, 3, grid).await?;
    let name = plugin_item_id(&m.output).await;
    let count = m.output.get_count().await;
    if count == 0 {
        return None;
    }
    let mut remainders = Vec::with_capacity(MATRIX_SIZE);
    for r in m.remainders {
        remainders.push(match non_empty(r).await {
            Some(st) => Some((plugin_item_id(&st).await, st.get_count().await)),
            None => None,
        });
    }
    Some(CraftOut {
        name,
        count,
        remainders,
    })
}

/// Gives `count` of `name` to the player, putting what does not fit into the network and
/// dropping the rest at their feet.
async fn give_or_store(player: &Player, pos: &PosKey, name: &str, count: i64) {
    let mut left = count;
    while left > 0 {
        let n = left.min(64);
        let leftover = player
            .get_inventory()
            .give_item(named_stack(name, n as u8).await, false)
            .await;
        left -= n;
        if let Some(rest) = leftover {
            let back = i64::from(rest.get_count().await);
            if back > 0 {
                let stored = take_from_network_insert(pos, name, back).max(0);
                if stored < back {
                    let _ = player
                        .get_inventory()
                        .give_item(named_stack(name, (back - stored) as u8).await, true)
                        .await;
                }
            }
        }
    }
}

async fn matrix_click(player: &Player, pos: &PosKey, slot: usize, button: u8, shift: bool) {
    if slot >= MATRIX_SIZE {
        return;
    }
    let inv = player.get_inventory();
    let cur = matrix_snapshot(pos).get(slot).cloned().flatten();
    if shift {
        if let Some((n, c)) = cur {
            let stored = take_from_network_insert(pos, &n, i64::from(c)).max(0);
            let rest = i64::from(c) - stored;
            if rest > 0 {
                give_or_store(player, pos, &n, rest).await;
            }
            matrix_set(pos, slot, None);
        }
        return;
    }
    let cursor = non_empty(inv.get_cursor_item()).await;
    match cursor {
        Some(held) => {
            let hn = plugin_item_id(&held).await;
            let hc = i64::from(held.get_count().await);
            let max = i64::from(held.get_max_count().await).max(1);
            let want = if button == 1 { 1 } else { hc };
            match cur {
                None => {
                    matrix_set(pos, slot, Some((hn, want as u8)));
                    set_cursor_count(&inv, held, hc - want).await;
                }
                Some((n, k)) if n == hn => {
                    let put = want.min(max - i64::from(k)).max(0);
                    if put > 0 {
                        matrix_set(pos, slot, Some((n, (i64::from(k) + put) as u8)));
                        set_cursor_count(&inv, held, hc - put).await;
                    }
                }
                Some((n, k)) => {
                    // Swap: the slot's stack goes to the cursor, the cursor's into the slot.
                    matrix_set(pos, slot, Some((hn, hc.min(64) as u8)));
                    inv.set_cursor_item(Some(named_stack(&n, k).await)).await;
                }
            }
        }
        None => {
            if let Some((n, k)) = cur {
                let take = if button == 1 {
                    (i64::from(k) + 1) / 2
                } else {
                    i64::from(k)
                };
                inv.set_cursor_item(Some(named_stack(&n, take as u8).await))
                    .await;
                let left = i64::from(k) - take;
                matrix_set(pos, slot, (left > 0).then_some((n, left as u8)));
            }
        }
    }
}

async fn encode_pattern(player: &Player, pos: &PosKey) {
    let Some(out) = craft_preview(pos).await else {
        return;
    };
    let snap = matrix_snapshot(pos);
    let ins: Vec<serde_json::Value> = snap
        .iter()
        .map(|s| match s {
            Some((n, _)) => serde_json::Value::String(n.clone()),
            None => serde_json::Value::Null,
        })
        .collect();
    let json = serde_json::json!({
        "in": ins,
        "out": out.name,
        "count": out.count,
    })
    .to_string();
    // ItemModel stays PATTERN_ITEM (jos_stack). Client items/pattern.json
    // picks the crafting icon from custom_name, which encoded stacks already set.
    let stack = jos_stack(logic::PATTERN_ITEM, 1).await;
    stack.set_string("jos", "pattern", &json).await;
    let _ = stack
        .set_typed_component(
            DataComponent::CustomName,
            TypedComponent::TextValue(TextComponent::text(&format!(
                "Pattern {} x{}",
                content::label_name(&out.name),
                out.count
            ))),
        )
        .await;
    let inv = player.get_inventory();
    if inv.get_cursor_item().is_none() {
        inv.set_cursor_item(Some(stack)).await;
    } else {
        let leftover = inv.give_item(stack, true).await;
        if leftover.is_some() {
            player.send_system_message(TextComponent::text("Inventory full"), true);
        }
    }
}

async fn handle_crafter_click(
    pos: &PosKey,
    slot: i16,
    click: ClickType,
    cursor: Option<ItemStack>,
) {
    let i = slot as usize;
    if (logic::UPGRADE_SLOT0..logic::UPGRADE_SLOT0 + logic::UPGRADE_SLOTS).contains(&i) {
        handle_upgrade_click(pos, i - logic::UPGRADE_SLOT0, click, cursor).await;
        return;
    }
    if i >= logic::PATTERN_SLOTS {
        return;
    }
    let clear = matches!(click, ClickType::Right | ClickType::ShiftRight) && cursor.is_none();
    if clear {
        STATE.with(|s| {
            if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
                if i < m.patterns.len() {
                    m.patterns[i] = None;
                }
            }
        });
        return;
    }
    let Some(item) = cursor else {
        return;
    };
    if plugin_item_id(&item).await != logic::PATTERN_ITEM {
        return;
    }
    let Some(json) = item.get_string("jos", "pattern").await else {
        return;
    };
    if parse_pattern(&json).is_none() {
        return;
    }
    STATE.with(|s| {
        if let Some(m) = s.borrow_mut().machines.get_mut(pos) {
            if i < m.patterns.len() {
                m.patterns[i] = Some(json);
            }
        }
    });
}

/// Drag distribution: puts up to `count` of the cursor stack into an empty or matching matrix slot.
async fn matrix_put(player: &Player, pos: &PosKey, slot: usize, count: i64) {
    if slot >= MATRIX_SIZE || count <= 0 {
        return;
    }
    let inv = player.get_inventory();
    let Some(held) = non_empty(inv.get_cursor_item()).await else {
        return;
    };
    let hn = plugin_item_id(&held).await;
    let hc = i64::from(held.get_count().await);
    let max = i64::from(held.get_max_count().await).max(1);
    let have = match matrix_snapshot(pos).get(slot).cloned().flatten() {
        None => 0,
        Some((n, k)) if n == hn => i64::from(k),
        Some(_) => return,
    };
    let put = count.min(hc).min(max - have).max(0);
    if put > 0 {
        matrix_set(pos, slot, Some((hn, (have + put) as u8)));
        set_cursor_count(&inv, held, hc - put).await;
    }
}

async fn set_cursor_count(inv: &PlayerInventory, held: ItemStack, left: i64) {
    if left <= 0 {
        inv.set_cursor_item(None).await;
    } else {
        held.set_count(left as u8).await;
        inv.set_cursor_item(Some(held)).await;
    }
}

/// Takes the output once (to the cursor) or, with shift, up to 64 crafts into the inventory.
/// Each craft consumes one of every ingredient, returns remainders (buckets, bottles) and then
/// refills the matrix from the network.
async fn craft_take(player: &Player, pos: &PosKey, shift: bool) {
    let inv = player.get_inventory();
    let mut crafted = 0;
    for _ in 0..(if shift { 64 } else { 1 }) {
        let Some(out) = craft_preview(pos).await else {
            break;
        };
        let held = if shift {
            None
        } else {
            non_empty(inv.get_cursor_item()).await
        };
        if let Some(h) = &held {
            let hn = plugin_item_id(h).await;
            let room = i64::from(h.get_max_count().await) - i64::from(h.get_count().await);
            if hn != out.name || room < i64::from(out.count) {
                break;
            }
        }
        let before = matrix_snapshot(pos);
        let mut overflow: Vec<(String, u8)> = Vec::new();
        for (i, slot) in before.iter().enumerate() {
            let Some((n, c)) = slot else { continue };
            let mut next = (*c > 1).then(|| (n.clone(), c - 1));
            if let Some(Some((rn, rc))) = out.remainders.get(i) {
                match &mut next {
                    None => next = Some((rn.clone(), *rc)),
                    Some((nn, nc)) if nn == rn && u16::from(*nc) + u16::from(*rc) <= 64 => {
                        *nc += rc
                    }
                    Some(_) => overflow.push((rn.clone(), *rc)),
                }
            }
            matrix_set(pos, i, next);
        }
        for (n, c) in overflow {
            give_or_store(player, pos, &n, i64::from(c)).await;
        }
        match held {
            Some(h) => {
                let total = i64::from(h.get_count().await) + i64::from(out.count);
                h.set_count(total as u8).await;
                inv.set_cursor_item(Some(h)).await;
            }
            None if !shift => {
                inv.set_cursor_item(Some(named_stack(&out.name, out.count).await))
                    .await;
            }
            None => give_or_store(player, pos, &out.name, i64::from(out.count)).await,
        }
        crafted += 1;
        // Pull from the network: top each ingredient slot back up to what was placed.
        let now = matrix_snapshot(pos);
        for (i, slot) in before.iter().enumerate() {
            let Some((n, want)) = slot else { continue };
            let have = match now.get(i).cloned().flatten() {
                None => 0,
                Some((cn, cc)) if cn == *n => i64::from(cc),
                Some(_) => continue,
            };
            let need = i64::from(*want) - have;
            if need > 0 {
                let got = extract_from_network(pos, n, need).max(0);
                if got > 0 {
                    matrix_set(pos, i, Some((n.clone(), (have + got) as u8)));
                }
            }
        }
    }
    tracing::info!(shift, crafted, "jos craft take");
}

async fn craft_pull(pos: &PosKey, item: &str, slot: u8) {
    let name = network_items(pos)
        .into_iter()
        .find(|(n, a)| *a > 0 && (n == item || namespaced(n) == item))
        .map(|(n, _)| n);
    let Some(name) = name else { return };
    let snap = matrix_snapshot(pos);
    let target = if slot == 255 {
        snap.iter().position(|m| match m {
            None => true,
            Some((n, c)) => *n == name && *c < 64,
        })
    } else {
        let i = slot as usize;
        snap.get(i).and_then(|m| match m {
            None => Some(i),
            Some((n, c)) if *n == name && *c < 64 => Some(i),
            _ => None,
        })
    };
    let Some(i) = target else { return };
    if extract_from_network(pos, &name, 1) > 0 {
        let c = snap[i].as_ref().map_or(0, |m| m.1);
        matrix_set(pos, i, Some((name, c + 1)));
    }
}

async fn handle_craft_action(player: &Player, a: protocol::CraftAction) {
    let Ok(screen_id) = u8::try_from(a.container_id) else {
        return;
    };
    let Some((pos, kind)) = session_for(player, screen_id) else {
        return;
    };
    if kind != SessionKind::Crafting {
        return;
    }
    match a.op {
        protocol::CRAFT_MATRIX_CLICK => {
            matrix_click(player, &pos, a.slot as usize, a.button, a.shift).await;
        }
        protocol::CRAFT_MATRIX_PUT => {
            matrix_put(player, &pos, a.slot as usize, i64::from(a.button)).await;
        }
        protocol::CRAFT_TAKE => craft_take(player, &pos, a.shift).await,
        protocol::CRAFT_PULL => craft_pull(&pos, &a.item, a.slot).await,
        protocol::CRAFT_CLEAR => {
            for i in 0..MATRIX_SIZE {
                matrix_click(player, &pos, i, 0, true).await;
            }
        }
        _ => return,
    }
    let world = player.get_world();
    persist_pos(&world, &pos);
    persist_network(&world, &pos);
    let key = session_key(player, screen_id);
    let session = STATE.with(|s| s.borrow_mut().sessions.remove(&key));
    if let Some(session) = session {
        fill_gui(&session.inv, &pos, kind).await;
        STATE.with(|s| {
            s.borrow_mut().sessions.insert(key, session);
        });
    }
    player.get_inventory().sync();
    send_storage_view(player, screen_id).await;
}

#[cfg(test)]
mod storage_ui_tests {
    use super::extract_amount;

    #[test]
    fn extract_amounts_follow_rs_semantics() {
        assert_eq!(extract_amount(1000, 64, 0), 64);
        assert_eq!(extract_amount(1000, 64, 1), 32);
        assert_eq!(extract_amount(5, 64, 1), 3);
        assert_eq!(extract_amount(5, 64, 0), 5);
        assert_eq!(extract_amount(10, 1, 0), 1);
        assert_eq!(extract_amount(1, 16, 1), 1);
    }
}
