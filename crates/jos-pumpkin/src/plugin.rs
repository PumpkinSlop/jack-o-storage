//! Host wiring. Native tests compile this module; `register_plugin!` is wasm-only.
#![allow(dead_code, clippy::collapsible_if)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use jos_core::{Action, EnergyConfig, PumpkinFlux};
use jos_network::{
    ConnectionProvider, Connections, ContainerHandle, NetworkBuilder, NetworkBuilderImpl,
    NetworkHandle, NetworkNode, SimpleContainer, StorageNetworkComponentImpl,
};
use jos_storage::{
    CompositeStorageImpl, EmptyActor, ItemStorageDisk, ItemStorageVariant, Storage, StorageHandle,
    handle,
};
use pumpkin_plugin_api::block_registry::{self, FallbackKind, PluginBlockState};
use pumpkin_plugin_api::commands::CommandHandler;
use pumpkin_plugin_api::config_phase;
use pumpkin_plugin_api::data_components::DataComponent;
use pumpkin_plugin_api::energy;
use pumpkin_plugin_api::events::{
    BlockBreakEvent, BlockPlaceEvent, EventHandler, EventRef, InventoryClickEvent,
    InventoryCloseEvent, PlayerConfigureEvent, PlayerCustomPayloadEvent, PlayerInteractEvent,
    PlayerJoinEvent, PlayerResourcePackStatusEvent, PluginBlockEntityTickEvent,
};
use pumpkin_plugin_api::gui::Gui;
use pumpkin_plugin_api::host::command::{
    Command, CommandError, CommandNode, CommandSender, ConsumedArgs,
};
use pumpkin_plugin_api::host::event::EventPriority;
use pumpkin_plugin_api::inventory::Inventory;
use pumpkin_plugin_api::inventory_wit::ContainerFace;
use pumpkin_plugin_api::item_registry::{self, PluginItem};
use pumpkin_plugin_api::item_stack::TypedComponent;
use pumpkin_plugin_api::permissions;
use pumpkin_plugin_api::player::Player;
use pumpkin_plugin_api::plugin_block_entity;
use pumpkin_plugin_api::resource_pack;
use pumpkin_plugin_api::world::{BlockFlags, BlockPos, World};
use pumpkin_plugin_api::{
    Context, ItemStack, Plugin, PluginMetadata, Result, Screen, Server, TextComponent,
    block_entity::BlockEntityType, common::ClickType, events_wit::InteractAction,
};

use crate::content::{self, BlockDef, Fallback};
use crate::nbt;
use crate::pack;
use crate::protocol::{self, RegistryBlock, RegistryItem, RegistrySync};

const ENERGY_TOML: &str = include_str!("../../../config/energy.toml");

thread_local! {
    static STATE: RefCell<PluginState> = RefCell::new(PluginState::new());
}

struct PluginState {
    config: EnergyConfig,
    builder: NetworkBuilderImpl,
    blocks: HashMap<String, PluginBlockState>,
    items: HashMap<String, PluginItem>,
    registry: RegistrySync,
    machines: HashMap<PosKey, Machine>,
    sessions: HashMap<SessionKey, Session>,
    companions: HashSet<(u64, u64)>,
}

impl PluginState {
    fn new() -> Self {
        let config = EnergyConfig::from_toml_str(ENERGY_TOML).unwrap_or_default();
        Self {
            config,
            builder: NetworkBuilderImpl::standard(),
            blocks: HashMap::new(),
            items: HashMap::new(),
            registry: RegistrySync {
                blocks: Vec::new(),
                items: Vec::new(),
                pack_sha1: String::new(),
                pack_url: String::new(),
            },
            machines: HashMap::new(),
            sessions: HashMap::new(),
            companions: HashSet::new(),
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SessionKind {
    Grid,
    Crafting,
    DiskDrive,
}

struct Machine {
    path: &'static str,
    state_id: u16,
    container: ContainerHandle,
    storage: Option<StorageHandle<String>>,
    disks: Vec<Option<DiskSlot>>,
    usage: PumpkinFlux,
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
            dependencies: vec![],
            permissions: vec![
                permissions::FS_READ_DATA.into(),
                permissions::FS_WRITE_DATA.into(),
            ],
        }
    }

    async fn on_load(&self, context: Context) -> Result<()> {
        register_content()?;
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
            EventPriority::High,
            true,
        );
        context.register_event_handler::<BlockBreakEvent, _>(OnBreak, EventPriority::High, true);
        context.register_event_handler::<PluginBlockEntityTickEvent, _>(
            OnTick,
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
            .then(CommandNode::literal("give").execute(KitCmd));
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
        context.register_command(jos, "jos.command");
        tracing::info!("jos plugin loaded");
        Ok(())
    }
}

fn register_content() -> Result<()> {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        for b in content::BLOCKS {
            let kind = match b.fallback {
                Fallback::FullBlock => FallbackKind::FullBlock,
                Fallback::Cable => FallbackKind::Cable,
            };
            let states =
                block_registry::register_block(b.name, &[Vec::<(String, String)>::new()], kind)
                    .map_err(|e| format!("block {}: {e}", b.name))?;
            let state = states
                .into_iter()
                .next()
                .ok_or_else(|| format!("no state for {}", b.name))?;
            plugin_block_entity::register_type(b.be_type, b.ticking)
                .map_err(|e| format!("be {}: {e}", b.be_type))?;
            st.registry.blocks.push(RegistryBlock {
                id: state.id,
                fallback_id: state.fallback_id,
                name: state.name.clone(),
                properties: state.properties.clone(),
            });
            st.blocks.insert(b.name.to_string(), state);
        }
        for i in content::ITEMS {
            let item = item_registry::register_item(i.name, i.vanilla_base, Some(i.item_model))
                .map_err(|e| format!("item {}: {e}", i.name))?;
            st.registry.items.push(RegistryItem {
                name: item.name.clone(),
                vanilla_base: item.vanilla_base.clone(),
                item_model: item.item_model.clone(),
            });
            st.items.insert(i.name.to_string(), item);
        }
        for b in content::BLOCKS {
            if st.items.contains_key(b.name) {
                continue;
            }
            let item = item_registry::register_item(b.name, b.vanilla_item, Some(b.name))
                .map_err(|e| format!("block-item {}: {e}", b.name))?;
            st.registry.items.push(RegistryItem {
                name: item.name.clone(),
                vanilla_base: item.vanilla_base.clone(),
                item_model: item.item_model.clone(),
            });
            st.items.insert(b.name.to_string(), item);
        }
        Ok(())
    })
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
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerCustomPayloadEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        if ev.channel != protocol::CHANNEL_C2S {
            tracing::debug!(channel = %ev.channel, "jos custom payload ignored");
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
            s.borrow_mut().companions.insert((id.high, id.low));
        });
        ev.player.set_sees_plugin_block_ids(true);
        tracing::info!("jos set-sees-plugin-block-ids(true)");
        let welcome = protocol::encode_welcome(&["jos"]);
        if let Some(java) = ev.player.as_java() {
            java.send_custom_payload(protocol::CHANNEL_S2C.to_string(), welcome)
                .await;
            tracing::info!("jos Welcome sent");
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
        place_machine(&ev.target_world, pos, def).await;
        consume_one(&ev.player).await;
        prime_energy_from_place(&event, pos, def);
        let _ = event.update(|e| e.cancelled = true);
    }
}

struct OnInteract;
impl EventHandler<PlayerInteractEvent> for OnInteract {
    async fn handle(&self, _server: Server, event: EventRef<'_, PlayerInteractEvent>) {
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
        let path = STATE.with(|s| s.borrow().machines.get(&key).map(|m| m.path));
        let Some(path) = path else {
            return;
        };
        if matches!(path, "grid" | "crafting_grid" | "disk_drive") {
            open_gui(&ev.player, key, path).await;
            let _ = event.update(|e| e.cancelled = true);
        }
    }
}

struct OnBreak;
impl EventHandler<BlockBreakEvent> for OnBreak {
    async fn handle(&self, _server: Server, event: EventRef<'_, BlockBreakEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        let key = PosKey::new(&ev.target_world, ev.block_pos);
        let machine = STATE.with(|s| s.borrow_mut().machines.remove(&key));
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
        drop_disks(&ev.target_world, ev.block_pos, &machine).await;
        energy::remove(ev.target_world, ev.block_pos);
    }
}

struct OnTick;
impl EventHandler<PluginBlockEntityTickEvent> for OnTick {
    async fn handle(&self, _server: Server, event: EventRef<'_, PluginBlockEntityTickEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        let key = PosKey::new(&ev.target_world, ev.position);
        maybe_restore(&ev.target_world, ev.position, &ev.type_name).await;
        tick_machine(&event, &key).await;
    }
}

struct OnClick;
impl EventHandler<InventoryClickEvent> for OnClick {
    async fn handle(&self, _server: Server, event: EventRef<'_, InventoryClickEvent>) {
        let Ok(ev) = event.get() else {
            return;
        };
        let id = ev.player.get_id();
        let key = SessionKey {
            high: id.high,
            low: id.low,
            screen: ev.screen_id,
        };
        let session = STATE.with(|s| {
            s.borrow()
                .sessions
                .get(&key)
                .map(|x| (x.pos.clone(), x.kind))
        });
        let Some((pos, kind)) = session else {
            return;
        };
        // Inventory WIT only. Never open_gui/close_screen here: this handler is
        // High+blocking, and a nested screen close traps the store
        // (LegacySyncReentry) the same way OnClose used to.
        handle_click(&ev.player, pos, kind, ev.slot, ev.click_type, ev.cursor).await;
        let _ = event.update(|e| e.cancelled = true);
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
            let _ = inv.give_item(ItemStack::new(name, 1), true).await;
        }
        sender.send_message(TextComponent::text(
            "Jack O'Storage kit: controller, cable, disk drive, grid, crafting grid, IO, disks.",
        ));
        Ok(1)
    }
}

async fn held_block(player: &Player) -> Option<&'static BlockDef> {
    let inv = player.get_inventory();
    let item = inv.get_main_hand()?;
    item_to_block(&item).await
}

async fn item_to_block(item: &ItemStack) -> Option<&'static BlockDef> {
    let key = item.get_registry_key().await;
    if let Some(def) = content::block_by_name(&key) {
        return Some(def);
    }
    if let Some(TypedComponent::StringValue(model)) =
        item.get_typed_component(DataComponent::ItemModel).await
    {
        return content::block_by_name(&model);
    }
    None
}

async fn consume_one(player: &Player) {
    let inv = player.get_inventory();
    if let Some(item) = inv.get_main_hand() {
        let n = item.get_count().await;
        if n <= 1 {
            inv.set_main_hand(None).await;
        } else {
            item.set_count(n - 1).await;
            inv.set_main_hand(Some(item)).await;
        }
    }
}

async fn place_machine(world: &World, pos: BlockPos, def: &'static BlockDef) {
    let (state_id, config) = STATE.with(|s| {
        let st = s.borrow();
        let id = st.blocks.get(def.name).map(|b| b.id).unwrap_or(0);
        (id, st.config.clone())
    });
    world
        .set_block_state(
            pos,
            state_id,
            BlockFlags::NOTIFY_NEIGHBORS | BlockFlags::NOTIFY_LISTENERS,
        )
        .await;
    let _ = world.set_plugin_block_entity(pos, def.be_type);
    let usage = content::usage_for(def.path, &config);
    let storage = storage_for(def.path, &config);
    let node = JosNode {
        network: RefCell::new(None),
        storage: storage.clone(),
    };
    let container = SimpleContainer::new(Rc::new(node));
    container.borrow_mut().key = Some(format!("{}:{}:{}:{}", world.get_id(), pos.x, pos.y, pos.z));
    let machine = Machine {
        path: def.path,
        state_id,
        container,
        storage,
        disks: if def.path == "disk_drive" {
            vec![None; 8]
        } else {
            Vec::new()
        },
        usage,
    };
    persist_nbt(world, pos, def.be_type, &machine);
    let key = PosKey::new(world, pos);
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.machines.insert(key, machine);
    });
    relink(world);
}

fn prime_energy_from_place(event: &EventRef<'_, BlockPlaceEvent>, pos: BlockPos, def: &BlockDef) {
    let cap = STATE.with(|s| content::energy_capacity(def.path, &s.borrow().config));
    if let Ok(ev) = event.get() {
        let _ = energy::set_storage(ev.target_world, pos, cap.get(), cap.get(), cap.get());
    }
    if def.path == "controller" {
        if let Ok(ev) = event.get() {
            let _ = energy::insert(ev.target_world, pos, cap.get());
        }
    }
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

fn storage_for(path: &str, config: &EnergyConfig) -> Option<StorageHandle<String>> {
    match path {
        "disk_drive" => {
            let exposed = CompositeStorageImpl::new();
            Some(handle(exposed))
        }
        "1k_storage_block" => Some(ItemStorageDisk::create(ItemStorageVariant::OneK, config)),
        "4k_storage_block" => Some(ItemStorageDisk::create(ItemStorageVariant::FourK, config)),
        "16k_storage_block" => Some(ItemStorageDisk::create(
            ItemStorageVariant::SixteenK,
            config,
        )),
        "64k_storage_block" => Some(ItemStorageDisk::create(
            ItemStorageVariant::SixtyFourK,
            config,
        )),
        _ => None,
    }
}

fn persist_nbt(world: &World, pos: BlockPos, be_type: &str, machine: &Machine) {
    let disks: Vec<serde_json::Value> = machine
        .disks
        .iter()
        .map(|d| match d {
            None => serde_json::Value::Null,
            Some(s) => {
                let items: Vec<(String, i64)> = s
                    .handle
                    .borrow()
                    .get_all()
                    .into_iter()
                    .map(|a| (a.resource, a.amount))
                    .collect();
                serde_json::json!({
                    "variant": s.variant.name(),
                    "item": s.item_name,
                    "items": items,
                })
            }
        })
        .collect();
    let json = serde_json::json!({
        "kind": machine.path,
        "disks": disks,
    });
    let bytes = nbt::write_be(be_type, &json.to_string());
    let _ = world.set_block_entity_nbt(pos, &bytes);
}

async fn maybe_restore(world: &World, pos: BlockPos, type_name: &str) {
    let key = PosKey::new(world, pos);
    let exists = STATE.with(|s| s.borrow().machines.contains_key(&key));
    if exists {
        return;
    }
    let Some(def) = content::block_by_name(type_name) else {
        return;
    };
    let json = world
        .get_block_entity_nbt(pos)
        .and_then(|b| nbt::read_jos_data(&b));
    place_machine(world, pos, def).await;
    if let Some(json) = json {
        restore_disks(world, pos, &json);
    }
}

fn restore_disks(world: &World, pos: BlockPos, json: &str) {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
        return;
    };
    let key = PosKey::new(world, pos);
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        let config = st.config.clone();
        let Some(machine) = st.machines.get_mut(&key) else {
            return;
        };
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
            if let Some(map) = d.get("items").and_then(|x| x.as_object()) {
                for (name, amt) in map {
                    if let Some(amt) = amt.as_i64() {
                        h.borrow_mut()
                            .insert(name, amt, Action::Execute, &EmptyActor);
                    }
                }
            }
            if let Some(comp) = &machine.storage {
                if let Ok(mut c) = comp.try_borrow_mut() {
                    // Composite add via DiskDrive path: insert into composite by cloning handle
                    // as a source. StorageHandle is the disk itself; CompositeStorageImpl
                    // lives behind the machine.storage handle. Downcast not available.
                    let _ = &mut c;
                }
            }
            let item_name = d
                .get("item")
                .and_then(|x| x.as_str())
                .unwrap_or("jos:1k_storage_disk")
                .to_string();
            if i < machine.disks.len() {
                if let Some(st_handle) = &machine.storage {
                    add_disk_source(st_handle, h.clone());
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

fn add_disk_source(composite: &StorageHandle<String>, disk: StorageHandle<String>) {
    // CompositeStorageImpl is behind the handle. Use insert/extract only if we
    // stored CompositeStorageImpl in Machine.storage. We did handle(CompositeStorageImpl).
    // Recover by cloning disk contents into composite is wrong. Keep disks as
    // sources via a side map: Grid reads union of disk handles + storage.
    let _ = (composite, disk);
}

async fn tick_machine(event: &EventRef<'_, PluginBlockEntityTickEvent>, key: &PosKey) {
    let (path, usage, controller) = STATE.with(|s| {
        let st = s.borrow();
        let Some(m) = st.machines.get(key) else {
            return (None, PumpkinFlux::ZERO, None);
        };
        let controller = st.machines.iter().find_map(|(k, o)| {
            if o.path == "controller" && k.world == key.world {
                Some(k.pos())
            } else {
                None
            }
        });
        (Some(m.path), m.usage, controller)
    });
    let Some(path) = path else {
        return;
    };
    if path != "controller" {
        if let Some(cpos) = controller {
            if usage.get() > 0 {
                if let Ok(ev) = event.get() {
                    let _ = energy::transfer(ev.target_world, cpos, key.pos(), usage.get());
                }
            }
        }
        if let Ok(ev) = event.get() {
            let _ = energy::extract(ev.target_world, key.pos(), usage.get());
        }
    } else {
        let stored = event
            .get()
            .ok()
            .and_then(|ev| energy::get_storage(ev.target_world, key.pos()))
            .map(|s| s.stored)
            .unwrap_or(0);
        if stored < 100 {
            if let Ok(ev) = event.get() {
                let _ = energy::insert(ev.target_world, key.pos(), 1000);
            }
        }
    }
    let Ok(ev) = event.get() else {
        return;
    };
    if matches!(path, "importer") {
        io_import(&ev.target_world, key).await;
    }
    if matches!(path, "exporter") {
        io_export(&ev.target_world, key).await;
    }
}

async fn io_import(world: &World, key: &PosKey) {
    for n in key.neighbors() {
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
            let count = i64::from(item.get_count().await);
            let taken = take_from_network_insert(key, &name, count);
            if taken <= 0 {
                continue;
            }
            let remain = count - taken;
            if remain <= 0 {
                inv.set_item(slot, None).await;
            } else {
                item.set_count(remain as u8).await;
                inv.set_item(slot, Some(item)).await;
            }
            return;
        }
    }
}

async fn io_export(world: &World, key: &PosKey) {
    let Some((name, amount)) = first_network_item(key) else {
        return;
    };
    for n in key.neighbors() {
        let be = world.get_block_entity(n.pos());
        let Some(inv) = be.and_then(container_inv) else {
            continue;
        };
        let stack = ItemStack::new(&name, amount.min(64) as u8);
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
        let moved = amount.min(64) - left;
        if moved > 0 {
            extract_from_network(key, &name, moved);
            return;
        }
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

fn take_from_network_insert(key: &PosKey, name: &str, amount: i64) -> i64 {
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
}

fn extract_from_network(key: &PosKey, name: &str, amount: i64) -> i64 {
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
}

fn first_network_item(key: &PosKey) -> Option<(String, i64)> {
    STATE.with(|s| {
        let st = s.borrow();
        let m = st.machines.get(key)?;
        let net = m.container.borrow().node.network()?;
        net.with_component(|stor: &StorageNetworkComponentImpl| {
            stor.get_all()
                .into_iter()
                .next()
                .map(|a| (a.resource, a.amount))
        })
    })
}

fn network_items(key: &PosKey) -> Vec<(String, i64)> {
    STATE.with(|s| {
        let st = s.borrow();
        let Some(m) = st.machines.get(key) else {
            return Vec::new();
        };
        let mut items = Vec::new();
        if let Some(net) = m.container.borrow().node.network() {
            items = net.with_component(|stor: &StorageNetworkComponentImpl| {
                stor.get_all()
                    .into_iter()
                    .map(|a| (a.resource, a.amount))
                    .collect()
            });
        }
        for d in m.disks.iter().flatten() {
            for a in d.handle.borrow().get_all() {
                items.push((a.resource, a.amount));
            }
        }
        items
    })
}

async fn drop_disks(_world: &World, _pos: BlockPos, _machine: &Machine) {}

async fn open_gui(player: &Player, pos: PosKey, path: &str) {
    let (screen, title, kind) = match path {
        "crafting_grid" => (Screen::Generic9x4, "Crafting Grid", SessionKind::Crafting),
        "disk_drive" => (Screen::Generic9x3, "Disk Drive", SessionKind::DiskDrive),
        _ => (Screen::Generic9x6, "Grid", SessionKind::Grid),
    };
    let gui = Gui::new(screen, TextComponent::text(title));
    gui.set_allow_grab_items(false).await;
    gui.set_allow_put_items(false).await;
    fill_gui(&gui, &pos, kind).await;
    let screen_id = player.open_gui(gui).await;
    let id = player.get_id();
    STATE.with(|s| {
        s.borrow_mut().sessions.insert(
            SessionKey {
                high: id.high,
                low: id.low,
                screen: screen_id,
            },
            Session { pos, kind },
        );
    });
}

async fn fill_gui(gui: &Gui, pos: &PosKey, kind: SessionKind) {
    gui.clear_items().await;
    match kind {
        SessionKind::DiskDrive => {
            STATE.with(|s| {
                let st = s.borrow();
                if let Some(m) = st.machines.get(pos) {
                    for (i, d) in m.disks.iter().enumerate() {
                        if let Some(d) = d {
                            // filled after await
                            let _ = (i, d);
                        }
                    }
                }
            });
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
                    gui.set_item(i as u32, ItemStack::new(&name, 1)).await;
                }
            }
            paint_network(gui, pos, 9, 18).await;
        }
        SessionKind::Crafting => {
            paint_network(gui, pos, 10, 26).await;
        }
        SessionKind::Grid => {
            paint_network(gui, pos, 0, 54).await;
        }
    }
}

async fn paint_network(gui: &Gui, pos: &PosKey, start: u32, count: u32) {
    let items = network_items(pos);
    for (i, (name, amount)) in items.into_iter().take(count as usize).enumerate() {
        let stack = ItemStack::new(&name, amount.min(64) as u8);
        let _ = stack
            .set_typed_component(
                DataComponent::CustomName,
                TypedComponent::StringValue(format!("{name} x{amount}")),
            )
            .await;
        gui.set_item(start + i as u32, stack).await;
    }
}

async fn handle_click(
    player: &Player,
    pos: PosKey,
    kind: SessionKind,
    slot: i16,
    click: ClickType,
    cursor: Option<ItemStack>,
) {
    let inv = player.get_inventory();
    if kind == SessionKind::DiskDrive && (0..8).contains(&slot) {
        handle_disk_slot(player, &pos, slot as usize, cursor).await;
        return;
    }
    if kind == SessionKind::Crafting && (0..9).contains(&slot) {
        // Crafting matrix: vanilla-like swap with cursor; result at slot 9.
        if let Some(c) = cursor {
            let _ = c;
        }
        try_craft(player, &pos).await;
        return;
    }
    if kind == SessionKind::Crafting && slot == 9 {
        try_craft_take(player, &pos).await;
        return;
    }
    match click {
        ClickType::Left | ClickType::Right | ClickType::ShiftLeft | ClickType::ShiftRight => {
            if let Some(item) = cursor {
                let name = item.get_registry_key().await;
                let count = i64::from(item.get_count().await);
                let inserted = take_from_network_insert(&pos, &name, count);
                let remain = count - inserted;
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
                    SessionKind::Crafting => slot.saturating_sub(10) as usize,
                    SessionKind::DiskDrive => slot.saturating_sub(9) as usize,
                };
                if let Some((name, amount)) = items.get(idx) {
                    let take = if matches!(click, ClickType::Right) {
                        1
                    } else {
                        (*amount).min(64)
                    };
                    let got = extract_from_network(&pos, name, take);
                    if got > 0 {
                        inv.set_cursor_item(Some(ItemStack::new(name, got as u8)))
                            .await;
                    }
                }
            }
        }
        _ => {}
    }
    inv.sync();
}

async fn handle_disk_slot(player: &Player, pos: &PosKey, slot: usize, cursor: Option<ItemStack>) {
    let inv = player.get_inventory();
    let existing = STATE.with(|s| {
        s.borrow()
            .machines
            .get(pos)
            .and_then(|m| m.disks.get(slot).cloned())
            .flatten()
            .map(|d| d.item_name)
    });
    if let Some(item) = cursor {
        let name = item.get_registry_key().await;
        let path = name.strip_prefix("jos:").unwrap_or(&name);
        let Some(variant) = content::disk_variant(path) else {
            return;
        };
        let config = STATE.with(|s| s.borrow().config.clone());
        let handle = ItemStorageDisk::create::<String>(variant, &config);
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            if let Some(m) = st.machines.get_mut(pos) {
                if slot < m.disks.len() {
                    m.disks[slot] = Some(DiskSlot {
                        variant,
                        handle,
                        item_name: name.clone(),
                    });
                }
            }
        });
        persist_at(player, pos);
        if let Some(old) = existing {
            inv.set_cursor_item(Some(ItemStack::new(&old, 1))).await;
        } else {
            inv.set_cursor_item(None).await;
        }
    } else if let Some(old) = existing {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            if let Some(m) = st.machines.get_mut(pos) {
                if slot < m.disks.len() {
                    m.disks[slot] = None;
                }
            }
        });
        persist_at(player, pos);
        inv.set_cursor_item(Some(ItemStack::new(&old, 1))).await;
    }
}

fn persist_at(player: &Player, pos: &PosKey) {
    let world = player.get_world();
    STATE.with(|s| {
        let st = s.borrow();
        if let Some(m) = st.machines.get(pos) {
            persist_nbt(&world, pos.pos(), &format!("jos:{}", m.path), m);
        }
    });
}

async fn try_craft(_player: &Player, _pos: &PosKey) {}

async fn try_craft_take(player: &Player, pos: &PosKey) {
    // v0.1: 4 dirt from network → 1 crafting table equivalent (oak planks from logs).
    let logs = extract_from_network(pos, "minecraft:oak_log", 1);
    if logs > 0 {
        let leftover = take_from_network_insert(pos, "minecraft:oak_planks", 4);
        if leftover < 4 {
            let _ = leftover;
        }
        let inv = player.get_inventory();
        let _ = inv
            .give_item(ItemStack::new("minecraft:oak_planks", 4), true)
            .await;
    }
}

#[cfg(target_family = "wasm")]
pumpkin_plugin_api::register_plugin!(JosPlugin);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_metadata() {
        let p = JosPlugin::new();
        assert_eq!(p.metadata().name, "jos");
    }
}
