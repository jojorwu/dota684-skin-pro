//! Скелет и анимации `.mdl` v49 (Source 1): кости, последовательности, кадры mstudioanim_t.
//! Форматы (studio.h Source 2013): mstudiobone_t 216 байт, mstudioseqdesc_t 212, mstudioanimdesc_t 100;
//! кадр кости — RAWROT (Quaternion48) / RAWROT2 (Quaternion64) / ANIMROT (RLE-эйлер) + RAWPOS / ANIMPOS.
use crate::mdl::Error;

pub type V3 = [f32; 3];
pub type Quat = [f32; 4];
/// Матрица 3×4 по строкам (как matrix3x4_t).
pub type M34 = [[f32; 4]; 3];

const BONE_SIZE: usize = 216;
const SEQ_SIZE: usize = 212;
const ANIMDESC_SIZE: usize = 100;
const STUDIO_LOOPING: i32 = 0x0001;
const STUDIO_DELTA: i32 = 0x0004;
const ANIM_RAWPOS: u8 = 0x01;
const ANIM_RAWROT: u8 = 0x02;
const ANIM_ANIMPOS: u8 = 0x04;
const ANIM_ANIMROT: u8 = 0x08;
const ANIM_DELTA: u8 = 0x10;
const ANIM_RAWROT2: u8 = 0x20;

#[derive(Clone, Debug)]
pub struct Bone {
    pub name: String,
    pub parent: i32,
    pub pos: V3,
    pub quat: Quat,
    rot: V3,
    pos_scale: V3,
    rot_scale: V3,
    pub pose_to_bone: M34,
}

#[derive(Clone, Debug)]
pub struct Sequence {
    pub name: String,
    pub activity: String,
    anim: usize,
}

#[derive(Clone, Debug)]
struct AnimDesc {
    /// Абсолютное смещение структуры в .mdl.
    at: usize,
    fps: f32,
    frames: usize,
    flags: i32,
    anim_index: usize,
    section_index: usize,
    section_frames: usize,
}

pub struct Skeleton {
    data: Vec<u8>,
    pub bones: Vec<Bone>,
    pub sequences: Vec<Sequence>,
    anims: Vec<AnimDesc>,
}

struct R<'a>(&'a [u8]);

impl R<'_> {
    fn b(&self, o: usize) -> Result<u8, Error> {
        self.0
            .get(o)
            .copied()
            .ok_or_else(|| Error(format!("mdl: анимация за границей файла ({o})")))
    }
    fn i16(&self, o: usize) -> Result<i16, Error> {
        Ok(i16::from_le_bytes([self.b(o)?, self.b(o + 1)?]))
    }
    fn u16(&self, o: usize) -> Result<u16, Error> {
        Ok(self.i16(o)? as u16)
    }
    fn i32(&self, o: usize) -> Result<i32, Error> {
        Ok(i32::from_le_bytes([
            self.b(o)?,
            self.b(o + 1)?,
            self.b(o + 2)?,
            self.b(o + 3)?,
        ]))
    }
    fn f32(&self, o: usize) -> Result<f32, Error> {
        Ok(f32::from_bits(self.i32(o)? as u32))
    }
    fn v3(&self, o: usize) -> Result<V3, Error> {
        Ok([self.f32(o)?, self.f32(o + 4)?, self.f32(o + 8)?])
    }
    fn cstr(&self, o: usize) -> String {
        let rest = self.0.get(o..).unwrap_or(&[]);
        String::from_utf8_lossy(&rest[..rest.iter().position(|&b| b == 0).unwrap_or(rest.len())])
            .into_owned()
    }
    fn half(&self, o: usize) -> Result<f32, Error> {
        Ok(half_to_f32(self.u16(o)?))
    }
}

fn half_to_f32(h: u16) -> f32 {
    let (s, e, m) = (
        (h >> 15) as u32,
        ((h >> 10) & 0x1f) as u32,
        (h & 0x3ff) as u32,
    );
    let bits = match e {
        0 if m == 0 => s << 31,
        0 => {
            // денормализованное
            let mut e = 127 - 15 + 1;
            let mut m = m;
            while m & 0x400 == 0 {
                m <<= 1;
                e -= 1;
            }
            (s << 31) | (e << 23) | ((m & 0x3ff) << 13)
        }
        31 => (s << 31) | (0xff << 23) | (m << 13),
        _ => (s << 31) | ((e + 127 - 15) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

/// AngleQuaternion(RadianEuler) из mathlib.
fn euler_quat(a: V3) -> Quat {
    let (sr, cr) = (a[0] * 0.5).sin_cos();
    let (sp, cp) = (a[1] * 0.5).sin_cos();
    let (sy, cy) = (a[2] * 0.5).sin_cos();
    [
        sr * cp * cy - cr * sp * sy,
        cr * sp * cy + sr * cp * sy,
        cr * cp * sy - sr * sp * cy,
        cr * cp * cy + sr * sp * sy,
    ]
}

fn nlerp(a: Quat, b: Quat, t: f32) -> Quat {
    let d: f32 = (0..4).map(|i| a[i] * b[i]).sum();
    let b = if d < 0.0 { b.map(|x| -x) } else { b };
    let q: Quat = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
    let l = q.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    q.map(|x| x / l)
}

/// Кватернион + позиция → 3×4 (QuaternionMatrix).
pub fn quat_matrix(q: Quat, p: V3) -> M34 {
    let [x, y, z, w] = q;
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
            p[0],
        ],
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
            p[1],
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
            p[2],
        ],
    ]
}

/// ConcatTransforms: a × b для 3×4.
pub fn concat(a: &M34, b: &M34) -> M34 {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            a[r][0] * b[0][c]
                + a[r][1] * b[1][c]
                + a[r][2] * b[2][c]
                + if c == 3 { a[r][3] } else { 0.0 }
        })
    })
}

/// RLE-значение mstudioanimvalue_t для кадра `frame`: блоки {valid, total} + `valid` short-ов.
fn anim_value(r: &R, mut p: usize, frame: usize) -> Result<f32, Error> {
    let mut k = frame;
    loop {
        let (valid, total) = (r.b(p)? as usize, r.b(p + 1)? as usize);
        if total == 0 {
            return Err(Error("mdl: битое RLE анимации (total = 0)".into()));
        }
        if total > k {
            let i = if valid > k { k + 1 } else { valid };
            return Ok(r.i16(p + 2 * i)? as f32);
        }
        k -= total;
        p += 2 * (valid + 1);
    }
}

impl Skeleton {
    pub fn parse(mdl: &[u8]) -> Result<Self, Error> {
        let r = R(mdl);
        let idx = |o: usize| -> Result<usize, Error> {
            usize::try_from(r.i32(o)?).map_err(|_| Error(format!("mdl: отрицательное поле {o}")))
        };
        let (nb, bi) = (idx(156)?, idx(160)?);
        let mut bones = Vec::with_capacity(nb);
        for i in 0..nb {
            let b = bi + BONE_SIZE * i;
            let m = |row: usize| -> Result<[f32; 4], Error> {
                let o = b + 96 + 16 * row;
                Ok([r.f32(o)?, r.f32(o + 4)?, r.f32(o + 8)?, r.f32(o + 12)?])
            };
            bones.push(Bone {
                name: r.cstr(b + idx(b)?).to_ascii_lowercase(),
                parent: r.i32(b + 4)?,
                pos: r.v3(b + 32)?,
                quat: [
                    r.f32(b + 44)?,
                    r.f32(b + 48)?,
                    r.f32(b + 52)?,
                    r.f32(b + 56)?,
                ],
                rot: r.v3(b + 60)?,
                pos_scale: r.v3(b + 72)?,
                rot_scale: r.v3(b + 84)?,
                pose_to_bone: [m(0)?, m(1)?, m(2)?],
            });
            if bones[i].parent >= i as i32 {
                return Err(Error(format!("mdl: родитель кости {i} не раньше неё")));
            }
        }
        let (na, ai) = (idx(180)?, idx(184)?);
        let anims = (0..na)
            .map(|i| {
                let a = ai + ANIMDESC_SIZE * i;
                Ok(AnimDesc {
                    at: a,
                    fps: r.f32(a + 8)?,
                    frames: idx(a + 16)?.max(1),
                    flags: r.i32(a + 12)?,
                    anim_index: idx(a + 56)?,
                    section_index: idx(a + 80)?,
                    section_frames: idx(a + 84)?,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        let (ns, si) = (idx(188)?, idx(192)?);
        let sequences = (0..ns)
            .map(|i| {
                let s = si + SEQ_SIZE * i;
                let anim = r.i16(s + idx(s + 60)?)? as usize; // animindexindex → первый элемент сетки бленда
                if anim >= na {
                    return Err(Error(format!(
                        "mdl: последовательность {i} ссылается на анимацию {anim}"
                    )));
                }
                Ok(Sequence {
                    name: r.cstr(s + idx(s + 4)?),
                    activity: r.cstr(s + idx(s + 8)?),
                    anim,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;
        Ok(Self {
            data: mdl.to_vec(),
            bones,
            sequences,
            anims,
        })
    }

    /// Последовательность по активности (`ACT_DOTA_RUN`) или имени, без учёта регистра.
    pub fn find(&self, key: &str) -> Option<usize> {
        let k = key.to_ascii_lowercase();
        self.sequences
            .iter()
            .position(|s| s.activity.to_ascii_lowercase() == k)
            .or_else(|| {
                self.sequences
                    .iter()
                    .position(|s| s.name.to_ascii_lowercase() == k)
            })
    }

    /// Длительность последовательности в секундах.
    pub fn duration(&self, seq: usize) -> f32 {
        let a = &self.anims[self.sequences[seq].anim];
        (a.frames.saturating_sub(1)).max(1) as f32 / a.fps.max(1.0)
    }

    /// Поза покоя: локальные (pos, quat) каждой кости.
    pub fn rest(&self) -> Vec<(V3, Quat)> {
        self.bones.iter().map(|b| (b.pos, b.quat)).collect()
    }

    /// Локальная поза кадра `frame` анимации `a`.
    fn frame(&self, a: &AnimDesc, frame: usize) -> Result<Vec<(V3, Quat)>, Error> {
        let r = R(&self.data);
        let mut pose = self.rest();
        let frame = frame.min(a.frames - 1);
        let (base, f) = if a.section_frames > 0 {
            let sec = (frame / a.section_frames).min((a.frames - 1) / a.section_frames);
            let e = a.at + a.section_index + 8 * sec;
            (
                a.at + r.i32(e + 4)? as usize,
                frame - sec * a.section_frames,
            )
        } else if a.anim_index == 0 {
            return Ok(pose);
        } else {
            (a.at + a.anim_index, frame)
        };
        let mut p = base;
        loop {
            let (bone, flags, next) = (r.b(p)? as usize, r.b(p + 1)?, r.i16(p + 2)?);
            if bone >= self.bones.len() {
                break; // 255 — конец списка
            }
            let b = &self.bones[bone];
            let delta = flags & ANIM_DELTA != 0;
            let mut o = p + 4;
            if flags & ANIM_RAWROT != 0 {
                let (x, y, zw) = (r.u16(o)?, r.u16(o + 2)?, r.u16(o + 4)?);
                let (x, y, z) = (
                    (x as f32 - 32768.0) / 32768.0,
                    (y as f32 - 32768.0) / 32768.0,
                    ((zw & 0x7fff) as f32 - 16384.0) / 16384.0,
                );
                let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
                pose[bone].1 = [x, y, z, if zw & 0x8000 != 0 { -w } else { w }];
                o += 6;
            } else if flags & ANIM_RAWROT2 != 0 {
                let v = (0..8).try_fold(0u64, |acc, i| {
                    r.b(o + i).map(|b| acc | (b as u64) << (8 * i))
                })?;
                let c = |s: u32| ((v >> s) & 0x1f_ffff) as f32 - 1_048_576.0;
                let (x, y, z) = (c(0) / 1_048_576.5, c(21) / 1_048_576.5, c(42) / 1_048_576.5);
                let w = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
                pose[bone].1 = [x, y, z, if v >> 63 != 0 { -w } else { w }];
                o += 8;
            } else if flags & ANIM_ANIMROT != 0 {
                let mut e = [0.0; 3];
                for (i, e) in e.iter_mut().enumerate() {
                    let off = r.i16(o + 2 * i)?;
                    let v = if off > 0 {
                        anim_value(&r, o + off as usize, f)?
                    } else {
                        0.0
                    };
                    *e = v * b.rot_scale[i] + if delta { 0.0 } else { b.rot[i] };
                }
                pose[bone].1 = euler_quat(e);
                o += 6;
            }
            if flags & ANIM_RAWPOS != 0 {
                pose[bone].0 = [r.half(o)?, r.half(o + 2)?, r.half(o + 4)?];
            } else if flags & ANIM_ANIMPOS != 0 {
                let mut v3 = [0.0; 3];
                for (i, v) in v3.iter_mut().enumerate() {
                    let off = r.i16(o + 2 * i)?;
                    let v0 = if off > 0 {
                        anim_value(&r, o + off as usize, f)?
                    } else {
                        0.0
                    };
                    *v = v0 * b.pos_scale[i] + if delta { 0.0 } else { b.pos[i] };
                }
                pose[bone].0 = v3;
            }
            if next <= 0 {
                break;
            }
            p += next as usize;
        }
        Ok(pose)
    }

    /// Локальная поза последовательности в момент `t` секунд (зацикленные — по кругу), между кадрами — lerp/nlerp.
    pub fn pose(&self, seq: usize, t: f32) -> Result<Vec<(V3, Quat)>, Error> {
        let a = &self.anims[self.sequences[seq].anim];
        if a.flags & STUDIO_DELTA != 0 {
            return Ok(self.rest());
        }
        let last = (a.frames - 1) as f32;
        let mut x = t * a.fps;
        x = if a.flags & STUDIO_LOOPING != 0 && last > 0.0 {
            x.rem_euclid(last)
        } else {
            x.clamp(0.0, last)
        };
        let f0 = x.floor() as usize;
        let s = x - f0 as f32;
        let p0 = self.frame(a, f0)?;
        if s < 1e-4 || f0 + 1 >= a.frames {
            return Ok(p0);
        }
        let p1 = self.frame(a, f0 + 1)?;
        Ok(p0
            .iter()
            .zip(&p1)
            .map(|((pa, qa), (pb, qb))| {
                (
                    std::array::from_fn(|i| pa[i] + (pb[i] - pa[i]) * s),
                    nlerp(*qa, *qb, s),
                )
            })
            .collect())
    }

    /// Мировые (в пространстве модели) матрицы костей.
    pub fn world(&self, pose: &[(V3, Quat)]) -> Vec<M34> {
        let mut out: Vec<M34> = Vec::with_capacity(self.bones.len());
        for (i, b) in self.bones.iter().enumerate() {
            let local = quat_matrix(pose[i].1, pose[i].0);
            out.push(if b.parent >= 0 {
                concat(&out[b.parent as usize], &local)
            } else {
                local
            });
        }
        out
    }

    /// Матрицы скиннинга: world × poseToBone.
    pub fn skin(&self, world: &[M34]) -> Vec<M34> {
        self.bones
            .iter()
            .zip(world)
            .map(|(b, w)| concat(w, &b.pose_to_bone))
            .collect()
    }
}

