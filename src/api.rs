//! Публичный API ядра: состояние (VPK + база) и операции apply/remove/reset.
//! Логика apply_skin — порт прототипа.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use crate::database::{self, Database, ItemEntry};
use crate::patch;
use crate::registry;
use crate::vpk::Vpk;

pub struct State {
    pub dota_dir: PathBuf,
    pub vpk: Vpk,
    pub db: Database,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<T>(f: impl FnOnce(&mut State) -> Result<T, String>) -> Result<T, String> {
    let mut guard = STATE.lock().unwrap();
    let state = guard.as_mut().ok_or_else(|| "база не загружена: вызови load_database".to_string())?;
    f(state)
}

pub fn load_database(dota_dir: &str) -> Result<Value, String> {
    let dir = PathBuf::from(dota_dir);
    let vpk_path = dir.join("pak01_dir.vpk");
    if !vpk_path.exists() {
        return Err(format!("файл pak01_dir.vpk не найден в {dota_dir}"));
    }
    let mut vpk = Vpk::open(&vpk_path.to_string_lossy())?;
    let db = database::build(&mut vpk)?;
    registry::sync_preexisting_mods(&dir);
    let heroes_count = db.heroes.len();
    let files = vpk.len();
    *STATE.lock().unwrap() = Some(State { dota_dir: dir, vpk, db });
    Ok(json!({"heroes": heroes_count, "vpk_files": files}))
}

fn target_label(e: &ItemEntry) -> String {
    let tag = if e.prefab == "default_item" { "БАЗА" } else { "СКИН" };
    format!("({}) {} [{}]", tag, e.name, e.slot)
}

fn cosmetic_label(e: &ItemEntry) -> String {
    format!("{} [{}]", e.name, e.slot)
}

pub fn get_heroes() -> Result<Vec<String>, String> {
    with_state(|s| Ok(s.db.heroes.keys().cloned().collect()))
}

pub fn get_hero_info(hero: &str) -> Result<Value, String> {
    with_state(|s| {
        let hd = s.db.heroes.get(hero).ok_or_else(|| format!("герой не найден: {hero}"))?;
        let targets: Vec<Value> = hd
            .targets
            .iter()
            .map(|e| json!({"label": target_label(e), "id": e.id, "slot": e.slot, "prefab": e.prefab}))
            .collect();
        let cosmetics: Vec<Value> = hd
            .cosmetics
            .iter()
            .map(|e| json!({"label": cosmetic_label(e), "id": e.id, "slot": e.slot}))
            .collect();
        Ok(json!({"targets": targets, "cosmetics": cosmetics}))
    })
}

/// Какую .mdl рендерить в 3D-превью: тело скина (base_mod) либо базовое тело героя.
/// Путь разрешается в preview.exe отдельно (сначала россыпь в папке dota, потом VPK).
pub fn get_preview(hero: &str, source_id: &str) -> Result<Value, String> {
    with_state(|s| {
        let hd = s.db.heroes.get(hero).ok_or_else(|| format!("герой не найден: {hero}"))?;
        let raw = hd
            .targets
            .first()
            .map(|t| t.raw_hero.clone())
            .or_else(|| hd.cosmetics.first().map(|c| c.raw_hero.clone()))
            .ok_or_else(|| "у героя нет ни целей, ни скинов".to_string())?;
        let mut model = String::new();
        if !source_id.is_empty() {
            if let Some(src) = hd.cosmetics.iter().find(|c| c.id == source_id) {
                if !src.base_mod.is_empty() {
                    model = src.base_mod.clone();
                }
            }
        }
        if model.is_empty() {
            model = s
                .db
                .hero_body_models
                .get(&raw)
                .cloned()
                .unwrap_or_else(|| format!("models/heroes/{raw}/{raw}.mdl"));
        }
        Ok(json!({"model": model, "hero": raw}))
    })
}

// ---------- логика apply ----------

fn copy_model_files(s: &mut State, src_mdl: &str, dst_mdl: &str, created: &mut Vec<String>) -> Result<usize, String> {
    let src_base = src_mdl.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| src_mdl.to_string());
    let dst_base = dst_mdl.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| dst_mdl.to_string());
    let mut copied = 0;
    for ext in [".mdl", ".vvd", ".dx90.vtx", ".phy"] {
        let vpk_file = format!("{}{}", src_base, ext);
        if s.vpk.contains(&vpk_file) {
            let data = s.vpk.read(&vpk_file)?;
            registry::write_tracked_file(&s.dota_dir, &format!("{}{}", dst_base, ext), &data, created)
                .map_err(|e| e.to_string())?;
            copied += 1;
        }
    }
    Ok(copied)
}

fn real_hero_pcf_path(s: &State, raw_hero: &str, target: &ItemEntry) -> String {
    if !target.pcf.is_empty() && s.vpk.contains(&target.pcf) {
        return target.pcf.clone();
    }
    if let Some(amb) = s.db.hero_ambient_items.get(raw_hero) {
        if !amb.pcf.is_empty() && s.vpk.contains(&amb.pcf) {
            return amb.pcf.clone();
        }
    }
    if let Some(pcf) = s.db.hero_npc_pcfs.get(raw_hero) {
        if s.vpk.contains(pcf) {
            return pcf.clone();
        }
    }
    let flat = format!("particles/units/heroes/hero_{}.pcf", raw_hero);
    if s.vpk.contains(&flat) {
        return flat;
    }
    format!("particles/units/heroes/hero_{}/{}.pcf", raw_hero, raw_hero)
}

fn attachment_priority(name: &str) -> u8 {
    let low = name.to_lowercase();
    if low.contains("trail") || low.contains("foot") || low.contains("step") {
        3
    } else if low.contains("eye") {
        2
    } else {
        0
    }
}

fn build_particle_replacements(s: &State, source: &ItemEntry, target: &ItemEntry, raw_hero: &str) -> BTreeMap<String, String> {
    let mut replacements: BTreeMap<String, String> = BTreeMap::new();

    let target_mods = &target.mods;
    for (base_eff, new_mod) in &source.mods {
        let dst_eff = target_mods.get(base_eff).cloned().unwrap_or_else(|| base_eff.clone());
        if !new_mod.is_empty() && !dst_eff.is_empty() && new_mod != &dst_eff {
            replacements.insert(new_mod.clone(), dst_eff);
        }
    }

    if !source.attached.is_empty() {
        let mut base_attached: Vec<String> = target.attached.clone();
        if let Some(amb) = s.db.hero_ambient_items.get(raw_hero) {
            for sys in &amb.attached {
                if !base_attached.contains(sys) {
                    base_attached.push(sys.clone());
                }
            }
        }
        // Сортировка по приоритету: trail/foot/step в конец, eye ближе к началу.
        base_attached.sort_by_key(|b| attachment_priority(b));

        let mut used_targets: std::collections::BTreeSet<String> = replacements.values().cloned().collect();

        for src_sys in &source.attached {
            if replacements.contains_key(src_sys) {
                continue;
            }
            let mut chosen_dst: Option<String> = None;
            if src_sys.to_lowercase().contains("eye") {
                chosen_dst = base_attached
                    .iter()
                    .find(|b| b.to_lowercase().contains("eye") && !used_targets.contains(*b))
                    .cloned();
            }
            if chosen_dst.is_none() {
                chosen_dst = base_attached.iter().find(|b| !used_targets.contains(*b)).cloned();
            }
            if chosen_dst.is_none() && !base_attached.is_empty() {
                let top_ambient = base_attached
                    .iter()
                    .find(|b| !b.to_lowercase().contains("trail") && !b.to_lowercase().contains("eye"))
                    .cloned();
                if let Some(top) = top_ambient {
                    replacements.retain(|_, v| v != &top);
                    chosen_dst = Some(top);
                }
            }
            if let Some(dst) = chosen_dst {
                if src_sys != &dst {
                    replacements.insert(src_sys.clone(), dst.clone());
                    used_targets.insert(dst.clone());
                }
            }
        }
    }
    replacements
}

const ICON_LOCATIONS: &[(&str, &str)] = &[
    ("resource/flash3/images/spellicons", ".png"),
    ("resource/flash3/images/miniheroes", ".png"),
    ("resource/flash3/images/heroes", ".png"),
    ("resource/flash3/images/heroes/selection", ".png"),
    ("materials/vgui/hud/spellicons", ".vmt"),
    ("materials/vgui/hud/spellicons", ".vtf"),
    ("materials/vgui/hud/minimap", ".vmt"),
    ("materials/vgui/hud/minimap", ".vtf"),
];

pub fn apply_skin(hero: &str, target_id: &str, source_id: &str) -> Result<Value, String> {
    with_state(|s| {
        let mut created: Vec<String> = Vec::new();
        let result = apply_inner(s, hero, target_id, source_id, &mut created);
        if result.is_err() {
            // Откат: удаляем записанные файлы, чтобы не оставлять сирот вне реестра.
            for rel in &created {
                let _ = std::fs::remove_file(s.dota_dir.join(rel));
            }
        }
        result
    })
}

fn apply_inner(s: &mut State, hero: &str, target_id: &str, source_id: &str, created: &mut Vec<String>) -> Result<Value, String> {
    let hd = s.db.heroes.get(hero).ok_or_else(|| "герой не найден".to_string())?;
    let target = hd.targets.iter().find(|e| e.id == target_id).cloned().ok_or("целевой предмет не найден")?;
    let source = hd.cosmetics.iter().find(|e| e.id == source_id).cloned().ok_or("скин не найден")?;
    let raw_hero = target.raw_hero.clone();

        // 1. Модель предмета.
        let mut models_copied = copy_model_files(s, &source.model, &target.model, created)?;

        // 2. Тело героя (base_model Арканы).
        if !source.base_mod.is_empty() {
            let orig_body = s
                .db
                .hero_body_models
                .get(&raw_hero)
                .cloned()
                .unwrap_or_else(|| format!("models/heroes/{}/{}/{}.mdl", raw_hero, raw_hero, raw_hero));
            models_copied += copy_model_files(s, &source.base_mod, &orig_body, created)?;
        }
        // 2.1. Пьедестал профиля — копируем как есть.
        if !source.pedestal_mod.is_empty() {
            models_copied += copy_model_files(s, &source.pedestal_mod, &source.pedestal_mod, created)?;
        }

        // 3. Частицы.
        let mut pcf_info = String::from("Эффекты: не требуются");
        if !source.pcf.is_empty() && s.vpk.contains(&source.pcf) {
            let dst_pcf_rel = real_hero_pcf_path(s, &raw_hero, &target);
            let replacements = build_particle_replacements(s, &source, &target, &raw_hero);
            let raw_pcf = s.vpk.read(&source.pcf)?;
            let patched = patch::pcf::patch_pcf_binary(&raw_pcf, &replacements);
            registry::write_tracked_file(&s.dota_dir, &dst_pcf_rel, &patched, created).map_err(|e| e.to_string())?;
            let base = dst_pcf_rel.rsplit('/').next().unwrap_or(&dst_pcf_rel);
            pcf_info = format!("Эффекты: {} шт. ({})", replacements.len(), base);
        }

        // 3.1. items_game.txt: перенос visuals/particle_file.
        let items_game_rel = "scripts/items/items_game.txt";
        if s.vpk.contains(items_game_rel) {
            let local_ig = s.dota_dir.join("scripts/items/items_game.txt");
            let base_ig_txt = if local_ig.exists() {
                std::fs::read_to_string(&local_ig).unwrap_or_default()
            } else {
                s.vpk.read_str(items_game_rel)?
            };
            let patched_ig = patch::items_game::patch_items_game_text(&base_ig_txt, &target.id, &source.id);
            if patched_ig != base_ig_txt {
                registry::write_tracked_file(&s.dota_dir, items_game_rel, patched_ig.as_bytes(), created)
                    .map_err(|e| e.to_string())?;
            }
        }

        // 4. Иконки.
        let mut icons_copied = 0;
        for (old_icon, new_icon) in &source.icons {
            for (folder, ext) in ICON_LOCATIONS {
                let src_icon_path = format!("{}/{}{}", folder, new_icon, ext);
                if s.vpk.contains(&src_icon_path) {
                    let data = s.vpk.read(&src_icon_path)?;
                    let dst_icon_rel = format!("{}/{}{}", folder, old_icon, ext);
                    registry::write_tracked_file(&s.dota_dir, &dst_icon_rel, &data, created).map_err(|e| e.to_string())?;
                    icons_copied += 1;
                }
            }
        }

        // 5. Звуки.
        let mut sounds_patched = 0;
        if !source.sounds.is_empty() {
            if let Some(snd_rel) = s.db.hero_sound_files.get(&raw_hero).cloned() {
                if s.vpk.contains(&snd_rel) {
                    let raw_snd = s.vpk.read_str(&snd_rel)?;
                    let patched_snd = patch::soundscript::patch_soundscript_text(&raw_snd, &source.sounds);
                    if patched_snd != raw_snd {
                        registry::write_tracked_file(&s.dota_dir, &snd_rel, patched_snd.as_bytes(), created)
                            .map_err(|e| e.to_string())?;
                        sounds_patched = source.sounds.len();
                    }
                }
            }
        }

        if models_copied == 0 {
            return Err("не удалось извлечь файлы модели из VPK".into());
        }

        let mut registry_map: Map<String, Value> = registry::load_registry(&s.dota_dir);
        let mod_title = format!("{}: {} [{}]", target.display_hero, source.name, target.slot);
        registry_map.insert(
            mod_title.clone(),
            Value::Array(created.iter().map(|p| Value::String(p.clone())).collect()),
        );
        registry::save_registry(&s.dota_dir, &registry_map);

        Ok(json!({
            "title": mod_title,
            "models": models_copied,
            "pcf": pcf_info,
            "icons": icons_copied,
            "sounds": sounds_patched,
        }))
}

pub fn list_mods() -> Result<Value, String> {
    with_state(|s| {
        let mods = registry::list_mods(&s.dota_dir);
        Ok(Value::Array(
            mods.into_iter().map(|(t, c)| json!({"title": t, "files": c})).collect(),
        ))
    })
}

pub fn remove_mod(index: usize) -> Result<Value, String> {
    with_state(|s| {
        let deleted = registry::remove_mod(&s.dota_dir, index)?;
        Ok(json!({"deleted": deleted}))
    })
}

pub fn reset_all() -> Result<Value, String> {
    with_state(|s| {
        let deleted = registry::reset_all(&s.dota_dir)?;
        Ok(json!({"deleted": deleted}))
    })
}
