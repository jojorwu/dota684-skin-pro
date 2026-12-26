//! База героев/предметов из VPK: алиасы, слоты, visuals — перенос логики прототипа.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;

use crate::vdf::Vdf;
use crate::vpk::Vpk;

pub const HERO_ALIASES: &[(&str, &str)] = &[
    ("nevermore", "Shadow Fiend"),
    ("shredder", "Timbersaw"),
    ("skeleton_king", "Wraith King"),
    ("zuus", "Zeus"),
    ("furion", "Nature's Prophet"),
    ("windrunner", "Windranger"),
    ("necrolyte", "Necrophos"),
    ("obsidian_destroyer", "Outworld Devourer"),
    ("wisp", "Io"),
    ("rattletrap", "Clockwerk"),
    ("magnataur", "Magnus"),
    ("treant", "Treant Protector"),
    ("abyssal_underlord", "Underlord"),
    ("doom_bringer", "Doom"),
    ("life_stealer", "Lifestealer"),
    ("centaur", "Centaur Warrunner"),
    ("vengefulspirit", "Vengeful Spirit"),
    ("queenofpain", "Queen of Pain"),
    ("antimage", "Anti-Mage"),
    ("crystal_maiden", "Crystal Maiden"),
    ("drow_ranger", "Drow Ranger"),
    ("phantom_lancer", "Phantom Lancer"),
    ("sand_king", "Sand King"),
    ("storm_spirit", "Storm Spirit"),
    ("shadow_shaman", "Shadow Shaman"),
    ("witch_doctor", "Witch Doctor"),
    ("faceless_void", "Faceless Void"),
    ("phantom_assassin", "Phantom Assassin"),
    ("templar_assassin", "Templar Assassin"),
    ("dragon_knight", "Dragon Knight"),
    ("dark_seer", "Dark Seer"),
    ("night_stalker", "Night Stalker"),
    ("bounty_hunter", "Bounty Hunter"),
    ("ancient_apparition", "Ancient Apparition"),
    ("spirit_breaker", "Spirit Breaker"),
    ("shadow_demon", "Shadow Demon"),
    ("lone_druid", "Lone Druid"),
    ("chaos_knight", "Chaos Knight"),
    ("ogre_magi", "Ogre Magi"),
    ("nyx_assassin", "Nyx Assassin"),
    ("naga_siren", "Naga Siren"),
    ("keeper_of_the_light", "Keeper of the Light"),
    ("troll_warlord", "Troll Warlord"),
    ("skywrath_mage", "Skywrath Mage"),
    ("elder_titan", "Elder Titan"),
    ("legion_commander", "Legion Commander"),
    ("ember_spirit", "Ember Spirit"),
    ("earth_spirit", "Earth Spirit"),
    ("winter_wyvern", "Winter Wyvern"),
];

pub fn display_hero(raw: &str) -> String {
    HERO_ALIASES
        .iter()
        .find(|(k, _)| *k == raw)
        .map(|(_, v)| v.to_string())
        .unwrap_or_else(|| {
            raw.split('_')
                .map(|w| {
                    let mut c: Vec<char> = w.chars().collect();
                    if let Some(first) = c.first_mut() {
                        let up: String = first.to_uppercase().collect();
                        *first = up.chars().next().unwrap_or(*first);
                    }
                    c.into_iter().collect::<String>()
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemEntry {
    pub id: String,
    pub name: String,
    pub slot: String,
    pub model: String,
    pub prefab: String,
    pub pcf: String,
    pub mods: BTreeMap<String, String>,
    pub icons: BTreeMap<String, String>,
    pub sounds: BTreeMap<String, String>,
    pub base_mod: String,
    pub pedestal_mod: String,
    pub attached: Vec<String>,
    pub hide_slots: Vec<String>,
    pub raw_hero: String,
    pub display_hero: String,
}

#[derive(Debug, Clone)]
pub struct AmbientInfo {
    pub pcf: String,
    pub attached: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HeroData {
    pub targets: Vec<ItemEntry>,
    pub cosmetics: Vec<ItemEntry>,
}

pub struct Database {
    pub heroes: BTreeMap<String, HeroData>,
    pub hero_body_models: HashMap<String, String>,
    /// Слот -> базовая модель предмета по героям (для скрытия конфликтующих слотов).
    pub hero_default_slots: HashMap<String, BTreeMap<String, String>>,
    pub hero_npc_pcfs: HashMap<String, String>,
    pub hero_sound_files: HashMap<String, String>,
    pub hero_ambient_items: HashMap<String, AmbientInfo>,
}

type Visuals = (BTreeMap<String, String>, BTreeMap<String, String>, BTreeMap<String, String>, String, String, Vec<String>, Vec<String>);

fn parse_visuals(visuals: &Vdf) -> Visuals {
    let mut particle_mods = BTreeMap::new();
    let mut icon_mods = BTreeMap::new();
    let mut sound_mods = BTreeMap::new();
    let mut base_body_model = String::new();
    let mut portrait_bg_model = String::new();
    let mut attached_systems: Vec<String> = Vec::new();
    let mut hide_slots: Vec<String> = Vec::new();

    for (vis_key, vis_val) in visuals.obj_pairs() {
        if !vis_val.is_obj() {
            continue;
        }
        let v_type = vis_val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let asset = vis_val.get("asset").and_then(|v| v.as_str()).unwrap_or("");
        let modifier = vis_val.get("modifier").and_then(|v| v.as_str()).unwrap_or("");
        match v_type {
            "particle" if !asset.is_empty() && !modifier.is_empty() => {
                particle_mods.insert(asset.to_string(), modifier.to_string());
            }
            "ability_icon" | "icon_replacement" if !asset.is_empty() && !modifier.is_empty() => {
                icon_mods.insert(asset.to_string(), modifier.to_string());
            }
            "sound" if !asset.is_empty() && !modifier.is_empty() => {
                sound_mods.insert(asset.to_string(), modifier.to_string());
            }
            "base_model" if !modifier.is_empty() => {
                base_body_model = modifier.replace('\\', "/");
            }
            "portrait_background_model" if !asset.is_empty() => {
                portrait_bg_model = asset.replace('\\', "/");
            }
            "hide_slot" if !asset.is_empty() => {
                if !hide_slots.contains(&asset.to_string()) {
                    hide_slots.push(asset.to_string());
                }
            }
            _ => {}
        }
        if vis_key.contains("attached_particlesystem") {
            if let Some(sys) = vis_val.get("system").and_then(|v| v.as_str()) {
                attached_systems.push(sys.to_string());
            }
        }
    }
    (particle_mods, icon_mods, sound_mods, base_body_model, portrait_bg_model, attached_systems, hide_slots)
}

const SLOT_KEYWORDS: &[&str] = &["head", "arms", "shoulder", "back", "belt", "legs", "tail", "neck", "misc", "mount", "offhand"];

fn norm(s: &str) -> String {
    s.replace('\\', "/").trim_start_matches('/').to_string()
}

pub fn build(vpk: &mut Vpk) -> Result<Database, String> {
    let mut db = Database {
        heroes: BTreeMap::new(),
        hero_body_models: HashMap::new(),
        hero_default_slots: HashMap::new(),
        hero_npc_pcfs: HashMap::new(),
        hero_sound_files: HashMap::new(),
        hero_ambient_items: HashMap::new(),
    };

    // 1. npc_heroes.txt
    if vpk.contains("scripts/npc/npc_heroes.txt") {
        let raw = vpk.read_str("scripts/npc/npc_heroes.txt")?;
        let root = crate::vdf::parse(&raw);
        if let Some(dota_heroes) = root.get("DOTAHeroes") {
            for (hero_key, hdata) in dota_heroes.obj_pairs() {
                if !hero_key.starts_with("npc_dota_hero_") || !hdata.is_obj() {
                    continue;
                }
                let raw_hero = &hero_key["npc_dota_hero_".len()..];
                if let Some(v) = hdata.get("ParticleFile").and_then(|v| v.as_str()) {
                    db.hero_npc_pcfs.insert(raw_hero.to_string(), norm(v));
                }
                if let Some(v) = hdata.get("Model").and_then(|v| v.as_str()) {
                    db.hero_body_models.insert(raw_hero.to_string(), norm(v));
                }
                if let Some(v) = hdata.get("GameSoundsFile").and_then(|v| v.as_str()) {
                    db.hero_sound_files.insert(raw_hero.to_string(), norm(v));
                }
            }
        }
    }

    // 2. items_game.txt
    let raw_items = vpk.read_str("scripts/items/items_game.txt")?;
    let root = crate::vdf::parse(&raw_items);
    let items = root
        .get("items_game")
        .and_then(|g| g.get("items"))
        .ok_or_else(|| "в items_game.txt нет items_game.items".to_string())?;

    for (item_id, item) in items.obj_pairs() {
        if !item.is_obj() {
            continue;
        }
        let used_by = match item.get("used_by_heroes") {
            Some(v) if v.is_obj() => v,
            _ => continue,
        };
        let model_path = item.get("model_player").and_then(|v| v.as_str()).unwrap_or("");
        let prefab = item.get("prefab").and_then(|v| v.as_str()).unwrap_or("");
        let pcf_file = norm(item.get("particle_file").and_then(|v| v.as_str()).unwrap_or(""));
        let (particle_mods, icon_mods, sound_mods, base_body_model, portrait_bg_model, attached_systems, hide_slots) =
            parse_visuals(item.get("visuals").unwrap_or(&Vdf::Str(String::new())));

        if model_path.is_empty() {
            if prefab == "default_item" && (!attached_systems.is_empty() || !pcf_file.is_empty()) {
                for (hero_key, _) in used_by.obj_pairs() {
                    let raw_hero = hero_key.strip_prefix("npc_dota_hero_").unwrap_or(hero_key);
                    let amb = db.hero_ambient_items.entry(raw_hero.to_string()).or_insert(AmbientInfo {
                        pcf: String::new(),
                        attached: Vec::new(),
                    });
                    if !pcf_file.is_empty() {
                        amb.pcf = pcf_file.clone();
                    }
                    for sys in &attached_systems {
                        if !amb.attached.contains(sys) {
                            amb.attached.push(sys.clone());
                        }
                    }
                }
            }
            continue;
        }

        let mut slot = item.get("item_slot").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let m_lower = model_path.to_lowercase();
        if slot.is_empty() {
            slot = SLOT_KEYWORDS
                .iter()
                .find(|kw| m_lower.contains(**kw))
                .unwrap_or(&"weapon")
                .to_string();
        }

        let clean_model = norm(model_path);
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Item")
            .to_string();

        for (hero_key, _) in used_by.obj_pairs() {
            let raw_hero = hero_key.strip_prefix("npc_dota_hero_").unwrap_or(hero_key);
            let disp = display_hero(raw_hero);

            if prefab == "default_item" && m_lower.contains("/heroes/") && !db.hero_body_models.contains_key(raw_hero) {
                let parts: Vec<&str> = clean_model.split('/').collect();
                if parts.len() >= 3 {
                    db.hero_body_models
                        .insert(raw_hero.to_string(), format!("models/heroes/{}/{}/{}.mdl", parts[2], parts[2], parts[2]));
                }
            }
            if prefab == "default_item" {
                // Как в прототипе: слот перезаписываем, если модель из папки того же героя.
                let slots_map = db.hero_default_slots.entry(raw_hero.to_string()).or_default();
                let own_hero = format!("/{}/", raw_hero);
                if !slots_map.contains_key(&slot) || m_lower.contains(&own_hero) {
                    slots_map.insert(slot.clone(), clean_model.clone());
                }
            }

            let tag = if prefab == "default_item" { "БАЗА" } else { "СКИН" };
            let entry = ItemEntry {
                id: item_id.to_string(),
                name: name.clone(),
                slot: slot.clone(),
                model: clean_model.clone(),
                prefab: prefab.to_string(),
                pcf: pcf_file.clone(),
                mods: particle_mods.clone(),
                icons: icon_mods.clone(),
                sounds: sound_mods.clone(),
                base_mod: base_body_model.clone(),
                pedestal_mod: portrait_bg_model.clone(),
                attached: attached_systems.clone(),
                hide_slots: hide_slots.clone(),
                raw_hero: raw_hero.to_string(),
                display_hero: disp.clone(),
            };

            let hd = db.heroes.entry(disp.clone()).or_insert_with(|| HeroData {
                targets: Vec::new(),
                cosmetics: Vec::new(),
            });
            hd.targets.push(entry.clone());
            if prefab != "default_item" {
                hd.cosmetics.push(entry);
            }
            let _ = tag;
        }
    }

    // Сортировка как в прототипе: сначала БАЗА (default_item), потом остальное, по алфавиту.
    for hd in db.heroes.values_mut() {
        hd.targets.sort_by_key(|e| {
            (if e.prefab == "default_item" { 0 } else { 1 }, e.name.to_lowercase())
        });
        hd.cosmetics.sort_by_key(|e| e.name.to_lowercase());
    }

    Ok(db)
}
