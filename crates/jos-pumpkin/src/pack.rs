//! Java resource-pack assets for Jack O'Storage models and textures.

use crate::content::{BLOCKS, ITEMS};
use crate::png::solid_16;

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
    for b in BLOCKS {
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
        out.push(Asset {
            path: format!("assets/jos/blockstates/{}.json", b.path),
            data: format!(
                "{{\n  \"variants\": {{\n    \"\": {{ \"model\": \"jos:block/{}\" }}\n  }}\n}}\n",
                b.path
            )
            .into_bytes(),
        });
        out.push(Asset {
            path: format!("assets/jos/models/block/{}.json", b.path),
            data: format!(
                "{{\n  \"parent\": \"minecraft:block/cube_all\",\n  \"textures\": {{ \"all\": \"jos:block/{}\" }}\n}}\n",
                b.path
            )
            .into_bytes(),
        });
        out.push(Asset {
            path: format!("assets/jos/models/item/{}.json", b.path),
            data: format!("{{\n  \"parent\": \"jos:block/{}\"\n}}\n", b.path).into_bytes(),
        });
        out.push(Asset {
            path: format!("assets/jos/items/{}.json", b.path),
            data: format!(
                "{{\n  \"model\": {{\n    \"type\": \"minecraft:model\",\n    \"model\": \"jos:item/{}\"\n  }}\n}}\n",
                b.path
            )
            .into_bytes(),
        });
        out.push(Asset {
            path: format!("assets/jos/textures/block/{}.png", b.path),
            data: solid_16(b.color),
        });
        out.push(Asset {
            path: format!("assets/jos/textures/item/{}.png", b.path),
            data: solid_16(b.color),
        });
    }
    for i in ITEMS {
        lang.push_str(",\n");
        lang.push_str(&format!(
            "  \"item.jos.{}\": \"{}\"",
            i.path,
            crate::content::display_name(i.path)
        ));
        out.push(Asset {
            path: format!("assets/jos/models/item/{}.json", i.path),
            data: format!(
                "{{\n  \"parent\": \"minecraft:item/generated\",\n  \"textures\": {{ \"layer0\": \"jos:item/{}\" }}\n}}\n",
                i.path
            )
            .into_bytes(),
        });
        out.push(Asset {
            path: format!("assets/jos/items/{}.json", i.path),
            data: format!(
                "{{\n  \"model\": {{\n    \"type\": \"minecraft:model\",\n    \"model\": \"jos:item/{}\"\n  }}\n}}\n",
                i.path
            )
            .into_bytes(),
        });
        out.push(Asset {
            path: format!("assets/jos/textures/item/{}.png", i.path),
            data: solid_16(i.color),
        });
    }
    lang.push_str("\n}\n");
    out.push(Asset {
        path: "assets/jos/lang/en_us.json".into(),
        data: lang.into_bytes(),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_contains_controller_and_disk() {
        let a = assets();
        assert!(
            a.iter()
                .any(|x| x.path == "assets/jos/models/block/controller.json")
        );
        assert!(
            a.iter()
                .any(|x| x.path == "assets/jos/textures/item/1k_storage_disk.png")
        );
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
        let lang = a.iter().find(|x| x.path.ends_with("en_us.json")).unwrap();
        let s = String::from_utf8_lossy(&lang.data);
        assert!(s.contains("block.jos.crafting_grid"));
        assert!(s.contains("Storage Disk (1k)"), "{s}");
        assert!(s.contains("\"item.jos.controller\": \"Controller\""), "{s}");
        assert!(s.contains("\"gui.jos.disk_drive\": \"Disk Drive\""), "{s}");
    }
}
