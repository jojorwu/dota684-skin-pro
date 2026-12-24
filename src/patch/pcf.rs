//! Точное переименование систем частиц в строковой таблице PCF 2 (без коллизий имён).
//! Порт patch_pcf_binary из прототипа.

use std::collections::BTreeMap;

pub fn patch_pcf_binary(raw_bytes: &[u8], replacements: &BTreeMap<String, String>) -> Vec<u8> {
    if replacements.is_empty() {
        return raw_bytes.to_vec();
    }
    // Заголовок до первого '\n' плюс 2 байта (как в прототипе).
    let Some(nl) = raw_bytes.iter().position(|&b| b == b'\n') else {
        return raw_bytes.to_vec();
    };
    let header_end = nl + 2;
    let header = &raw_bytes[..header_end];
    let body = &raw_bytes[header_end..];

    if body.len() < 4 {
        return raw_bytes.to_vec();
    }
    let num_strings = u32::from_le_bytes(body[0..4].try_into().unwrap()) as usize;

    let mut pos = 4usize;
    let mut strings: Vec<Vec<u8>> = Vec::new();
    for _ in 0..num_strings {
        let Some(end_rel) = body[pos..].iter().position(|&b| b == 0) else {
            return raw_bytes.to_vec();
        };
        let end = pos + end_rel;
        strings.push(body[pos..end].to_vec());
        pos = end + 1;
    }

    let rest_of_file = &body[pos..];
    let mut new_table: Vec<u8> = Vec::new();
    new_table.extend_from_slice(&(strings.len() as u32).to_le_bytes());
    for (i, s) in strings.iter().enumerate() {
        let txt = String::from_utf8_lossy(s);
        if let Some(new_name) = replacements.get(&txt.into_owned()) {
            new_table.extend_from_slice(new_name.as_bytes());
        } else {
            new_table.extend_from_slice(s);
        }
        if i + 1 < strings.len() {
            new_table.push(0);
        }
    }
    if !strings.is_empty() {
        new_table.push(0);
    }

    let mut out = Vec::with_capacity(header.len() + new_table.len() + rest_of_file.len());
    out.extend_from_slice(header);
    out.extend_from_slice(&new_table);
    out.extend_from_slice(rest_of_file);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_string_in_table() {
        // header "PCFV\x02\n\x00" + count=2 + "abc\0xyz\0"
        let mut raw: Vec<u8> = b"PCFV\x02\n\x00".to_vec();
        raw.extend_from_slice(&2u32.to_le_bytes());
        raw.extend_from_slice(b"abc\0xyz\0");
        let mut rep = BTreeMap::new();
        rep.insert("abc".to_string(), "AAA".to_string());
        let out = patch_pcf_binary(&raw, &rep);
        assert!(out.windows(3).any(|w| w == b"AAA"));
        assert!(out.windows(3).any(|w| w == b"xyz"));
    }
}
