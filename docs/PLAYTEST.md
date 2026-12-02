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

## Join (textures)

On join, server sends the plugin resource pack (`CAddResourcePack`, not forced, prompt "Jack O'Storage textures"). Accept it.

Server log should show, in order:

1. `jos resource pack built` with `url` and `sha1` (GET `/` on the pack HTTP is 404; the zip is `{url}`).
2. `jos configure hold` then `jos configure Registry sent` with block/item counts.
3. `jos configure complete`.
4. Companion: `jos Hello received`, `jos set-sees-plugin-block-ids(true)`, `jos Welcome sent`.
5. `jos sending resource pack` (`reason=join`, and again `reason=hello` for companion).
6. `jos resource pack status` after the client accepts/declines.

`/jos kit` items should use the pack's `assets/jos/items/*.json` + colored 16x16 textures (not purple/black). Vanilla clients get the same pack via item_model; companion dummy `jos:*` items use the same files.

Opening/closing a JOS GUI must not kill the plugin store. After close, `/jos kit` still works.

## Companion

Config-phase: server `hold`s, sends `S2C Registry` (id 5) on `pumpkinslop:s2c`, then `complete`.
Play: client `Hello`, server `Welcome` + `set-sees-plugin-block-ids(true)`. Pack is also sent on `PlayerJoin` so vanilla gets textures without Hello.

Vanilla clients without the companion still get the pack. Placed blocks stay note_block / chorus_plant unless the companion remaps state ids.
