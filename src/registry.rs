//! Реестр установленных модов (installed_mods.json): sync, удаление, сброс,
//! очистка пустых папок. Порт соответствующих методов прототипа.

use std::collections::{BTreeMap, BTreeSet};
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

fn norm_rel(s: &str) -> String {
    s.replace('\\', "/").to_lowercase()
}

/// Файлы записи: новый формат (dict с "files") или старый (просто массив путей).
pub fn entry_files(v: &Value) -> Vec<String> {
    match v {
        Value::Array(arr) => arr.iter().filter_map(|x| x.as_str()).map(|s| s.to_string()).collect(),
        Value::Object(_) => v
            .get("files")
            .and_then(|f| f.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| s.to_string()).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

pub fn entry_shared(v: &Value) -> Vec<String> {
    v.get("shared_files")
        .and_then(|f| f.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

pub fn entry_str(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").trim().to_string()
}

pub fn entry_str_map(v: &Value, key: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(Value::Object(obj)) = v.get(key) {
        for (k, val) in obj {
            if let Some(s) = val.as_str() {
                out.insert(k.clone(), s.to_string());
            }
        }
    }
    out
}

pub fn entry_str_list(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str()).map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

/// Используется ли файл другим модом (помимо exclude_key).
pub fn is_rel_used_by_other_mods(registry: &Map<String, Value>, rel_path: &str, exclude_key: Option<&str>) -> bool {
    let target = norm_rel(rel_path);
    registry.iter().any(|(k, v)| {
        if exclude_key.is_some_and(|e| k.as_str() == e) {
            return false;
        }
        entry_files(v).iter().any(|f| norm_rel(f) == target)
    })
}

/// Записи реестра для items_game/звуков: обычные первыми, моды с base_model_dst (Арканы) последними.
/// Сортировка устойчивая, порядок внутри групп сохраняется.
pub fn registry_patch_order(registry: &Map<String, Value>) -> Vec<(String, Value)> {
    let mut items: Vec<(String, Value)> = registry.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    items.sort_by_key(|(_, v)| if entry_str(v, "base_model_dst").is_empty() { 0u8 } else { 1u8 });
    items
}

/// Запись "старых" модов, найденных в папке dota: dict-формат как у новых модов.
pub fn legacy_entry(files: Vec<String>) -> Value {
    serde_json::json!({ "files": files, "shared_files": [] })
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
        for f in entry_files(v) {
            already.insert(norm_rel(&f));
        }
    }
    let untracked: Vec<String> = scan_existing_override_files(dota_dir)
        .into_iter()
        .filter(|f| !already.contains(&norm_rel(f)))
        .collect();
    if !untracked.is_empty() {
        let key = "Ранее установленные моды (найдены в папке dota)".to_string();
        let mut existing: Vec<String> = Vec::new();
        if let Some(v) = registry.get(&key) {
            existing = entry_files(v);
        }
        let mut set: BTreeSet<String> = BTreeSet::new();
        for f in existing.into_iter().chain(untracked) {
            set.insert(f);
        }
        registry.insert(key, legacy_entry(set.into_iter().collect()));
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

/// Запись пересобранного shared-файла (в created не пишется: файл производный от метаданных).
pub fn write_plain_file(dota_dir: &Path, rel_path: &str, data: &[u8]) -> std::io::Result<()> {
    let full = dota_dir.join(rel_path.replace('\\', "/"));
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&full, data)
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
        if folder.is_dir() && fs::read_dir(&folder).map(|mut d| d.next().is_none()).unwrap_or(false) {
            let _ = fs::remove_dir(&folder);
        }
    }
}

fn delete_file(path: &Path) -> Result<bool, String> {
    if !path.exists() {
        return Ok(false);
    }
    if let Ok(meta) = fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = fs::set_permissions(path, perms);
        }
    }
    fs::remove_file(path)
        .map(|_| true)
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// Удаляет файлы одного мода по правилам прототипа remove_selected_skin:
/// пропускает shared-файлы мода, items_game, звуки, .pcf, файлы других модов
/// и bases чужих target_model/base_model_dst/hidden_slot_dsts.
/// Возвращает полные пути удалённых файлов.
pub fn delete_mod_files(dota_dir: &Path, registry: &Map<String, Value>, mod_title: &str) -> Result<Vec<PathBuf>, String> {
    let Some(mod_entry) = registry.get(mod_title) else {
        return Ok(Vec::new());
    };
    let shared_set: BTreeSet<String> = entry_shared(mod_entry).into_iter().map(|p| norm_rel(&p)).collect();
    let always_shared: BTreeSet<String> = ["scripts/items/items_game.txt"].iter().map(|p| norm_rel(p)).collect();
    let sounds_prefix = norm_rel("scripts/game_sounds_heroes");

    // Базы моделей, принадлежащие другим модам (тело Арканы, target_model, hidden slots).
    let mut protected_bases: BTreeSet<String> = BTreeSet::new();
    for (k, v) in registry.iter() {
        if k == mod_title {
            continue;
        }
        let mut paths: Vec<String> = Vec::new();
        for field in ["base_model_dst", "target_model"] {
            let s = entry_str(v, field);
            if !s.is_empty() {
                paths.push(s);
            }
        }
        paths.extend(entry_str_list(v, "hidden_slot_dsts"));
        for p in paths {
            if p.is_empty() {
                continue;
            }
            let base = p.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| p.clone());
            protected_bases.insert(norm_rel(&base));
        }
    }

    let mut deleted_full: Vec<PathBuf> = Vec::new();
    for rel_path in entry_files(mod_entry) {
        let rel_case = norm_rel(&rel_path);
        if shared_set.contains(&rel_case)
            || always_shared.contains(&rel_case)
            || rel_case.starts_with(&sounds_prefix)
            || rel_case.ends_with(".pcf")
        {
            continue;
        }
        if is_rel_used_by_other_mods(registry, &rel_path, Some(mod_title)) {
            continue;
        }
        let rel_base = rel_path.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| rel_path.clone());
        if protected_bases.contains(&norm_rel(&rel_base)) {
            continue;
        }
        let full_path = dota_dir.join(&rel_path);
        if !full_path.exists() {
            continue;
        }
        match delete_file(&full_path) {
            Ok(true) => deleted_full.push(full_path),
            Ok(false) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(deleted_full)
}

/// Полный сброс: удаляет файлы установленных модов из реестра и очищает реестр.
/// ВНИМАНИЕ: не сканирует папку — посторонние файлы не трогаются.
pub fn reset_all(dota_dir: &Path) -> Result<usize, String> {
    let mut registry = load_registry(dota_dir);
    let mut all: BTreeSet<String> = BTreeSet::new();
    for v in registry.values() {
        for f in entry_files(v) {
            all.insert(f);
        }
    }
    let mut deleted_full = Vec::new();
    let mut count = 0;
    let mut failed: BTreeSet<String> = BTreeSet::new();
    let mut errors: Vec<String> = Vec::new();
    for rel in &all {
        match delete_file(&dota_dir.join(rel)) {
            Ok(true) => {
                count += 1;
                deleted_full.push(dota_dir.join(rel));
            }
            Ok(false) => {}
            Err(e) => {
                failed.insert(rel.to_lowercase());
                errors.push(e);
            }
        }
    }
    cleanup_empty_dirs(dota_dir, &deleted_full);
    if failed.is_empty() {
        registry = Map::new();
    } else {
        for v in registry.values_mut() {
            *v = legacy_entry(
                entry_files(v)
                    .into_iter()
                    .filter(|s| failed.contains(&s.to_lowercase()))
                    .collect(),
            );
        }
        registry.retain(|_, v| !entry_files(v).is_empty());
    }
    save_registry(dota_dir, &registry);
    if !errors.is_empty() {
        return Err(format!(
            "не удалось удалить {} файл(ов): {}",
            errors.len(),
            errors.join("; ")
        ));
    }
    Ok(count)
}

/// Список модов для UI: [(заголовок, число файлов)] в порядке реестра.
pub fn list_mods(dota_dir: &Path) -> Vec<(String, usize)> {
    let registry = load_registry(dota_dir);
    registry
        .iter()
        .map(|(k, v)| (k.clone(), entry_files(v).len()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "dota_registry_{name}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn entry_files_supports_legacy_and_dict() {
        let legacy = legacy_entry(vec!["a/x.bin".to_string()]);
        assert_eq!(entry_files(&legacy), vec!["a/x.bin"]);
        assert!(entry_shared(&legacy).is_empty());
        let dict = serde_json::json!({"files": ["b/y.bin"], "shared_files": ["s.bin"]});
        assert_eq!(entry_files(&dict), vec!["b/y.bin"]);
        assert_eq!(entry_shared(&dict), vec!["s.bin"]);
    }

    #[test]
    fn delete_mod_keeps_files_shared_with_other_mods() {
        let dir = temp_dir("shared");
        fs::create_dir_all(dir.join("a")).unwrap();
        fs::create_dir_all(dir.join("b")).unwrap();
        fs::write(dir.join("a/x.bin"), b"a").unwrap();
        fs::write(dir.join("b/y.bin"), b"b").unwrap();
        fs::write(dir.join("shared.bin"), b"s").unwrap();
        fs::write(
            tracker_path(&dir),
            serde_json::to_string(&serde_json::json!({
                "mod a": {"files": ["a/x.bin", "shared.bin"], "shared_files": ["shared.bin"]},
                "mod b": {"files": ["b/y.bin", "shared.bin"], "shared_files": ["shared.bin"]}
            }))
            .unwrap(),
        )
        .unwrap();

        let deleted = delete_mod_files(&dir, &load_registry(&dir), "mod a").unwrap();
        assert_eq!(deleted, vec![dir.join("a/x.bin")]);
        assert!(!dir.join("a/x.bin").exists());
        assert!(dir.join("b/y.bin").exists());
        assert!(dir.join("shared.bin").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_removes_files_from_dict_and_legacy_entries() {
        let dir = temp_dir("reset");
        fs::create_dir_all(dir.join("m")).unwrap();
        fs::write(dir.join("m/x.bin"), b"x").unwrap();
        fs::write(dir.join("m/legacy.bin"), b"l").unwrap();
        fs::write(
            tracker_path(&dir),
            serde_json::to_string(&serde_json::json!({
                "mod dict": {"files": ["m/x.bin"], "shared_files": []},
                "mod legacy": ["m/legacy.bin"]
            }))
            .unwrap(),
        )
        .unwrap();

        assert_eq!(reset_all(&dir).unwrap(), 2);
        assert!(!dir.join("m/x.bin").exists());
        assert!(!dir.join("m/legacy.bin").exists());
        assert!(list_mods(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_removes_readonly_files() {
        let dir = temp_dir("readonly");
        fs::write(dir.join("ro.bin"), b"x").unwrap();
        let mut perms = fs::metadata(dir.join("ro.bin")).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(dir.join("ro.bin"), perms).unwrap();
        fs::write(tracker_path(&dir), r#"{"mod":["ro.bin"]}"#).unwrap();

        assert_eq!(reset_all(&dir).unwrap(), 1);
        assert!(!dir.join("ro.bin").exists());
        assert!(list_mods(&dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
