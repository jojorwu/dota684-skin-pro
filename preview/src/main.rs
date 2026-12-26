//! 3D-превью героя (Source 1 `.mdl`) — полный (тело + крепления по костям), PNG или интерактив.
//!
//! Запуск: `preview.exe --dota <папка> --model models/heroes/axe/axe.mdl --out out.png [--size 512] [--interactive]`
//! Без `--interactive`: рендерит кадр в PNG и закрывается. С `--interactive`: окно с вращением мышью.
//! Сборка героя: тело + соседние `.mdl` в папке героя, склеенные по одноимённым костям (bonemerge).
#![windows_subsystem = "windows"]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use eframe::egui;
use eframe::glow::{self, HasContext};

mod anim;
mod mdl;
mod vpk;
mod vmt;
mod vtf;

use anim::M34;
use vpk::Assets;

// ------------------------------------------------------------------ аргументы

struct Args {
    dota: PathBuf,
    model: String,
    out: PathBuf,
    size: u32,
    interactive: bool,
    full: bool,
    parts: Vec<String>,
    exclude: Vec<String>,
}

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        dota: PathBuf::from(r"D:\games\dota classik\dotaclassic684\dota"),
        model: String::new(),
        out: PathBuf::from("preview.png"),
        size: 512,
        interactive: false,
        full: false,
        parts: Vec::new(),
        exclude: Vec::new(),
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dota" => a.dota = it.next().ok_or("--dota <папка>")?.into(),
            "--model" => a.model = it.next().ok_or("--model <путь.mdl>")?.into(),
            "--part" => a.parts.push(it.next().ok_or("--part <путь.mdl>")?),
            "--exclude" => a.exclude.push(it.next().ok_or("--exclude <путь.mdl>")?),
            "--out" => a.out = it.next().ok_or("--out <png>")?.into(),
            "--size" => {
                a.size = it.next().ok_or("--size <px>")?.parse().map_err(|_| "--size число")?
            }
            "--interactive" => a.interactive = true,
            "--full" => a.full = true,
            "--list" => {
                let p = it.next().ok_or("--list <префикс>")?;
                let a2 = Assets::open(&a.dota).map_err(|e| e.to_string())?;
                for x in a2.list(&p, ".mdl") {
                    println!("{x}");
                }
                std::process::exit(0);
            }
            other => return Err(format!("неизвестный аргумент: {other}")),
        }
    }
    if a.model.is_empty() {
        return Err("нужен --model <путь.mdl>".into());
    }
    Ok(a)
}

// ------------------------------------------------------------------ mat4 (column-major)

fn v3norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 1e-9 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        v
    }
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn look_at(eye: [f32; 3], center: [f32; 3], up: [f32; 3]) -> [f32; 16] {
    let z = v3norm([eye[0] - center[0], eye[1] - center[1], eye[2] - center[2]]);
    let x = v3norm(cross(up, z));
    let y = cross(z, x);
    [
        x[0], y[0], z[0], 0.0, x[1], y[1], z[1], 0.0, x[2], y[2], z[2], 0.0,
        -dot(x, eye), -dot(y, eye), -dot(z, eye), 1.0,
    ]
}
fn perspective(fovy_deg: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let f = 1.0 / ((fovy_deg.to_radians() / 2.0).tan());
    [
        f / aspect, 0.0, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 0.0,
        (far + near) / (near - far), -1.0, 0.0, 0.0, (2.0 * far * near) / (near - far), 0.0,
    ]
}
fn mul(a: [f32; 16], b: [f32; 16]) -> [f32; 16] {
    let mut o = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + r] * b[c * 4 + k];
            }
            o[c * 4 + r] = s;
        }
    }
    o
}

// 3×4 матрица кости: точка и только поворот (для нормали).
fn apply_m34(m: &M34, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2] + m[0][3],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2] + m[1][3],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2] + m[2][3],
    ]
}
fn apply_rot(m: &M34, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}
fn ident_m34() -> M34 {
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]
}
// Y-up -> Z-up
fn rot_zup(v: [f32; 3]) -> [f32; 3] {
    [v[0], -v[2], v[1]]
}

// ------------------------------------------------------------------ шейдеры

const VS: &str = r#"#version 330 core
uniform mat4 u_vp;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_nrm;
layout(location = 2) in vec2 a_uv;
out vec3 v_nrm;
out vec2 v_uv;
out vec3 v_pos;
void main() {
    v_nrm = a_nrm;
    v_uv = a_uv;
    v_pos = a_pos;
    gl_Position = u_vp * vec4(a_pos, 1.0);
}"#;

const FS: &str = r#"#version 330 core
uniform sampler2D u_tex;
uniform float u_has;
uniform float u_alpha;
uniform vec3 u_cam;
in vec3 v_nrm;
in vec2 v_uv;
in vec3 v_pos;
out vec4 o_color;
void main() {
    vec4 c = u_has > 0.5 ? texture(u_tex, v_uv) : vec4(0.68, 0.69, 0.72, 1.0);
    if (u_alpha > 0.5 && c.a < 0.4) discard;
    vec3 n = normalize(v_nrm);
    vec3 V = normalize(u_cam - v_pos);
    if (!gl_FrontFacing) n = -n;
    vec3 key = normalize(vec3(0.35, -0.45, 0.82));
    float ndl = clamp(dot(n, key) * 0.5 + 0.5, 0.0, 1.0);
    float rim = pow(clamp(1.0 - abs(n.z), 0.0, 1.0), 2.0) * 0.35;
    vec3 col = c.rgb * (0.32 + 0.82 * ndl) + vec3(0.72, 0.76, 0.84) * rim * (0.2 + 0.6 * ndl);
    o_color = vec4(clamp(col, 0.0, 1.0), 1.0);
}"#;

const BG_VS: &str = r#"#version 330 core
out vec2 v_uv;
void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    v_uv = p;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}"#;

const BG_FS: &str = r#"#version 330 core
in vec2 v_uv;
out vec4 o_color;
void main() {
    vec2 q = (v_uv * 2.0 - 1.0) * vec2(0.9, 1.0);
    float t = smoothstep(0.05, 1.25, length(q));
    vec3 center = vec3(0.105, 0.115, 0.135);
    vec3 edge = vec3(0.048, 0.051, 0.060);
    o_color = vec4(mix(center, edge, t), 1.0);
}"#;

fn shader(gl: &glow::Context, kind: u32, src: &str) -> Result<glow::Shader, String> {
    // SAFETY: текущий GL-контекст eframe в потоке UI.
    unsafe {
        let s = gl.create_shader(kind)?;
        gl.shader_source(s, src);
        gl.compile_shader(s);
        if !gl.get_shader_compile_status(s) {
            return Err(gl.get_shader_info_log(s));
        }
        Ok(s)
    }
}
fn program(gl: &glow::Context, vs: &str, fs: &str) -> Result<glow::Program, String> {
    // SAFETY: текущий GL-контекст eframe в потоке UI.
    unsafe {
        let program = gl.create_program()?;
        let (vs, fs) = (shader(gl, glow::VERTEX_SHADER, vs)?, shader(gl, glow::FRAGMENT_SHADER, fs)?);
        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        Ok(program)
    }
}

// ------------------------------------------------------------------ текстуры

fn upload(gl: &glow::Context, t: &vtf::Texture) -> Result<glow::Texture, String> {
    // SAFETY: текущий GL-контекст.
    unsafe {
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        for (level, m) in t.mips.iter().enumerate() {
            let (w, h, l) = (m.width as i32, m.height as i32, level as i32);
            match t.format {
                vtf::Format::Dxt1 => gl.compressed_tex_image_2d(
                    glow::TEXTURE_2D, l, glow::COMPRESSED_RGBA_S3TC_DXT1_EXT as i32,
                    w, h, 0, m.data.len() as i32, &m.data),
                vtf::Format::Dxt3 => gl.compressed_tex_image_2d(
                    glow::TEXTURE_2D, l, glow::COMPRESSED_RGBA_S3TC_DXT3_EXT as i32,
                    w, h, 0, m.data.len() as i32, &m.data),
                vtf::Format::Dxt5 => gl.compressed_tex_image_2d(
                    glow::TEXTURE_2D, l, glow::COMPRESSED_RGBA_S3TC_DXT5_EXT as i32,
                    w, h, 0, m.data.len() as i32, &m.data),
                vtf::Format::Rgba8 => gl.tex_image_2d(
                    glow::TEXTURE_2D, l, glow::RGBA8 as i32, w, h, 0,
                    glow::RGBA, glow::UNSIGNED_BYTE,
                    glow::PixelUnpackData::Slice(Some(&m.data))),
            };
        }
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, t.mips.len() as i32 - 1);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        Ok(tex)
    }
}
fn white_tex(gl: &glow::Context) -> glow::Texture {
    // SAFETY: текущий GL-контекст.
    unsafe {
        let t = gl.create_texture().unwrap();
        gl.bind_texture(glow::TEXTURE_2D, Some(t));
        gl.tex_image_2d(
            glow::TEXTURE_2D, 0, glow::RGBA8 as i32, 1, 1, 0,
            glow::RGBA, glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(&[200, 200, 205, 255])),
        );
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
        t
    }
}
struct Material {
    data: Vec<u8>,
    alpha_test: bool,
}

/// Материал ищется по VMT (там настоящий `$basetexture`), а не по одноимённому VTF:
/// у героев рядом лежат служебные маски вроде `lina_base.vtf`, это не цвет.
fn resolve_material(assets: &Assets, name: &str) -> Option<Material> {
    if let Some(vmt_bytes) = assets.read(&format!("materials/{name}.vmt")) {
        if let Some(v) = vmt::parse(&String::from_utf8_lossy(&vmt_bytes)) {
            let alpha_test = ["$alphatest", "$translucent"]
                .iter()
                .any(|k| v.keys.get(*k).is_some_and(|x| x.trim() == "1"))
                || v.shader.contains("alphatest");
            let data = v
                .keys
                .get("$basetexture")
                .map(|bt| {
                    bt.trim()
                        .trim_matches('"')
                        .replace('\\', "/")
                        .to_ascii_lowercase()
                })
                .and_then(|p| {
                    let p = p.strip_prefix("materials/").unwrap_or(&p);
                    let p = p.strip_suffix(".vtf").unwrap_or(p);
                    assets.read(&format!("materials/{p}.vtf"))
                });
            if let Some(data) = data {
                return Some(Material { data, alpha_test });
            }
            // VMT без $basetexture (CustomHero/патч) — пробуем одноимённый VTF.
            if let Some(data) = assets.read(&format!("materials/{name}.vtf")) {
                return Some(Material { data, alpha_test });
            }
        }
    }
    assets
        .read(&format!("materials/{name}.vtf"))
        .map(|data| Material { data, alpha_test: false })
}

fn load_texture(gl: &glow::Context, assets: &Assets, name: &str) -> Option<(glow::Texture, bool)> {
    let Some(m) = resolve_material(assets, name) else {
        eprintln!("[preview] нет материала: {name}");
        return None;
    };
    let t = match vtf::parse(&m.data) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[preview] vtf {name}: {e}");
            return None;
        }
    };
    let tex = match upload(gl, &t) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[preview] gl {name}: {e}");
            return None;
        }
    };
    Some((tex, m.alpha_test))
}

// ------------------------------------------------------------------ сборка героя

struct Draw {
    first: i32,
    count: i32,
    texname: String,
}

struct Hero {
    verts: Vec<[f32; 8]>,
    indices: Vec<u32>,
    draws: Vec<Draw>,
    center: [f32; 3],
    radius: f32,
}

fn read3(assets: &Assets, stem: &str) -> Result<(Vec<u8>, Vec<u8>, Vec<u8>), String> {
    let m = assets.read(&format!("{stem}.mdl")).ok_or("нет .mdl")?;
    let v = assets.read(&format!("{stem}.vvd")).ok_or("нет .vvd")?;
    let x = assets.read(&format!("{stem}.dx90.vtx")).ok_or("нет .dx90.vtx")?;
    Ok((m, v, x))
}

/// Собирает героя: тело + соседние модели и явные `--part`, склеенные по костям в rest-позе.
fn build_hero(
    assets: &Assets,
    body_path: &str,
    full: bool,
    extra_parts: &[String],
    exclude_paths: &[String],
) -> Result<Hero, String> {
    let body_stem = body_path.strip_suffix(".mdl").unwrap_or(body_path);
    let (bm, bv, bx) = read3(assets, body_stem)?;
    let body = mdl::load(&bm, &bv, &bx, 0, 0).map_err(|e| e.to_string())?;
    let body_sk = anim::Skeleton::parse(&bm).map_err(|e| e.to_string())?;
    let body_world = body_sk.world(&body_sk.rest());
    let mut yup = mdl::y_up(&body);

    let stem_of = |p: &str| p.replace('\\', "/").trim_end_matches(".mdl").to_string();
    let excluded: Vec<String> = exclude_paths.iter().map(|p| stem_of(p).to_lowercase()).collect();
    // У арканы/персоны свои детали: не подмешиваем одноимённые детали базовой модели.
    let variant = ["arcana", "persona"]
        .into_iter()
        .find(|v| body_stem.to_ascii_lowercase().contains(v));

    // Соседние .mdl в папке героя (оружие/волосы/броня) — кроме тела.
    let folder = match body_stem.rfind('/') {
        Some(i) => &body_stem[..i + 1],
        None => "",
    };
    let mut parts: Vec<(String, bool, bool)> = vec![(body_stem.to_string(), true, true)];
    for p in assets.list(folder, ".mdl") {
        if full && p != format!("{body_stem}.mdl") {
            let st = stem_of(&p);
            let lower = st.to_lowercase();
            if excluded.contains(&lower) {
                continue;
            }
            if variant.is_some_and(|v| !lower.contains(v)) {
                continue;
            }
            parts.push((st, false, false));
        }
    }
    for p in extra_parts {
        let st = stem_of(p);
        if !st.is_empty() && !parts.iter().any(|(s, _, _)| s.eq_ignore_ascii_case(&st)) {
            parts.push((st, false, true));
        }
    }

    let mut hero = Hero {
        verts: Vec::new(),
        indices: Vec::new(),
        draws: Vec::new(),
        center: [0.0; 3],
        radius: 1.0,
    };
    let mut blo = [f32::MAX; 3];
    let mut bhi = [f32::MIN; 3];
    for (stem, is_body, explicit) in parts {
        let (m, v, x) = match read3(assets, &stem) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let model = match mdl::load(&m, &v, &x, 0, 0) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let sk = match anim::Skeleton::parse(&m) {
            Ok(s) => s,
            Err(_) => continue,
        };
        // Крепление имеет смысл, если кости части совпадают с костями тела:
        // у оружия/аксессуаров это заметная доля скелета, у чужих моделей
        // (форж-спирит, пьедестал арканы) — почти ничего.
        let matched = sk.bones.iter().filter(|b| body_sk.bones.iter().any(|bb| bb.name == b.name)).count();
        if !is_body {
            let share = matched as f32 / sk.bones.len().max(1) as f32;
            let blocked = ["arcana", "persona", "pedestal", "forge_spirit", "deathsim", "debris", "_item"]
                .iter()
                .any(|bad| stem.contains(bad) && variant != Some(*bad));
            let skip = if explicit {
                matched == 0
            } else {
                matched < 2 || share < 0.2 || blocked
            };
            if skip {
                continue;
            }
        }
        // Кость части -> кость тела по имени: переносим bind-позу части в rest-позу тела.
        let skin: Vec<M34> = sk
            .bones
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if is_body {
                    anim::concat(&body_world[i], &b.pose_to_bone)
                } else {
                    match body_sk.bones.iter().position(|bb| bb.name == b.name) {
                        Some(k) => anim::concat(&body_world[k], &b.pose_to_bone),
                        None => ident_m34(),
                    }
                }
            })
            .collect();
        let (mut plo, mut phi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let mut part_verts: Vec<[f32; 8]> = Vec::new();
        let mut part_draws: Vec<(i32, i32, String)> = Vec::new();
        let mut part_indices: Vec<u32> = Vec::new();
        for mesh in &model.meshes {
            let name = model.textures.get(mesh.texture).cloned().unwrap_or_default();
            if name.starts_with("dev/") {
                continue;
            }
            let base = part_verts.len() as u32;
            let ident = ident_m34();
            for vt in &mesh.vertices {
                let mut wsum = 0.0;
                for w in vt.weights {
                    wsum += w;
                }
                let (mut p, mut n) = ([0.0f32; 3], [0.0f32; 3]);
                if wsum > 1e-6 {
                    for k in 0..3 {
                        let w = vt.weights[k];
                        if w <= 0.0 {
                            continue;
                        }
                        let bi = vt.bones[k] as usize;
                        let m = skin.get(bi).unwrap_or(&ident);
                        let pp = apply_m34(m, vt.pos);
                        let nn = apply_rot(m, vt.normal);
                        p = [p[0] + w * pp[0], p[1] + w * pp[1], p[2] + w * pp[2]];
                        n = [n[0] + w * nn[0], n[1] + w * nn[1], n[2] + w * nn[2]];
                    }
                } else {
                    let m = skin.get(vt.bones[0] as usize).unwrap_or(&ident);
                    p = apply_m34(m, vt.pos);
                    n = apply_rot(m, vt.normal);
                }
                n = v3norm(n);
                for k in 0..3 {
                    plo[k] = plo[k].min(p[k]);
                    phi[k] = phi[k].max(p[k]);
                }
                part_verts.push([p[0], p[1], p[2], n[0], n[1], n[2], vt.uv[0], vt.uv[1]]);
            }
            for &i in &mesh.indices {
                part_indices.push(base + i);
            }
            part_draws.push((base as i32, mesh.indices.len() as i32, name));
        }
        if part_verts.is_empty() {
            continue;
        }
        eprintln!("[preview] add {stem}: verts={} draws={} lo={plo:?} hi={phi:?}", part_verts.len(), part_draws.len());
        let base = hero.verts.len() as u32;
        for vt in part_verts {
            hero.verts.push(vt);
        }
        for i in part_indices {
            hero.indices.push(base + i);
        }
        for (first, count, name) in part_draws {
            hero.draws.push(Draw { first: base as i32 + first, count, texname: name });
        }
        if is_body {
            blo = plo;
            bhi = phi;
        }
    }
    if hero.indices.is_empty() {
        return Err("в герое нет геометрии".into());
    }
    // Авто-ориентация: выбираем поворот, при котором герой выше по Z.
    let ry = bhi[1] - blo[1];
    let rz = bhi[2] - blo[2];
    if yup && ry < rz {
        yup = false;
    } else if !yup && ry >= rz {
        yup = true;
    }
    if yup {
        for vt in hero.verts.iter_mut() {
            let (p, n) = (rot_zup([vt[0], vt[1], vt[2]]), rot_zup([vt[3], vt[4], vt[5]]));
            vt[0] = p[0]; vt[1] = p[1]; vt[2] = p[2];
            vt[3] = n[0]; vt[4] = n[1]; vt[5] = n[2];
        }
    }
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for vt in &hero.verts {
        for k in 0..3 {
            lo[k] = lo[k].min(vt[k]);
            hi[k] = hi[k].max(vt[k]);
        }
    }
    hero.center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    let ext = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    hero.radius = (ext[0].max(ext[1]).max(ext[2]) / 2.0).max(1.0);
    Ok(hero)
}

// ------------------------------------------------------------------ GL-сборка

struct Gl {
    program: glow::Program,
    bg_program: glow::Program,
    vao: glow::VertexArray,
    bg_vao: glow::VertexArray,
    draws: Vec<(i32, i32, Option<glow::Texture>, bool)>,
    white: glow::Texture,
    u_vp: Option<glow::UniformLocation>,
    u_tex: Option<glow::UniformLocation>,
    u_has: Option<glow::UniformLocation>,
    u_alpha: Option<glow::UniformLocation>,
    u_cam: Option<glow::UniformLocation>,
    center: [f32; 3],
    radius: f32,
}

fn build_gl(
    gl: &glow::Context,
    assets: &Assets,
    body_path: &str,
    full: bool,
    parts: &[String],
    exclude: &[String],
) -> Result<Gl, String> {
    let hero = build_hero(assets, body_path, full, parts, exclude)?;
    let model_program = program(gl, VS, FS)?;
    let bg_program = program(gl, BG_VS, BG_FS)?;
    let mut cache: HashMap<String, Option<(glow::Texture, bool)>> = HashMap::new();
    let mut draws = Vec::new();
    for d in &hero.draws {
        let tex = match cache.get(&d.texname) {
            Some(&t) => t,
            None => {
                let t = load_texture(gl, assets, &d.texname);
                cache.insert(d.texname.clone(), t);
                t
            }
        };
        match tex {
            Some((t, alpha)) => draws.push((d.first, d.count, Some(t), alpha)),
            None => draws.push((d.first, d.count, None, false)),
        }
    }
    // SAFETY: текущий GL-контекст.
    unsafe {
        let vao = gl.create_vertex_array()?;
        gl.bind_vertex_array(Some(vao));
        let vbo = gl.create_buffer()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        let bytes = std::slice::from_raw_parts(
            hero.verts.as_ptr().cast::<u8>(),
            std::mem::size_of_val(hero.verts.as_slice()),
        );
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes, glow::STATIC_DRAW);
        let stride = std::mem::size_of::<[f32; 8]>() as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, stride, 24);
        let ibo = gl.create_buffer()?;
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ibo));
        let ibytes = std::slice::from_raw_parts(
            hero.indices.as_ptr().cast::<u8>(),
            std::mem::size_of_val(hero.indices.as_slice()),
        );
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, ibytes, glow::STATIC_DRAW);
        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ARRAY_BUFFER, None);
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
        let bg_vao = gl.create_vertex_array()?;
        let u_vp = gl.get_uniform_location(model_program, "u_vp");
        let u_tex = gl.get_uniform_location(model_program, "u_tex");
        let u_has = gl.get_uniform_location(model_program, "u_has");
        let u_alpha = gl.get_uniform_location(model_program, "u_alpha");
        let u_cam = gl.get_uniform_location(model_program, "u_cam");
        let white = white_tex(gl);
        Ok(Gl {
            program: model_program,
            bg_program,
            vao,
            bg_vao,
            draws,
            white,
            u_vp,
            u_tex,
            u_has,
            u_alpha,
            u_cam,
            center: hero.center,
            radius: hero.radius,
        })
    }
}

fn paint(g: &Gl, gl: &glow::Context, yaw: f32, pitch: f32, zoom: f32, aspect: f32) {
    let fov = 36.0f32;
    let half_v = (fov * 0.5).to_radians();
    let tan_v = half_v.tan();
    let tan_min = tan_v.min(tan_v * aspect.max(0.2));
    let dist = g.radius / tan_min * 1.15 * zoom;
    let dir = [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        pitch.sin(),
    ];
    let c = g.center;
    let eye = [c[0] + dir[0] * dist, c[1] + dir[1] * dist, c[2] + dir[2] * dist];
    let near = (dist - g.radius * 2.5).max(g.radius * 0.05);
    let far = dist + g.radius * 3.0;
    let mvp = mul(perspective(fov, aspect, near, far), look_at(eye, c, [0.0, 0.0, 1.0]));
    // SAFETY: текущий GL-контекст.
    unsafe {
        gl.clear_color(0.048, 0.051, 0.060, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        // Фон: мягкий нейтральный градиент, без цветных засветов.
        gl.disable(glow::DEPTH_TEST);
        gl.depth_mask(false);
        gl.use_program(Some(g.bg_program));
        gl.bind_vertex_array(Some(g.bg_vao));
        gl.draw_arrays(glow::TRIANGLES, 0, 3);
        gl.depth_mask(true);
        gl.enable(glow::DEPTH_TEST);
        gl.use_program(Some(g.program));
        gl.uniform_matrix_4_f32_slice(g.u_vp.as_ref(), false, &mvp);
        gl.uniform_3_f32(g.u_cam.as_ref(), eye[0], eye[1], eye[2]);
        gl.uniform_1_i32(g.u_tex.as_ref(), 0);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_vertex_array(Some(g.vao));
        for &(first, count, tex, alpha) in &g.draws {
            match tex {
                Some(t) => {
                    gl.bind_texture(glow::TEXTURE_2D, Some(t));
                    gl.uniform_1_f32(g.u_has.as_ref(), 1.0);
                }
                None => {
                    gl.bind_texture(glow::TEXTURE_2D, Some(g.white));
                    gl.uniform_1_f32(g.u_has.as_ref(), 0.0);
                }
            }
            gl.uniform_1_f32(g.u_alpha.as_ref(), if alpha { 1.0 } else { 0.0 });
            // glow ждёт смещение в байтах, а не индекс вершины.
            gl.draw_elements(glow::TRIANGLES, count, glow::UNSIGNED_INT, first * 4);
        }
        gl.bind_vertex_array(None);
    }
}

// ------------------------------------------------------------------ приложение

struct Ctx {
    gl: Option<Gl>,
    body: String,
    assets: Assets,
    full: bool,
    parts: Vec<String>,
    exclude: Vec<String>,
}

const HOME_YAW: f32 = std::f32::consts::PI + 0.9;
const HOME_PITCH: f32 = 0.25;

struct PreviewApp {
    ctx: Arc<Mutex<Ctx>>,
    interactive: bool,
    out: PathBuf,
    frame: u32,
    shot: bool,
    yaw: f32,
    pitch: f32,
    zoom: f32,
}

impl eframe::App for PreviewApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let rect = ui.max_rect();
        let mut changed = false;
        if self.interactive {
            let resp = ui.interact(rect, egui::Id::new("orbit"), egui::Sense::drag());
            if resp.dragged() {
                let d = resp.drag_delta();
                self.yaw += d.x * 0.01;
                self.pitch = (self.pitch + d.y * 0.01).clamp(-1.45, 1.45);
                changed = true;
            }
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if scroll != 0.0 {
                self.zoom = (self.zoom * (-scroll * 0.0015).exp()).clamp(0.35, 6.0);
                changed = true;
            } else if pinch != 0.0 {
                self.zoom = (self.zoom / pinch).clamp(0.35, 6.0);
                changed = true;
            }
            ui.painter().add(egui::PaintCallback {
                rect,
                callback: Arc::new(eframe::egui_glow::CallbackFn::new({
                    let ctx = self.ctx.clone();
                    let (yaw, pitch, zoom) = (self.yaw, self.pitch, self.zoom);
                    move |info, p| {
                        let mut c = ctx.lock().unwrap();
                        if c.gl.is_none() {
                            match build_gl(p.gl(), &c.assets, &c.body, c.full, &c.parts, &c.exclude) {
                                Ok(g) => c.gl = Some(g),
                                Err(e) => eprintln!("[preview] build_gl: {e}"),
                            }
                        }
                        if let Some(g) = &c.gl {
                            let vp = info.viewport_in_pixels();
                            let aspect = vp.width_px.max(1) as f32 / vp.height_px.max(1) as f32;
                            paint(g, p.gl(), yaw, pitch, zoom, aspect);
                        }
                    }
                })),
            });
            egui::Area::new(egui::Id::new("controls"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-12.0, -12.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(egui::Color32::from_rgba_unmultiplied(14, 15, 18, 220))
                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 18)))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(6, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("−").clicked() {
                                    self.zoom = (self.zoom * 1.2).min(6.0);
                                }
                                if ui.button("+").clicked() {
                                    self.zoom = (self.zoom / 1.2).max(0.35);
                                }
                                if ui.button("Сброс").clicked() {
                                    self.yaw = HOME_YAW;
                                    self.pitch = HOME_PITCH;
                                    self.zoom = 1.0;
                                }
                            });
                        });
                });
            egui::Area::new(egui::Id::new("hint"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(12.0, -12.0))
                .show(ui.ctx(), |ui| {
                    ui.label(
                        egui::RichText::new("ЛКМ — вращение · колесо — масштаб")
                            .size(12.0)
                            .color(egui::Color32::from_rgb(150, 148, 142)),
                    );
                });
        } else {
            let ctx = self.ctx.clone();
            let aspect = rect.width() / rect.height().max(1.0);
            let (yaw, pitch, zoom) = (self.yaw, self.pitch, self.zoom);
            ui.painter().add(egui::PaintCallback {
                rect,
                callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |_info, p| {
                    let mut c = ctx.lock().unwrap();
                    if c.gl.is_none() {
                        match build_gl(p.gl(), &c.assets, &c.body, c.full, &c.parts, &c.exclude) {
                            Ok(g) => c.gl = Some(g),
                            Err(e) => eprintln!("[preview] build_gl: {e}"),
                        }
                    }
                    if let Some(g) = &c.gl {
                        paint(g, p.gl(), yaw, pitch, zoom, aspect);
                    }
                })),
            });
        }
        self.frame += 1;
        if !self.interactive && !self.shot && self.frame >= 2 {
            self.shot = true;
            let path = self.out.clone();
            let vctx = ui.ctx().clone();
            ui.ctx().request_screenshot(move |img| {
                if let Err(e) = save_png(&path, &img) {
                    eprintln!("[preview] png: {e}");
                }
                vctx.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        } else if changed {
            ui.ctx().request_repaint();
        }
    }
}

fn save_png(path: &Path, img: &egui::ColorImage) -> image::ImageResult<()> {
    let [w, h] = img.size;
    let mut rgba = vec![0u8; w * h * 4];
    for (i, c) in img.pixels.iter().enumerate() {
        rgba[i * 4] = c.r();
        rgba[i * 4 + 1] = c.g();
        rgba[i * 4 + 2] = c.b();
        rgba[i * 4 + 3] = c.a();
    }
    image::save_buffer(path, &rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8)
}

fn main() {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("ошибка: {e}");
            std::process::exit(2);
        }
    };
    let assets = match Assets::open(&args.dota) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("VPK: {e}");
            std::process::exit(3);
        }
    };
    let size = args.size as i32;
    let interactive = args.interactive;
    let out = args.out.clone();
    let body = args.model.clone();
    let full = args.full;
    let parts = args.parts.clone();
    let exclude = args.exclude.clone();
    let ctx = Arc::new(Mutex::new(Ctx { gl: None, body, assets, full, parts, exclude }));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Dota 6.84 — 3D")
            .with_inner_size(egui::vec2(size as f32, size as f32))
            .with_min_inner_size(if interactive { egui::vec2(360.0, 360.0) } else { egui::vec2(64.0, 64.0) })
            .with_position(if interactive { egui::pos2(200.0, 200.0) } else { egui::pos2(-6000.0, -6000.0) })
            .with_decorations(true)
            .with_resizable(interactive),
        depth_buffer: 24,
        multisampling: 4,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let ctx_paint = ctx.clone();
    let res = eframe::run_native(
        "preview",
        options,
        Box::new(move |cc| {
            let mut visuals = egui::Visuals::dark();
            visuals.window_fill = egui::Color32::from_rgb(15, 16, 19);
            visuals.panel_fill = egui::Color32::from_rgb(15, 16, 19);
            cc.egui_ctx.set_visuals(visuals);
            Ok(Box::new(PreviewApp {
                ctx: ctx_paint.clone(),
                interactive,
                out: out.clone(),
                frame: 0,
                shot: false,
                yaw: HOME_YAW,
                pitch: HOME_PITCH,
                zoom: 1.0,
            }))
        }),
    );
    if let Err(e) = res {
        eprintln!("eframe: {e}");
        std::process::exit(6);
    }
}