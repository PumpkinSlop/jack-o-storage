//! Survival crafting and smelting recipes (RS2 shapes, vanilla tags).

use pumpkin_plugin_api::{
    Context, CookingRecipeBuilder, Ingredient, ItemStack, ShapedRecipeBuilder,
    ShapelessRecipeBuilder,
};

const QE_IRON: &str = "jos:quartz_enriched_iron";
const QE_COPPER: &str = "jos:quartz_enriched_copper";
const SILICON: &str = "jos:silicon";
const CASING: &str = "jos:machine_casing";
const BASIC: &str = "jos:basic_processor";
const IMPROVED: &str = "jos:improved_processor";
const ADVANCED: &str = "jos:advanced_processor";
const BINDING: &str = "jos:processor_binding";
const CONSTRUCTION: &str = "jos:construction_core";
const DESTRUCTION: &str = "jos:destruction_core";

/// One shaped recipe: id suffix, output, count, rows, keys.
pub struct Shaped {
    /// Recipe id suffix (under `jos:`).
    pub id: &'static str,
    /// Output item id.
    pub out: &'static str,
    /// Output count.
    pub count: u8,
    /// Pattern rows.
    pub rows: &'static [&'static str],
    /// Pattern keys.
    pub keys: &'static [(char, &'static [&'static str])],
}

/// One shapeless recipe.
pub struct Shapeless {
    /// Recipe id suffix (under `jos:`).
    pub id: &'static str,
    /// Output item id.
    pub out: &'static str,
    /// Output count.
    pub count: u8,
    /// Ingredient item ids.
    pub inputs: &'static [&'static str],
}

/// One furnace recipe.
pub struct Smelt {
    /// Recipe id suffix (under `jos:`).
    pub id: &'static str,
    /// Accepted input item ids.
    pub input: &'static [&'static str],
    /// Output item id.
    pub out: &'static str,
    /// Experience.
    pub xp: f32,
}

const STONES: &[&str] = &[
    "minecraft:stone",
    "minecraft:cobblestone",
    "minecraft:deepslate",
    "minecraft:cobbled_deepslate",
    "minecraft:andesite",
    "minecraft:diorite",
    "minecraft:granite",
    "minecraft:tuff",
];
const GLASS: &[&str] = &["minecraft:glass"];
const REDSTONE: &[&str] = &["minecraft:redstone"];
const E: &[&str] = &[QE_IRON];

macro_rules! one {
    ($x:expr) => {
        &[$x] as &'static [&'static str]
    };
}

/// Shaped crafting recipes.
pub const SHAPED: &[Shaped] = &[
    Shaped {
        id: "quartz_enriched_iron",
        out: QE_IRON,
        count: 4,
        rows: &["II", "IQ"],
        keys: &[
            ('I', one!("minecraft:iron_ingot")),
            ('Q', one!("minecraft:quartz")),
        ],
    },
    Shaped {
        id: "quartz_enriched_copper",
        out: QE_COPPER,
        count: 4,
        rows: &["CC", "CQ"],
        keys: &[
            ('C', one!("minecraft:copper_ingot")),
            ('Q', one!("minecraft:quartz")),
        ],
    },
    Shaped {
        id: "processor_binding",
        out: BINDING,
        count: 8,
        rows: &["SLS"],
        keys: &[
            ('S', one!("minecraft:string")),
            ('L', one!("minecraft:slime_ball")),
        ],
    },
    Shaped {
        id: "machine_casing",
        out: CASING,
        count: 1,
        rows: &["EEE", "ESE", "EEE"],
        keys: &[('E', E), ('S', STONES)],
    },
    Shaped {
        id: "storage_housing",
        out: "jos:storage_housing",
        count: 1,
        rows: &["GRG", "R R", "EEE"],
        keys: &[('G', GLASS), ('R', REDSTONE), ('E', E)],
    },
    Shaped {
        id: "cable",
        out: "jos:cable",
        count: 12,
        rows: &["EEE", "GRG", "EEE"],
        keys: &[('E', one!(QE_COPPER)), ('G', GLASS), ('R', REDSTONE)],
    },
    Shaped {
        id: "controller",
        out: "jos:controller",
        count: 1,
        rows: &["EPE", "SMS", "ESE"],
        keys: &[
            ('E', E),
            ('P', one!(ADVANCED)),
            ('S', one!(SILICON)),
            ('M', one!(CASING)),
        ],
    },
    Shaped {
        id: "disk_drive",
        out: "jos:disk_drive",
        count: 1,
        rows: &["ECE", "EME", "EPE"],
        keys: &[
            ('E', E),
            ('C', one!("minecraft:chest")),
            ('M', one!(CASING)),
            ('P', one!(ADVANCED)),
        ],
    },
    Shaped {
        id: "grid",
        out: "jos:grid",
        count: 1,
        rows: &["PCG", "EMG", "PDG"],
        keys: &[
            ('P', one!(IMPROVED)),
            ('C', one!(CONSTRUCTION)),
            ('G', GLASS),
            ('E', E),
            ('M', one!(CASING)),
            ('D', one!(DESTRUCTION)),
        ],
    },
    Shaped {
        id: "1k_storage_part",
        out: "jos:1k_storage_part",
        count: 1,
        rows: &["SES", "GRG", "SGS"],
        keys: &[
            ('S', one!(SILICON)),
            ('E', E),
            ('G', GLASS),
            ('R', REDSTONE),
        ],
    },
    Shaped {
        id: "4k_storage_part",
        out: "jos:4k_storage_part",
        count: 1,
        rows: &["PEP", "SRS", "PSP"],
        keys: &[
            ('P', one!(BASIC)),
            ('E', E),
            ('S', one!("jos:1k_storage_part")),
            ('R', REDSTONE),
        ],
    },
    Shaped {
        id: "16k_storage_part",
        out: "jos:16k_storage_part",
        count: 1,
        rows: &["PEP", "SRS", "PSP"],
        keys: &[
            ('P', one!(IMPROVED)),
            ('E', E),
            ('S', one!("jos:4k_storage_part")),
            ('R', REDSTONE),
        ],
    },
    Shaped {
        id: "64k_storage_part",
        out: "jos:64k_storage_part",
        count: 1,
        rows: &["PEP", "SRS", "PSP"],
        keys: &[
            ('P', one!(ADVANCED)),
            ('E', E),
            ('S', one!("jos:16k_storage_part")),
            ('R', REDSTONE),
        ],
    },
    Shaped {
        id: "1k_storage_disk",
        out: "jos:1k_storage_disk",
        count: 1,
        rows: &["GRG", "RPR", "EEE"],
        keys: &[
            ('G', GLASS),
            ('R', REDSTONE),
            ('P', one!("jos:1k_storage_part")),
            ('E', E),
        ],
    },
    Shaped {
        id: "4k_storage_disk",
        out: "jos:4k_storage_disk",
        count: 1,
        rows: &["GRG", "RPR", "EEE"],
        keys: &[
            ('G', GLASS),
            ('R', REDSTONE),
            ('P', one!("jos:4k_storage_part")),
            ('E', E),
        ],
    },
    Shaped {
        id: "16k_storage_disk",
        out: "jos:16k_storage_disk",
        count: 1,
        rows: &["GRG", "RPR", "EEE"],
        keys: &[
            ('G', GLASS),
            ('R', REDSTONE),
            ('P', one!("jos:16k_storage_part")),
            ('E', E),
        ],
    },
    Shaped {
        id: "64k_storage_disk",
        out: "jos:64k_storage_disk",
        count: 1,
        rows: &["GRG", "RPR", "EEE"],
        keys: &[
            ('G', GLASS),
            ('R', REDSTONE),
            ('P', one!("jos:64k_storage_part")),
            ('E', E),
        ],
    },
    Shaped {
        id: "1k_storage_block",
        out: "jos:1k_storage_block",
        count: 1,
        rows: &["EPE", "EME", "ERE"],
        keys: &[
            ('E', E),
            ('P', one!("jos:1k_storage_part")),
            ('M', one!(CASING)),
            ('R', REDSTONE),
        ],
    },
    Shaped {
        id: "4k_storage_block",
        out: "jos:4k_storage_block",
        count: 1,
        rows: &["EPE", "EME", "ERE"],
        keys: &[
            ('E', E),
            ('P', one!("jos:4k_storage_part")),
            ('M', one!(CASING)),
            ('R', REDSTONE),
        ],
    },
    Shaped {
        id: "16k_storage_block",
        out: "jos:16k_storage_block",
        count: 1,
        rows: &["EPE", "EME", "ERE"],
        keys: &[
            ('E', E),
            ('P', one!("jos:16k_storage_part")),
            ('M', one!(CASING)),
            ('R', REDSTONE),
        ],
    },
    Shaped {
        id: "64k_storage_block",
        out: "jos:64k_storage_block",
        count: 1,
        rows: &["EPE", "EME", "ERE"],
        keys: &[
            ('E', E),
            ('P', one!("jos:64k_storage_part")),
            ('M', one!(CASING)),
            ('R', REDSTONE),
        ],
    },
    Shaped {
        id: "wrench",
        out: "jos:wrench",
        count: 1,
        rows: &["EPE", "EEE", " E "],
        keys: &[('E', E), ('P', one!(BASIC))],
    },
    // Placeholder blocks (no behaviour yet), RS2 shapes.
    Shaped {
        id: "interface",
        out: "jos:interface",
        count: 1,
        rows: &["ICI", "EME", "IDI"],
        keys: &[
            ('I', one!(BASIC)),
            ('C', one!(CONSTRUCTION)),
            ('E', E),
            ('M', one!(CASING)),
            ('D', one!(DESTRUCTION)),
        ],
    },
    Shaped {
        id: "external_storage",
        out: "jos:external_storage",
        count: 1,
        rows: &["CEC", "PMP", "CEC"],
        keys: &[
            ('C', one!("jos:cable")),
            ('E', E),
            ('P', one!(IMPROVED)),
            ('M', one!("minecraft:chest")),
        ],
    },
    Shaped {
        id: "detector",
        out: "jos:detector",
        count: 1,
        rows: &["ECE", "RMR", "EPE"],
        keys: &[
            ('E', E),
            ('C', one!("minecraft:comparator")),
            ('R', REDSTONE),
            ('M', one!(CASING)),
            ('P', one!(IMPROVED)),
        ],
    },
    Shaped {
        id: "disk_interface",
        out: "jos:disk_interface",
        count: 1,
        rows: &["EIE", "DMC", "EIE"],
        keys: &[
            ('E', E),
            ('I', one!(ADVANCED)),
            ('D', one!(DESTRUCTION)),
            ('M', one!("jos:disk_drive")),
            ('C', one!(CONSTRUCTION)),
        ],
    },
    Shaped {
        id: "upgrade",
        out: "jos:upgrade",
        count: 1,
        rows: &[" G ", "GIG", " G "],
        keys: &[('G', GLASS), ('I', E)],
    },
    Shaped {
        id: "pattern",
        out: "jos:pattern",
        count: 1,
        rows: &[" P ", "PRP", " P "],
        keys: &[('P', one!("minecraft:paper")), ('R', REDSTONE)],
    },
    Shaped {
        id: "autocrafter",
        out: "jos:autocrafter",
        count: 1,
        rows: &["EPE", "TMT", "EPE"],
        keys: &[
            ('E', E),
            ('P', one!(IMPROVED)),
            ('T', one!("minecraft:crafting_table")),
            ('M', one!(CASING)),
        ],
    },
    Shaped {
        id: "storage_monitor",
        out: "jos:storage_monitor",
        count: 1,
        rows: &["PCG", "EMG", "PDG"],
        keys: &[
            ('P', one!(BASIC)),
            ('C', one!(CONSTRUCTION)),
            ('G', GLASS),
            ('E', E),
            ('M', one!(CASING)),
            ('D', one!(DESTRUCTION)),
        ],
    },
];

/// Shapeless crafting recipes.
pub const SHAPELESS: &[Shapeless] = &[
    Shapeless {
        id: "raw_basic_processor",
        out: "jos:raw_basic_processor",
        count: 1,
        inputs: &[
            BINDING,
            "minecraft:iron_ingot",
            SILICON,
            "minecraft:redstone",
        ],
    },
    Shapeless {
        id: "raw_improved_processor",
        out: "jos:raw_improved_processor",
        count: 1,
        inputs: &[
            BINDING,
            "minecraft:gold_ingot",
            SILICON,
            "minecraft:redstone",
        ],
    },
    Shapeless {
        id: "raw_advanced_processor",
        out: "jos:raw_advanced_processor",
        count: 1,
        inputs: &[BINDING, "minecraft:diamond", SILICON, "minecraft:redstone"],
    },
    Shapeless {
        id: "construction_core",
        out: CONSTRUCTION,
        count: 1,
        inputs: &[BASIC, "minecraft:glowstone_dust"],
    },
    Shapeless {
        id: "destruction_core",
        out: DESTRUCTION,
        count: 1,
        inputs: &[BASIC, "minecraft:quartz"],
    },
    Shapeless {
        id: "crafting_grid",
        out: "jos:crafting_grid",
        count: 1,
        inputs: &["jos:grid", ADVANCED, "minecraft:crafting_table"],
    },
    Shapeless {
        id: "pattern_grid",
        out: "jos:pattern_grid",
        count: 1,
        inputs: &["jos:crafting_grid", "jos:pattern"],
    },
    Shapeless {
        id: "speed_upgrade",
        out: "jos:speed_upgrade",
        count: 1,
        inputs: &["jos:upgrade", "minecraft:sugar"],
    },
    Shapeless {
        id: "stack_upgrade",
        out: "jos:stack_upgrade",
        count: 1,
        inputs: &["jos:upgrade", "minecraft:sticky_piston"],
    },
    Shapeless {
        id: "importer",
        out: "jos:importer",
        count: 1,
        inputs: &["jos:cable", DESTRUCTION, IMPROVED],
    },
    Shapeless {
        id: "exporter",
        out: "jos:exporter",
        count: 1,
        inputs: &["jos:cable", CONSTRUCTION, IMPROVED],
    },
    Shapeless {
        id: "constructor",
        out: "jos:constructor",
        count: 1,
        inputs: &["jos:cable", CONSTRUCTION, IMPROVED, "minecraft:redstone"],
    },
    Shapeless {
        id: "destructor",
        out: "jos:destructor",
        count: 1,
        inputs: &["jos:cable", DESTRUCTION, IMPROVED, "minecraft:redstone"],
    },
    Shapeless {
        id: "1k_storage_disk_from_housing",
        out: "jos:1k_storage_disk",
        count: 1,
        inputs: &["jos:storage_housing", "jos:1k_storage_part"],
    },
    Shapeless {
        id: "4k_storage_disk_from_housing",
        out: "jos:4k_storage_disk",
        count: 1,
        inputs: &["jos:storage_housing", "jos:4k_storage_part"],
    },
    Shapeless {
        id: "16k_storage_disk_from_housing",
        out: "jos:16k_storage_disk",
        count: 1,
        inputs: &["jos:storage_housing", "jos:16k_storage_part"],
    },
    Shapeless {
        id: "64k_storage_disk_from_housing",
        out: "jos:64k_storage_disk",
        count: 1,
        inputs: &["jos:storage_housing", "jos:64k_storage_part"],
    },
];

/// Furnace recipes.
pub const SMELTING: &[Smelt] = &[
    Smelt {
        id: "silicon",
        input: &["minecraft:quartz"],
        out: SILICON,
        xp: 0.5,
    },
    Smelt {
        id: "silicon_from_raw",
        input: &["jos:raw_silicon"],
        out: SILICON,
        xp: 0.5,
    },
    Smelt {
        id: "basic_processor",
        input: &["jos:raw_basic_processor"],
        out: BASIC,
        xp: 0.5,
    },
    Smelt {
        id: "improved_processor",
        input: &["jos:raw_improved_processor"],
        out: IMPROVED,
        xp: 0.5,
    },
    Smelt {
        id: "advanced_processor",
        input: &["jos:raw_advanced_processor"],
        out: ADVANCED,
        xp: 0.5,
    },
];

fn ingredient(options: &[&str]) -> Ingredient {
    if options.len() == 1 {
        Ingredient::item(options[0])
    } else {
        Ingredient::one_of(options.iter().copied())
    }
}

/// Registers every recipe; returns how many registered.
pub async fn register(context: &Context) -> usize {
    let mut ok = 0;
    for r in SHAPED {
        let mut b =
            ShapedRecipeBuilder::new(format!("jos:{}", r.id), ItemStack::new(r.out, r.count))
                .pattern(r.rows.iter().copied());
        for (c, opts) in r.keys {
            b = b.key(*c, ingredient(opts));
        }
        match b.register_to_context(context).await {
            Ok(()) => ok += 1,
            Err(e) => tracing::warn!(id = r.id, error = ?e, "jos recipe failed"),
        }
    }
    for r in SHAPELESS {
        let b =
            ShapelessRecipeBuilder::new(format!("jos:{}", r.id), ItemStack::new(r.out, r.count))
                .ingredients(r.inputs.iter().map(|i| Ingredient::item(*i)));
        match b.register_to_context(context).await {
            Ok(()) => ok += 1,
            Err(e) => tracing::warn!(id = r.id, error = ?e, "jos recipe failed"),
        }
    }
    for r in SMELTING {
        let b = CookingRecipeBuilder::smelting(
            format!("jos:{}", r.id),
            ingredient(r.input),
            ItemStack::new(r.out, 1),
        )
        .experience(r.xp);
        match b.register_to_context(context).await {
            Ok(()) => ok += 1,
            Err(e) => tracing::warn!(id = r.id, error = ?e, "jos recipe failed"),
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(id: &str) -> bool {
        id.starts_with("minecraft:") || crate::content::is_jos_id(id)
    }

    #[test]
    fn every_recipe_uses_known_items() {
        for r in SHAPED {
            assert!(known(r.out), "{}", r.out);
            for (c, opts) in r.keys {
                assert!(
                    r.rows.iter().any(|row| row.contains(*c)),
                    "{} key {c}",
                    r.id
                );
                for o in *opts {
                    assert!(known(o), "{o}");
                }
            }
            for row in r.rows {
                for ch in row.chars() {
                    assert!(
                        ch == ' ' || r.keys.iter().any(|(c, _)| *c == ch),
                        "{} {ch}",
                        r.id
                    );
                }
            }
        }
        for r in SHAPELESS {
            assert!(known(r.out));
            assert!(r.inputs.iter().all(|i| known(i)), "{}", r.id);
        }
        for r in SMELTING {
            assert!(known(r.out));
            assert!(r.input.iter().all(|i| known(i)), "{}", r.id);
        }
    }

    #[test]
    fn every_survival_block_and_item_is_craftable() {
        let outputs: Vec<&str> = SHAPED
            .iter()
            .map(|r| r.out)
            .chain(SHAPELESS.iter().map(|r| r.out))
            .chain(SMELTING.iter().map(|r| r.out))
            .collect();
        for b in crate::content::BLOCKS.iter().filter(|b| !b.is_variant()) {
            if b.path == "creative_controller" {
                continue;
            }
            assert!(outputs.contains(&b.name), "no recipe for {}", b.name);
        }
        for i in crate::content::all_items() {
            if i.path == "raw_silicon" {
                continue;
            }
            assert!(outputs.contains(&i.name), "no recipe for {}", i.name);
        }
    }
}
