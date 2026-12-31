//! Harita motoru: karo yukleme, cizim, etiketler, konum takibi.
use crate::{camera::*, gl, line::Line, nav::{Course, Guard, Nav}, route::Route, pack::{self, Pack}, style::*, text::*, tile::{self, Tile}};
use std::{collections::{HashMap, HashSet}, ffi::{c_char, c_void}, sync::{mpsc, Arc, Condvar, Mutex}, time::Instant};

const LEVELS: [u32; 5] = [6, 8, 10, 12, 14];
const BUILDING_ZOOM: f64 = 15.2;
/// GPU'da tutulan karo ust siniri (1 GB RAM'li cihaz)
const GPU_BUDGET: usize = 48 << 20;

struct GpuChunk { vbo: u32, ibo: u32, draws: Vec<tile::Draw> }
struct GpuTile { chunks: Vec<GpuChunk>, labels: Vec<tile::Label>, bytes: usize, used: u64 }

#[derive(Default)]
struct Queue { want: Vec<u64>, busy: HashSet<u64>, stop: bool }
struct Loader { queue: Arc<(Mutex<Queue>, Condvar)>, done: mpsc::Receiver<(u64, Tile)> }

impl Loader {
    fn new(pack: Pack) -> Loader {
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        let (tx, done) = mpsc::sync_channel(8);
        let pack = Arc::new(pack);
        for _ in 0..2 {
            let (queue, tx, pack) = (queue.clone(), tx.clone(), pack.clone());
            std::thread::spawn(move || loop {
                let key = {
                    let mut q = queue.0.lock().unwrap();
                    loop {
                        if q.stop { return; }
                        if !q.want.is_empty() { break; }
                        q = queue.1.wait(q).unwrap();
                    }
                    let k = q.want.remove(0);
                    q.busy.insert(k);
                    k
                };
                // Okunamayan karo bos sayilir; harita calismaya devam eder.
                let t = pack.tile(key).ok().flatten().and_then(|d| tile::decode(&d)).unwrap_or_default();
                if tx.send((key, t)).is_err() { return; }
            });
        }
        Loader { queue, done }
    }
}
impl Drop for Loader { fn drop(&mut self) { self.queue.0.lock().unwrap().stop = true; self.queue.1.notify_all(); } }

struct Program { id: u32, m: i32, color: i32, half: i32 }
#[derive(Clone, Copy)]
struct Fix { x: f64, y: f64, bearing: f64, speed: f64, acc: f64, at: Instant }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Follow { Off = 0, North = 1, Drive = 2 }

pub struct Map {
    pub cam: Camera, pub night: bool, pub follow: Follow,
    loader: Option<Loader>, tiles: HashMap<u64, GpuTile>, frame: u64,
    ground: Program, text_prog: (u32, i32), text_vbo: u32, quad: (u32, u32), text: Text,
    /// Telefonun pusulasi; yavasken GPS yonunun yerine gecer.
    compass: Option<f64>, fix: Option<Fix>, puck: Option<(f64, f64, f64)>,
    fling: (f64, f64), target: Option<(f64, f64, f64)>, // hedef yakinlik ve sabit kalacak ekran noktasi
    pub nav: Option<Nav>, guard: Guard, course: Course, reroute: bool, routes: Vec<(Route, Line)>, picked: usize, pin: Option<(f64, f64)>, route_vbo: u32, touched: Option<Instant>,
    tilt_goal: f64, bearing_goal: Option<f64>, last: Instant, born: Instant, shown: HashSet<u64>, pub ready: bool,
}

const GROUND_VS: &str = "attribute vec2 a_pos; attribute vec2 a_n; uniform mat3 u_m; uniform float u_half;
void main(){ vec3 p=u_m*vec3(a_pos+a_n*u_half,1.0); gl_Position=vec4(p.xy,0.0,p.z); }";
const GROUND_FS: &str = "precision mediump float; uniform vec4 u_color; void main(){ gl_FragColor=u_color; }";
const TEXT_VS: &str = "attribute vec2 a_pos; attribute vec2 a_uv; attribute vec4 a_col; attribute vec4 a_halo; uniform vec2 u_px;
varying vec2 v_uv; varying vec4 v_col; varying vec4 v_halo;
void main(){ v_uv=a_uv; v_col=a_col; v_halo=a_halo; gl_Position=vec4(a_pos.x*u_px.x-1.0,1.0-a_pos.y*u_px.y,0.0,1.0); }";
const TEXT_FS: &str = "precision mediump float; uniform sampler2D u_tex; varying vec2 v_uv; varying vec4 v_col; varying vec4 v_halo;
void main(){ vec4 t=texture2D(u_tex,v_uv); vec4 c=mix(v_halo,v_col,t.r); gl_FragColor=vec4(c.rgb,c.a*t.a); }";

unsafe fn program(vs: &str, fs: &str, attrs: &[&std::ffi::CStr]) -> u32 {
    let id = gl::glCreateProgram();
    for (kind, src) in [(gl::VERTEX_SHADER, vs), (gl::FRAGMENT_SHADER, fs)] {
        let s = gl::glCreateShader(kind);
        let (p, n) = (src.as_ptr().cast::<c_char>(), src.len() as i32);
        gl::glShaderSource(s, 1, &p, &n);
        gl::glCompileShader(s);
        gl::glAttachShader(id, s);
    }
    for (i, a) in attrs.iter().enumerate() { gl::glBindAttribLocation(id, i as u32, a.as_ptr()); }
    gl::glLinkProgram(id);
    id
}
unsafe fn buffer<T>(target: u32, d: &[T], usage: u32) -> u32 {
    let mut b = 0;
    gl::glGenBuffers(1, &mut b);
    gl::glBindBuffer(target, b);
    gl::glBufferData(target, std::mem::size_of_val(d) as isize, d.as_ptr().cast(), usage);
    b
}
const WORLD: f64 = 2147483648.0;
fn int(p: (f64, f64)) -> (i32, i32) { ((p.0 * WORLD) as i32, (p.1 * WORLD) as i32) }
fn angle_diff(a: f64, b: f64) -> f64 { (b - a + 540.0).rem_euclid(360.0) - 180.0 }

impl Map {
    pub fn new() -> Map {
        let (x, y) = project(39.0, 35.2);
        let no = Program { id: 0, m: 0, color: 0, half: 0 };
        Map { cam: Camera { x, y, zoom: 5.0, bearing: 0.0, tilt: 0.0, w: 1.0, h: 1.0, density: 1.0, offset: 0.0 },
            night: false, follow: Follow::Off, loader: None, tiles: HashMap::new(), frame: 0, ground: no, text_prog: (0, 0), text_vbo: 0, quad: (0, 0),
            text: Text::new(), compass: None, fix: None, puck: None, fling: (0.0, 0.0), target: None, tilt_goal: 0.0, bearing_goal: None,
            nav: None, guard: Guard::default(), course: Course::default(), reroute: false, routes: vec![], picked: 0, pin: None, route_vbo: 0, touched: None,
            last: Instant::now(), born: Instant::now(), shown: HashSet::new(), ready: false }
    }
    pub fn open(&mut self, path: &str) -> Result<(), String> {
        let p = Pack::open(path).map_err(|e| e.to_string())?;
        self.loader = Some(Loader::new(p));
        Ok(())
    }
    /// Yeni GL baglami: eski kimlikler gecersizdir, silinmeden unutulur.
    pub unsafe fn init(&mut self, density: f64) {
        self.cam.density = density;
        self.tiles.clear();
        let id = program(GROUND_VS, GROUND_FS, &[c"a_pos", c"a_n"]);
        let u = |id, n: &std::ffi::CStr| gl::glGetUniformLocation(id, n.as_ptr());
        self.ground = Program { id, m: u(id, c"u_m"), color: u(id, c"u_color"), half: u(id, c"u_half") };
        let t = program(TEXT_VS, TEXT_FS, &[c"a_pos", c"a_uv", c"a_col", c"a_halo"]);
        self.text_prog = (t, u(t, c"u_px"));
        let e = tile::EXTENT as i16;
        let v = [(0, 0), (e, 0), (e, e), (0, e)].map(|(x, y)| tile::Vertex { x, y, nx: 0, ny: 0, pad: [0; 2] });
        self.quad = (buffer(gl::ARRAY_BUFFER, &v, gl::STATIC_DRAW), buffer(gl::ELEMENT_ARRAY_BUFFER, &[0u16, 1, 2, 0, 2, 3], gl::STATIC_DRAW));
        gl::glGenBuffers(1, &mut self.text_vbo);
        gl::glGenBuffers(1, &mut self.route_vbo);
        self.text.reset(density as f32);
        gl::glEnable(gl::BLEND);
        gl::glBlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA);
        self.ready = true;
    }
    pub fn resize(&mut self, w: i32, h: i32) {
        let first = self.cam.w <= 1.0;
        (self.cam.w, self.cam.h) = (w.max(1) as f64, h.max(1) as f64);
        // Ilk acilista Turkiye'nin tamami (yaklasik 19.5 derece) ekrana sigsin.
        if first && self.fix.is_none() { self.cam.zoom = (self.cam.w * 360.0 / 20.5 / 512.0 / self.cam.density).log2().max(3.5); }
    }

    // ---- hareket ----
    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.follow = Follow::Off;
        self.fling = (0.0, 0.0);
        self.shift(dx, dy);
    }
    fn shift(&mut self, dx: f64, dy: f64) {
        let c = (self.cam.w / 2.0, self.cam.h * 0.6);
        let (a, b) = (self.cam.to_world(c.0, c.1), self.cam.to_world(c.0 - dx, c.1 - dy));
        self.cam.x = (self.cam.x + b.0 - a.0).clamp(0.0, 1.0);
        self.cam.y = (self.cam.y + b.1 - a.1).clamp(0.0, 1.0);
    }
    pub fn fling(&mut self, vx: f64, vy: f64) { self.fling = (vx, vy); }
    fn zoom_at(&mut self, z: f64, sx: f64, sy: f64) {
        let a = self.cam.to_world(sx, sy);
        self.cam.zoom = z.clamp(3.5, 19.0);
        if self.follow == Follow::Off {
            let b = self.cam.to_world(sx, sy);
            self.cam.x += a.0 - b.0;
            self.cam.y += a.1 - b.1;
        }
    }
    pub fn pinch(&mut self, factor: f64, sx: f64, sy: f64) { self.target = None; self.touched = Some(Instant::now()); self.zoom_at(self.cam.zoom + factor.max(0.01).log2(), sx, sy); }
    pub fn rotate(&mut self, deg: f64) { if self.follow == Follow::Drive { self.follow = Follow::Off; } self.bearing_goal = None; self.cam.bearing = (self.cam.bearing + deg).rem_euclid(360.0); }
    pub fn zoom_step(&mut self, by: f64, sx: f64, sy: f64) {
        self.touched = Some(Instant::now());
        let from = self.target.map_or(self.cam.zoom, |t| t.0);
        self.target = Some(((from + by).clamp(3.5, 19.0), sx, sy));
    }
    pub fn set_follow(&mut self, f: Follow) {
        self.follow = f;
        self.fling = (0.0, 0.0);
        self.tilt_goal = if f == Follow::Drive { 45.0 } else { 0.0 };
        self.bearing_goal = if f == Follow::Drive { None } else { Some(0.0) };
        if f != Follow::Off && self.fix.is_some() {
            let z = if f == Follow::Drive { 17.0 } else { self.cam.zoom.max(15.5) };
            self.target = Some((z, self.cam.w / 2.0, self.cam.h / 2.0));
        }
    }
    pub fn north_up(&mut self) { if self.follow == Follow::Drive { self.follow = Follow::North; } self.tilt_goal = 0.0; self.bearing_goal = Some(0.0); }
    /// Aramada uzaklik icin: konum, yoksa ekran merkezi
    pub fn here(&self) -> (i32, i32) { let p = self.fix.map_or((self.cam.x, self.cam.y), |f| (f.x, f.y)); int(p) }
    /// Rota baslangici ve gidis yonu (dururken bilinmez: -1)
    pub fn origin(&self) -> Option<((i32, i32), f64)> { self.fix.map(|f| (int((f.x, f.y)), if f.speed > 2.0 { f.bearing } else { -1.0 })) }
    pub fn set_routes(&mut self, r: Vec<Route>, quiet: bool) {
        self.picked = 0;
        self.reroute = false;
        self.routes = r.into_iter().map(|r| { let l = Line::new(&r); (r, l) }).collect();
        if self.nav.is_none() && !quiet { self.fit(); }
    }
    pub fn select(&mut self, i: usize, look: bool) { if i < self.routes.len() { self.picked = i; if look { self.fit(); } } }
    /// Secili rota, soldaki panelin yaninda kalan alana sigar.
    fn fit(&mut self) {
        let Some((r, _)) = self.routes.get(self.picked) else { return };
        let (mut a, mut b) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
        for p in &r.pts { let p = (p.0 as f64 / WORLD, p.1 as f64 / WORLD); a = (a.0.min(p.0), a.1.min(p.1)); b = (b.0.max(p.0), b.1.max(p.1)); }
        self.follow = Follow::Off;
        self.fling = (0.0, 0.0);
        (self.tilt_goal, self.bearing_goal, self.target) = (0.0, Some(0.0), None);
        let d = self.cam.density;
        let wide = self.cam.w > self.cam.h;
        let (left, bottom) = if wide { (400.0 * d, 0.0) } else { (0.0, self.cam.h * 0.42) };
        let (w, h) = ((self.cam.w - left - 150.0 * d).max(80.0), (self.cam.h - bottom - 90.0 * d).max(80.0));
        let z = (w / (b.0 - a.0).max(1e-7)).min(h / (b.1 - a.1).max(1e-7)) / 512.0 / d;
        self.cam.zoom = z.log2().clamp(4.0, 16.5);
        let s = self.cam.scale();
        self.cam.bearing = 0.0;
        self.cam.x = (a.0 + b.0) / 2.0 - (left / 2.0 - 40.0 * d * wide as u8 as f64) / s;
        self.cam.y = (a.1 + b.1) / 2.0 + (bottom / 2.0) / s;
    }
    pub fn start_nav(&mut self) -> bool {
        let Some((r, _)) = self.routes.get(self.picked) else { return false };
        self.nav = Some(Nav::new(r.clone(), false));
        self.guard = Guard::default();
        let keep = self.routes.swap_remove(self.picked);
        self.routes = vec![keep];
        self.picked = 0;
        self.set_follow(Follow::Drive);
        true
    }
    pub fn clear_route(&mut self) { self.nav = None; self.reroute = false; self.routes.clear(); self.pin = None; }
    pub fn set_pin(&mut self, lat: f64, lon: f64, look: bool) {
        let p = project(lat, lon);
        self.pin = Some(p);
        if look { self.follow = Follow::Off; self.fling = (0.0, 0.0); (self.cam.x, self.cam.y) = p; self.cam.zoom = self.cam.zoom.clamp(15.0, 17.0); self.target = None; (self.tilt_goal, self.bearing_goal) = (0.0, Some(0.0)); }
    }
    pub fn nav_state(&mut self) -> String {
        let Some(n) = &mut self.nav else { return String::new() };
        let voice = std::mem::take(&mut n.voice).join(",");
        let i = n.next();
        let s = &n.route.steps[i];
        let then = n.route.steps.get(i + 1).filter(|t| t.at - s.at < 400.0).map_or(String::new(), |t| t.kind.clip());
        let road = if s.road.is_empty() { n.route.span(n.at).name.clone() } else { s.road.clone() };
        format!("{}\t{:.0}\t{}\t{}\t{:.0}\t{:.0}\t{}\t{}\t{}\t{}", s.kind.clip(), (s.at - n.at).max(0.0), road.replace(['\t', '\n'], " "), then,
            (n.route.meters - n.at).max(0.0), n.route.remaining(n.at), n.limit(), n.arrived as u8, std::mem::take(&mut self.reroute) as u8, voice)
    }
    pub fn location(&mut self, lat: f64, lon: f64, bearing: f64, speed: f64, acc: f64) {
        let (mut x, mut y) = project(lat, lon);
        let at = int((x, y));
        let mut bearing = self.course.fix(at, bearing, speed);
        let dt = self.fix.map_or(1.0, |f| f.at.elapsed().as_secs_f64());
        let now = self.born.elapsed().as_secs_f64();
        if let Some(n) = &mut self.nav {
            n.dt = dt;
            let want = n.update(at, speed, if speed > 2.0 { bearing } else { -1.0 }, acc);
            if let Some(say) = self.guard.check(want, n.snapped.is_some(), at, speed, now, dt) { self.reroute = true; if say { n.voice.push("x_yeniden".into()); } }
            // Rotadayken ok yola oturur.
            if let Some((q, b)) = n.snapped { (x, y) = (q.0 as f64 / WORLD, q.1 as f64 / WORLD); if speed > 2.0 { bearing = b; } }
        }
        // Dururken GPS yonu guvenilmez; son yon korunur.
        let old = self.fix.map(|f| f.bearing).unwrap_or(0.0);
        let bearing = if speed > 2.0 && bearing >= 0.0 { bearing } else { self.compass.unwrap_or(old) };
        let first = self.fix.is_none();
        self.fix = Some(Fix { x, y, bearing, speed: if speed > 0.7 { speed } else { 0.0 }, acc, at: Instant::now() });
        if first && self.follow != Follow::Off { let f = self.follow; self.set_follow(f); (self.cam.x, self.cam.y) = (x, y); }
    }

    pub fn heading(&mut self, deg: f64) {
        self.compass = Some(deg);
        if let Some(f) = &mut self.fix { if f.speed <= 2.0 { f.bearing = deg; } }
    }
    fn step(&mut self) -> bool {
        let dt = self.last.elapsed().as_secs_f64().min(0.1);
        self.last = Instant::now();
        let ease = |k: f64| 1.0 - (-dt * k).exp();
        let mut moving = false;
        if let Some(f) = self.fix {
            // GPS saniyede bir gelir; arada hiz ve yonle en cok 1.5 sn ilerletilir.
            let ahead = f.at.elapsed().as_secs_f64().min(1.5) * f.speed;
            let lat = unproject(f.x, f.y).0.to_radians();
            let m = 1.0 / (40_075_016.7 * lat.cos());
            let (s, c) = f.bearing.to_radians().sin_cos();
            let goal = (f.x + s * ahead * m, f.y - c * ahead * m);
            let p = self.puck.get_or_insert((f.x, f.y, f.bearing));
            let gap = (goal.0 - p.0).hypot(goal.1 - p.1) / m;
            let turn = angle_diff(p.2, f.bearing);
            if gap > 300.0 { *p = (goal.0, goal.1, f.bearing); }
            else {
                p.0 += (goal.0 - p.0) * ease(5.0);
                p.1 += (goal.1 - p.1) * ease(5.0);
                p.2 = (p.2 + turn * ease(4.0)).rem_euclid(360.0);
            }
            moving |= gap > 0.05 || turn.abs() > 0.2 || f.speed > 0.0 && f.at.elapsed().as_secs() < 3;
            if self.follow != Follow::Off {
                let k = ease(8.0);
                let p = self.puck.unwrap();
                let (dx, dy) = (p.0 - self.cam.x, p.1 - self.cam.y);
                moving |= dx.hypot(dy) * self.cam.scale() > 0.3;
                self.cam.x += dx * k;
                self.cam.y += dy * k;
                if self.follow == Follow::Drive { self.bearing_goal = Some(p.2); }
            }
        }
        if let (Some(n), Some(f), Follow::Drive) = (&self.nav, self.fix, self.follow) {
            // Hizlandikca uzaklas, donus yaklasinca yakinlas; elle ayardan sonra 10 sn dokunma.
            if self.touched.map_or(true, |t| t.elapsed().as_secs() > 10) {
                let near = n.route.steps[n.next()].at - n.at < 220.0;
                let goal = (17.2 - ((f.speed - 9.0) / 25.0).clamp(0.0, 1.0) * 1.9 + if near { 0.5 } else { 0.0 }).min(17.6);
                if (goal - self.cam.zoom).abs() > 0.05 { let z = self.cam.zoom + (goal - self.cam.zoom) * ease(0.9); let (w, h) = (self.cam.w / 2.0, self.cam.h / 2.0); self.target = None; self.zoom_at(z, w, h); moving = true; }
            }
        }
        if let Some((z, x, y)) = self.target {
            let d = z - self.cam.zoom;
            if d.abs() < 0.004 { self.zoom_at(z, x, y); self.target = None; } else { self.zoom_at(self.cam.zoom + d * ease(9.0), x, y); moving = true; }
        }
        if let Some(g) = self.bearing_goal {
            let d = angle_diff(self.cam.bearing, g);
            if d.abs() < 0.1 { self.cam.bearing = g; self.bearing_goal = None; } else { self.cam.bearing = (self.cam.bearing + d * ease(6.0)).rem_euclid(360.0); moving = true; }
        }
        let goal = if self.follow == Follow::Drive { -0.42 } else { 0.0 };
        // Uzaktan bakista egim anlamsiz
        let tilt = if self.cam.zoom < 11.5 { 0.0 } else { self.tilt_goal };
        for (v, g) in [(&mut self.cam.tilt, tilt), (&mut self.cam.offset, goal)] {
            let d = g - *v;
            if d.abs() < 0.002 { *v = g; } else { *v += d * ease(6.0); moving = true; }
        }
        if self.fling.0.hypot(self.fling.1) > 20.0 {
            let (fx, fy) = self.fling;
            self.shift(fx * dt, fy * dt);
            let k = (-dt * 4.0).exp();
            self.fling = (fx * k, fy * k);
            moving = true;
        } else { self.fling = (0.0, 0.0); }
        moving
    }

    // ---- cizim ----
    unsafe fn upload(&mut self) -> bool {
        let Some(l) = &self.loader else { return false };
        let mut any = false;
        // Kare basina az sayida yukleme: takilma olmasin.
        for _ in 0..3 {
            let Ok((key, t)) = l.done.try_recv() else { break };
            any = true;
            l.queue.0.lock().unwrap().busy.remove(&key);
            let mut bytes = t.labels.iter().map(|l| 64 + l.path.len() * 4 + l.text.len()).sum::<usize>();
            let chunks = t.chunks.into_iter().map(|c| {
                bytes += c.verts.len() * 8 + c.idx.len() * 2;
                GpuChunk { vbo: buffer(gl::ARRAY_BUFFER, &c.verts, gl::STATIC_DRAW), ibo: buffer(gl::ELEMENT_ARRAY_BUFFER, &c.idx, gl::STATIC_DRAW), draws: c.draws }
            }).collect();
            self.tiles.insert(key, GpuTile { chunks, labels: t.labels, bytes, used: self.frame });
        }
        any
    }
    unsafe fn evict(&mut self) {
        let mut total: usize = self.tiles.values().map(|t| t.bytes).sum();
        if total <= GPU_BUDGET && self.tiles.len() < 600 { return; }
        let mut old: Vec<(u64, u64)> = self.tiles.iter().filter(|(_, t)| t.used < self.frame).map(|(k, t)| (t.used, *k)).collect();
        old.sort_unstable();
        for (_, k) in old {
            if total <= GPU_BUDGET * 3 / 4 && self.tiles.len() < 450 { break; }
            let t = self.tiles.remove(&k).unwrap();
            total -= t.bytes;
            for c in &t.chunks { gl::glDeleteBuffers(2, [c.vbo, c.ibo].as_ptr()); }
        }
    }
    unsafe fn color(&self, c: u32, a: f32) { let f = |s: u32| (c >> s & 255) as f32 / 255.0; gl::glUniform4f(self.ground.color, f(16), f(8), f(0), a); }

    /// true: yeni kare gerekiyor
    pub unsafe fn draw(&mut self) -> bool {
        self.frame += 1;
        let mut more = self.step();
        more |= self.upload();
        let th = if self.night { &NIGHT } else { &DAY };
        let z = self.cam.zoom;
        gl::glViewport(0, 0, self.cam.w as i32, self.cam.h as i32);
        let f = |s: u32| (th.land >> s & 255) as f32 / 255.0;
        gl::glClearColor(f(16), f(8), f(0), 1.0);
        gl::glClear(gl::COLOR_BUFFER_BIT);

        let li = LEVELS.iter().rposition(|&l| l as f64 <= z).unwrap_or(0);
        let level = LEVELS[li];
        let visible = self.cam.tiles(level);
        // Hazir olmayan karonun yerini yuklu olan en yakin ustu doldurur.
        let (mut show, mut want): (Vec<Vec<(u32, u32)>>, Vec<u64>) = (vec![vec![]; LEVELS.len()], vec![]);
        let mut backup = vec![];
        for &(x, y) in &visible {
            let k = pack::key(level, 0, x, y);
            if self.tiles.contains_key(&k) { show[li].push((x, y)); continue; }
            want.push(k);
            for a in (0..li).rev() {
                let s = level - LEVELS[a];
                let (px, py) = (x >> s, y >> s);
                if self.tiles.contains_key(&pack::key(LEVELS[a], 0, px, py)) { if !show[a].contains(&(px, py)) { show[a].push((px, py)); } break; }
                if a + 1 == li { backup.push(pack::key(LEVELS[a], 0, px, py)); }
            }
        }
        backup.dedup();
        let buildings: Vec<(u32, u32)> = if z >= BUILDING_ZOOM { show[li].clone() } else { vec![] };
        want.extend(buildings.iter().map(|&(x, y)| pack::key(level, 1, x, y)).filter(|k| !self.tiles.contains_key(k)));
        // Once kaba ust karo: ekran bos kalmaz.
        backup.extend(want);
        if let Some(l) = &self.loader {
            let mut q = l.queue.0.lock().unwrap();
            backup.retain(|k| !q.busy.contains(k));
            more |= !backup.is_empty() || !q.busy.is_empty();
            q.want = backup;
            if !q.want.is_empty() { l.queue.1.notify_all(); }
        }

        gl::glUseProgram(self.ground.id);
        for i in 0..2 { gl::glEnableVertexAttribArray(i); }
        for i in 2..4 { gl::glDisableVertexAttribArray(i); }
        for (a, tiles) in show.iter().enumerate().filter(|(_, t)| !t.is_empty()) { self.group(th, LEVELS[a], tiles, if a == li { &buildings } else { &[] }); }
        self.route_lines();
        self.evict();

        self.text.begin();
        self.puck(th);
        self.pin_icon();
        let under = self.text.out.len();
        self.labels(th, level, &show[li]);
        // Konum oku yazilarin ustunde kalsin.
        self.text.out.rotate_left(under);
        gl::glUseProgram(self.text_prog.0);
        gl::glUniform2f(self.text_prog.1, 2.0 / self.cam.w as f32, 2.0 / self.cam.h as f32);
        gl::glBindBuffer(gl::ARRAY_BUFFER, self.text_vbo);
        let o = &self.text.out;
        gl::glBufferData(gl::ARRAY_BUFFER, std::mem::size_of_val(&o[..]) as isize, o.as_ptr().cast(), gl::STREAM_DRAW);
        for i in 0..4 { gl::glEnableVertexAttribArray(i); }
        for (i, (n, ty, norm, off)) in [(2, gl::FLOAT, 0, 0), (2, gl::FLOAT, 0, 8), (4, gl::UNSIGNED_BYTE, 1, 16), (4, gl::UNSIGNED_BYTE, 1, 20)].into_iter().enumerate() {
            gl::glVertexAttribPointer(i as u32, n, ty, norm, 24, off as *const c_void);
        }
        gl::glDrawArrays(gl::TRIANGLES, 0, o.len() as i32);
        more
    }

    unsafe fn group(&mut self, th: &Theme, level: u32, tiles: &[(u32, u32)], buildings: &[(u32, u32)]) {
        let n = (1u64 << level) as f64;
        let unit = 1.0 / n / tile::EXTENT;
        let px = (unit * self.cam.scale() / self.cam.density) as f32; // birim basina dp
        let z = self.cam.zoom as f32;
        let mats: Vec<[f32; 9]> = tiles.iter().map(|t| self.cam.matrix(t.0 as f64 / n, t.1 as f64 / n, unit).map(|v| v as f32)).collect();
        for t in tiles { if let Some(t) = self.tiles.get_mut(&pack::key(level, 0, t.0, t.1)) { t.used = self.frame; } }
        for t in buildings { if let Some(t) = self.tiles.get_mut(&pack::key(level, 1, t.0, t.1)) { t.used = self.frame; } }
        let bind = |vbo: u32, ibo: u32| {
            gl::glBindBuffer(gl::ARRAY_BUFFER, vbo);
            gl::glBindBuffer(gl::ELEMENT_ARRAY_BUFFER, ibo);
            gl::glVertexAttribPointer(0, 2, gl::SHORT, 0, 8, std::ptr::null());
            gl::glVertexAttribPointer(1, 2, gl::BYTE, 0, 8, 4 as *const c_void);
        };
        let set = |m: &[f32; 9]| gl::glUniformMatrix3fv(self.ground.m, 1, 0, m.as_ptr());
        gl::glUniform1f(self.ground.half, 0.0);
        self.color(th.land, 1.0);
        bind(self.quad.0, self.quad.1);
        for m in &mats { set(m); gl::glDrawElements(gl::TRIANGLES, 6, gl::UNSIGNED_SHORT, std::ptr::null()); }

        // Her gecis tum karolarda tamamlanir; sinirlarda yollar birbirini ezmez.
        let pass = |kind: u32, line: bool, class: u8| {
            for (t, m) in tiles.iter().zip(&mats) {
                let Some(g) = self.tiles.get(&pack::key(level, kind, t.0, t.1)) else { continue };
                let mut bound_m = false;
                for c in &g.chunks {
                    let mut bound = false;
                    for d in c.draws.iter().filter(|d| d.line == line && d.class == class) {
                        if !bound_m { set(m); bound_m = true; }
                        if !bound { bind(c.vbo, c.ibo); bound = true; }
                        gl::glDrawElements(gl::TRIANGLES, d.count as i32, gl::UNSIGNED_SHORT, (d.first as usize * 2) as *const c_void);
                    }
                }
            }
        };
        for class in 0..8u8 { self.color(th.fills[class as usize], 1.0); pass(0, false, class); }
        let half = |w: f32| gl::glUniform1f(self.ground.half, w / 2.0 / px / tile::NORMAL as f32);
        let stroke = |class: u8, color: u32, extra: f32| {
            let w = width(class, z);
            if w < 0.12 { return; }
            // 1 pikselden ince cizgi yerine saydamlik: titreme olmaz.
            self.color(color, w.min(1.0));
            half(w.max(1.0) + extra);
            pass(0, true, class);
        };
        for class in 0..6u8 { stroke(class, th.lines[class as usize], 0.0); }
        if !buildings.is_empty() {
            gl::glUniform1f(self.ground.half, 0.0);
            self.color(th.fills[8], ((z - BUILDING_ZOOM as f32) * 2.5).clamp(0.0, 1.0));
            pass(1, false, 8);
        }
        for class in 8..16u8 { if width(class, z) > 2.2 { stroke(class, th.casing[class as usize], 1.6); } }
        for class in 6..16u8 { stroke(class, th.lines[class as usize], 0.0); }
    }

    /// Secenekler gri, secili rota mavi; gecilen kisim silinir.
    unsafe fn route_lines(&mut self) {
        if self.routes.is_empty() { return; }
        let (scale, d) = (self.cam.scale(), self.cam.density);
        let radius = self.cam.w.max(self.cam.h) * if self.cam.tilt > 5.0 { 2.6 } else { 0.9 };
        let m = self.cam.matrix(self.cam.x, self.cam.y, 1.0 / scale).map(|v| v as f32);
        gl::glUniformMatrix3fv(self.ground.m, 1, 0, m.as_ptr());
        gl::glBindBuffer(gl::ARRAY_BUFFER, self.route_vbo);
        let order = (0..self.routes.len()).filter(|i| *i != self.picked).chain([self.picked]);
        for i in order {
            let main = i == self.picked;
            let (at, start) = match (&self.nav, self.puck) { (Some(n), Some(p)) if n.snapped.is_some() => (n.at + 8.0, Some(int((p.0, p.1)))), (Some(n), _) => (n.at, None), _ => (-1.0, None) };
            let mut v: Vec<[f32; 4]> = Vec::new();
            self.routes[i].1.mesh(self.cam.zoom, (self.cam.x, self.cam.y), scale, radius, at, start, &mut v);
            if v.is_empty() { continue; }
            gl::glBufferData(gl::ARRAY_BUFFER, std::mem::size_of_val(&v[..]) as isize, v.as_ptr().cast(), gl::STREAM_DRAW);
            gl::glVertexAttribPointer(0, 2, gl::FLOAT, 0, 16, std::ptr::null());
            gl::glVertexAttribPointer(1, 2, gl::FLOAT, 0, 16, 8 as *const c_void);
            let w = ((self.cam.zoom - 8.0) * 0.55 + 6.0).clamp(5.5, 11.0) * d;
            let (edge, fill) = match (main, self.night) { (true, false) => (0x1557B0, 0x3B87F5), (true, true) => (0x0E2F5E, 0x4C93FF), (false, false) => (0x8796AA, 0xB4C0CF), _ => (0x2B3648, 0x5A6A82) };
            for (c, w) in [(edge, w + 3.0 * d), (fill, w)] {
                self.color(c, 1.0);
                gl::glUniform1f(self.ground.half, (w / 2.0) as f32);
                gl::glDrawArrays(gl::TRIANGLES, 0, v.len() as i32);
            }
        }
    }
    fn pin_icon(&mut self) {
        let end = self.routes.get(self.picked).and_then(|r| r.0.pts.last()).map(|p| (p.0 as f64 / WORLD, p.1 as f64 / WORLD));
        let Some(p) = self.pin.or(end) else { return };
        let Some((x, y)) = self.cam.to_screen(p.0, p.1) else { return };
        let px = (44.0 * self.cam.density).round() as u16;
        self.text.put_rotated('\u{e55f}', px, x as f32, y as f32 - px as f32 * 0.42, (1.0, 0.0), 0.0, rgba(0xE0483E, 1.0), rgba(0xFFFFFF, 1.0));
    }

    fn puck(&mut self, th: &Theme) {
        let (Some(p), Some(f)) = (self.puck, self.fix) else { return };
        let Some((sx, sy)) = self.cam.to_screen(p.0, p.1) else { return };
        let (w, h, d) = (self.cam.w, self.cam.h, self.cam.density);
        if sx < -200.0 || sy < -200.0 || sx > w + 200.0 || sy > h + 200.0 { return; }
        let s = self.cam.scale();
        // Zemine yatik kare: yaricap ekran pikseli cinsinden, yon derece.
        let ground = |cam: &Camera, r: f64, deg: f64, dx: f64, dy: f64| {
            let (sn, cs) = deg.to_radians().sin_cos();
            [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, b): (f64, f64)| {
                let (a, b) = (a * r + dx, b * r + dy);
                let q = cam.to_screen(p.0 + (a * cs - b * sn) / s, p.1 + (a * sn + b * cs) / s).unwrap_or((sx, sy));
                (q.0 as f32, q.1 as f32)
            })
        };
        let lat = unproject(p.0, p.1).0.to_radians();
        let acc = f.acc / (40_075_016.7 * lat.cos()) * s;
        let none = [0; 4];
        let blue = 0x1A73E8;
        if acc > 26.0 * d && acc < w * 2.0 { let q = ground(&self.cam, acc, 0.0, 0.0, 0.0); self.text.put_quad(DISC, 128, q, rgba(blue, 0.12), none); }
        let q = ground(&self.cam, 27.0 * d, 0.0, 0.0, 3.0 * d);
        self.text.put_quad(DISC, 128, q, rgba(0, 0.18), none);
        let q = ground(&self.cam, 25.0 * d, 0.0, 0.0, 0.0);
        self.text.put_quad(DISC, 128, q, rgba(if th.land == NIGHT.land { 0x263244 } else { 0xFFFFFF }, 1.0), none);
        let px = (34.0 * d).round() as u16;
        let g = self.text.glyph('\u{e55d}', px);
        let q = ground(&self.cam, g.w as f64 / 2.0, p.2, 0.0, 0.0);
        self.text.put_quad('\u{e55d}', px, q, rgba(if th.land == NIGHT.land { 0x5AA2FF } else { blue }, 1.0), none);
    }

    fn labels(&mut self, th: &Theme, level: u32, tiles: &[(u32, u32)]) {
        let (z, d) = (self.cam.zoom as f32, self.cam.density as f32);
        let (w, h) = (self.cam.w, self.cam.h);
        let n = (1u64 << level) as f64;
        let unit = 1.0 / n / tile::EXTENT;
        let upx = (unit * self.cam.scale()) as f32;
        let halo = rgba(th.halo, if self.night { 0.9 } else { 0.92 });
        struct Cand<'a> { pri: i32, id: u64, l: &'a tile::Label, m: [f64; 9], sparse: bool }
        let mut cands: Vec<Cand> = Vec::new();
        for t in tiles {
            let Some(g) = self.tiles.get(&pack::key(level, 0, t.0, t.1)) else { continue };
            let m = self.cam.matrix(t.0 as f64 / n, t.1 as f64 / n, unit);
            // Adi az olan yerde (kucuk ilce, koy) isimler daha uzaktan gorunur; harita bos kalmasin.
            let sparse = level >= 14 && g.labels.iter().filter(|l| l.class >= 16).count() < 80;
            let early = if sparse { 1.9 } else { 0.0 };
            for (i, l) in g.labels.iter().enumerate() {
                let ok = match l.class {
                    0 => z < 14.5, 1 => z > 7.6 && z < 15.5, 2 => z > 11.5 && z < 16.5, 3 => z > 11.3, 4 => z > 14.2, 5 => z > 14.6,
                    16 => z > 10.0, 17..=127 => z > 18.3 - early - l.rank as f32 * 0.034,
                    // Sokak adi: cizgi yaziya yetecek kadar uzun mu?
                    128..=159 => z > 14.0 && l.rank as f32 * 64.0 * upx > l.text.len() as f32 * 5.5 * d,
                    _ => z > 7.5 && (l.class - 160 >= 14 || z > 9.5) && l.rank as f32 * 64.0 * upx > 60.0 * d,
                };
                if !ok { continue; }
                let mid = l.path[l.path.len() / 2];
                let Some(s) = apply(&m, mid.0 as f64, mid.1 as f64, w, h) else { continue };
                if s.0 < -50.0 || s.1 < -50.0 || s.0 > w + 50.0 || s.1 > h + 50.0 { continue; }
                let id = pack::key(level, 0, t.0, t.1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ i as u64;
                let base = match l.class { 0 => 2000, 1 => 1500, 2 => 900, 3 => 700, 4 => 500, 5 => 100, 16..=127 => 250, 160.. => 600, _ => 400 + (l.class as i32 - 128) * 10 };
                // Gorunen etikete kucuk oncelik: harita kayarken yazilar titremez.
                cands.push(Cand { pri: base + l.rank as i32 + if self.shown.contains(&id) { 120 } else { 0 }, id, l, m, sparse });
            }
        }
        cands.sort_by(|a, b| b.pri.cmp(&a.pri).then(a.id.cmp(&b.id)));
        let mut boxes: Vec<[f32; 4]> = Vec::new();
        if let Some((x, y)) = self.puck.and_then(|p| self.cam.to_screen(p.0, p.1)) { let r = 28.0 * d; boxes.push([x as f32 - r, y as f32 - r, x as f32 + r, y as f32 + r]); }
        let mut names: Vec<(&str, f32, f32)> = Vec::new();
        let mut shown = HashSet::new();
        let hit = |b: &[[f32; 4]], q: &[f32; 4]| b.iter().any(|a| a[0] < q[2] && q[0] < a[2] && a[1] < q[3] && q[1] < a[3]);
        for c in cands.iter().take(700) {
            if shown.len() >= 110 { break; }
            let l = c.l;
            let mid = l.path[l.path.len() / 2];
            let Some((sx, sy)) = apply(&c.m, mid.0 as f64, mid.1 as f64, w, h) else { continue };
            let (sx, sy) = (sx as f32, sy as f32);
            let near = |names: &[(&str, f32, f32)], r: f32| names.iter().any(|n| n.0 == l.text && (n.1 - sx).hypot(n.2 - sy) < r * d);
            let pad = 4.0 * d;
            if l.class < 16 {
                let size = match l.class { 0 => 15.0 + (z - 6.0).clamp(0.0, 6.0) + (l.rank as f32 - 180.0).clamp(0.0, 60.0) * 0.06, 1 => 14.0 + (z - 9.0).clamp(0.0, 4.0) * 0.8, 2 => 14.0, 3 => 13.5, 4 => 13.0, _ => 12.0 };
                let px = (size * d).round() as u16;
                if near(&names, 200.0) { continue; }
                let tw = self.text.measure(&l.text, px);
                let b = [sx - tw / 2.0 - pad, sy - px as f32 * 0.7 - pad, sx + tw / 2.0 + pad, sy + px as f32 * 0.45 + pad];
                if hit(&boxes, &b) { continue; }
                boxes.push(b);
                let col = if l.class <= 1 { th.text } else { th.street };
                self.text.put(&l.text, px, sx - tw / 2.0, sy + px as f32 * 0.35, rgba(col, 1.0), halo);
            } else if l.class < 128 {
                let (icon, color) = poi(l.class);
                let (r, px) = (10.0 * d, (12.0 * d).round() as u16);
                let named = z > 16.0 || c.sparse || l.class == 16;
                let tw = if named { self.text.measure(&l.text, px) } else { 0.0 };
                let mut b = [sx - r, sy - r, sx + r, sy + r];
                if hit(&boxes, &b) { continue; }
                if named {
                    let t = [sx - tw / 2.0, sy + r, sx + tw / 2.0, sy + r + px as f32 * 1.35];
                    if hit(&boxes, &t) { continue; }
                    b = [b[0].min(t[0]) - pad, b[1] - pad, b[2].max(t[2]) + pad, t[3] + pad];
                }
                boxes.push(b);
                let disc = (20.0 * d).round() as u16;
                self.text.put_rotated(DISC, disc + (2.0 * d) as u16, sx, sy, (1.0, 0.0), 0.0, halo, [0; 4]);
                self.text.put_rotated(DISC, disc, sx, sy, (1.0, 0.0), 0.0, rgba(color, 1.0), [0; 4]);
                self.text.put_rotated(icon, (13.0 * d).round() as u16, sx, sy, (1.0, 0.0), 0.0, rgba(0xFFFFFF, 1.0), rgba(color, 0.0));
                if named { self.text.put(&l.text, px, sx - tw / 2.0, sy + r + px as f32, rgba(if self.night { th.street } else { shade(color) }, 1.0), halo); }
            } else if l.class >= 160 {
                if near(&names, 260.0) { continue; }
                let px = (11.5 * d).round() as u16;
                let tw = self.text.measure(&l.text, px);
                let (bw, bh) = (tw + 12.0 * d, 18.0 * d);
                let b = [sx - bw / 2.0 - pad, sy - bh / 2.0 - pad, sx + bw / 2.0 + pad, sy + bh / 2.0 + pad];
                if hit(&boxes, &b) { continue; }
                boxes.push(b);
                // Turkiye tabelalari: otoyol yesil, devlet yolu mavi
                let col = if l.class - 160 == 15 { 0x1E8E4E } else { 0x2B62B5 };
                self.text.pill(sx, sy, bw + 2.0 * d, bh + 2.0 * d, rgba(0xFFFFFF, if self.night { 0.55 } else { 1.0 }));
                self.text.pill(sx, sy, bw, bh, rgba(col, 1.0));
                self.text.put(&l.text, px, sx - tw / 2.0, sy + px as f32 * 0.35, rgba(0xFFFFFF, 1.0), rgba(col, 0.0));
            } else {
                if near(&names, 240.0) { continue; }
                let water = l.class == 129;
                let px = ((if l.class >= 138 { 13.0 } else { 11.5 } + (z - 16.0).clamp(0.0, 2.0)) * d).round() as u16;
                let path: Vec<(f32, f32)> = l.path.iter().filter_map(|p| apply(&c.m, p.0 as f64, p.1 as f64, w, h)).map(|p| (p.0 as f32, p.1 as f32)).collect();
                if path.len() != l.path.len() { continue; }
                let Some(g) = along(&mut self.text, &path, &l.text, px) else { continue };
                let q: Vec<[f32; 4]> = g.iter().map(|&(_, x, y, _)| { let r = px as f32 * 0.6; [x - r, y - r, x + r, y + r] }).collect();
                if q.iter().any(|q| hit(&boxes, q)) { continue; }
                boxes.extend(q);
                let col = rgba(if water { th.water_text } else { th.street }, 1.0);
                for (ch, x, y, dir) in g { self.text.put_rotated(ch, px, x, y, dir, px as f32 * 0.35, col, halo); }
            }
            shown.insert(c.id);
            names.push((&l.text, sx, sy));
        }
        self.shown = shown;
    }
    pub fn state(&self) -> String {
        format!("{};{:.1};{:.2};{}", self.follow as u8, self.cam.bearing, self.cam.zoom, self.fix.is_some() as u8)
    }
}

/// Harfleri cizginin ortasina dizer; keskin donemecte vazgecer.
fn along(t: &mut Text, p: &[(f32, f32)], s: &str, px: u16) -> Option<Vec<(char, f32, f32, (f32, f32))>> {
    let seg = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
    let total: f32 = p.windows(2).map(|w| seg(w[0], w[1])).sum();
    let tw = t.measure(s, px);
    if total < tw * 1.1 { return None; }
    let at = |mut d: f32| {
        for w in p.windows(2) {
            let l = seg(w[0], w[1]);
            if d <= l && l > 0.0 { let k = d / l; return ((w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k), ((w[1].0 - w[0].0) / l, (w[1].1 - w[0].1) / l)); }
            d -= l;
        }
        (p[p.len() - 1], (1.0, 0.0))
    };
    let start = (total - tw) / 2.0;
    let flip = at(start + tw).0 .0 < at(start).0 .0;
    let mut out = Vec::with_capacity(s.len());
    let mut x = start;
    let mut prev: Option<(f32, f32)> = None;
    for c in s.chars() {
        let a = t.glyph(c, px).adv;
        let m = x + a / 2.0;
        let (q, mut dir) = at(if flip { total - m } else { m });
        if flip { dir = (-dir.0, -dir.1); }
        if prev.is_some_and(|d| d.0 * dir.0 + d.1 * dir.1 < 0.85) { return None; }
        prev = Some(dir);
        if c != ' ' { out.push((c, q.0, q.1, dir)); }
        x += a;
    }
    Some(out)
}
fn shade(c: u32) -> u32 { let f = |s: u32| ((c >> s & 255) * 7 / 10) << s; f(16) | f(8) | f(0) }
fn poi(c: u8) -> (char, u32) {
    match c {
        16 => ('\u{e53d}', 0x5B6FB5), 17 => ('\u{e546}', 0x2F7DE1), 18 => ('\u{e548}', 0xE0483E), 19 => ('\u{e550}', 0xE0483E), 20 => ('\u{e54f}', 0x3E6FD0),
        21 => ('\u{eab2}', 0x3F8F6B), 22 => ('\u{e80c}', 0x8A6D4B), 23 => ('\u{e56c}', 0xF08A24), 24 => ('\u{e541}', 0xB9743A), 25 => ('\u{e84f}', 0x5E7387),
        26 => ('\u{ef56}', 0x35528F), 27 => ('\u{e530}', 0x2F7DE1), 28 => ('\u{e56d}', 0x1FA463), 29 => ('\u{e564}', 0x7D6B52), 30 => ('\u{e53a}', 0xC2549D),
        31 => ('\u{ea36}', 0x8559B8), 32 => ('\u{e8cc}', 0x2F7DE1), 34 => ('\u{e7f1}', 0x5E7387), 35 => ('\u{ea63}', 0x3F9B57), _ => ('\u{e8d1}', 0x6C8AA8),
    }
}
