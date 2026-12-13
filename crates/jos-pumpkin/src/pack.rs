//! Java resource-pack assets for Jack O'Storage models and textures.

use crate::content::{BLOCKS, all_items};

/// One pack file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// Path inside the zip (`assets/...`).
    pub path: String,
    /// File bytes.
    pub data: Vec<u8>,
}

/// Generated pack files (pack.mcmeta, lang, blockstates, models, textures).
#[must_use]
pub fn assets() -> Vec<Asset> {
    let mut out = Vec::new();
    out.push(Asset {
        path: "pack.mcmeta".into(),
        data: br#"{
  "pack": {
    "description": "Jack O'Storage",
    "min_format": [97, 1],
    "max_format": 97
  }
}
"#
        .to_vec(),
    });
    let mut lang = String::from("{\n");
    let mut first = true;
    for b in BLOCKS.iter().filter(|b| !b.is_variant()) {
        if !first {
            lang.push_str(",\n");
        }
        first = false;
        let pretty = crate::content::display_name(b.path);
        lang.push_str(&format!(
            "  \"block.jos.{}\": \"{}\",\n  \"item.jos.{}\": \"{}\"",
            b.path, pretty, b.path, pretty
        ));
        if matches!(b.path, "grid" | "crafting_grid" | "disk_drive") {
            lang.push_str(&format!(",\n  \"gui.jos.{}\": \"{}\"", b.path, pretty));
        }
    }
    for i in all_items() {
        lang.push_str(",\n");
        lang.push_str(&format!(
            "  \"item.jos.{}\": \"{}\"",
            i.path,
            crate::content::display_name(i.path)
        ));
    }
    lang.push_str("\n}\n");
    out.push(Asset {
        path: "assets/jos/lang/en_us.json".into(),
        data: lang.into_bytes(),
    });
    for (path, data) in rs2::PACK_FILES {
        out.push(Asset {
            path: (*path).to_string(),
            data: data.to_vec(),
        });
    }
    out
}

/// Models and textures from Refined Storage 2 (MIT, see `pack/LICENSE-RS2.md`), namespace `jos`.
mod rs2 {
    include!(concat!(env!("OUT_DIR"), "/rs2_pack.rs"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_contains_controller_and_disk() {
        let a = assets();
        assert!(
            a.iter()
                .any(|x| x.path == "assets/jos/blockstates/controller.json")
        );
        assert!(
            a.iter()
                .any(|x| x.path == "assets/jos/textures/item/1k_storage_disk.png")
        );
        assert!(a.iter().any(|x| x.path == "LICENSE-RS2.md"));
        assert!(a.iter().any(|x| x.path == "pack.mcmeta"));
        let meta = a.iter().find(|x| x.path == "pack.mcmeta").unwrap();
        let meta_s = String::from_utf8_lossy(&meta.data);
        assert!(meta_s.contains("97"), "{meta_s}");
        assert!(
            a.iter()
                .any(|x| x.path == "assets/jos/items/controller.json")
        );
        assert!(
            a.iter()
                .any(|x| x.path == "assets/jos/items/1k_storage_disk.json")
        );
        // Occupied Disk Drive: multipart blockstate with one disk model per slot.
        let drive = a
            .iter()
            .find(|x| x.path == "assets/jos/blockstates/disk_drive_disks.json")
            .unwrap();
        let drive = String::from_utf8_lossy(&drive.data);
        for slot in 0..8 {
            let path = format!("assets/jos/models/block/disk_drive/disk_{slot}.json");
            assert!(a.iter().any(|x| x.path == path), "{path}");
            assert!(drive.contains(&format!("jos:block/disk_drive/disk_{slot}")));
        }
        let lang = a.iter().find(|x| x.path.ends_with("en_us.json")).unwrap();
        let s = String::from_utf8_lossy(&lang.data);
        assert!(s.contains("block.jos.crafting_grid"));
        assert!(s.contains("Storage Disk (1k)"), "{s}");
        assert!(s.contains("\"item.jos.controller\": \"Controller\""), "{s}");
        assert!(s.contains("\"gui.jos.disk_drive\": \"Disk Drive\""), "{s}");
        for machine in [
            "cable",
            "importer",
            "exporter",
            "constructor",
            "destructor",
            "external_storage",
        ] {
            let item = a
                .iter()
                .find(|x| x.path == format!("assets/jos/items/{machine}.json"))
                .unwrap();
            let item = String::from_utf8_lossy(&item.data);
            assert!(
                item.contains(&format!("jos:item/jos/{machine}")),
                "{machine} item: {item}"
            );
            let wrapper = a
                .iter()
                .find(|x| x.path == format!("assets/jos/models/item/jos/{machine}.json"))
                .unwrap();
            let wrapper = String::from_utf8_lossy(&wrapper.data);
            assert!(
                wrapper.contains(&format!("jos:item/{machine}/base")),
                "{machine} wrapper: {wrapper}"
            );
            assert!(
                wrapper.contains("jos:block/cable/light_blue"),
                "{machine} wrapper: {wrapper}"
            );
        }
        let pattern = a
            .iter()
            .find(|x| x.path == "assets/jos/models/item/jos/pattern.json")
            .unwrap();
        assert!(
            String::from_utf8_lossy(&pattern.data).contains("jos:item/pattern/empty"),
            "empty pattern texture"
        );
        let pattern_item = a
            .iter()
            .find(|x| x.path == "assets/jos/items/pattern.json")
            .unwrap();
        let pattern_item = String::from_utf8_lossy(&pattern_item.data);
        assert!(
            pattern_item.contains("minecraft:has_component"),
            "encoded icon from existing component, not ItemModel: {pattern_item}"
        );
        assert!(
            pattern_item.contains("minecraft:custom_name"),
            "encoded stacks already carry custom_name: {pattern_item}"
        );
        assert!(
            pattern_item.contains("jos:item/jos/pattern_crafting"),
            "{pattern_item}"
        );
        assert!(
            a.iter()
                .any(|x| x.path == "assets/jos/models/item/jos/pattern_crafting.json")
        );
        let raw = a
            .iter()
            .find(|x| x.path == "assets/jos/models/item/jos/raw_silicon.json")
            .unwrap();
        assert!(
            String::from_utf8_lossy(&raw.data).contains("jos:item/raw_silicon"),
            "raw silicon uses its own texture"
        );
        assert!(
            a.iter()
                .any(|x| x.path == "assets/jos/textures/item/raw_silicon.png")
        );
        let tab = a
            .iter()
            .find(|x| x.path == "assets/jos/pumpkinslop/tab.json")
            .unwrap();
        let tab = String::from_utf8_lossy(&tab.data);
        assert!(tab.contains("Jack O'Storage"), "{tab}");
        assert!(tab.contains("jos:controller"), "{tab}");
        assert!(!tab.contains("Refined Storage"), "{tab}");
    }
}
