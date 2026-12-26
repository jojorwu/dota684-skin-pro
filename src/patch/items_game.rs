//! Перенос блока visuals/particle_file и инвентарных метаданных скина/Арканы в секцию
//! заменяемого предмета в scripts/items/items_game.txt. Порт patch_items_game_text из прототипа.
use std::collections::BTreeSet;

const COPY_KEYS: &[&str] = &[
    "name",
    "image_inventory",
    "item_description",
    "item_name",
    "item_rarity",
    "item_type_name",
    "particle_file",
    "portraits",
    "visuals",
];

fn find_item_span(lines: &[String], item_id: &str) -> Option<(usize, usize, usize)> {
    let target_header = format!("\"{}\"", item_id);
    let n = lines.len();
    let mut idx = 0usize;
    while idx < n {
        if lines[idx].trim() == target_header {
            let mut j = idx + 1;
            while j < n && lines[j].trim().is_empty() {
                j += 1;
            }
            if j < n && lines[j].trim().starts_with('{') {
                let mut depth = 0i32;
                let mut end_j = j;
                while end_j < n {
                    depth += super::brace_delta(&lines[end_j]);
                    end_j += 1;
                    if depth <= 0 {
                        break;
                    }
                }
                return Some((idx, j, end_j));
            }
        }
        idx += 1;
    }
    None
}

fn top_key(line: &str) -> Option<&str> {
    let s = line.trim_start();
    if !s.starts_with('"') {
        return None;
    }
    let rest = &s[1..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

/// Конец записи верхнего уровня: строка-значение либо блок `key` + `{ ... }`.
fn entry_end(inner: &[String], k: usize) -> usize {
    if super::brace_delta(&inner[k]) > 0 {
        let mut depth = 0i32;
        let mut j = k;
        while j < inner.len() {
            depth += super::brace_delta(&inner[j]);
            j += 1;
            if depth <= 0 {
                break;
            }
        }
        return j;
    }
    let mut m = k + 1;
    while m < inner.len() && inner[m].trim().is_empty() {
        m += 1;
    }
    if m < inner.len() && inner[m].trim().starts_with('{') {
        let mut depth = 0i32;
        let mut j = m;
        while j < inner.len() {
            depth += super::brace_delta(&inner[j]);
            j += 1;
            if depth <= 0 {
                break;
            }
        }
        return j;
    }
    k + 1
}

fn extract_fields(inner: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut k = 0usize;
    while k < inner.len() {
        if depth == 0 {
            if let Some(key) = top_key(&inner[k]) {
                if COPY_KEYS.contains(&key) {
                    let end = entry_end(inner, k);
                    out.extend_from_slice(&inner[k..end]);
                    k = end;
                    continue;
                }
            }
        }
        depth += super::brace_delta(&inner[k]);
        k += 1;
    }
    out
}

fn strip_fields(inner: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut k = 0usize;
    while k < inner.len() {
        if depth == 0 {
            if let Some(key) = top_key(&inner[k]) {
                if COPY_KEYS.contains(&key) {
                    k = entry_end(inner, k);
                    continue;
                }
            }
        }
        depth += super::brace_delta(&inner[k]);
        out.push(inner[k].clone());
        k += 1;
    }
    out
}

fn quoted_tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut esc = false;
    for c in line.chars() {
        if in_str {
            if esc {
                cur.push(c);
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                out.push(std::mem::take(&mut cur));
                in_str = false;
            } else {
                cur.push(c);
            }
            continue;
        }
        if c == '"' {
            in_str = true;
        }
    }
    out
}

const UNSAFE_VISUAL_TYPES: &[&str] = &["pet", "companion", "additional_wearable", "extra_wearable", "entity_clientside"];

/// Как в прототипе _filter_safe_visuals_dict: выбрасывает pet/companion/dop. слоты
/// и hide_slot для занятых (protected) слотов.
fn vis_entry_blocked(span: &[String], protected: &BTreeSet<String>) -> bool {
    let mut vis_type = String::new();
    let mut asset = String::new();
    for line in span {
        let toks = quoted_tokens(line);
        for (i, t) in toks.iter().enumerate() {
            if t == "type" && i + 1 < toks.len() {
                vis_type = toks[i + 1].to_lowercase();
            }
            if t == "asset" && i + 1 < toks.len() {
                asset = toks[i + 1].to_lowercase();
            }
        }
    }
    if UNSAFE_VISUAL_TYPES.contains(&vis_type.as_str()) {
        return true;
    }
    vis_type == "hide_slot" && !asset.is_empty() && protected.contains(&asset)
}

/// Фильтрует под-блоки внутри уже извлечённого поля "visuals".
fn filter_visuals_block(lines: &[String], protected: &BTreeSet<String>) -> Vec<String> {
    if protected.is_empty() {
        return lines.to_vec();
    }
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() && lines[i].trim() != "{" {
        out.push(lines[i].clone());
        i += 1;
    }
    if i >= lines.len() {
        return lines.to_vec();
    }
    out.push(lines[i].clone());
    i += 1;
    let mut depth = 1i32;
    while i < lines.len() {
        let t = lines[i].trim();
        if t == "}" {
            depth -= 1;
            out.push(lines[i].clone());
            i += 1;
            if depth <= 0 {
                break;
            }
            continue;
        }
        if depth == 1 && t.starts_with('"') {
            let end = entry_end(lines, i);
            let span = &lines[i..end.min(lines.len())];
            if !vis_entry_blocked(span, protected) {
                out.extend_from_slice(span);
            }
            i = end.min(lines.len());
            continue;
        }
        depth += super::brace_delta(&lines[i]);
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

/// Применяет один патч (strip полей цели + перенос полей источника) к списку строк.
fn apply_one_patch(lines: &[String], target_id: &str, source_id: &str, protected: &BTreeSet<String>) -> Option<Vec<String>> {
    let src_span = find_item_span(lines, source_id)?;
    let dst_span = find_item_span(lines, target_id)?;

    let src_inner = &lines[src_span.1 + 1..src_span.2.saturating_sub(1)];
    let mut extracted = extract_fields(src_inner);

    // Фильтр unsafe/hide_slot внутри скопированного visuals.
    if let Some(pos) = extracted.iter().position(|l| l.trim() == "\"visuals\"") {
        let end = entry_end(&extracted, pos).min(extracted.len());
        let filtered = filter_visuals_block(&extracted[pos..end], protected);
        extracted.drain(pos..end);
        extracted.extend(filtered);
    }

    let (_dst_start, dst_brace, dst_end) = dst_span;
    let dst_inner = &lines[dst_brace + 1..dst_end.saturating_sub(1)];
    let mut cleaned_inner = strip_fields(dst_inner);
    cleaned_inner.extend(extracted);

    let mut new_lines: Vec<String> = Vec::new();
    new_lines.extend_from_slice(&lines[..dst_brace + 1]);
    new_lines.extend(cleaned_inner);
    new_lines.extend_from_slice(&lines[dst_end.saturating_sub(1)..]);
    Some(new_lines)
}

#[allow(dead_code)]
pub fn patch_items_game_text(raw_text: &str, target_id: &str, source_id: &str) -> String {
    let lines: Vec<String> = raw_text.split_inclusive('\n').map(|s| s.to_string()).collect();
    match apply_one_patch(&lines, target_id, source_id, &BTreeSet::new()) {
        Some(new_lines) => new_lines.concat(),
        None => raw_text.to_string(),
    }
}

/// Патчит items_game по нескольким модам подряд (как patch_items_game_text_many прототипа).
/// Каждый патч: (target_id, source_id, protected_slots) — слоты, занятые другими модами,
/// которые нельзя прятать hide_slot'ом.
pub fn patch_items_game_text_many(raw_text: &str, patches: &[(String, String, Vec<String>)]) -> String {
    let mut lines: Vec<String> = raw_text.split_inclusive('\n').map(|s| s.to_string()).collect();
    for (target_id, source_id, protected) in patches {
        let prot: BTreeSet<String> = protected.iter().map(|s| s.to_lowercase()).collect();
        if let Some(new_lines) = apply_one_patch(&lines, target_id, source_id, &prot) {
            lines = new_lines;
        }
    }
    lines.concat()
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn moves_visuals_to_target() {
        let raw = "\"item_a\"\n{\n\t\"name\" \"A\"\n\t\"particle_file\" \"particles/a.pcf\"\n\t\"visuals\"\n\t{\n\t\t\"x\"\n\t}\n}\n\"item_b\"\n{\n\t\"name\" \"B\"\n\t\"particle_file\" \"particles/b.pcf\"\n\t\"visuals\"\n\t{\n\t\t\"y\"\n\t}\n}\n";
        let out = patch_items_game_text(raw, "item_b", "item_a");
        assert!(out.contains("particles/a.pcf"));
        assert!(!out.contains("particles/b.pcf"));
    }

    #[test]
    fn copies_inventory_metadata_but_keeps_slot_and_prefab() {
        let raw = "\"item_a\"\n{\n\t\"name\"\t\t\"Demon Eater\"\n\t\"prefab\"\t\t\"wearable\"\n\t\"image_inventory\"\t\t\"econ/demon\"\n\t\"item_rarity\"\t\t\"arcana\"\n\t\"item_slot\"\t\t\"head\"\n\t\"portraits\"\n\t{\n\t\t\"game\"\n\t\t{\n\t\t\t\"PortraitFOV\"\t\t\"33\"\n\t\t}\n\t}\n\t\"visuals\"\n\t{\n\t\t\"asset_modifier0\"\n\t\t{\n\t\t\t\"type\"\t\t\"base_model\"\n\t\t\t\"modifier\"\t\t\"models/arcana.mdl\"\n\t\t}\n\t}\n}\n\"item_b\"\n{\n\t\"name\"\t\t\"Default Head\"\n\t\"prefab\"\t\t\"default_item\"\n\t\"image_inventory\"\t\t\"econ/default\"\n\t\"item_slot\"\t\t\"head\"\n}\n";
        let out = patch_items_game_text(raw, "item_b", "item_a");
        assert!(out.contains("\"name\"\t\t\"Demon Eater\""));
        assert!(out.contains("\"image_inventory\"\t\t\"econ/demon\""));
        assert!(out.contains("\"item_rarity\"\t\t\"arcana\""));
        assert!(out.contains("\"PortraitFOV\"\t\t\"33\""));
        assert!(out.contains("\"models/arcana.mdl\""));
        assert!(!out.contains("Default Head"));
        assert!(!out.contains("econ/default"));
        assert!(out.contains("\"prefab\"\t\t\"default_item\""));
        assert!(out.contains("\"item_slot\"\t\t\"head\""));
    }

    #[test]
    fn hides_protected_slots_and_unsafe_visual_types() {
        let raw = "\"item_a\"\n{\n\t\"name\" \"A\"\n\t\"visuals\"\n\t{\n\t\t\"hide_back\"\n\t\t{\n\t\t\t\"type\"\t\t\"hide_slot\"\n\t\t\t\"asset\"\t\t\"back\"\n\t\t}\n\t\t\"hide_weapon\"\n\t\t{\n\t\t\t\"type\"\t\t\"hide_slot\"\n\t\t\t\"asset\"\t\t\"weapon\"\n\t\t}\n\t\t\"pet\"\n\t\t{\n\t\t\t\"type\"\t\t\"pet\"\n\t\t}\n\t\t\"keep\"\n\t\t{\n\t\t\t\"type\"\t\t\"particle\"\n\t\t}\n\t}\n}\n\"item_b\"\n{\n\t\"name\" \"B\"\n}\n";
        // protected: occupied by other mods -> "back" hidden, "weapon" stays.
        let out = patch_items_game_text_many(raw, &[("item_b".to_string(), "item_a".to_string(), vec!["back".to_string()])]);
        let item_b = out.split("\"item_b\"").nth(1).unwrap();
        assert!(!item_b.contains("hide_back"), "protected hide_slot не отфильтрован");
        assert!(item_b.contains("hide_weapon"));
        assert!(!item_b.contains("\"pet\""), "unsafe тип pet не отфильтрован");
        assert!(item_b.contains("\"keep\""));
    }
}
