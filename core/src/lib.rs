//! JNI koprusu. Tum islevler GL is parcacigindan cagrilir; `state` haric.
#![allow(clippy::missing_safety_doc)]
mod camera;
#[cfg(target_os = "android")] mod gl;
#[cfg(target_os = "android")] mod map;
#[cfg(target_os = "android")] mod pack;
#[cfg(target_os = "android")] mod style;
#[cfg(target_os = "android")] mod text;
mod net;
mod tile;

#[cfg(target_os = "android")]
mod jni {
    use crate::{gl, map::{Follow, Map}};
    use std::{ffi::{c_char, c_void, CStr, CString}, sync::Mutex};

    type Env = *mut *const *const c_void;
    type Obj = *mut c_void;
    static MAP: Mutex<Option<Map>> = Mutex::new(None);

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
    macro_rules! export { ($($name:ident($env:ident $(, $a:ident: $t:ty)*) $(-> $r:ty)? $b:block)*) => { $(
        #[no_mangle] pub unsafe extern "system" fn $name($env: Env, _: Obj $(, $a: $t)*) $(-> $r)? { let _ = $env; $b }
    )* } }
    export! {
        Java_com_carharita_app_Native_open(env, path: Obj) -> Obj { let p = input(env, path); let r = with(|m| m.open(&p)); out(env, r.err().as_deref().unwrap_or("")) }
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
        Java_com_carharita_app_Native_gpu(env) -> Obj {
            let t = |n| { let p = gl::glGetString(n); if p.is_null() { "?".into() } else { CStr::from_ptr(p.cast()).to_string_lossy() } };
            out(env, &format!("{} / {}", t(gl::RENDERER), t(gl::VERSION)))
        }
    }
}
