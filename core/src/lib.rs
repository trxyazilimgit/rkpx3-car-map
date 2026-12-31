//! JNI koprusu. Tum islevler GL is parcacigindan cagrilir; `state` haric.
#![allow(clippy::missing_safety_doc)]
mod camera;
pub mod data;
pub mod nav;
pub mod route;
pub mod search;
#[cfg(target_os = "android")] mod gl;
mod line;
#[cfg(target_os = "android")] mod map;
#[cfg(target_os = "android")] mod pack;
#[cfg(target_os = "android")] mod style;
#[cfg(target_os = "android")] mod text;
mod net;
mod tile;

#[cfg(target_os = "android")]
mod jni {
    use crate::{camera::unproject, data, gl, map::{Follow, Map}, nav::Nav, route::{Pt, Route, Router}, search::Search};
    use std::{ffi::{c_char, c_void, CStr, CString}, sync::{Arc, Mutex}};

    type Env = *mut *const *const c_void;
    type Obj = *mut c_void;
    static MAP: Mutex<Option<Map>> = Mutex::new(None);

    /// Arama ve rota harita kilidini tutmadan, arka planda calisir.
    static ENGINE: Mutex<Option<Arc<(Search, Router)>>> = Mutex::new(None);
    const W: f64 = 2147483648.0;
    fn engine() -> Option<Arc<(Search, Router)>> { ENGINE.lock().unwrap_or_else(|e| e.into_inner()).clone() }
    fn point(lat: f64, lon: f64) -> Pt { let p = crate::camera::project(lat, lon); ((p.0 * W) as i32, (p.1 * W) as i32) }
    fn latlon(p: Pt) -> (f64, f64) { unproject(p.0 as f64 / W, p.1 as f64 / W) }
    fn load(path: &str) -> Result<(), String> {
        let s = data::section(path, 0).map_err(|e| e.to_string())?.ok_or("harita dosyası eksik veya eski")?;
        let e = Arc::new((Search::new(s), Router::open(path).map_err(|e| e.to_string())?));
        *ENGINE.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
        Ok(())
    }
    fn clean(s: &str) -> String { s.replace(['\t', '\n'], " ") }
    fn summary(r: &Route) -> String {
        // En uzun surulen yol, rotayi tarif eder.
        let mut len: std::collections::HashMap<&str, f64> = Default::default();
        for (i, s) in r.spans.iter().enumerate() { if !s.name.is_empty() { *len.entry(&s.name).or_default() += r.spans.get(i + 1).map_or(r.meters, |n| n.at) - s.at; } }
        let via = len.into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or("", |v| v.0);
        format!("{:.0}\t{:.0}\t{}\t{}\t{}\t{}", r.meters, r.seconds, r.toll as u8, r.ferry as u8, r.cams.len(), clean(via))
    }

    fn with<R>(f: impl FnOnce(&mut Map) -> R) -> R {
        let mut g = MAP.lock().unwrap_or_else(|e| e.into_inner());
        f(g.get_or_insert_with(Map::new))
    }
    unsafe fn out(env: Env, s: &str) -> Obj {
        let c = CString::new(s.replace('\0', "")).unwrap_or_default();
        let f: extern "system" fn(Env, *const c_char) -> Obj = std::mem::transmute(*(*env).add(167)); // NewStringUTF
        f(env, c.as_ptr())
    }
    unsafe fn input(env: Env, s: Obj) -> String {
        if s.is_null() { return String::new(); }
        let get: extern "system" fn(Env, Obj, *mut u8) -> *const c_char = std::mem::transmute(*(*env).add(169));
        let free: extern "system" fn(Env, Obj, *const c_char) = std::mem::transmute(*(*env).add(170));
        let p = get(env, s, std::ptr::null_mut());
        if p.is_null() { return String::new(); }
        let r = CStr::from_ptr(p).to_string_lossy().into_owned();
        free(env, s, p);
        r
    }
    #[cfg(not(target_arch = "x86"))]
    #[inline(always)]
    fn aligned<R>(f: impl FnOnce() -> R) -> R { f() }
    /// Yalniz x86 emulatoru: Android 4.4 yigini 16 bayta hizalamadan cagirir, SSE komutlari coker.
    #[cfg(target_arch = "x86")]
    #[inline(always)]
    fn aligned<R>(f: impl FnOnce() -> R) -> R {
        unsafe extern "C" fn run<F: FnOnce() -> R, R>(d: *mut (Option<F>, Option<R>)) { let d = &mut *d; d.1 = d.0.take().map(|f| f()); }
        fn of<F: FnOnce() -> R, R>(_: &(Option<F>, Option<R>)) -> unsafe extern "C" fn(*mut (Option<F>, Option<R>)) { run::<F, R> }
        let mut d = (Some(f), None);
        let g = of(&d);
        unsafe { std::arch::asm!("mov edi, esp", "and esp, -16", "sub esp, 16", "mov [esp], ecx", "call eax", "mov esp, edi", in("eax") g, in("ecx") &mut d, out("edi") _, clobber_abi("C")); }
        d.1.unwrap()
    }
    macro_rules! export { ($($name:ident($env:ident $(, $a:ident: $t:ty)*) $(-> $r:ty)? $b:block)*) => { $(
        #[no_mangle] pub unsafe extern "system" fn $name($env: Env, _: Obj $(, $a: $t)*) $(-> $r)? { let _ = $env; aligned(move || $b) }
    )* } }
    export! {
        Java_com_carharita_app_Native_open(env, path: Obj) -> Obj { let p = input(env, path); let r = load(&p).and_then(|_| with(|m| m.open(&p))); out(env, r.err().as_deref().unwrap_or("")) }
        Java_com_carharita_app_Native_init(env, density: f32) { with(|m| m.init(density as f64)) }
        Java_com_carharita_app_Native_resize(env, w: i32, h: i32) { with(|m| m.resize(w, h)) }
        Java_com_carharita_app_Native_draw(env) -> u8 { with(|m| m.ready && m.draw()) as u8 }
        Java_com_carharita_app_Native_pan(env, dx: f32, dy: f32) { with(|m| m.pan(dx as f64, dy as f64)) }
        Java_com_carharita_app_Native_fling(env, vx: f32, vy: f32) { with(|m| m.fling(vx as f64, vy as f64)) }
        Java_com_carharita_app_Native_pinch(env, f: f32, x: f32, y: f32) { with(|m| m.pinch(f as f64, x as f64, y as f64)) }
        Java_com_carharita_app_Native_rotate(env, deg: f32) { with(|m| m.rotate(deg as f64)) }
        Java_com_carharita_app_Native_zoomStep(env, by: f32, x: f32, y: f32) { with(|m| m.zoom_step(by as f64, x as f64, y as f64)) }
        Java_com_carharita_app_Native_follow(env, mode: i32) { with(|m| m.set_follow(match mode { 1 => Follow::North, 2 => Follow::Drive, _ => Follow::Off })) }
        Java_com_carharita_app_Native_northUp(env) { with(|m| m.north_up()) }
        Java_com_carharita_app_Native_night(env, on: u8) { with(|m| m.night = on != 0) }
        Java_com_carharita_app_Native_location(env, lat: f64, lon: f64, bearing: f32, speed: f32, acc: f32) { with(|m| m.location(lat, lon, bearing as f64, speed as f64, acc as f64)) }
        Java_com_carharita_app_Native_state(env) -> Obj { let s = with(|m| m.state()); out(env, &s) }
        // Ag islevleri harita kilidini almaz; indirme surerken harita akici kalir.
        Java_com_carharita_app_Native_text(env, url: Obj) -> Obj { let u = input(env, url); let s = crate::net::text(&u).unwrap_or_else(|e| format!("!{e}")); out(env, &s) }
        Java_com_carharita_app_Native_fetch(env, url: Obj, path: Obj, size: i64, sha: Obj) -> Obj {
            let (u, p, h) = (input(env, url), input(env, path), input(env, sha));
            out(env, crate::net::fetch(&u, &p, size as u64, &h).err().as_deref().unwrap_or(""))
        }
        Java_com_carharita_app_Native_progress(env) -> i64 { crate::net::DONE.load(std::sync::atomic::Ordering::Relaxed) as i64 }
        Java_com_carharita_app_Native_cancel(env) { crate::net::CANCEL.store(true, std::sync::atomic::Ordering::Relaxed) }
        // ad, yer, sinif, enlem, boylam, metre
        Java_com_carharita_app_Native_find(env, query: Obj) -> Obj {
            let q = input(env, query);
            let near = with(|m| m.here());
            let l = engine().map(|e| e.0.find(&q, near, 25)).unwrap_or_default();
            out(env, &l.iter().map(|h| { let p = latlon(h.pos); format!("{}\t{}\t{}\t{:.6}\t{:.6}\t{:.0}", clean(&h.name), clean(&h.place), h.class, p.0, p.1, h.meters) }).collect::<Vec<_>>().join("\n"))
        }
        Java_com_carharita_app_Native_route(env, lat: f64, lon: f64, free: u8, quiet: u8) -> Obj {
            let Some((from, heading)) = with(|m| m.origin()) else { return out(env, "!Konum bekleniyor") };
            let l = engine().map(|e| e.1.find(from, point(lat, lon), heading, free != 0, 3)).unwrap_or_default();
            if l.is_empty() { return out(env, "!Uygun rota bulunamadı"); }
            let s = l.iter().map(summary).collect::<Vec<_>>().join("\n");
            with(|m| m.set_routes(l, quiet != 0));
            out(env, &s)
        }
        // Surus sirasinda yeniden hesaplama
        Java_com_carharita_app_Native_reroute(env, lat: f64, lon: f64, free: u8) -> u8 {
            let Some((from, heading)) = with(|m| m.origin()) else { return 0 };
            let Some(r) = engine().and_then(|e| e.1.onward(from, point(lat, lon), heading, free != 0)) else { return 0 };
            with(|m| if m.nav.as_ref().is_some_and(|n| !n.arrived) { m.set_routes(vec![r.clone()], true); m.nav = Some(Nav::new(r, true)); 1 } else { 0 })
        }
        Java_com_carharita_app_Native_selectRoute(env, i: i32, look: u8) { with(|m| m.select(i as usize, look != 0)) }
        Java_com_carharita_app_Native_heading(env, deg: f32) { with(|m| m.heading(deg as f64)) }
        Java_com_carharita_app_Native_startNav(env) -> u8 { with(|m| m.start_nav()) as u8 }
        Java_com_carharita_app_Native_clearRoute(env) { with(|m| m.clear_route()) }
        Java_com_carharita_app_Native_pin(env, lat: f64, lon: f64, look: u8) { with(|m| m.set_pin(lat, lon, look != 0)) }
        // Uzun basilan nokta: enlem;boylam
        Java_com_carharita_app_Native_pick(env, x: f32, y: f32) -> Obj { let p = with(|m| { let w = m.cam.to_world(x as f64, y as f64); unproject(w.0, w.1) }); out(env, &format!("{:.6};{:.6}", p.0, p.1)) }
        // adim, metre, yol, sonraki adim, kalan metre, kalan sn, hiz siniri, vardi, yeniden hesapla, sesler
        Java_com_carharita_app_Native_navState(env) -> Obj { let s = with(|m| m.nav_state()); out(env, &s) }
        Java_com_carharita_app_Native_gpu(env) -> Obj {
            let t = |n| { let p = gl::glGetString(n); if p.is_null() { "?".into() } else { CStr::from_ptr(p.cast()).to_string_lossy() } };
            out(env, &format!("{} / {}", t(gl::RENDERER), t(gl::VERSION)))
        }
    }
}
