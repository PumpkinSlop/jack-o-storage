# Jack O'Storage play-test

Server: PumpkinSlop/Pumpkin `master` @ `b3e32320f` (`PLUGIN_API_VERSION` 12).
Plugin: `artifacts/jos_pumpkin.wasm` (sha256 in `artifacts/jos_pumpkin.wasm.sha256`).

## Load

1. Copy `jos_pumpkin.wasm` into the server `plugins/` directory.
2. Start the fork. Log should show plugin `jos` loaded.
3. Optional: Fabric companion `pumpkinslop-client` with `REGISTRY` cap.

## In game

1. `/jos kit` — controller, cable, disk drive, grid, crafting grid, importer, exporter, disks, silicon, processor.
2. Place **controller**.
3. Place **cable** adjacent.
4. Place **disk drive** adjacent to the cable.
5. Place **grid** adjacent to the cable.
6. Right-click the disk drive. Put `jos:1k_storage_disk` in a top slot.
7. Right-click the grid. Insert a stack (dirt). Extract with a click.
8. Stand on the controller: `/pf get` — stored PF, capacity 1000.
9. Right-click **crafting grid**. Shift-clicking the result slot crafts oak logs from the network into planks when a log is stored.

## Companion

Config-phase: server `hold`s, sends `S2C Registry` (id 5) on `pumpkinslop:s2c`, then `complete`.
Play: client `Hello`, server `Welcome` + `set-sees-plugin-block-ids(true)` + resource pack URL/SHA-1.

Vanilla clients ignore the custom payload and keep note_block / chorus_plant + chest GUIs.
