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
- **E1** no upstream energy registry — `modkit-core.wasm` + IPC (`crates/jos-pumpkin/src/pf.rs`). Recipient `modkit-core`; routes `modkit-energy.*`. Pin PumpkinSlop/modkit `@ 1d5fb13`.
- **R1** no plugin API to *emit* redstone power from a custom block (events exist; output does not). **Input** is neighbour block-state (`crates/jos-pumpkin/src/redstone.rs`, from modkit `src/redstone`).

Do not file Pumpkin-MC/Pumpkin issues from this work.

## Core / config

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| `Action` simulate/execute | `jos-core::Action` | done | |
| `CoreValidations` | `jos-core::CoreValidations` | done | |
| component map | `jos-core::component` | done | |
| `DefaultEnergyUsage` | `config/energy.toml` + `EnergyConfig` | partial | Usage/disk 1:1. Controller cap 32k PF, not 1000 FE. |
| FE `EnergyStorage` | `jos-network::energy` + `modkit-core` IPC | done | Controller is a receiver so a Stirling Dynamo can push. |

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
| `ExternalStorage` | `jos-storage::external` + plugin tick | partial | Facing chest is a network source. Insert is capped by simulated chest free slots (remainder walks other composite sources). Tick merges cache Δ and chest Δ vs last (extracts clamped to what exists), then writes the fitted chest. Filter applies. |
| fluids | generic `Resource` only | missing | No fluid host API in jos. |

## Network graph

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| network initialize / merge / split | `jos-network::graph` | done | |
| controller node | `ControllerNetworkNode` + plugin tick | done | Buffer in `modkit-core`. Visual off / nearly_off (≤10%) / on. |
| creative controller | `jos:creative_controller` | done | Infinite fill each tick. |
| disk drive 8 slots | plugin + `DiskDriveNetworkNode` | done | Occupied variant keeps `facing`. |
| cable | `jos:cable` + connect rules | done | |
| importer | plugin tick | partial | Facing inventory only; 9-slot allow/block GUI; redstone Ignore/High/Low (default Ignore); speed (1–4 extra ops/tick) and stack (64 vs 1) upgrades. |
| exporter | plugin tick | partial | Same. |
| grid watcher snapshot+delta | `jos-network::grid` | done | |
| grid GUI | chest GUI + optional companion storage UI | partial | 54-slot vanilla cap; companion `CAP_STORAGE` for full list. |
| crafting grid | plugin + `RecipeManager` | partial | Vanilla recipes. Pattern grid encodes simple 3×3 recipes. |
| query parser | `jos-query` + `/jos search` | partial | Lexer/parser/eval. Command search on the player's network. Chest GUI search box **blocked-by-platform** (no text field on Generic9x6). |

## Machines

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| interface | `jos:interface` | partial | 6-way import+export + filter GUI. Redstone Ignore/High/Low. No fluid, no crafting pattern, no pulse-only mode. |
| external storage | `jos:external_storage` | partial | Live write-through to the facing chest (tick-scoped; `Storage` is sync, host inventory is async). Insert cap = chest free slots; same-tick player/hopper vs grid edits merge by delta. Filter applies. |
| detector | `jos:detector` | partial | Filter + amount + compare (`>=` `>` `=` `<` `<=`). Result stored; **no redstone output** — **blocked-by-platform** (R1). Shape already slab+pole. |
| constructor | `jos:constructor` | partial | Places one matching network item as a default-state block on the facing air cell. Speed upgrades retry the same cell (only one air). Redstone Ignore/High/Low. No replacements, no entity place. |
| destructor | `jos:destructor` | partial | Breaks the facing block into the network (no vanilla drops) if insert succeeds. Speed retries. Redstone Ignore/High/Low. Skips air, jos machines, liquids. No silk/fortune. |
| storage monitor | `jos:storage_monitor` | partial | Right-click with item sets resource; empty hand extracts a stack (sneak = 1); sneak+item inserts. Action bar count. No 3D item display — **blocked-by-platform** unless using display entities (not wired). |
| disk interface | `jos:disk_interface` | partial | 3 disk slots as extra network storage (like a small drive). No RS2 disk-to-disk transfer program. |

## Items / recipes

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| processors, parts, disks, silicon, casing | `content::ITEMS` + recipes | done | Survival batch. |
| wrench | `jos:wrench` | partial | Item + recipe. No rotate-on-use. |
| construction / destruction core | items + recipes | done | Constructor/destructor still work without them in the GUI. |
| upgrades (speed, stack, fortune, silk, regulator, range, autocraft) | speed/stack items + GUI | partial | `jos:upgrade` / `speed_upgrade` / `stack_upgrade` in ITEMS_V2 (append). item_model + `jos:id` custom data. 4 slots on IO machines. Fortune/silk/regulator/range/autocraft still config-only. |
| security card | config keys only | missing | |

## Autocrafting / wireless / security / extra

| RS2 | jos | Status | Notes |
| --- | --- | --- | --- |
| pattern grid / autocrafter / autocrafting monitor | `jos:pattern_grid` + `jos:autocrafter` | partial | Pattern grid encodes a 3×3 vanilla recipe onto `jos:pattern`. Autocrafter crafts from the network once per pattern per tick. No autocrafting monitor, no processing patterns, no fluid. Blocks appended after `controller_lit`. |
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
| Shared PF with pumpkin-dynamics | done | Same `modkit-core` map; world UUID key. Recipient `modkit-core`. |
| Plugin globals | done | `global_state!`, not `thread_local` on wasm. |
| Resource pack | done | Server-built zip. |
| Companion registry / Hello | done | Fork config-phase (F1). |
| Vanilla-only (no companion) | partial | Fallback note_block / chorus_plant. |
| Client e2e | — | Not in CI. |

## Highest-value remaining (after this PR)

1. Detector redstone — **blocked-by-platform** until custom blocks can emit power.
2. Grid search box on the chest GUI — **blocked-by-platform** on vanilla Generic9x6 (`/jos search` works).
3. Fortune/silk/regulator/range upgrades; autocrafting monitor; processing patterns.
4. Fluids — `modkit-core` tanks (`modkit-core.fluid.*`) exist; jos not wired.

## What this repo will not do

- Open PRs/issues on Pumpkin-MC/Pumpkin.
- Add new fork WIT to jos.
- Copy RS2's 1000 FE controller cap.
