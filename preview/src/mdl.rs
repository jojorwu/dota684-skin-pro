//! Модели Source 1: `.mdl` (v49) + `.vvd` (v4) + `.dx90.vtx` (v7), только LOD 0, поза покоя.
//! Strip group в VTX этой сборки — 33 байта (с topology-полями), проверено на всех 248 моделях карты.
use std::fmt;

const MDL_VERSION: i32 = 49;
const VVD_VERSION: i32 = 4;
const VTX_VERSION: i32 = 7;
const BODYPART_SIZE: usize = 16;
const MODEL_SIZE: usize = 148;
const MESH_SIZE: usize = 116;
const TEXTURE_SIZE: usize = 64;
const VVD_VERTEX_SIZE: usize = 48;
const VTX_MESH_SIZE: usize = 9;
const VTX_STRIPGROUP_SIZE: usize = 33;
const VTX_VERTEX_SIZE: usize = 9;

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// Веса до 3 костей (сумма 1) и индексы костей модели (как float — для атрибута шейдера).
    pub weights: [f32; 3],
    pub bones: [f32; 3],
    /// Тангент из VVD (xyz, w — знак бинормали); нули, если в файле нет тангентов.
    pub tangent: [f32; 4],
}

pub struct Mesh {
    /// Индекс в `Model::textures` (уже через таблицу скинов).
    pub texture: usize,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// Бит `studiohdr.flags` (смещение 152): статический пропс (`$staticprop`, одна кость `static_prop`).
const STATIC_PROP: i32 = 0x10;

pub struct Model {
    /// `STATIC_PROP`: VVD уже Z-up (как карта), поворот +90°X не нужен; остальные модели Y-up.
    pub static_prop: bool,
    /// Есть настоящие анимации (кадров > 1): сырой bind pose таких моделей Y-up, а поза — Z-up.
    pub animated: bool,
    /// Имена материалов без `materials/` и расширения; искать в каждой из `cdmaterials`.
    pub textures: Vec<String>,
    pub cdmaterials: Vec<String>,
    pub meshes: Vec<Mesh>,
}

#[derive(Debug)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}

struct R<'a>(&'a [u8], &'static str);

impl R<'_> {
    fn get(&self, off: usize, len: usize) -> Result<&[u8], Error> {
        self.0
            .get(off..off + len)
            .ok_or_else(|| Error(format!("{}: выход за границы ({off}+{len})", self.1)))
    }
    fn i32(&self, off: usize) -> Result<i32, Error> {
        Ok(i32::from_le_bytes(self.get(off, 4)?.try_into().unwrap()))
    }
    fn idx(&self, off: usize) -> Result<usize, Error> {
        usize::try_from(self.i32(off)?)
            .map_err(|_| Error(format!("{}: отрицательное смещение по {off}", self.1)))
    }
    fn u16(&self, off: usize) -> Result<u16, Error> {
        Ok(u16::from_le_bytes(self.get(off, 2)?.try_into().unwrap()))
    }
    fn f32(&self, off: usize) -> Result<f32, Error> {
        Ok(f32::from_le_bytes(self.get(off, 4)?.try_into().unwrap()))
    }
    fn cstr(&self, off: usize) -> Result<String, Error> {
        let rest = self
            .0
            .get(off..)
            .ok_or_else(|| Error(format!("{}: строка за границей", self.1)))?;
        Ok(String::from_utf8_lossy(
            &rest[..rest.iter().position(|&b| b == 0).unwrap_or(rest.len())],
        )
        .into_owned())
    }
}

/// Вершины LOD 0 из VVD с учётом таблицы fixup.
fn vvd_vertices(v: &R) -> Result<Vec<Vertex>, Error> {
    if v.get(0, 4)? != b"IDSV" || v.i32(4)? != VVD_VERSION {
        return Err(Error("vvd: ожидался IDSV v4".into()));
    }
    let lod0 = v.idx(16)?;
    let (nfix, fix_start, data, tangents) = (v.idx(48)?, v.idx(52)?, v.idx(56)?, v.idx(60)?);
    let vert = |i: usize| -> Result<Vertex, Error> {
        let base = data + VVD_VERTEX_SIZE * i;
        // mstudioboneweight_t: float weight[3], char bone[3], byte numbones
        let n = (v.get(base + 15, 1)?[0] as usize).min(3);
        let bone = v.get(base + 12, 3)?;
        let mut weights = [0.0; 3];
        for (k, w) in weights.iter_mut().enumerate().take(n) {
            *w = v.f32(base + 4 * k)?;
        }
        let o = base + 16;
        let f = |k: usize| v.f32(o + 4 * k);
        Ok(Vertex {
            pos: [f(0)?, f(1)?, f(2)?],
            normal: [f(3)?, f(4)?, f(5)?],
            uv: [f(6)?, f(7)?],
            weights,
            bones: [0, 1, 2].map(|k| if k < n { bone[k] as f32 } else { 0.0 }),
            tangent: if tangents == 0 {
                [0.0; 4]
            } else {
                let t = |k: usize| v.f32(tangents + 16 * i + 4 * k);
                [t(0)?, t(1)?, t(2)?, t(3)?]
            },
        })
    };
    if nfix == 0 {
        return (0..lod0).map(vert).collect();
    }
    let mut out = Vec::with_capacity(lod0);
    for k in 0..nfix {
        let o = fix_start + 12 * k;
        if v.i32(o)? >= 0 {
            let (src, num) = (v.idx(o + 4)?, v.idx(o + 8)?);
            for i in src..src + num {
                out.push(vert(i)?);
            }
        }
    }
    Ok(out)
}

/// `body` — номер комбинации bodygroup (как ключ `body` у сущности), `skin` — семейство скинов.
pub fn load(mdl: &[u8], vvd: &[u8], vtx: &[u8], body: usize, skin: usize) -> Result<Model, Error> {
    let (m, v, x) = (R(mdl, "mdl"), R(vvd, "vvd"), R(vtx, "vtx"));
    if m.get(0, 4)? != b"IDST" || m.i32(4)? != MDL_VERSION {
        return Err(Error("mdl: ожидался IDST v49".into()));
    }
    let static_prop = m.i32(152)? & STATIC_PROP != 0;
    let (nanim, anim0) = (m.idx(180)?, m.idx(184)?);
    let animated = (0..nanim).any(|i| m.idx(anim0 + 100 * i + 16).is_ok_and(|frames| frames > 1));
    if x.i32(0)? != VTX_VERSION {
        return Err(Error("vtx: ожидалась версия 7".into()));
    }
    let (ntex, tex) = (m.idx(204)?, m.idx(208)?);
    let textures = (0..ntex)
        .map(|i| {
            let t = tex + TEXTURE_SIZE * i;
            Ok(m.cstr(t + m.idx(t)?)?
                .replace('\\', "/")
                .to_ascii_lowercase())
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let (ncd, cd) = (m.idx(212)?, m.idx(216)?);
    let cdmaterials = (0..ncd)
        .map(|i| {
            Ok(m.cstr(m.idx(cd + 4 * i)?)?
                .replace('\\', "/")
                .to_ascii_lowercase())
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let (nskinref, nfam, skins) = (m.idx(220)?, m.idx(224)?, m.idx(228)?);
    let family = if skin < nfam { skin } else { 0 };
    let skin_tex = |material: usize| -> Result<usize, Error> {
        if material >= nskinref {
            return Ok(material);
        }
        Ok(m.u16(skins + 2 * (family * nskinref + material))? as usize)
    };

    let verts = vvd_vertices(&v)?;
    let (nbp, bp) = (m.idx(232)?, m.idx(236)?);
    if x.idx(28)? != nbp {
        return Err(Error("vtx: число bodypart не совпадает с mdl".into()));
    }
    let xbp0 = x.idx(32)?;
    let mut meshes = Vec::new();
    for b in 0..nbp {
        let mb = bp + BODYPART_SIZE * b;
        let (nmodels, base, model_off) = (m.idx(mb + 4)?, m.idx(mb + 8)?.max(1), m.idx(mb + 12)?);
        if nmodels == 0 {
            continue;
        }
        let mi = (body / base) % nmodels;
        let mm = mb + model_off + MODEL_SIZE * mi;
        let (nmesh, mesh_off, model_vert) = (
            m.idx(mm + 72)?,
            m.idx(mm + 76)?,
            m.idx(mm + 84)? / VVD_VERTEX_SIZE,
        );

        let xbp = xbp0 + 8 * b;
        let xm = xbp + x.idx(xbp + 4)? + 8 * mi;
        if x.idx(xm)? == 0 {
            continue; // пустая модель bodygroup (например, «без кроны»)
        }
        let xl = xm + x.idx(xm + 4)?; // LOD 0
        if x.idx(xl)? != nmesh {
            return Err(Error("vtx: число мешей не совпадает с mdl".into()));
        }
        let xmesh0 = xl + x.idx(xl + 4)?;
        for me in 0..nmesh {
            let ms = mm + mesh_off + MESH_SIZE * me;
            let (material, mesh_vert) = (m.idx(ms)?, m.idx(ms + 12)?);
            let xme = xmesh0 + VTX_MESH_SIZE * me;
            let (nsg, sg_off) = (x.idx(xme)?, x.idx(xme + 4)?);
            let mut mesh = Mesh {
                texture: skin_tex(material)?,
                vertices: Vec::new(),
                indices: Vec::new(),
            };
            for g in 0..nsg {
                let sg = xme + sg_off + VTX_STRIPGROUP_SIZE * g;
                let (nv, voff, ni, ioff) =
                    (x.idx(sg)?, x.idx(sg + 4)?, x.idx(sg + 8)?, x.idx(sg + 12)?);
                let start = mesh.vertices.len() as u32;
                for k in 0..nv {
                    let orig = x.u16(sg + voff + VTX_VERTEX_SIZE * k + 4)? as usize;
                    let gi = model_vert + mesh_vert + orig;
                    mesh.vertices.push(*verts.get(gi).ok_or_else(|| {
                        Error(format!("vtx: вершина {gi} вне vvd ({})", verts.len()))
                    })?);
                }
                for k in 0..ni {
                    let i = x.u16(sg + ioff + 2 * k)? as usize;
                    if i >= nv {
                        return Err(Error(format!("vtx: индекс {i} ≥ {nv}")));
                    }
                    mesh.indices.push(start + i as u32);
                }
            }
            if !mesh.indices.is_empty() {
                meshes.push(mesh);
            }
        }
    }
    Ok(Model {
        static_prop,
        animated,
        textures,
        cdmaterials,
        meshes,
    })
}

/// Ось высоты сырого VVD (bind pose): статические пропсы (`sprp`, флаг 0x10) уже Z-up;
/// у анимируемых моделей сырой bind pose Y-up (высота по Y, пол на Y=0), а поза анимации — Z-up.
/// Модели без анимаций (только BindPose, напр. фонтаны) — по bbox.
pub fn y_up(model: &Model) -> bool {
    if model.static_prop {
        return false;
    }
    if model.animated {
        return true;
    }
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for v in model.meshes.iter().flat_map(|m| &m.vertices) {
        for k in 0..3 {
            lo[k] = lo[k].min(v.pos[k]);
            hi[k] = hi[k].max(v.pos[k]);
        }
    }
    let (ex, ey, ez) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
    ey >= ex && ey >= ez
}

