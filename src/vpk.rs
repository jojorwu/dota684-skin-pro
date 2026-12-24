//! Чтение pak01_dir.vpk. Поддерживаются два формата:
//! 1) VPK с сигнатурой 0x55AA1234 (Dota 6.84/DotaLegacy): cstring-индекс,
//!    данные лежат в pak01_XXX.vpk по абсолютным смещениям.
//! 2) Классический "PK20" VPK v1 (для тестов и обычных карт).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::vdf;

#[derive(Debug, Clone)]
struct Entry {
    archive_index: u16,
    archive_offset: u64,
    file_length: u64,
}

pub struct Vpk {
    dir_file: File,
    entries: HashMap<String, Entry>,
    header_len: u64,
    tree_len: u64,
    /// Полный путь к dir-файлу (для вычисления имён pak01_XXX.vpk).
    dir_path: String,
    /// Кэш открытых чанков.
    paks: HashMap<u16, File>,
    /// Формат 0x55AA1234 (реальный Dota 6.84) или legacy PK20.
    is_sig_format: bool,
    /// Legacy PK20: смещения относительно начала секции данных.
    pk20_data_start: u64,
    pk20_absolute: bool,
}

fn read_cstring(buf: &[u8], pos: &mut usize) -> Option<String> {
    let start = *pos;
    while *pos < buf.len() && buf[*pos] != 0 {
        *pos += 1;
    }
    if *pos >= buf.len() {
        return None;
    }
    let s = String::from_utf8_lossy(&buf[start..*pos]).into_owned();
    *pos += 1;
    Some(s)
}

impl Vpk {
    pub fn open(path: &str) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| format!("не удалось открыть VPK: {e}"))?;
        let mut header = [0u8; 12];
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        file.read_exact(&mut header).map_err(|e| e.to_string())?;
        let sig = u32::from_le_bytes(header[0..4].try_into().unwrap());
        let _version = u32::from_le_bytes(header[4..8].try_into().unwrap());
        let tree_len = u32::from_le_bytes(header[8..12].try_into().unwrap()) as u64;

        let mut vpk = Vpk {
            dir_file: file,
            entries: HashMap::new(),
            header_len: 12,
            tree_len,
            dir_path: path.to_string(),
            paks: HashMap::new(),
            is_sig_format: sig == 0x55aa1234,
            pk20_data_start: 0,
            pk20_absolute: true,
        };

        if sig == 0x55aa1234 {
            vpk.parse_sig_index()?;
        } else if &header[0..4] == b"PK20" {
            vpk.pk20_data_start = 16 + tree_len;
            vpk.parse_pk20_index()?;
            vpk.detect_mode()?;
        } else {
            return Err("файл не похож на VPK (нет магии 0x55AA1234 или PK20)".into());
        }
        Ok(vpk)
    }

    /// Индекс формата 0x55AA1234: ext -> path -> name -> 18 байт метаданных.
    fn parse_sig_index(&mut self) -> Result<(), String> {
        let mut buf = vec![0u8; self.tree_len as usize];
        self.dir_file.seek(SeekFrom::Start(self.header_len)).map_err(|e| e.to_string())?;
        self.dir_file.read_exact(&mut buf).map_err(|e| e.to_string())?;

        let mut pos = 0usize;
        while let Some(ext) = read_cstring(&buf, &mut pos) {
            if ext.is_empty() {
                break;
            }
            while let Some(path) = read_cstring(&buf, &mut pos) {
                if path.is_empty() {
                    break;
                }
                let path = if path == " " { String::new() } else { path };
                while let Some(name) = read_cstring(&buf, &mut pos) {
                    if name.is_empty() {
                        break;
                    }
                    if pos + 18 > buf.len() {
                        return Err("битый индекс VPK".into());
                    }
                    let crc32 = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap());
                    let preload_length = u16::from_le_bytes(buf[pos + 4..pos + 6].try_into().unwrap()) as usize;
                    let archive_index = u16::from_le_bytes(buf[pos + 6..pos + 8].try_into().unwrap());
                    let archive_offset = u32::from_le_bytes(buf[pos + 8..pos + 12].try_into().unwrap()) as u64;
                    let file_length = u32::from_le_bytes(buf[pos + 12..pos + 16].try_into().unwrap()) as u64;
                    let suffix = u16::from_le_bytes(buf[pos + 16..pos + 18].try_into().unwrap());
                    pos += 18;
                    if suffix != 0xffff {
                        return Err("битый индекс VPK (suffix)".into());
                    }
                    // Пропускаем preload-байты (обычно 0).
                    pos += preload_length;
                    let _ = crc32;

                    if file_length == 0 {
                        continue;
                    }
                    let full = if path.is_empty() {
                        format!("{}.{}", name, ext)
                    } else {
                        format!("{}/{}.{}", path, name, ext)
                    };
                    self.entries.insert(full, Entry { archive_index, archive_offset, file_length });
                }
            }
        }
        Ok(())
    }

    /// Классический PK20: дерево VDF в секции files.
    fn parse_pk20_index(&mut self) -> Result<(), String> {
        let mut tree = vec![0u8; self.tree_len as usize];
        self.dir_file.seek(SeekFrom::Start(16)).map_err(|e| e.to_string())?;
        self.dir_file.read_exact(&mut tree).map_err(|e| e.to_string())?;
        let tree_text = String::from_utf8_lossy(&tree).into_owned();
        let root = vdf::parse(&tree_text);
        let files = root.get("files").ok_or_else(|| "в VPK нет секции files".to_string())?;
        for (key, val) in files.obj_pairs() {
            let rel = val.get("path").and_then(|v| v.as_str()).unwrap_or(key).replace('\\', "/");
            let offset = val.get("offset").and_then(|v| v.as_str()).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            let length = val.get("length").or_else(|| val.get("size")).and_then(|v| v.as_str()).and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
            if length > 0 {
                self.entries.insert(rel, Entry { archive_index: 0x7fff, archive_offset: offset, file_length: length });
            }
        }
        Ok(())
    }

    /// Для PK20 определяем, абсолютные смещения или относительно секции данных.
    fn detect_mode(&mut self) -> Result<(), String> {
        let probe = "scripts/npc/npc_heroes.txt";
        if !self.contains(probe) {
            // Пробника нет — нет оснований менять предположение об абсолютных смещениях.
            return Ok(());
        }
        let Ok(bytes) = self.read_pk20(probe, true) else {
            self.pk20_absolute = false;
            return Ok(());
        };
        let txt = String::from_utf8_lossy(&bytes);
        if !txt.contains("DOTAHeroes") && !txt.contains("npc_dota_hero_") {
            if let Ok(bytes2) = self.read_pk20(probe, false) {
                let txt2 = String::from_utf8_lossy(&bytes2);
                if txt2.contains("DOTAHeroes") || txt2.contains("npc_dota_hero_") {
                    self.pk20_absolute = false;
                }
            }
        }
        Ok(())
    }

    fn read_pk20(&self, rel: &str, absolute: bool) -> Result<Vec<u8>, String> {
        let e = self.entries.get(rel).ok_or_else(|| "нет такого файла в VPK".to_string())?;
        let base = if absolute { e.archive_offset } else { self.pk20_data_start + e.archive_offset };
        let mut buf = vec![0u8; e.file_length as usize];
        let mut f = self.dir_file.try_clone().map_err(|e| e.to_string())?;
        f.seek(SeekFrom::Start(base)).map_err(|e| e.to_string())?;
        f.read_exact(&mut buf).map_err(|e| e.to_string())?;
        Ok(buf)
    }

    /// Открыть чанк pak01_XXX.vpk (кэш).
    fn pak_file(&mut self, index: u16) -> Result<File, String> {
        if let Some(f) = self.paks.get(&index) {
            return f.try_clone().map_err(|e| e.to_string());
        }
        // Меняем только имя файла: "pak01_dir.vpk" -> "pak01_NNN.vpk" в той же папке.
        let dir = Path::new(&self.dir_path);
        let file_name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("pak01_dir.vpk");
        let new_name = file_name.replace("dir.", &format!("{:03}.", index));
        let pak_path = match dir.parent() {
            Some(p) => p.join(&new_name),
            None => PathBuf::from(&new_name),
        };
        let f = File::open(&pak_path).map_err(|e| format!("не удалось открыть чанк {}: {e}", pak_path.display()))?;
        self.paks.insert(index, f.try_clone().map_err(|e| e.to_string())?);
        Ok(f)
    }

    pub fn contains(&self, rel: &str) -> bool {
        self.entries.contains_key(rel)
    }

    pub fn read(&mut self, rel: &str) -> Result<Vec<u8>, String> {
        let e = self.entries.get(rel).cloned().ok_or_else(|| "нет такого файла в VPK".to_string())?;
        if e.archive_index == 0x7fff {
            if self.is_sig_format {
                // Встроено в dir-файл после индекса.
                let base = self.header_len + self.tree_len + e.archive_offset;
                let mut buf = vec![0u8; e.file_length as usize];
                let mut f = self.dir_file.try_clone().map_err(|e| e.to_string())?;
                f.seek(SeekFrom::Start(base)).map_err(|e| e.to_string())?;
                f.read_exact(&mut buf).map_err(|e| e.to_string())?;
                return Ok(buf);
            }
            return self.read_pk20(rel, self.pk20_absolute);
        }
        let mut f = self.pak_file(e.archive_index)?;
        let mut buf = vec![0u8; e.file_length as usize];
        f.seek(SeekFrom::Start(e.archive_offset)).map_err(|e| e.to_string())?;
        f.read_exact(&mut buf).map_err(|e| e.to_string())?;
        Ok(buf)
    }

    pub fn read_str(&mut self, rel: &str) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.read(rel)?).into_owned())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}
