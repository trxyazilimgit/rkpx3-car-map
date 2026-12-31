//! Kullandigimiz OpenGL ES 2.0 islevleri.
use std::ffi::{c_char, c_void};

pub const COLOR_BUFFER_BIT: u32 = 0x4000;
pub const TRIANGLES: u32 = 4;
pub const FLOAT: u32 = 0x1406;
pub const ARRAY_BUFFER: u32 = 0x8892;
pub const STATIC_DRAW: u32 = 0x88E4;
pub const VERTEX_SHADER: u32 = 0x8B31;
pub const FRAGMENT_SHADER: u32 = 0x8B30;
pub const COMPILE_STATUS: u32 = 0x8B81;
pub const LINK_STATUS: u32 = 0x8B82;
pub const VENDOR: u32 = 0x1F00;
pub const RENDERER: u32 = 0x1F01;
pub const VERSION: u32 = 0x1F02;
pub const MAX_TEXTURE_SIZE: u32 = 0x0D33;

pub const ELEMENT_ARRAY_BUFFER: u32 = 0x8893;
pub const STREAM_DRAW: u32 = 0x88E0;
pub const SHORT: u32 = 0x1402;
pub const BYTE: u32 = 0x1400;
pub const UNSIGNED_BYTE: u32 = 0x1401;
pub const UNSIGNED_SHORT: u32 = 0x1403;
pub const BLEND: u32 = 0x0BE2;
pub const SRC_ALPHA: u32 = 0x0302;
pub const ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
pub const TEXTURE_2D: u32 = 0x0DE1;
pub const TEXTURE_MIN_FILTER: u32 = 0x2801;
pub const TEXTURE_MAG_FILTER: u32 = 0x2800;
pub const TEXTURE_WRAP_S: u32 = 0x2802;
pub const TEXTURE_WRAP_T: u32 = 0x2803;
pub const LINEAR: i32 = 0x2601;
pub const CLAMP_TO_EDGE: i32 = 0x812F;
pub const LUMINANCE_ALPHA: u32 = 0x190A;
pub const UNPACK_ALIGNMENT: u32 = 0x0CF5;

#[link(name = "GLESv2")]
extern "C" {
    pub fn glGetString(name: u32) -> *const u8;
    pub fn glGetIntegerv(name: u32, out: *mut i32);
    pub fn glGetError() -> u32;
    pub fn glCreateShader(kind: u32) -> u32;
    pub fn glShaderSource(id: u32, n: i32, src: *const *const c_char, len: *const i32);
    pub fn glCompileShader(id: u32);
    pub fn glGetShaderiv(id: u32, name: u32, out: *mut i32);
    pub fn glCreateProgram() -> u32;
    pub fn glAttachShader(p: u32, s: u32);
    pub fn glLinkProgram(p: u32);
    pub fn glGetProgramiv(p: u32, name: u32, out: *mut i32);
    pub fn glUseProgram(p: u32);
    pub fn glGetAttribLocation(p: u32, name: *const c_char) -> i32;
    pub fn glGetUniformLocation(p: u32, name: *const c_char) -> i32;
    pub fn glUniform4f(loc: i32, a: f32, b: f32, c: f32, d: f32);
    pub fn glGenBuffers(n: i32, out: *mut u32);
    pub fn glBindBuffer(t: u32, id: u32);
    pub fn glBufferData(t: u32, size: isize, data: *const c_void, usage: u32);
    pub fn glEnableVertexAttribArray(i: u32);
    pub fn glVertexAttribPointer(i: u32, n: i32, ty: u32, norm: u8, stride: i32, off: *const c_void);
    pub fn glDrawArrays(mode: u32, first: i32, count: i32);
    pub fn glViewport(x: i32, y: i32, w: i32, h: i32);
    pub fn glClearColor(r: f32, g: f32, b: f32, a: f32);
    pub fn glClear(mask: u32);
    pub fn glBindAttribLocation(p: u32, i: u32, name: *const c_char);
    pub fn glDisableVertexAttribArray(i: u32);
    pub fn glUniform2f(loc: i32, a: f32, b: f32);
    pub fn glUniform1f(loc: i32, a: f32);
    pub fn glUniformMatrix3fv(loc: i32, n: i32, transpose: u8, m: *const f32);
    pub fn glDrawElements(mode: u32, n: i32, ty: u32, off: *const c_void);
    pub fn glDeleteBuffers(n: i32, ids: *const u32);
    pub fn glEnable(cap: u32);
    pub fn glBlendFunc(s: u32, d: u32);
    pub fn glGenTextures(n: i32, out: *mut u32);
    pub fn glBindTexture(t: u32, id: u32);
    pub fn glTexParameteri(t: u32, name: u32, v: i32);
    pub fn glPixelStorei(name: u32, v: i32);
    pub fn glTexImage2D(t: u32, level: i32, ifmt: i32, w: i32, h: i32, border: i32, fmt: u32, ty: u32, d: *const c_void);
    pub fn glTexSubImage2D(t: u32, level: i32, x: i32, y: i32, w: i32, h: i32, fmt: u32, ty: u32, d: *const c_void);
}
