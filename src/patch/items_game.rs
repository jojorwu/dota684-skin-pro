//! Перенос блока visuals и particle_file скина/Арканы в секцию заменяемого предмета
//! в scripts/items/items_game.txt. Порт patch_items_game_text из прототипа.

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
                    depth += lines[end_j].matches('{').count() as i32 - lines[end_j].matches('}').count() as i32;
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

pub fn patch_items_game_text(raw_text: &str, target_id: &str, source_id: &str) -> String {
    let lines: Vec<String> = raw_text.split_inclusive('\n').map(|s| s.to_string()).collect();

    let Some(src_span) = find_item_span(&lines, source_id) else {
        return raw_text.to_string();
    };
    let Some(dst_span) = find_item_span(&lines, target_id) else {
        return raw_text.to_string();
    };

    let (_, src_brace, src_end) = src_span;
    let src_lines = &lines[src_brace + 1..src_end.saturating_sub(1)];

    // Извлекаем "visuals" и "particle_file" из исходного скина.
    let mut extracted_visuals: Vec<String> = Vec::new();
    let mut extracted_pcf_line: Option<String> = None;
    let mut k = 0usize;
    while k < src_lines.len() {
        let st = src_lines[k].trim();
        if st.starts_with("\"particle_file\"") {
            extracted_pcf_line = Some(src_lines[k].clone());
        } else if st == "\"visuals\"" {
            let mut m = k + 1;
            while m < src_lines.len() && src_lines[m].trim().is_empty() {
                m += 1;
            }
            if m < src_lines.len() && src_lines[m].trim().starts_with('{') {
                let mut d = 0i32;
                let mut end_m = m;
                while end_m < src_lines.len() {
                    d += src_lines[end_m].matches('{').count() as i32 - src_lines[end_m].matches('}').count() as i32;
                    end_m += 1;
                    if d <= 0 {
                        break;
                    }
                }
                extracted_visuals = src_lines[k..end_m].to_vec();
                k = end_m;
                continue;
            }
        }
        k += 1;
    }

    // Чистим целевой блок: убираем старые particle_file и visuals.
    let (_dst_start, dst_brace, dst_end) = dst_span;
    let dst_inner = &lines[dst_brace + 1..dst_end.saturating_sub(1)];
    let mut cleaned_inner: Vec<String> = Vec::new();
    let mut k = 0usize;
    while k < dst_inner.len() {
        let st = dst_inner[k].trim();
        if st.starts_with("\"particle_file\"") {
            k += 1;
            continue;
        }
        if st == "\"visuals\"" {
            let mut m = k + 1;
            while m < dst_inner.len() && dst_inner[m].trim().is_empty() {
                m += 1;
            }
            if m < dst_inner.len() && dst_inner[m].trim().starts_with('{') {
                let mut d = 0i32;
                let mut end_m = m;
                while end_m < dst_inner.len() {
                    d += dst_inner[end_m].matches('{').count() as i32 - dst_inner[end_m].matches('}').count() as i32;
                    end_m += 1;
                    if d <= 0 {
                        break;
                    }
                }
                k = end_m;
                continue;
            }
        }
        cleaned_inner.push(dst_inner[k].clone());
        k += 1;
    }

    if let Some(pcf_line) = extracted_pcf_line {
        cleaned_inner.push(pcf_line);
    }
    if !extracted_visuals.is_empty() {
        cleaned_inner.extend(extracted_visuals);
    }

    let mut new_lines: Vec<String> = Vec::new();
    new_lines.extend_from_slice(&lines[..dst_brace + 1]);
    new_lines.extend(cleaned_inner);
    new_lines.extend_from_slice(&lines[dst_end.saturating_sub(1)..]);
    new_lines.concat()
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
}
