# Jack O'Storage

PumpkinMC storage network. Logic port of [Refined Storage 2](https://github.com/refinedmods/refinedstorage2) (MIT). Product name is **Jack O'Storage**; do not use "Refined Storage" as this project's brand.

Minecraft-independent RS2 logic in `jos-core` / `jos-resource` / `jos-storage` / `jos-network` / `jos-query`. `jos-pumpkin` is the PumpkinMC WASM plugin (API v0.2 / `PLUGIN_API_VERSION` 12) against [PumpkinSlop/Pumpkin](https://github.com/PumpkinSlop/Pumpkin) `b3e32320f`.

## Architecture

```
config/energy.toml          PF capacities + per-tick costs (usage FE 1:1; controller 32k)
        │
        ▼
 jos-core        Action, validations, TypeId component map, PumpkinFlux, EnergyConfig
        │
        ▼
 jos-resource    generic Resource + amounts, lists, filters, grid view repository
        │
        ▼
 jos-storage     disks, priorities, composite storage, tracked changes, root storage
        │
        ▼
 jos-network     graph merge/split, energy, controller, disk drive, importer, exporter, grid
 jos-query       grid search lexer + Pratt parser
    jos-pumpkin     PumpkinMC WASM plugin (block/item/BE/pack/config)
                    PF buffers → modkit-core.wasm (upstream IPC, `pf.rs`; routes `modkit-energy.*`)
```

Energy unit is **Pumpkin Flux (PF)**. Per-tick usage maps RS2 Forge Energy 1:1. Controller buffer default is **32,000 PF** (live behaviour; 10% nearly-off glow). Not RS2's 1000 FE. Every capacity and per-tick cost loads from `config/energy.toml` (serde); missing keys fall back to those defaults.

The Controller's buffer lives in the **`modkit-core`** library plugin (upstream IPC), not the fork `energy.wit` host registry. pumpkin-dynamics (Stirling Dynamo) pushes into the same store. Load `modkit-core.wasm` next to `jos_pumpkin.wasm` and keep `"modkit-core"` in plugin dependencies. Energy **routes** stay `modkit-energy.*`; the IPC recipient is `modkit-core` (PumpkinSlop/modkit `@ 1d5fb13`). Call names in `jos-pumpkin::pf` are `create` / `get` / `give` / `take` / `remove`. jos does not cargo-depend on private PumpkinSlop/modkit. Drop leftover `modkit-energy.wasm`. Host-copy old energy data: `cp -an plugins/data/modkit-energy/. plugins/data/modkit-core/`.

Resource identity is generic (`Clone + Eq + Hash`) so fluids can land later without changing storage/network APIs. M0 disks are item-only (1k / 4k / 16k / 64k).

## Module mapping (RS2 Java → Rust)

| RS2 module / package | Rust crate / module | M0 |
| --- | --- | --- |
| `refinedstorage-core-api` `api.core.Action` | `jos-core::Action` | ported |
| `refinedstorage-core-api` `api.core.CoreValidations` | `jos-core::CoreValidations` | ported |
| `refinedstorage-core-api` `api.core.component` | `jos-core::component` (`TypeId` keys) | ported |
| RS2 `DefaultEnergyUsage` / FE `EnergyStorage` | `jos-core::{PumpkinFlux, EnergyConfig}` + `jos-network::energy` | ported (PF) |
| `refinedstorage-resource-api` `api.resource` | `jos-resource` (`Resource`, `ResourceAmount`) | ported |
| `refinedstorage-resource-api` `api.resource.filter` | `jos-resource::filter` | ported |
| `refinedstorage-resource-api` `api.resource.list` | `jos-resource::list` | ported |
| `refinedstorage-resource-api` `api.resource.repository` | `jos-resource::repository` | ported |
| `refinedstorage-storage-api` `api.storage` | `jos-storage::storage` | ported |
| `refinedstorage-storage-api` `api.storage.limited` | `jos-storage::limited` | ported |
| `refinedstorage-storage-api` `api.storage.composite` | `jos-storage::composite` | ported |
| `refinedstorage-storage-api` `api.storage.tracked` | `jos-storage::tracked` | ported |
| `refinedstorage-storage-api` `api.storage.root` | `jos-storage::root` | ported |
| `refinedstorage-storage-api` `api.storage.external` | `jos-storage::external` | ported (no world IO) |
| `ItemStorageVariant` 1k/4k/16k/64k | `jos-storage::disk` | ported (capacities from config) |
| `ItemStorageVariant.CREATIVE` | — | deferred |
| `refinedstorage-network-api` `api.network` | `jos-network::graph` | ported |
| `refinedstorage-network-api` `api.network.energy` | `jos-network::energy` | ported |
| `refinedstorage-network` `NetworkBuilderImpl` | `jos-network::NetworkBuilderImpl` | ported |
| `ControllerNetworkNode` | `jos-network::ControllerNetworkNode` | ported |
| `DiskDriveNetworkNode` | `jos-network::DiskDriveNetworkNode` | ported |
| `ImporterNetworkNode` / `ExporterNetworkNode` | `jos-network::node` + `transfer` | ported |
| grid watcher snapshot + delta | `jos-network::grid` | ported |
| `refinedstorage-query-parser` | `jos-query` | ported |
| autocrafting (`pattern`, `task`, autocrafter) | — | deferred |
| wireless / portable grid | config keys only | deferred |
| fluids | generic `Resource` only | deferred |
| security, relay | config keys only | deferred |
| `refinedstorage-network-test` JUnit extension | — | not ported (Rust `#[test]` instead) |
| Minecraft / Pumpkin WASM plugin | `jos-pumpkin` | v0.1 machines, grid, crafting grid, PF |

## Ported vs deferred

**Ported**

- Workspace + CI (`fmt`, `clippy -D warnings`, `test` on stable)
- Core validations, component map, PF energy + TOML config
- Resource lists, filters, view repository
- Storage insert/extract, limited disks, composite + priorities, tracked resources, root storage, transfer helper
- Network graph initialize / merge / split / remove
- Controller (default 32,000 PF buffer), disk drive (8-slot tests), importer, exporter, grid watcher snapshot+delta
- Query lexer, parser, eval (`/jos search` on the player's network; chest search box is a host gap)
- Facing importer/exporter, allow/block filter GUIs, speed/stack upgrades, interface, live external storage, detector compare, constructor/destructor, storage monitor, 3-slot disk interface, pattern grid + autocrafter (see [docs/PARITY.md](docs/PARITY.md))

**Deferred**

- Autocrafting, wireless transmitters/grids, fluids as a first-class type
- Security network, relays, fortune/silk upgrades, detector redstone output (host gap)
- Creative disks, wireless grids, autocrafting monitor
- RS2 `network-test` JUnit fixtures (`@NetworkTest`, `@AddNetworkNode`)
- Energy WIT still takes owned `world` handles (guest re-gets the event world) — unused; PF is IPC now

## Build

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
cargo build -p jos-pumpkin --target wasm32-wasip3 --release
```

Requires Rust 1.97+ (CI uses stable + `wasm32-wasip3`). Plugin `.wasm` lives in `artifacts/jos_pumpkin.wasm`.

Drop `artifacts/jos_pumpkin.wasm` **and** `modkit-core.wasm` (from PumpkinSlop/modkit `@ 1d5fb13`: `cargo build -p modkit-core --release --target wasm32-wasip3`; cargo emits `modkit_core.wasm`, copy/rename to `modkit-core.wasm`) into the Pumpkin server `plugins/` folder (fork `master` @ `d621e90ee` or later).

## Play-test

Companion optional. Vanilla sees note_block / chorus_plant + chest GUIs.

1. `/jos kit` (or `/jos give`)
2. Place **controller**, **cable**, **disk drive**, **grid** in a line
3. Put a `1k` disk in the drive GUI (slots 0–7)
4. Open the **grid**, insert items from the cursor
5. `/jos pf` — stored PF / capacity on each Controller (shared `modkit-core` store; a Stirling Dynamo can fill it)
6. Companion: Hello then plugin block ids; config-phase `Registry` remaps chunks, injects `item.jos.*` translations, caches the pack by SHA-1
7. Break a placed machine: it stays gone and drops the named jos item (disks too on a drive)

See [docs/PLAYTEST.md](docs/PLAYTEST.md).

## License

MIT. See [LICENSE](LICENSE) and [NOTICE](NOTICE). Logic derived from Refined Storage 2, Copyright (c) 2020–2026 Refined Mods.

## Real blocks and art (PumpkinSlop companion v2)

Since the v2 port, every Jack O'Storage block and item is a real plugin-registered block/item
(`block-content` / `item-content`, API rev `d83d716dd`), not a note-block/chorus stand-in. Players
need the PumpkinSlop companion 0.3.0+. Machines use RS2 `BlockProperties` (strength 2.0/6.0, stone
sound); cables 0.35/0.35, glass sound, RS2 `CableShapes` hitboxes (core + arm per connection) and
connect to any block in `#jos:network`.

Block and item models/textures in `crates/jos-pumpkin/pack/` come from Refined Storage 2 (MIT,
Copyright (c) Refined Mods; `pack/LICENSE-RS2.md`, `pack/CREDITS.txt`) with the namespace changed to
`jos`. Regenerate with `tools/import_rs2_assets.py <refinedstorage2 checkout>`.
