//! Реестр установленных модов (installed_mods.json): sync, удаление, сброс,
//! очистка пустых папок. Порт соответствующих методов прототипа.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

pub const TRACKER_FILE: &str = "installed_mods.json";

const SCAN_ROOTS: &[&str] = &[
    "models/heroes",
    "models/items",
    "particles",
    "scripts/items",
    "scripts/game_sounds_heroes",
    "resource/flash3/images/spellicons",
    "resource/flash3/images/miniheroes",
    "resource/flash3/images/heroes",
    "materials/vgui/hud/spellicons",
    "materials/vgui/hud/minimap",
];

fn tracker_path(dota_dir: &Path) -> PathBuf {
    dota_dir.join(TRACKER_FILE)
}

pub fn load_registry(dota_dir: &Path) -> Map<String, Value> {
    let p = tracker_path(dota_dir);
    if !p.exists() {
        return Map::new();
    }
    fs::read_to_string(&p)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn save_registry(dota_dir: &Path, registry: &Map<String, Value>) {
    let p = tracker_path(dota_dir);
    if registry.is_empty() {
        let _ = fs::remove_file(p);
        return;
    }
    if let Ok(text) = serde_json::to_string_pretty(&Value::Object(registry.clone())) {
        let _ = fs::write(p, text);
    }
}

fn walk_files(dir: &Path, out: &mut Vec<String>, dota_dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_files(&path, out, dota_dir);
            } else if let Ok(rel) = path.strip_prefix(dota_dir) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

pub fn scan_existing_override_files(dota_dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for sub in SCAN_ROOTS {
        let full = dota_dir.join(sub);
        if full.exists() {
            walk_files(&full, &mut found, dota_dir);
        }
    }
    found
}

/// Добавляет файлы на диске, которых нет в реестре, в legacy-запись.
pub fn sync_preexisting_mods(dota_dir: &Path) {
    let mut registry = load_registry(dota_dir);
    let mut already: BTreeSet<String> = BTreeSet::new();
    for v in registry.values() {
        if let Some(arr) = v.as_array() {
            for item in arr {
                if let Some(s) = item.as_str() {
                    already.insert(s.replace('\\', "/").to_lowercase());
                }
            }
        }
    }
    let untracked: Vec<String> = scan_existing_override_files(dota_dir)
        .into_iter()
        .filter(|f| !already.contains(&f.to_lowercase()))
        .collect();
    if !untracked.is_empty() {
        let key = "Ранее установленные моды (найдены в папке dota)".to_string();
        let mut existing: Vec<Value> = Vec::new();
        if let Some(Value::Array(arr)) = registry.get(&key) {
            existing = arr.clone();
        }
        let mut set: BTreeSet<String> = BTreeSet::new();
        for v in &existing {
            if let Some(s) = v.as_str() {
                set.insert(s.to_string());
            }
        }
        for f in untracked {
            set.insert(f);
        }
        registry.insert(key, Value::Array(set.into_iter().map(Value::String).collect()));
        save_registry(dota_dir, &registry);
    }
}

pub fn write_tracked_file(dota_dir: &Path, rel_path: &str, data: &[u8], created: &mut Vec<String>) -> std::io::Result<()> {
    let full = dota_dir.join(rel_path.replace('\\', "/"));
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&full, data)?;
    if !created.iter().any(|p| p == rel_path) {
        created.push(rel_path.to_string());
    }
    Ok(())
}

pub fn cleanup_empty_dirs(dota_dir: &Path, deleted_full_paths: &[PathBuf]) {
    let mut dirs: BTreeSet<PathBuf> = BTreeSet::new();
    for full in deleted_full_paths {
        let mut parent = full.parent().map(|p| p.to_path_buf());
        while let Some(p) = parent {
            if p == dota_dir {
                break;
            }
            dirs.insert(p.clone());
            parent = p.parent().map(|x| x.to_path_buf());
        }
    }
    let mut list: Vec<PathBuf> = dirs.into_iter().collect();
    list.sort_by_key(|b| std::cmp::Reverse(b.components().count()));
    for folder in list {
        if folder.is_dir() {
            if fs::read_dir(&folder).map(|mut d| d.next().is_none()).unwrap_or(false) {
                let _ = fs::remove_dir(&folder);
            }
        }
    }
}

/// Удаляет файлы одного мода из реестра по индексу (как в прототипе: по порядку ключей).
pub fn remove_mod(dota_dir: &Path, index: usize) -> Result<usize, String> {
    let mut registry = load_registry(dota_dir);
    let keys: Vec<String> = registry.keys().cloned().collect();
    let Some(mod_title) = keys.get(index) else {
        return Err("мод с таким индексом не найден".into());
    };
    let files = registry.get(mod_title).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut deleted = Vec::new();
    let mut deleted_full = Vec::new();
    for item in &files {
        if let Some(rel) = item.as_str() {
            let full = dota_dir.join(rel);
            if full.exists() {
                if fs::remove_file(&full).is_ok() {
                    deleted.push(rel.to_string());
                    deleted_full.push(full);
                }
            }
        }
    }
    cleanup_empty_dirs(dota_dir, &deleted_full);
    registry.remove(mod_title);
    save_registry(dota_dir, &registry);
    Ok(deleted.len())
}

/// Полный сброс: удаляет все файлы из реестра и очищает реестр.
pub fn reset_all(dota_dir: &Path) -> Result<usize, String> {
    sync_preexisting_mods(dota_dir);
    let registry = load_registry(dota_dir);
    let mut all: BTreeSet<String> = BTreeSet::new();
    for v in registry.values() {
        if let Some(arr) = v.as_array() {
            for item in arr {
                if let Some(s) = item.as_str() {
                    all.insert(s.to_string());
                }
            }
        }
    }
    if all.is_empty() {
        return Ok(0);
    }
    let mut deleted_full = Vec::new();
    let mut count = 0;
    for rel in &all {
        let full = dota_dir.join(rel);
        if full.exists() {
            if fs::remove_file(&full).is_ok() {
                count += 1;
                deleted_full.push(full);
            }
        }
    }
    cleanup_empty_dirs(dota_dir, &deleted_full);
    save_registry(dota_dir, &Map::new());
    Ok(count)
}

/// Список модов для UI: [(заголовок, число файлов)] в порядке реестра.
pub fn list_mods(dota_dir: &Path) -> Vec<(String, usize)> {
    let registry = load_registry(dota_dir);
    registry
        .iter()
        .map(|(k, v)| (k.clone(), v.as_array().map(|a| a.len()).unwrap_or(0)))
        .collect()
}
