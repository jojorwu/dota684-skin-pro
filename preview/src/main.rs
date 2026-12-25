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
}

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        dota: PathBuf::from(r"D:\games\dota classik\dotaclassic684\dota"),
        model: String::new(),
        out: PathBuf::from("preview.png"),
        size: 512,
        interactive: false,
        full: false,
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dota" => a.dota = it.next().ok_or("--dota <папка>")?.into(),
            "--model" => a.model = it.next().ok_or("--model <путь.mdl>")?.into(),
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
void main() {
    v_nrm = a_nrm;
    v_uv = a_uv;
    gl_Position = u_vp * vec4(a_pos, 1.0);
}"#;

const FS: &str = r#"#version 330 core
uniform sampler2D u_tex;
uniform float u_has;
in vec3 v_nrm;
in vec2 v_uv;
out vec4 o_color;
void main() {
    vec4 c = u_has > 0.5 ? texture(u_tex, v_uv) : vec4(0.75, 0.75, 0.78, 1.0);
    if (c.a < 0.35) discard;
    vec3 n = normalize(v_nrm);
    vec3 L = normalize(vec3(0.35, 0.45, 0.85));
    float diff = clamp(dot(n, L) * 0.5 + 0.5, 0.0, 1.0);
    vec3 col = c.rgb * (0.32 + 0.78 * diff);
    o_color = vec4(col, 1.0);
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
fn resolve_vtf(assets: &Assets, name: &str) -> Option<Vec<u8>> {
    if let Some(d) = assets.read(&format!("materials/{name}.vtf")) {
        return Some(d);
    }
    let vmt = assets.read(&format!("materials/{name}.vmt"))?;
    let v = vmt::parse(&String::from_utf8_lossy(&vmt))?;
    let bt = v.keys.get("$basetexture")?;
    let p = bt.trim().trim_matches('"');
    let p = p.strip_prefix("materials/").unwrap_or(p);
    assets
        .read(&format!("materials/{p}.vtf"))
        .or_else(|| assets.read(&format!("{p}.vtf")))
}
fn load_texture(gl: &glow::Context, assets: &Assets, name: &str) -> Option<glow::Texture> {
    resolve_vtf(assets, name)
        .and_then(|d| vtf::parse(&d).ok())
        .and_then(|t| upload(gl, &t).ok())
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

/// Собирает героя: тело + соседние модели, склеенные по костям в rest-позе.
fn build_hero(assets: &Assets, body_path: &str, full: bool) -> Result<Hero, String> {
    let body_stem = body_path.strip_suffix(".mdl").unwrap_or(body_path);
    let (bm, bv, bx) = read3(assets, body_stem)?;
    let body = mdl::load(&bm, &bv, &bx, 0, 0).map_err(|e| e.to_string())?;
    let body_sk = anim::Skeleton::parse(&bm).map_err(|e| e.to_string())?;
    let body_world = body_sk.world(&body_sk.rest());
    let mut yup = mdl::y_up(&body);

    // Соседние .mdl в папке героя (оружие/волосы/броня) — кроме тела.
    let folder = match body_stem.rfind('/') {
        Some(i) => &body_stem[..i + 1],
        None => "",
    };
    let mut parts: Vec<(String, bool)> = vec![(body_stem.to_string(), true)];
    for p in assets.list(folder, ".mdl") {
        if full && p != format!("{body_stem}.mdl") {
            parts.push((p.strip_suffix(".mdl").unwrap_or(&p).to_string(), false));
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
    for (stem, is_body) in parts {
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
        // Крепление имеет смысл только если кость части совпадает с костью тела.
        let matched = sk.bones.iter().filter(|b| body_sk.bones.iter().any(|bb| bb.name == b.name)).count();
        if !is_body && matched < 3 {
            continue;
        }
        // Кость части -> кость тела по имени (для тела — сама себе).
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
        for mesh in &model.meshes {
            let name = model.textures.get(mesh.texture).cloned().unwrap_or_default();
            if name.starts_with("dev/") {
                continue;
            }
            let base = hero.verts.len() as u32;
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
                if is_body {
                    for k in 0..3 {
                        blo[k] = blo[k].min(p[k]);
                        bhi[k] = bhi[k].max(p[k]);
                    }
                }
                hero.verts.push([p[0], p[1], p[2], n[0], n[1], n[2], vt.uv[0], vt.uv[1]]);
            }
            for &i in &mesh.indices {
                hero.indices.push(base + i);
            }
            hero.draws.push(Draw {
                first: base as i32,
                count: mesh.indices.len() as i32,
                texname: name,
            });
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
    eprintln!("[dbg] verts={} draws={} center={:?} radius={}", hero.verts.len(), hero.draws.len(), hero.center, hero.radius);
    Ok(hero)
}

// ------------------------------------------------------------------ GL-сборка

struct Gl {
    program: glow::Program,
    vao: glow::VertexArray,
    draws: Vec<(i32, i32, Option<glow::Texture>)>,
    white: glow::Texture,
    u_vp: glow::UniformLocation,
    u_tex: glow::UniformLocation,
    u_has: glow::UniformLocation,
    center: [f32; 3],
    radius: f32,
}

fn build_gl(gl: &glow::Context, assets: &Assets, body_path: &str, solo: bool) -> Result<Gl, String> {
    let hero = build_hero(assets, body_path, solo)?;
    let program = program(gl, VS, FS)?;
    let mut cache: HashMap<String, Option<glow::Texture>> = HashMap::new();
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
        draws.push((d.first, d.count, tex));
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
        let u_vp = gl.get_uniform_location(program, "u_vp").unwrap();
        let u_tex = gl.get_uniform_location(program, "u_tex").unwrap();
        let u_has = gl.get_uniform_location(program, "u_has").unwrap();
        let white = white_tex(gl);
        Ok(Gl { program, vao, draws, white, u_vp, u_tex, u_has, center: hero.center, radius: hero.radius })
    }
}

fn paint(g: &Gl, gl: &glow::Context, yaw: f32, pitch: f32, zoom: f32) {
    let dist = g.radius * zoom;
    let dir = [
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        pitch.sin(),
    ];
    let c = g.center;
    let eye = [c[0] + dir[0] * dist, c[1] + dir[1] * dist, c[2] + dir[2] * dist];
    let near = (dist - g.radius * 2.0).max(0.01);
    let far = dist + g.radius * 3.0;
    let mvp = mul(perspective(40.0, 1.0, near, far), look_at(eye, c, [0.0, 0.0, 1.0]));
    // SAFETY: текущий GL-контекст.
    unsafe {
        gl.clear_color(0.09, 0.09, 0.10, 1.0);
        gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        gl.enable(glow::DEPTH_TEST);
        gl.use_program(Some(g.program));
        gl.uniform_matrix_4_f32_slice(Some(&g.u_vp), false, &mvp);
        gl.uniform_1_i32(Some(&g.u_tex), 0);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_vertex_array(Some(g.vao));
        for &(first, count, tex) in &g.draws {
            match tex {
                Some(t) => {
                    gl.bind_texture(glow::TEXTURE_2D, Some(t));
                    gl.uniform_1_f32(Some(&g.u_has), 1.0);
                }
                None => {
                    gl.bind_texture(glow::TEXTURE_2D, Some(g.white));
                    gl.uniform_1_f32(Some(&g.u_has), 0.0);
                }
            }
            gl.draw_elements(glow::TRIANGLES, count, glow::UNSIGNED_INT, first);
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
}

struct PreviewApp {
    ctx: Arc<Mutex<Ctx>>,
    interactive: bool,
    out: PathBuf,
    frame: u32,
    yaw: f32,
    pitch: f32,
    zoom: f32,
}

impl eframe::App for PreviewApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let rect = ui.max_rect();
        ui.horizontal(|ui| {
            if ui.button("−").clicked() {
                self.zoom = (self.zoom * 1.25).min(40.0);
            }
            if ui.button("+").clicked() {
                self.zoom = (self.zoom * 0.8).max(0.6);
            }
            ui.label(format!("zoom {:.1}", self.zoom));
        });
        let orbit = egui::Rect::from_min_max(egui::pos2(rect.min.x, ui.cursor().min.y), rect.max);
        if self.interactive {
            let resp = ui.interact(orbit, egui::Id::new("orbit"), egui::Sense::drag());
            if resp.dragged() {
                let d = resp.drag_delta();
                self.yaw += d.x * 0.01;
                self.pitch = (self.pitch + d.y * 0.01).clamp(-1.45, 1.45);
            }
            let scroll = ui.input(|i| i.zoom_delta());
            if scroll != 0.0 {
                self.zoom = (self.zoom * (1.0 - scroll * 0.1)).clamp(0.6, 40.0);
            }
            ui.ctx().request_repaint();
        }
        let ctx = self.ctx.clone();
        let (yaw, pitch, zoom) = (self.yaw, self.pitch, self.zoom);
        ui.painter().add(egui::PaintCallback {
            rect: orbit,
            callback: Arc::new(eframe::egui_glow::CallbackFn::new(move |_info, p| {
                let mut c = ctx.lock().unwrap();
                if c.gl.is_none() {
                    match build_gl(p.gl(), &c.assets, &c.body, c.full) {
                        Ok(g) => c.gl = Some(g),
                        Err(e) => eprintln!("[preview] build_gl: {e}"),
                    }
                }
                if let Some(g) = &c.gl {
                    paint(g, p.gl(), yaw, pitch, zoom);
                }
            })),
        });
        self.frame += 1;
        if !self.interactive && self.frame >= 2 {
            let path = self.out.clone();
            let vctx = ui.ctx().clone();
            ui.ctx().request_screenshot(move |img| {
                if let Err(e) = save_png(&path, &img) {
                    eprintln!("[preview] png: {e}");
                }
                vctx.send_viewport_cmd(egui::ViewportCommand::Close);
            });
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
    let ctx = Arc::new(Mutex::new(Ctx { gl: None, body, assets, full }));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(egui::vec2(size as f32, size as f32))
            .with_position(if interactive { egui::pos2(200.0, 200.0) } else { egui::pos2(-6000.0, -6000.0) })
            .with_decorations(true)
            .with_resizable(interactive),
        depth_buffer: 24,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let ctx_paint = ctx.clone();
    let res = eframe::run_native(
        "preview",
        options,
        Box::new(move |_| Ok(Box::new(PreviewApp {
            ctx: ctx_paint.clone(),
            interactive,
            out: out.clone(),
            frame: 0,
            yaw: std::f32::consts::PI + 0.9,
            pitch: 0.25,
            zoom: 3.2,
        }))),
    );
    if let Err(e) = res {
        eprintln!("eframe: {e}");
        std::process::exit(6);
    }
}