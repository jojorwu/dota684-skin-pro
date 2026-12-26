//! Публичный API ядра: состояние (VPK + база) и операции apply/remove/reset.
//! Логика apply_skin — порт прототипа.

use std::collections::{BTreeMap, BTreeSet};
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
pub fn get_preview(hero: &str, source_id: &str, target_id: &str) -> Result<Value, String> {
    with_state(|s| {
        let hd = s.db.heroes.get(hero).ok_or_else(|| format!("герой не найден: {hero}"))?;
        let raw = hd
            .targets
            .first()
            .map(|t| t.raw_hero.clone())
            .or_else(|| hd.cosmetics.first().map(|c| c.raw_hero.clone()))
            .ok_or_else(|| "у героя нет ни целей, ни скинов".to_string())?;
        let body = s
            .db
            .hero_body_models
            .get(&raw)
            .cloned()
            .unwrap_or_else(|| format!("models/heroes/{raw}/{raw}.mdl"));
        let mut model = body.clone();
        let mut parts: Vec<String> = Vec::new();
        let mut exclude: Vec<String> = Vec::new();
        if !source_id.is_empty() {
            if let Some(src) = hd.cosmetics.iter().find(|c| c.id == source_id) {
                if !src.base_mod.is_empty() {
                    model = src.base_mod.clone();
                }
                if !src.model.is_empty() && src.model != model {
                    parts.push(src.model.clone());
                }
                // Базовую вещь того же слота не показываем вместе со скином.
                for t in &hd.targets {
                    if t.prefab == "default_item" && t.slot == src.slot && t.raw_hero == src.raw_hero
                        && !t.model.is_empty() && t.model != model
                    {
                        exclude.push(t.model.clone());
                    }
                }
            }
        }
        if !source_id.is_empty() && !target_id.is_empty() {
            if let Some(t) = hd.targets.iter().find(|t| t.id == target_id) {
                if !t.model.is_empty() && t.model != model {
                    exclude.push(t.model.clone());
                }
            }
        }
        Ok(json!({"model": model, "hero": raw, "parts": parts, "exclude": exclude}))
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

fn norm_path(s: &str) -> String {
    s.replace('\\', "/").to_lowercase()
}

fn model_base(s: &str) -> String {
    s.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| s.to_string())
}

/// Пустая модель для скрытия слотов (как _get_empty_model_source прототипа).
fn empty_model_source(s: &State) -> String {
    for c in [
        "models/development/invisiblebox.mdl",
        "models/editor/axis_helper.mdl",
        "models/props_gameplay/dummy.mdl",
    ] {
        if s.vpk.contains(c) {
            return c.to_string();
        }
    }
    String::new()
}

/// Копия модели + отметка новых файлов в shared-списке.
fn copy_model_shared(s: &mut State, src_mdl: &str, dst_mdl: &str, created: &mut Vec<String>, shared: &mut Vec<String>) -> Result<usize, String> {
    let before = created.len();
    let n = copy_model_files(s, src_mdl, dst_mdl, created)?;
    for rel in &created[before..] {
        if !shared.iter().any(|p| p == rel) {
            shared.push(rel.clone());
        }
    }
    Ok(n)
}

fn model_source_available(s: &State, src_mdl: &str) -> bool {
    let base = model_base(src_mdl);
    [".mdl", ".vvd", ".dx90.vtx", ".phy"].iter().any(|ext| s.vpk.contains(&format!("{}{}", base, ext)))
}

/// Патчи items_game по записям реестра (порядок: обычные первыми, Арканы последними).
/// new — новый мод (target, source, raw_hero, slot, is_base), вставляется по приоритету.
fn ig_patches_with_new(registry: &Map<String, Value>, new: Option<(&str, &str, &str, &str, bool)>) -> Vec<(String, String, Vec<String>)> {
    let mut entries: Vec<(u8, String, String, String, String)> = Vec::new();
    for (_, v) in registry::registry_patch_order(registry) {
        let t = registry::entry_str(&v, "target_id");
        let src = registry::entry_str(&v, "source_id");
        if t.is_empty() || src.is_empty() {
            continue;
        }
        let prio = if registry::entry_str(&v, "base_model_dst").is_empty() { 0u8 } else { 1u8 };
        entries.push((prio, t, src, registry::entry_str(&v, "raw_hero"), registry::entry_str(&v, "slot")));
    }
    if let Some((t, src, hero, slot, is_base)) = new {
        let prio = if is_base { 1u8 } else { 0u8 };
        entries.push((prio, t.to_string(), src.to_string(), hero.to_string(), slot.to_string()));
    }
    entries.sort_by_key(|e| e.0); // устойчивая: порядок внутри групп сохраняется
    // Занятые слоты по героям: hide_slot не должен прятать чужие надетые скины.
    let mut occupied: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (_, _, _, hero, slot) in &entries {
        if !hero.is_empty() && !slot.is_empty() {
            occupied.entry(hero.clone()).or_default().insert(slot.to_lowercase());
        }
    }
    let mut patches: Vec<(String, String, Vec<String>)> = Vec::new();
    for (_, t, src, hero, slot) in &entries {
        let mut protected: Vec<String> = Vec::new();
        if let Some(set) = occupied.get(hero) {
            for sl in set {
                if *sl != slot.to_lowercase() {
                    protected.push(sl.clone());
                }
            }
        }
        patches.push((t.clone(), src.clone(), protected));
    }
    patches
}

/// Пересборка общих файлов (items_game, звуки, .pcf, модели, иконки) из оставшихся модов.
/// Возвращает удалённые shared-файлы (для очистки пустых папок).
fn rebuild_shared_scripts(s: &mut State, registry: &Map<String, Value>, removed: &[Value]) -> Result<Vec<PathBuf>, String> {
    let mut deleted: Vec<PathBuf> = Vec::new();

    // 1. items_game.txt: всегда из чистого VPK по реестру.
    let ig_rel = "scripts/items/items_game.txt";
    let ig_full = s.dota_dir.join(ig_rel);
    let ig_patches = ig_patches_with_new(registry, None);
    if !ig_patches.is_empty() && s.vpk.contains(ig_rel) {
        let base_ig = s.vpk.read_str(ig_rel)?;
        let patched = patch::items_game::patch_items_game_text_many(&base_ig, &ig_patches);
        registry::write_plain_file(&s.dota_dir, ig_rel, patched.as_bytes()).map_err(|e| e.to_string())?;
    } else if ig_full.exists() && !registry::is_rel_used_by_other_mods(registry, ig_rel, None) {
        if std::fs::remove_file(&ig_full).is_ok() {
            deleted.push(ig_full);
        }
    }

    // 2. Файлы звуков героев.
    let sounds_dir = s.dota_dir.join("scripts/game_sounds_heroes");
    if sounds_dir.exists() {
        let mut active_sounds: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for v in registry.values() {
            let snd = registry::entry_str(v, "sound_file");
            if snd.is_empty() {
                continue;
            }
            let mods = registry::entry_str_map(v, "sound_mods");
            if !mods.is_empty() {
                active_sounds.entry(norm_path(&snd)).or_default().extend(mods);
            }
        }
        if let Ok(rd) = std::fs::read_dir(&sounds_dir) {
            for entry in rd.flatten() {
                let fname = entry.file_name().to_string_lossy().to_string();
                let rel = format!("scripts/game_sounds_heroes/{}", fname);
                let full = s.dota_dir.join(&rel);
                if let Some(mods) = active_sounds.get(&norm_path(&rel)) {
                    if s.vpk.contains(&rel) {
                        let raw = s.vpk.read_str(&rel)?;
                        let patched = patch::soundscript::patch_soundscript_text(&raw, mods);
                        registry::write_plain_file(&s.dota_dir, &rel, patched.as_bytes()).map_err(|e| e.to_string())?;
                    }
                } else if full.exists() && !registry::is_rel_used_by_other_mods(registry, &rel, None) {
                    if std::fs::remove_file(&full).is_ok() {
                        deleted.push(full);
                    }
                }
            }
        }
    }

    // 3. .pcf (legacy-формат: pcf_dst + pcf_src + pcf_replacements).
    let mut active_pcf: BTreeMap<String, Vec<(String, BTreeMap<String, String>)>> = BTreeMap::new();
    let mut candidates: BTreeSet<String> = BTreeSet::new();
    for v in registry.values() {
        let dst = registry::entry_str(v, "pcf_dst");
        if dst.is_empty() {
            continue;
        }
        candidates.insert(norm_path(&dst));
        let src = registry::entry_str(v, "pcf_src");
        if !src.is_empty() {
            let reps = registry::entry_str_map(v, "pcf_replacements");
            active_pcf.entry(norm_path(&dst)).or_default().push((src, reps));
        }
        for f in registry::entry_files(v) {
            if f.to_lowercase().ends_with(".pcf") {
                candidates.insert(norm_path(&f));
            }
        }
    }
    for v in removed.iter() {
        for key in ["pcf_dst", "pcf_src"] {
            let p = registry::entry_str(v, key);
            if !p.is_empty() {
                candidates.insert(norm_path(&p));
            }
        }
        for f in registry::entry_files(v) {
            if f.to_lowercase().ends_with(".pcf") {
                candidates.insert(norm_path(&f));
            }
        }
    }
    let mut cand_vec: Vec<String> = candidates.into_iter().collect();
    cand_vec.sort();
    for rel in cand_vec {
        let full = s.dota_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR.to_string().as_str()));
        if let Some(patches) = active_pcf.get(&rel) {
            let mut base: Option<Vec<u8>> = None;
            if s.vpk.contains(&rel) {
                base = s.vpk.read(&rel).ok();
            }
            if base.is_none() && full.exists() {
                base = std::fs::read(&full).ok();
            }
            if base.is_none() {
                if let Some((last_src, _)) = patches.last() {
                    if s.vpk.contains(last_src) {
                        base = s.vpk.read(last_src).ok();
                    }
                }
            }
            if let Some(base_data) = base {
                let mut merged: BTreeMap<String, String> = BTreeMap::new();
                for (_, reps) in patches {
                    merged.extend(reps.clone());
                }
                let patched = patch::pcf::patch_pcf_binary(&base_data, &merged);
                registry::write_plain_file(&s.dota_dir, &rel, &patched).map_err(|e| e.to_string())?;
            }
            continue;
        }
        if full.exists() && !registry::is_rel_used_by_other_mods(registry, &rel, None) {
            if std::fs::remove_file(&full).is_ok() {
                deleted.push(full);
            }
        }
    }

    // 4. Модели: приоритет hide_slot < target_model < base_model.
    #[derive(Clone)]
    enum ModelOp { Empty, Copy(String) }
    let mut ops: BTreeMap<String, ModelOp> = BTreeMap::new();
    let mut model_cands: BTreeSet<String> = BTreeSet::new();
    for v in registry.values() {
        for dst in registry::entry_str_list(v, "hidden_slot_dsts") {
            if !dst.is_empty() {
                model_cands.insert(norm_path(&dst));
                ops.insert(norm_path(&dst), ModelOp::Empty);
            }
        }
    }
    for v in registry.values() {
        let t = registry::entry_str(v, "target_model");
        if t.is_empty() {
            continue;
        }
        model_cands.insert(norm_path(&t));
        let sm = registry::entry_str(v, "source_model");
        if !sm.is_empty() {
            ops.insert(norm_path(&t), ModelOp::Copy(sm));
        }
    }
    for v in registry.values() {
        let b = registry::entry_str(v, "base_model_dst");
        if b.is_empty() {
            continue;
        }
        model_cands.insert(norm_path(&b));
        let bs = registry::entry_str(v, "base_model_src");
        if !bs.is_empty() {
            ops.insert(norm_path(&b), ModelOp::Copy(bs));
        }
    }
    for v in removed.iter() {
        for field in ["target_model", "base_model_dst"] {
            let m = registry::entry_str(v, field);
            if !m.is_empty() {
                model_cands.insert(norm_path(&m));
            }
        }
        for dst in registry::entry_str_list(v, "hidden_slot_dsts") {
            if !dst.is_empty() {
                model_cands.insert(norm_path(&dst));
            }
        }
    }
    let empty_src = empty_model_source(s);
    let mut mc_vec: Vec<String> = model_cands.into_iter().collect();
    mc_vec.sort();
    for rel in mc_vec {
        let base = rel.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| rel.clone());
        let op = ops.get(&rel).cloned();
        let src_to_copy = match &op {
            Some(ModelOp::Empty) => empty_src.clone(),
            Some(ModelOp::Copy(m)) => m.clone(),
            None => String::new(),
        };
        let resolved = if src_to_copy.is_empty() {
            String::new()
        } else {
            let b = model_base(&src_to_copy);
            if [".mdl", ".vvd", ".dx90.vtx", ".phy"].iter().any(|e| s.vpk.contains(&format!("{}{}", b, e))) {
                b
            } else {
                String::new()
            }
        };
        if !resolved.is_empty() {
            for ext in [".mdl", ".vvd", ".dx90.vtx", ".phy"] {
                let old = s.dota_dir.join(format!("{}{}", base, ext));
                if old.exists() {
                    let _ = std::fs::remove_file(&old);
                }
            }
            for ext in [".mdl", ".vvd", ".dx90.vtx", ".phy"] {
                let vpk_file = format!("{}{}", resolved, ext);
                if s.vpk.contains(&vpk_file) {
                    if let Ok(data) = s.vpk.read(&vpk_file) {
                        let _ = registry::write_plain_file(&s.dota_dir, &format!("{}{}", base, ext), &data);
                    }
                }
            }
            continue;
        }
        // Нет операции/источника: удалить, если файл не принадлежит другим модам.
        for ext in [".mdl", ".vvd", ".dx90.vtx", ".phy"] {
            let rel_ext = format!("{}{}", base, ext);
            let old = s.dota_dir.join(rel_ext.replace('/', std::path::MAIN_SEPARATOR.to_string().as_str()));
            if old.exists() && !registry::is_rel_used_by_other_mods(registry, &rel_ext, None) {
                if std::fs::remove_file(&old).is_ok() {
                    deleted.push(old);
                }
            }
        }
    }

    // 5. Иконки по icon_files и shared-кандидатам.
    let mut active_icons: BTreeMap<String, String> = BTreeMap::new();
    let mut icon_cands: BTreeSet<String> = BTreeSet::new();
    for v in registry.values() {
        if let Some(Value::Object(map)) = v.get("icon_files") {
            for (dst, src) in map {
                icon_cands.insert(norm_path(dst));
                if let Some(src_str) = src.as_str() {
                    if !src_str.is_empty() {
                        active_icons.insert(norm_path(dst), src_str.to_string());
                    }
                }
            }
        }
        for rel_shared in registry::entry_shared(v) {
            let low = rel_shared.replace('\\', "/").to_lowercase();
            if low.starts_with("resource/flash3/images/") || low.starts_with("materials/vgui/hud/") {
                icon_cands.insert(norm_path(&rel_shared));
            }
        }
    }
    for v in removed.iter() {
        if let Some(Value::Object(map)) = v.get("icon_files") {
            for dst in map.keys() {
                icon_cands.insert(norm_path(dst));
            }
        }
    }
    let mut ic_vec: Vec<String> = icon_cands.into_iter().collect();
    ic_vec.sort();
    for rel in ic_vec {
        let full = s.dota_dir.join(rel.replace('/', std::path::MAIN_SEPARATOR.to_string().as_str()));
        if let Some(src) = active_icons.get(&rel) {
            if s.vpk.contains(src) {
                if let Ok(data) = s.vpk.read(src) {
                    registry::write_plain_file(&s.dota_dir, &rel, &data).map_err(|e| e.to_string())?;
                }
            }
            continue;
        }
        if full.exists() && !registry::is_rel_used_by_other_mods(registry, &rel, None) {
            if std::fs::remove_file(&full).is_ok() {
                deleted.push(full);
            }
        }
    }

    Ok(deleted)
}

fn apply_inner(s: &mut State, hero: &str, target_id: &str, source_id: &str, created: &mut Vec<String>) -> Result<Value, String> {
    let hd = s.db.heroes.get(hero).ok_or_else(|| "герой не найден".to_string())?;
    let target = hd.targets.iter().find(|e| e.id == target_id).cloned().ok_or("целевой предмет не найден")?;
    let source = hd.cosmetics.iter().find(|e| e.id == source_id).cloned().ok_or("скин не найден")?;
    let raw_hero = target.raw_hero.clone();

    let mut registry = registry::load_registry(&s.dota_dir);

    // 0. Удаляем старые моды того же целевого предмета/слота (как matched_keys прототипа).
    let old_prefix = format!("{}: {} -> ", target.display_hero, target.name);
    let mut matched_keys: Vec<String> = Vec::new();
    for (key, val) in registry.iter() {
        let same_target = !target.id.is_empty() && registry::entry_str(val, "target_id") == target.id;
        let same_slot = registry::entry_str(val, "raw_hero") == raw_hero && registry::entry_str(val, "slot") == target.slot;
        let missing_meta = registry::entry_str(val, "raw_hero").is_empty() || registry::entry_str(val, "slot").is_empty();
        let legacy_prefix = missing_meta && key.starts_with(&old_prefix);
        if same_target || same_slot || legacy_prefix {
            matched_keys.push(key.clone());
        }
    }
    let mut removed_entries: Vec<Value> = Vec::new();
    let mut all_deleted: Vec<PathBuf> = Vec::new();
    for key in &matched_keys {
        let val = registry.get(key).cloned().unwrap_or(Value::Null);
        let deleted = registry::delete_mod_files(&s.dota_dir, &registry, key)?;
        all_deleted.extend(deleted);
        registry.remove(key);
        removed_entries.push(val);
    }
    if !removed_entries.is_empty() {
        let deleted_shared = rebuild_shared_scripts(s, &registry, &removed_entries)?;
        all_deleted.extend(deleted_shared);
        registry::cleanup_empty_dirs(&s.dota_dir, &all_deleted);
        registry::save_registry(&s.dota_dir, &registry);
    }

    // Пути, занятые активными target_model/base_model (например, телом Арканы).
    let mut active_protected: BTreeSet<String> = BTreeSet::new();
    for v in registry.values() {
        for field in ["target_model", "base_model_dst"] {
            let m = registry::entry_str(v, field);
            if !m.is_empty() {
                active_protected.insert(norm_path(&m));
            }
        }
    }
    let target_model_norm = norm_path(&target.model);

    let mut shared_files: Vec<String> = Vec::new();
    let mut models_copied;

    // 1. Модель предмета: не затираем чужую активную base_model/target_model.
    if active_protected.contains(&target_model_norm) {
        models_copied = if model_source_available(s, &source.model) { 1 } else { 0 };
    } else {
        models_copied = copy_model_files(s, &source.model, &target.model, created)?;
    }
    if models_copied == 0 {
        return Err("не удалось извлечь файлы модели из VPK".into());
    }

    // 2. Тело героя (base_model Арканы) — подменяем и его.
    let mut base_model_dst = String::new();
    let mut base_model_src = String::new();
    if !source.base_mod.is_empty() {
        let orig_body = s.db.hero_body_models.get(&raw_hero).cloned()
            .unwrap_or_else(|| format!("models/heroes/{}/{}/{}.mdl", raw_hero, raw_hero, raw_hero));
        models_copied += copy_model_shared(s, &source.base_mod, &orig_body, created, &mut shared_files)?;
        base_model_dst = orig_body.clone();
        base_model_src = source.base_mod.clone();
        active_protected.insert(norm_path(&orig_body));
    }

    // 2.1. Пьедестал профиля — копируем как есть.
    if !source.pedestal_mod.is_empty() {
        models_copied += copy_model_files(s, &source.pedestal_mod, &source.pedestal_mod, created)?;
    }

    // 3. Скрытие конфликтующих слотов пустой моделью (hide_slot скина).
    let mut hidden_slot_dsts: Vec<String> = Vec::new();
    for hidden in &source.hide_slots {
        let slot_mdl = s.db.hero_default_slots.get(&raw_hero)
            .and_then(|m| m.get(hidden.as_str())).cloned();
        let Some(slot_mdl) = slot_mdl else { continue };
        if slot_mdl == target.model {
            continue;
        }
        hidden_slot_dsts.push(slot_mdl.clone());
        let slot_key = norm_path(&slot_mdl);
        if active_protected.contains(&slot_key) || slot_key == target_model_norm {
            continue;
        }
        let empty_src = empty_model_source(s);
        if !empty_src.is_empty() {
            models_copied += copy_model_shared(s, &empty_src, &slot_mdl, created, &mut shared_files)?;
        }
    }
    hidden_slot_dsts.sort();
    hidden_slot_dsts.dedup();

    // 4. Частицы: патчим PCF героя (legacy-метаданные для пересборки).
    let mut pcf_info = String::from("Эффекты: не требуются");
    let mut pcf_dst = String::new();
    let mut pcf_src = String::new();
    let mut pcf_replacements: BTreeMap<String, String> = BTreeMap::new();
    if !source.pcf.is_empty() && s.vpk.contains(&source.pcf) {
        let dst = real_hero_pcf_path(s, &raw_hero, &target);
        pcf_replacements = build_particle_replacements(s, &source, &target, &raw_hero);
        let raw_pcf = s.vpk.read(&source.pcf)?;
        let patched = patch::pcf::patch_pcf_binary(&raw_pcf, &pcf_replacements);
        registry::write_tracked_file(&s.dota_dir, &dst, &patched, created).map_err(|e| e.to_string())?;
        shared_files.push(dst.clone());
        pcf_dst = dst.clone();
        pcf_src = source.pcf.clone();
        let base = dst.rsplit('/').next().unwrap_or(&dst);
        pcf_info = format!("Эффекты: {} шт. ({})", pcf_replacements.len(), base);
    }

    // 5. Иконки.
    let mut icons_copied = 0usize;
    let mut icon_files: BTreeMap<String, String> = BTreeMap::new();
    for (old_icon, new_icon) in &source.icons {
        for (folder, ext) in ICON_LOCATIONS {
            let src_icon_path = format!("{}/{}{}", folder, new_icon, ext);
            if s.vpk.contains(&src_icon_path) {
                let data = s.vpk.read(&src_icon_path)?;
                let dst_icon_rel = format!("{}/{}{}", folder, old_icon, ext);
                registry::write_tracked_file(&s.dota_dir, &dst_icon_rel, &data, created).map_err(|e| e.to_string())?;
                if !shared_files.iter().any(|p| p == &dst_icon_rel) {
                    shared_files.push(dst_icon_rel.clone());
                }
                icon_files.insert(dst_icon_rel, src_icon_path.clone());
                icons_copied += 1;
            }
        }
    }

    // 6. Звуки: merging с другими модами того же sound_file (порядок реестра).
    let mut sounds_patched = 0usize;
    let mut sound_file = String::new();
    let mut sound_mods: BTreeMap<String, String> = BTreeMap::new();
    if !source.sounds.is_empty() {
        if let Some(snd) = s.db.hero_sound_files.get(&raw_hero).cloned() {
            if s.vpk.contains(&snd) {
                for (_, v) in registry::registry_patch_order(&registry) {
                    if registry::entry_str(&v, "sound_file") == snd {
                        for (k, val) in registry::entry_str_map(&v, "sound_mods") {
                            sound_mods.insert(k, val);
                        }
                    }
                }
                for (k, val) in &source.sounds {
                    sound_mods.insert(k.clone(), val.clone());
                }
                let raw_snd = s.vpk.read_str(&snd)?;
                let patched_snd = patch::soundscript::patch_soundscript_text(&raw_snd, &sound_mods);
                registry::write_tracked_file(&s.dota_dir, &snd, patched_snd.as_bytes(), created).map_err(|e| e.to_string())?;
                shared_files.push(snd.clone());
                sound_file = snd;
                sounds_patched = source.sounds.len();
            }
        }
    }

    // 7. items_game.txt: пересборка из чистого VPK по всем активным модам + новый.
    let ig_rel = "scripts/items/items_game.txt";
    if s.vpk.contains(ig_rel) {
        let base_ig = s.vpk.read_str(ig_rel)?;
        let patches = ig_patches_with_new(&registry, Some((&target.id, &source.id, &raw_hero, &target.slot, !source.base_mod.is_empty())));
        let patched_ig = patch::items_game::patch_items_game_text_many(&base_ig, &patches);
        registry::write_tracked_file(&s.dota_dir, ig_rel, patched_ig.as_bytes(), created).map_err(|e| e.to_string())?;
        shared_files.push(ig_rel.to_string());
    }

    let mod_title = format!("{}: {} -> {} [{}]", target.display_hero, target.name, source.name, target.slot);
    let mut entry = Map::new();
    entry.insert("files".into(), Value::Array(created.iter().map(|p| Value::String(p.clone())).collect()));
    entry.insert("shared_files".into(), Value::Array(shared_files.iter().map(|p| Value::String(p.clone())).collect()));
    entry.insert("target_id".into(), Value::String(target.id.clone()));
    entry.insert("source_id".into(), Value::String(source.id.clone()));
    entry.insert("raw_hero".into(), Value::String(raw_hero.clone()));
    entry.insert("slot".into(), Value::String(target.slot.clone()));
    entry.insert("target_model".into(), Value::String(target.model.clone()));
    entry.insert("source_model".into(), Value::String(source.model.clone()));
    entry.insert("base_model_dst".into(), Value::String(base_model_dst.clone()));
    entry.insert("base_model_src".into(), Value::String(base_model_src.clone()));
    entry.insert("hidden_slot_dsts".into(), Value::Array(hidden_slot_dsts.iter().map(|p| Value::String(p.clone())).collect()));
    entry.insert("pcf_dst".into(), Value::String(pcf_dst.clone()));
    entry.insert("pcf_src".into(), Value::String(pcf_src.clone()));
    entry.insert("pcf_replacements".into(), serde_json::to_value(&pcf_replacements).unwrap_or_else(|_| Value::Object(Map::new())));
    entry.insert("sound_file".into(), Value::String(sound_file.clone()));
    entry.insert("sound_mods".into(), serde_json::to_value(&sound_mods).unwrap_or_else(|_| Value::Object(Map::new())));
    entry.insert("icon_files".into(), serde_json::to_value(&icon_files).unwrap_or_else(|_| Value::Object(Map::new())));
    registry.insert(mod_title.clone(), Value::Object(entry));
    registry::save_registry(&s.dota_dir, &registry);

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
        let mut registry = registry::load_registry(&s.dota_dir);
        let keys: Vec<String> = registry.keys().cloned().collect();
        let Some(mod_title) = keys.get(index).cloned() else {
            return Err("мод с таким индексом не найден".into());
        };
        let entry_val = registry.get(&mod_title).cloned().unwrap_or(Value::Null);
        let mut deleted_full = registry::delete_mod_files(&s.dota_dir, &registry, &mod_title)?;
        registry.remove(&mod_title);
        let deleted_shared = rebuild_shared_scripts(s, &registry, &[entry_val])?;
        deleted_full.extend(deleted_shared);
        registry::cleanup_empty_dirs(&s.dota_dir, &deleted_full);
        registry::save_registry(&s.dota_dir, &registry);
        Ok(json!({"deleted": deleted_full.len()}))
    })
}

pub fn reset_all() -> Result<Value, String> {
    with_state(|s| {
        let deleted = registry::reset_all(&s.dota_dir)?;
        Ok(json!({"deleted": deleted}))
    })
}