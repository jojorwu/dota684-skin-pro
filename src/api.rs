//! Публичный API ядра: состояние (VPK + база) и операции apply/remove/reset.
//! Логика apply_skin — порт прототипа.

use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::database::{self, Database, ItemEntry};
use crate::registry;
use crate::vpk::Vpk;

pub struct State {
    pub dota_dir: PathBuf,
    pub vpk: Vpk,
    pub db: Database,
}

pub static STATE: Mutex<Option<State>> = Mutex::new(None);

pub fn with_state<T>(f: impl FnOnce(&mut State) -> Result<T, String>) -> Result<T, String> {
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

pub use crate::apply::apply_skin;
pub use crate::mods::{list_mods, remove_mod, reset_all};
