# Jack O'Storage ↔ Refined Storage 2 parity

Survey of [refinedmods/refinedstorage2](https://github.com/refinedmods/refinedstorage2) against this repo. Status:

| Status | Meaning |
| --- | --- |
| **done** | Behaviour in jos matches RS2 closely enough to use. |
| **partial** | Present, missing RS2 rules or host wiring. |
| **missing** | Not implemented. Next work if it is core network / storage / grid. |
| **blocked-by-platform** | Needs a Pumpkin host API that is fork-only or absent. See PumpkinSlop/modkit `docs/API_GAPS.md`. Do not invent new fork APIs. |

Energy unit is Pumpkin Flux (PF). Per-tick usage maps RS2 FE 1:1. **Controller buffer is 32,000 PF** (live / 10% nearly-off glow). Not RS2 `DefaultEnergyUsage.CONTROLLER_CAPACITY` (1000 FE).

Platform notes used below:

- **F1** custom block/item ids, `block-content` / `item-content` / `plugin-block-entity` / config-phase — fork-only (`API_GAPS` fork table). jos already uses the PumpkinSlop fork for machines.
- **G2** inventory click has no window id — session is last-opened GUI.
- **E1** no upstream energy registry — `modkit-energy.wasm` + IPC (`crates/jos-pumpkin/src/pf.rs`).
- **R1** no plugin API to *emit* redstone power from a custom block (events exist; output does not).

Do not file Pumpkin-MC/Pumpkin issues from this work.

## Core / config

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| `Action` simulate/execute | `jos-core::Action` | done | |
| `CoreValidations` | `jos-core::CoreValidations` | done | |
| component map | `jos-core::component` | done | |
| `DefaultEnergyUsage` | `config/energy.toml` + `EnergyConfig` | partial | Usage/disk 1:1. Controller cap 32k PF, not 1000 FE. |
| FE `EnergyStorage` | `jos-network::energy` + `modkit-energy` IPC | done | Controller is a receiver so a Stirling Dynamo can push. |

## Resource / storage

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| generic `Resource` | `jos-resource` (`String` item ids in plugin) | done | Fluids later without API change. |
| `Filter` / `FilterMode` | `jos-resource::filter` + GUI | partial | Paper slot cycles allow/block. Empty block-list = all; empty allow-list = none. No fuzzy/NBT normalizer. |
| resource list / repository | `jos-resource::{list,repository}` | done | |
| storage insert/extract | `jos-storage` | done | |
| limited disks 1k–64k | `ItemStorageDisk` | done | Capacities from config. |
| creative disk | — | missing | Deferred. |
| composite + priorities | `jos-storage::composite` | done | |
| tracked storage | `jos-storage::tracked` | done | |
| root storage | `jos-storage::root` | done | |
| `ExternalStorage` | `jos-storage::external` + plugin tick | partial | Logic crate exists. Plugin treats the facing inventory as facing-only import+export, not a live composite source (sync `Storage` vs async host inventory). |
| fluids | generic `Resource` only | missing | No fluid host API in jos. |

## Network graph

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| network initialize / merge / split | `jos-network::graph` | done | |
| controller node | `ControllerNetworkNode` + plugin tick | done | Buffer in `modkit-energy`. Visual off / nearly_off (≤10%) / on. |
| creative controller | `jos:creative_controller` | done | Infinite fill each tick. |
| disk drive 8 slots | plugin + `DiskDriveNetworkNode` | done | Occupied variant keeps `facing`. |
| cable | `jos:cable` + connect rules | done | |
| importer | plugin tick | partial | Facing inventory only; 9-slot allow/block GUI; no speed/stack upgrades. |
| exporter | plugin tick | partial | Same. |
| grid watcher snapshot+delta | `jos-network::grid` | done | |
| grid GUI | chest GUI + optional companion storage UI | partial | 54-slot vanilla cap; companion `CAP_STORAGE` for full list. |
| crafting grid | plugin + `RecipeManager` | partial | Vanilla recipes; no pattern grid / autocraft. |
| query parser | `jos-query` + `/jos search` | partial | Lexer/parser/eval. Command search on the player's network. Chest GUI search box **blocked-by-platform** (no text field on Generic9x6). |

## Machines (this PR)

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| interface | `jos:interface` | partial | 6-way import+export + filter GUI. No fluid, no crafting pattern, no redstone pulse. |
| external storage | `jos:external_storage` | partial | Facing-only import+export + filter. Chest is not a live network storage source. |
| detector | `jos:detector` | partial | Filter + amount + compare (`>=` `>` `=` `<` `<=`). Result stored; **no redstone output** — **blocked-by-platform** (R1). Shape already slab+pole. |
| constructor | `jos:constructor` | partial | Places one matching network item as a default-state block on the facing air cell per tick. No replacements, no upgrades, no entity place. |
| destructor | `jos:destructor` | partial | Breaks the facing block into the network (no vanilla drops) if insert succeeds. Skips air, jos machines, liquids. No silk/fortune upgrades. |
| storage monitor | `jos:storage_monitor` | partial | Right-click with item sets resource; empty hand extracts a stack (sneak = 1); sneak+item inserts. Action bar count. No 3D item display — **blocked-by-platform** unless using display entities (not wired). |
| disk interface | `jos:disk_interface` | partial | 3 disk slots as extra network storage (like a small drive). No RS2 disk-to-disk transfer program. |

## Items / recipes

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| processors, parts, disks, silicon, casing | `content::ITEMS` + recipes | done | Survival batch. |
| wrench | `jos:wrench` | partial | Item + recipe. No rotate-on-use. |
| construction / destruction core | items + recipes | done | Constructor/destructor still work without them in the GUI. |
| upgrades (speed, stack, fortune, silk, regulator, range, autocraft) | config keys only | missing | Per-tick costs reserved. No slot on machines. |
| security card | config keys only | missing | |

## Autocrafting / wireless / security / extra

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| pattern grid / autocrafter / autocrafting monitor | — | missing | Core storage/grid first. |
| wireless transmitter / wireless grid / portable grid | config keys only | missing | |
| relay | — | missing | |
| security manager | — | missing | |
| network transmitter / receiver | — | missing | |
| color variants | — | missing | |
| fluid grid / fluid disks | — | missing | |

## Host / plugin packaging

| Topic | Status | Notes |
| --- | --- | --- |
| WASM plugin v0.2 | done | `jos-pumpkin`, `wasm32-wasip3`. |
| Shared PF with pumpkin-dynamics | done | Same `modkit-energy` map; world UUID key. |
| Plugin globals | done | `global_state!`, not `thread_local` on wasm. |
| Resource pack | done | Server-built zip. |
| Companion registry / Hello | done | Fork config-phase (F1). |
| Vanilla-only (no companion) | partial | Fallback note_block / chorus_plant. |
| Client e2e | — | Not in CI. |

## Highest-value remaining (after this PR)

1. Live external storage write-through (needs an async-aware `Storage` or a tick-scoped snapshot that other nodes can insert into).
2. Detector redstone — **blocked-by-platform** until custom blocks can emit power.
3. Grid search box on the chest GUI — **blocked-by-platform** on vanilla Generic9x6 (`/jos search` works).
4. Speed/stack upgrades on importer/exporter.
5. Autocrafting (pattern + autocrafter) after storage/grid is solid.
6. Fluids when a host fluid API exists.

## What this repo will not do

- Open PRs/issues on Pumpkin-MC/Pumpkin.
- Add new fork WIT to jos.
- Copy RS2's 1000 FE controller cap.
