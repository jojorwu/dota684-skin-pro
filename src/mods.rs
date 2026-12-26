//! Управление модами: список, удаление одного, полный сброс.

use serde_json::{json, Value};

use crate::api::with_state;
use crate::apply::rebuild_shared_scripts;
use crate::registry;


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