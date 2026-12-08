//! PumpkinSlop companion protocol v1 extras for Jack O'Storage.
//!
//! Additive on play `pumpkinslop:s2c` / `pumpkinslop:c2s`. Config-phase uses the
//! same channel names. Unknown ids stay ignored.

/// Protocol version. Same as companion `Caps.PROTOCOL_VERSION`.
pub const PROTOCOL_VERSION: u32 = 1;
/// Server → client channel.
pub const CHANNEL_S2C: &str = "pumpkinslop:s2c";
/// Client → server channel.
pub const CHANNEL_C2S: &str = "pumpkinslop:c2s";

/// Widget screens.
pub const CAP_SCREEN: u32 = 1 << 0;
/// Chunk-map widget.
pub const CAP_CHUNK_MAP: u32 = 1 << 1;
/// Image widgets.
pub const CAP_WIDGET_IMAGE: u32 = 1 << 2;
/// Party snapshots.
pub const CAP_PARTY: u32 = 1 << 3;
/// Registry + chunk remap + hashed pack (config-phase `Registry` packet).
pub const CAP_REGISTRY: u32 = 1 << 4;
/// Caps this plugin advertises in `Welcome`.
pub const SERVER_CAPS: u32 =
    CAP_SCREEN | CAP_CHUNK_MAP | CAP_WIDGET_IMAGE | CAP_PARTY | CAP_REGISTRY | CAP_STORAGE;

/// C2S Hello.
pub const C2S_HELLO: u32 = 0;
/// C2S storage action from the companion storage screen.
pub const C2S_STORAGE_ACTION: u32 = 9;
/// S2C storage view for the companion storage screen.
pub const S2C_STORAGE_VIEW: u32 = 9;
/// Client draws native storage screens (Grid, Crafting Grid, Disk Drive).
pub const CAP_STORAGE: u32 = 1 << 6;

/// Screen kind in a storage view.
pub const VIEW_GRID: u8 = 0;
/// Crafting Grid.
pub const VIEW_CRAFTING: u8 = 1;
/// Disk Drive.
pub const VIEW_DRIVE: u8 = 2;

/// Storage action: take from the network (button 0 = stack, 1 = half, shift = to inventory).
pub const ACTION_EXTRACT: u8 = 0;
/// Storage action: put the cursor stack into the network (button 0 = all, 1 = one).
pub const ACTION_INSERT: u8 = 1;

/// C2S craft action id (Crafting Grid matrix and output).
pub const C2S_CRAFT_ACTION: u32 = 10;
/// Craft op: click matrix slot `slot` (button 0/1, shift moves the stack to the network).
pub const CRAFT_MATRIX_CLICK: u8 = 0;
/// Craft op: take the output (shift crafts as many as fit into the inventory).
pub const CRAFT_TAKE: u8 = 1;
/// Craft op: pull one `item` from the network into matrix slot `slot` (255 = first free slot).
pub const CRAFT_PULL: u8 = 2;
/// Craft op: send the whole matrix back to the network.
pub const CRAFT_CLEAR: u8 = 3;
/// Craft op: put `button` items of the cursor stack into matrix slot `slot` (drag distribution).
pub const CRAFT_MATRIX_PUT: u8 = 4;

/// An item and count (a matrix slot or the craft output); empty `item` means nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ViewStack {
    /// Namespaced item id, empty when the slot is empty.
    pub item: String,
    /// Count.
    pub count: u8,
}

/// C2S craft action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CraftAction {
    /// Container id the client had open.
    pub container_id: u32,
    /// CRAFT_* op.
    pub op: u8,
    /// Matrix slot 0-8 (or 255).
    pub slot: u8,
    /// Mouse button: 0 left, 1 right.
    pub button: u8,
    /// Shift held.
    pub shift: bool,
    /// Item id (pull only).
    pub item: String,
}

/// One stored resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewEntry {
    /// Namespaced item id.
    pub item: String,
    /// Amount stored.
    pub amount: i64,
}

/// One disk slot in a drive view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewDisk {
    /// Slot index (0-7).
    pub slot: u8,
    /// Stored items.
    pub used: i64,
    /// Capacity.
    pub capacity: i64,
}

/// S2C storage view: everything a storage screen draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageView {
    /// Container (window) id of the open chest menu this view belongs to.
    pub container_id: u32,
    /// VIEW_* kind.
    pub kind: u8,
    /// Whether the block is on a network with storage.
    pub connected: bool,
    /// Total stored.
    pub used: i64,
    /// Total capacity.
    pub capacity: i64,
    /// Stored resources.
    pub entries: Vec<ViewEntry>,
    /// Drive disks (drive views only).
    pub disks: Vec<ViewDisk>,
    /// Crafting matrix (9 entries, crafting views only; empty otherwise).
    pub matrix: Vec<ViewStack>,
    /// Crafting output for the current matrix (crafting views only).
    pub output: ViewStack,
}

/// C2S storage action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageAction {
    /// Container id the client had open.
    pub container_id: u32,
    /// ACTION_*.
    pub action: u8,
    /// Item id (extract only).
    pub item: String,
    /// Mouse button: 0 left, 1 right.
    pub button: u8,
    /// Shift held.
    pub shift: bool,
}
/// S2C Welcome.
pub const S2C_WELCOME: u32 = 0;
/// S2C Registry (config or play). Additive id 5.
pub const S2C_REGISTRY: u32 = 5;

/// One plugin block state in a Registry packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryBlock {
    /// Server state id (≥ 35723).
    pub id: u16,
    /// Vanilla fallback state id.
    pub fallback_id: u16,
    /// Namespaced block name.
    pub name: String,
    /// State properties.
    pub properties: Vec<(String, String)>,
}

/// One plugin item in a Registry packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryItem {
    /// Namespaced item name.
    pub name: String,
    /// Vanilla clone.
    pub vanilla_base: String,
    /// `minecraft:item_model`.
    pub item_model: String,
}

/// One locale table inside a Registry packet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryLocale {
    /// Minecraft language code (`en_us` required).
    pub locale: String,
    /// `translation key -> text` pairs for this locale.
    pub entries: Vec<(String, String)>,
}

/// Registry + pack metadata. Sent during config-phase (and optionally play).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrySync {
    /// Plugin block states in register order.
    pub blocks: Vec<RegistryBlock>,
    /// Plugin items.
    pub items: Vec<RegistryItem>,
    /// SHA-1 hex of the served zip. Empty if pack build failed.
    pub pack_sha1: String,
    /// HTTP URL of the served zip. Empty if pack build failed.
    pub pack_url: String,
    /// Per-locale translation tables. `en_us` must be present when this is non-empty.
    pub translations: Vec<RegistryLocale>,
}

/// Hello from the companion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    /// Protocol version the mod speaks.
    pub protocol_version: u32,
    /// Mod version string.
    pub mod_version: String,
    /// Capability bits.
    pub capabilities: u32,
}

/// Encode S2C Welcome.
#[must_use]
pub fn encode_welcome(plugins: &[&str]) -> Vec<u8> {
    let mut w = Buf::new();
    w.varint(S2C_WELCOME);
    w.varint(PROTOCOL_VERSION);
    w.u32(SERVER_CAPS);
    w.varint(plugins.len() as u32);
    for p in plugins {
        w.string(p);
    }
    w.0
}

/// Encode S2C Registry.
#[must_use]
pub fn encode_registry(sync: &RegistrySync) -> Vec<u8> {
    let mut w = Buf::new();
    w.varint(S2C_REGISTRY);
    w.varint(sync.blocks.len() as u32);
    for b in &sync.blocks {
        w.u16(b.id);
        w.u16(b.fallback_id);
        w.string(&b.name);
        w.varint(b.properties.len() as u32);
        for (k, v) in &b.properties {
            w.string(k);
            w.string(v);
        }
    }
    w.varint(sync.items.len() as u32);
    for i in &sync.items {
        w.string(&i.name);
        w.string(&i.vanilla_base);
        w.string(&i.item_model);
    }
    w.string(&sync.pack_sha1);
    w.string(&sync.pack_url);
    w.varint(sync.translations.len() as u32);
    for locale in &sync.translations {
        w.string(&locale.locale);
        w.varint(locale.entries.len() as u32);
        for (key, text) in &locale.entries {
            w.string(key);
            w.string(text);
        }
    }
    w.0
}

fn put_i64(w: &mut Buf, v: i64) {
    w.u32((v as u64 >> 32) as u32);
    w.u32(v as u64 as u32);
}

/// Encode S2C storage view.
#[must_use]
pub fn encode_storage_view(v: &StorageView) -> Vec<u8> {
    let mut w = Buf::new();
    w.varint(S2C_STORAGE_VIEW);
    w.varint(v.container_id);
    w.0.push(v.kind);
    w.0.push(u8::from(v.connected));
    put_i64(&mut w, v.used);
    put_i64(&mut w, v.capacity);
    w.varint(v.entries.len() as u32);
    for e in &v.entries {
        w.string(&e.item);
        put_i64(&mut w, e.amount);
    }
    w.varint(v.disks.len() as u32);
    for d in &v.disks {
        w.0.push(d.slot);
        put_i64(&mut w, d.used);
        put_i64(&mut w, d.capacity);
    }
    w.varint(v.matrix.len() as u32);
    for m in &v.matrix {
        w.string(&m.item);
        w.0.push(m.count);
    }
    w.string(&v.output.item);
    w.0.push(v.output.count);
    w.0
}

/// Decode C2S craft action. `None` if not a craft action or truncated.
#[must_use]
pub fn decode_craft_action(data: &[u8]) -> Option<CraftAction> {
    let mut r = Reader { data, pos: 0 };
    if r.varint()? != C2S_CRAFT_ACTION {
        return None;
    }
    Some(CraftAction {
        container_id: r.varint()?,
        op: r.u8()?,
        slot: r.u8()?,
        button: r.u8()?,
        shift: r.u8()? != 0,
        item: r.string()?,
    })
}

/// Decode C2S storage action. `None` if not a storage action or truncated.
#[must_use]
pub fn decode_storage_action(data: &[u8]) -> Option<StorageAction> {
    let mut r = Reader { data, pos: 0 };
    if r.varint()? != C2S_STORAGE_ACTION {
        return None;
    }
    Some(StorageAction {
        container_id: r.varint()?,
        action: r.u8()?,
        item: r.string()?,
        button: r.u8()?,
        shift: r.u8()? != 0,
    })
}

/// Decode C2S Hello. `None` if not Hello or truncated.
#[must_use]
pub fn decode_hello(data: &[u8]) -> Option<Hello> {
    let mut r = Reader { data, pos: 0 };
    let id = r.varint()?;
    if id != C2S_HELLO {
        return None;
    }
    Some(Hello {
        protocol_version: r.varint()?,
        mod_version: r.string()?,
        capabilities: r.u32()?,
    })
}

/// Decode S2C Registry. `None` if not Registry or truncated.
#[must_use]
pub fn decode_registry(data: &[u8]) -> Option<RegistrySync> {
    let mut r = Reader { data, pos: 0 };
    if r.varint()? != S2C_REGISTRY {
        return None;
    }
    let n = r.varint()? as usize;
    let mut blocks = Vec::with_capacity(n);
    for _ in 0..n {
        let id = r.u16()?;
        let fallback_id = r.u16()?;
        let name = r.string()?;
        let pn = r.varint()? as usize;
        let mut properties = Vec::with_capacity(pn);
        for _ in 0..pn {
            properties.push((r.string()?, r.string()?));
        }
        blocks.push(RegistryBlock {
            id,
            fallback_id,
            name,
            properties,
        });
    }
    let n = r.varint()? as usize;
    let mut items = Vec::with_capacity(n);
    for _ in 0..n {
        items.push(RegistryItem {
            name: r.string()?,
            vanilla_base: r.string()?,
            item_model: r.string()?,
        });
    }
    let pack_sha1 = r.string()?;
    let pack_url = r.string()?;
    let translations = if r.remaining() == 0 {
        Vec::new()
    } else {
        let n = r.varint()? as usize;
        let mut locales = Vec::with_capacity(n);
        for _ in 0..n {
            let locale = r.string()?;
            let en = r.varint()? as usize;
            let mut entries = Vec::with_capacity(en);
            for _ in 0..en {
                entries.push((r.string()?, r.string()?));
            }
            locales.push(RegistryLocale { locale, entries });
        }
        locales
    };
    Some(RegistrySync {
        blocks,
        items,
        pack_sha1,
        pack_url,
        translations,
    })
}

struct Buf(Vec<u8>);

impl Buf {
    fn new() -> Self {
        Self(Vec::new())
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn varint(&mut self, mut v: u32) {
        loop {
            if (v & !0x7f) == 0 {
                self.0.push(v as u8);
                break;
            }
            self.0.push((v as u8 & 0x7f) | 0x80);
            v >>= 7;
        }
    }
    fn string(&mut self, s: &str) {
        let b = s.as_bytes();
        self.varint(b.len() as u32);
        self.0.extend_from_slice(b);
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
    fn u8(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }
    fn u16(&mut self) -> Option<u16> {
        let hi = u16::from(self.u8()?);
        let lo = u16::from(self.u8()?);
        Some((hi << 8) | lo)
    }
    fn u32(&mut self) -> Option<u32> {
        let a = u32::from(self.u8()?);
        let b = u32::from(self.u8()?);
        let c = u32::from(self.u8()?);
        let d = u32::from(self.u8()?);
        Some((a << 24) | (b << 16) | (c << 8) | d)
    }
    fn varint(&mut self) -> Option<u32> {
        let mut value = 0u32;
        let mut shift = 0;
        loop {
            let b = self.u8()?;
            value |= u32::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Some(value);
            }
            shift += 7;
            if shift >= 35 {
                return None;
            }
        }
    }
    fn string(&mut self) -> Option<String> {
        let len = self.varint()? as usize;
        if len > 32767 || self.pos + len > self.data.len() {
            return None;
        }
        let s = std::str::from_utf8(&self.data[self.pos..self.pos + len]).ok()?;
        self.pos += len;
        Some(s.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_roundtrip() {
        let sync = RegistrySync {
            blocks: vec![RegistryBlock {
                id: 35723,
                fallback_id: 12,
                name: "jos:controller".into(),
                properties: vec![("facing".into(), "north".into())],
            }],
            items: vec![RegistryItem {
                name: "jos:silicon".into(),
                vanilla_base: "minecraft:iron_ingot".into(),
                item_model: "jos:silicon".into(),
            }],
            pack_sha1: "a".repeat(40),
            pack_url: "https://example.test/pack.zip".into(),
            translations: vec![RegistryLocale {
                locale: "en_us".into(),
                entries: vec![("item.jos.controller".into(), "Controller".into())],
            }],
        };
        let bytes = encode_registry(&sync);
        assert_eq!(bytes[0], S2C_REGISTRY as u8);
        assert_eq!(decode_registry(&bytes), Some(sync));
    }

    #[test]
    fn registry_without_trailing_translations_still_decodes() {
        let sync = RegistrySync {
            blocks: Vec::new(),
            items: Vec::new(),
            pack_sha1: String::new(),
            pack_url: String::new(),
            translations: Vec::new(),
        };
        let mut w = Buf::new();
        w.varint(S2C_REGISTRY);
        w.varint(0);
        w.varint(0);
        w.string("");
        w.string("");
        assert_eq!(decode_registry(&w.0), Some(sync));
    }

    #[test]
    fn hello_roundtrip_matches_java_layout() {
        // Same layout as Protocol.encodeHello.
        let mut w = Buf::new();
        w.varint(C2S_HELLO);
        w.varint(1);
        w.string("0.1.0");
        w.u32(CAP_REGISTRY);
        let hello = decode_hello(&w.0).unwrap();
        assert_eq!(hello.protocol_version, 1);
        assert_eq!(hello.mod_version, "0.1.0");
        assert_eq!(hello.capabilities, CAP_REGISTRY);
        assert!(decode_hello(&[1]).is_none());
    }

    #[test]
    fn storage_action_decodes_java_layout() {
        // id 9, container 3, extract, "minecraft:stone", button 1, shift
        let mut w = Buf::new();
        w.varint(C2S_STORAGE_ACTION);
        w.varint(3);
        w.0.push(ACTION_EXTRACT);
        w.string("minecraft:stone");
        w.0.push(1);
        w.0.push(1);
        let a = decode_storage_action(&w.0).unwrap();
        assert_eq!(a.container_id, 3);
        assert_eq!(a.item, "minecraft:stone");
        assert_eq!(a.button, 1);
        assert!(a.shift);
        assert!(decode_hello(&w.0).is_none());
    }

    #[test]
    fn craft_action_decodes() {
        let mut w = Buf::new();
        w.varint(C2S_CRAFT_ACTION);
        w.varint(4);
        w.0.push(CRAFT_PULL);
        w.0.push(255);
        w.0.push(0);
        w.0.push(0);
        w.string("minecraft:oak_planks");
        let a = decode_craft_action(&w.0).unwrap();
        assert_eq!((a.container_id, a.op, a.slot), (4, CRAFT_PULL, 255));
        assert_eq!(a.item, "minecraft:oak_planks");
        assert!(decode_storage_action(&w.0).is_none());
    }

    #[test]
    fn storage_view_carries_matrix_and_output() {
        let v = StorageView {
            container_id: 1,
            kind: VIEW_CRAFTING,
            connected: true,
            used: 0,
            capacity: 0,
            entries: vec![],
            disks: vec![],
            matrix: vec![ViewStack {
                item: "minecraft:stick".into(),
                count: 2,
            }],
            output: ViewStack {
                item: "minecraft:torch".into(),
                count: 4,
            },
        };
        let b = encode_storage_view(&v);
        let tail = &b[b.len() - 4 - "minecraft:torch".len() - 1..];
        assert_eq!(tail[tail.len() - 1], 4);
        assert!(b.windows(15).any(|w| w == b"minecraft:torch"));
    }

    #[test]
    fn storage_view_encodes_large_amounts() {
        let v = StorageView {
            container_id: 2,
            kind: VIEW_GRID,
            connected: true,
            used: 5_000_000_000,
            capacity: 65_536,
            entries: vec![ViewEntry {
                item: "minecraft:dirt".into(),
                amount: 5_000_000_000,
            }],
            disks: vec![],
            matrix: vec![],
            output: ViewStack::default(),
        };
        let b = encode_storage_view(&v);
        assert_eq!(b[0], 9);
        assert_eq!(b[1], 2);
        assert_eq!(&b[4..8], &[0, 0, 0, 1]);
    }

    #[test]
    fn welcome_starts_with_id_zero() {
        let b = encode_welcome(&["jos"]);
        assert_eq!(b[0], 0);
        assert!(b.len() > 4);
    }
}
