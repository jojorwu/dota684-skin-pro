//! Файловая система игры: сначала россыпь в `<dota>\…`, потом архивы `pak01_*.vpk` (VPK v1).
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

struct Entry {
    archive: u16,
    offset: u32,
    len: u32,
    /// Смещение preload-байт в dir-файле и их число.
    preload: (usize, usize),
}

pub struct Assets {
    root: PathBuf,
    dir: Vec<u8>,
    /// Начало данных архива 0x7fff (лежат в самом dir-файле, сразу после дерева).
    dir_data: usize,
    entries: HashMap<String, Entry>,
}

fn cstr(d: &[u8], pos: &mut usize) -> Option<String> {
    let end = *pos + d.get(*pos..)?.iter().position(|&b| b == 0)?;
    let s = String::from_utf8_lossy(&d[*pos..end]).into_owned();
    *pos = end + 1;
    Some(s)
}

fn parse_tree(d: &[u8], mut pos: usize, end: usize) -> Option<HashMap<String, Entry>> {
    let mut entries = HashMap::new();
    let u16_at = |p: usize| d.get(p..p + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |p: usize| {
        d.get(p..p + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    loop {
        let ext = cstr(d, &mut pos)?;
        if ext.is_empty() {
            break;
        }
        loop {
            let dir = cstr(d, &mut pos)?;
            if dir.is_empty() {
                break;
            }
            loop {
                let name = cstr(d, &mut pos)?;
                if name.is_empty() {
                    break;
                }
                // CRC u32, PreloadBytes u16, ArchiveIndex u16, Offset u32, Length u32, 0xffff
                let preload_len = u16_at(pos + 4)? as usize;
                let e = Entry {
                    archive: u16_at(pos + 6)?,
                    offset: u32_at(pos + 8)?,
                    len: u32_at(pos + 12)?,
                    preload: (pos + 18, preload_len),
                };
                pos += 18 + preload_len;
                let path = if dir == " " {
                    format!("{name}.{ext}")
                } else {
                    format!("{dir}/{name}.{ext}")
                };
                entries.insert(path.to_ascii_lowercase(), e);
            }
        }
        if pos > end {
            return None;
        }
    }
    Some(entries)
}

impl Assets {
    /// `root` — папка `dota` игры (там `pak01_dir.vpk`).
    pub fn open(root: &Path) -> Result<Self, String> {
        let dir_path = root.join("pak01_dir.vpk");
        let dir = std::fs::read(&dir_path).map_err(|e| format!("{}: {e}", dir_path.display()))?;
        let header = |i: usize| {
            dir.get(i * 4..i * 4 + 4)
                .map(|b| u32::from_le_bytes(b.try_into().unwrap()))
        };
        if header(0) != Some(0x55aa_1234) || header(1) != Some(1) {
            return Err(format!("{}: ожидался VPK v1", dir_path.display()));
        }
        let tree = header(2)
            .ok_or_else(|| format!("{}: короткий заголовок VPK", dir_path.display()))?
            as usize;
        let entries = parse_tree(&dir, 12, 12 + tree)
            .ok_or_else(|| format!("{}: битое дерево VPK", dir_path.display()))?;
        Ok(Self {
            root: root.into(),
            dir,
            dir_data: 12 + tree,
            entries,
        })
    }

    /// Все файлы с данным префиксом и расширением (для списка моделей героя).
    pub fn list(&self, prefix: &str, suffix: &str) -> Vec<String> {
        let mut v: Vec<String> = self
            .entries
            .keys()
            .filter(|k| k.starts_with(prefix) && k.ends_with(suffix))
            .cloned()
            .collect();
        v.sort();
        v
    }

    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        let path = path.replace('\\', "/").to_ascii_lowercase();
        if let Ok(d) = std::fs::read(self.root.join(&path)) {
            return Some(d);
        }
        let e = self.entries.get(&path)?;
        let mut out = self
            .dir
            .get(e.preload.0..e.preload.0 + e.preload.1)?
            .to_vec();
        if e.len > 0 {
            if e.archive == 0x7fff {
                let start = self.dir_data + e.offset as usize;
                out.extend_from_slice(self.dir.get(start..start + e.len as usize)?);
            } else {
                let mut f =
                    File::open(self.root.join(format!("pak01_{:03}.vpk", e.archive))).ok()?;
                f.seek(SeekFrom::Start(e.offset as u64)).ok()?;
                let mut buf = vec![0; e.len as usize];
                f.read_exact(&mut buf).ok()?;
                out.extend(buf);
            }
        }
        Some(out)
    }
}

