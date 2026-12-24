//! Копирование блоков звуков Арканы/Immortal в блоки дефолтных звуков героя.
//! Порт patch_soundscript_text из прототипа.

use std::collections::BTreeMap;

/// Собирает карту имя -> строки блока (от строки с `{` до закрывающей `}`).
fn collect_blocks(lines: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut blocks = BTreeMap::new();
    let n = lines.len();
    let mut i = 0usize;
    while i < n {
        let stripped = lines[i].trim();
        if stripped.starts_with('"') && stripped.ends_with('"') && stripped.matches('"').count() == 2 {
            let block_name = stripped[1..stripped.len() - 1].to_string();
            let mut j = i + 1;
            while j < n && lines[j].trim().is_empty() {
                j += 1;
            }
            if j < n && lines[j].trim().starts_with('{') {
                let mut depth = 0i32;
                let mut block_lines: Vec<String> = Vec::new();
                while j < n {
                    let l = &lines[j];
                    block_lines.push(l.clone());
                    depth += l.matches('{').count() as i32 - l.matches('}').count() as i32;
                    j += 1;
                    if depth <= 0 {
                        break;
                    }
                }
                blocks.insert(block_name, block_lines);
                i = j;
                continue;
            }
        }
        i += 1;
    }
    blocks
}

pub fn patch_soundscript_text(raw_text: &str, sound_mods: &BTreeMap<String, String>) -> String {
    if sound_mods.is_empty() {
        return raw_text.to_string();
    }
    let lines: Vec<String> = raw_text.split_inclusive('\n').map(|s| s.to_string()).collect();
    let blocks = collect_blocks(&lines);
    if blocks.is_empty() {
        return raw_text.to_string();
    }

    let mut out_lines: Vec<String> = lines.clone();
    for (orig_snd, new_snd) in sound_mods {
        if let Some(new_block) = blocks.get(new_snd.as_str()) {
            let mut target_block: Vec<String> = Vec::new();
            target_block.push(format!("\"{}\"\n", orig_snd));
            target_block.extend_from_slice(new_block);

            let mut replaced = false;
            let mut idx = 0usize;
            while idx < out_lines.len() {
                let s = out_lines[idx].trim();
                if s == format!("\"{}\"", orig_snd) {
                    let mut end_idx = idx + 1;
                    while end_idx < out_lines.len() && out_lines[end_idx].trim().is_empty() {
                        end_idx += 1;
                    }
                    if end_idx < out_lines.len() && out_lines[end_idx].trim().starts_with('{') {
                        let mut d = 0i32;
                        while end_idx < out_lines.len() {
                            d += out_lines[end_idx].matches('{').count() as i32
                                - out_lines[end_idx].matches('}').count() as i32;
                            end_idx += 1;
                            if d <= 0 {
                                break;
                            }
                        }
                        out_lines.splice(idx..end_idx, target_block.iter().cloned());
                        replaced = true;
                        break;
                    }
                }
                idx += 1;
            }
            if !replaced {
                out_lines.push("\n".to_string());
                out_lines.extend(target_block);
            }
        }
    }
    out_lines.concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_block_over_target() {
        let raw = "\"A\"\n{\n\t\"k\" \"1\"\n}\n\"B\"\n{\n\t\"k\" \"2\"\n}\n";
        let mut mods = BTreeMap::new();
        mods.insert("A".to_string(), "B".to_string());
        let out = patch_soundscript_text(raw, &mods);
        // Блок A заменён содержимым B; исходный блок B остаётся.
        assert!(out.contains("\"k\" \"2\""));
        assert!(!out.contains("\"k\" \"1\""));
        assert_eq!(out.matches("\"k\"").count(), 2);
    }
}
