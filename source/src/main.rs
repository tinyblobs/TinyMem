//! TinyMem: gets everything that isn't being used out of the RAM. Windows 10 and 11, x64.
#![no_std]
#![no_main]

use core::ffi::c_void;
use core::mem::{size_of, zeroed};
use core::ptr::{addr_of_mut, null, null_mut};
use core::sync::atomic::{AtomicU8, Ordering};

mod blob;
mod clean;
mod paint;
#[cfg(feature = "test")]
mod test;
use blob::{whole, Anim, Swirl};
use paint::*;

// ---------------------------------------------------------------------------------------------
// Win32 bindings (only what we use). raw-dylib means that the calls go straight into the DLLs of Windows.
// ---------------------------------------------------------------------------------------------

#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Pt {
    x: i32,
    y: i32,
}
#[repr(C)]
struct WndClass {
    style: u32,
    proc_: unsafe extern "system" fn(H, u32, usize, isize) -> isize,
    cls_extra: i32,
    wnd_extra: i32,
    inst: H,
    icon: H,
    cursor: H,
    bg: H,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
struct Msg {
    hwnd: H,
    msg: u32,
    w: usize,
    l: isize,
    time: u32,
    pt: Pt,
    private: u32,
}
#[repr(C)]
struct Paint {
    dc: H,
    erase: i32,
    rc: Rect,
    restore: i32,
    inc: i32,
    reserved: [u8; 32],
}
#[repr(C)]
struct Nid {
    size: u32,
    hwnd: H,
    id: u32,
    flags: u32,
    cbmsg: u32,
    icon: H,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
}
#[repr(C)]
struct AppBar {
    size: u32,
    hwnd: H,
    cbmsg: u32,
    edge: u32,
    rc: Rect,
    l: isize,
}
#[repr(C)]
struct Bih {
    size: u32,
    w: i32,
    h: i32,
    planes: u16,
    bits: u16,
    rest: [u32; 6],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Memory {
    size: u32,
    load: u32, // percent
    total: u64,
    free: u64,
    rest: [u64; 5],
}

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn GetModuleFileNameW(m: H, b: *mut u16, n: u32) -> u32;
    fn GetCommandLineW() -> *const u16;
    fn ExitProcess(c: u32) -> !;
    fn QueryPerformanceCounter(c: *mut i64) -> i32;
    fn QueryPerformanceFrequency(f: *mut i64) -> i32;
    fn CloseHandle(h: H) -> i32;
    fn SetProcessWorkingSetSize(p: H, min: usize, max: usize) -> i32;
    fn GlobalMemoryStatusEx(m: *mut Memory) -> i32;
    fn GetPhysicallyInstalledSystemMemory(kb: *mut u64) -> i32;
    fn CreateMutexW(sa: H, own: i32, name: *const u16) -> H;
    fn GetSystemDirectoryW(b: *mut u16, n: u32) -> u32;
    fn GetFileAttributesW(p: *const u16) -> u32;
    fn CreateFileW(p: *const u16, a: u32, s: u32, sa: H, d: u32, f: u32, t: H) -> H;
    fn WriteFile(h: H, b: *const c_void, n: u32, w: *mut u32, o: H) -> i32;
    fn DeleteFileW(p: *const u16) -> i32;
    fn CreateProcessW(
        app: *const u16,
        cmd: *mut u16,
        pa: H,
        ta: H,
        inherit: i32,
        flags: u32,
        env: H,
        dir: *const u16,
        si: *const [usize; 13],
        pi: *mut [H; 3],
    ) -> i32;
    fn WaitForSingleObject(h: H, ms: u32) -> u32;
}
#[link(name = "user32", kind = "raw-dylib")]
extern "system" {
    fn RegisterClassW(c: *const WndClass) -> u16;
    fn CreateWindowExW(
        ex: u32,
        cls: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: H,
        menu: H,
        inst: H,
        param: H,
    ) -> H;
    fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    fn PeekMessageW(m: *mut Msg, h: H, a: u32, b: u32, remove: u32) -> i32;
    fn WaitMessage() -> i32;
    fn DispatchMessageW(m: *const Msg) -> isize;
    fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32;
    fn FindWindowW(c: *const u16, n: *const u16) -> H;
    fn ShowWindow(h: H, c: i32) -> i32;
    fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, hh: i32, f: u32) -> i32;
    fn SetForegroundWindow(h: H) -> i32;
    fn AllowSetForegroundWindow(pid: u32) -> i32;
    fn InvalidateRect(h: H, r: *const Rect, erase: i32) -> i32;
    fn BeginPaint(h: H, ps: *mut Paint) -> H;
    fn EndPaint(h: H, ps: *const Paint) -> i32;
    fn FillRect(dc: H, r: *const Rect, b: H) -> i32;
    fn DrawTextW(dc: H, s: *const u16, n: i32, r: *mut Rect, f: u32) -> i32;
    fn LoadCursorW(i: H, n: *const u16) -> H;
    fn SetCursor(h: H) -> H;
    fn SetTimer(h: H, id: usize, ms: u32, f: H) -> usize;
    fn KillTimer(h: H, id: usize) -> i32;
    fn GetCursorPos(p: *mut Pt) -> i32;
    fn ScreenToClient(h: H, p: *mut Pt) -> i32;
    fn WindowFromPoint(p: Pt) -> H;
    fn GetDpiForSystem() -> i32;
    fn SystemParametersInfoW(a: u32, b: u32, p: H, f: u32) -> i32;
    fn CreatePopupMenu() -> H;
    fn AppendMenuW(m: H, f: u32, id: usize, s: *const u16) -> i32;
    fn TrackPopupMenu(m: H, f: u32, x: i32, y: i32, r: i32, h: H, rc: *const Rect) -> i32;
    fn DestroyMenu(m: H) -> i32;
    fn CreateIcon(i: H, w: i32, h: i32, planes: u8, bits: u8, and: *const u32, xor: *const u32) -> H;
    fn DestroyIcon(icon: H) -> i32;
    fn MessageBoxW(hwnd: H, body: *const u16, title: *const u16, flags: u32) -> i32;
    fn IsWindow(h: H) -> i32;
}
#[link(name = "gdi32", kind = "raw-dylib")]
extern "system" {
    fn CreateCompatibleDC(dc: H) -> H;
    fn CreateDIBSection(dc: H, bmi: *const Bih, usage: u32, bits: *mut H, section: H, offset: u32) -> H;
    fn SelectObject(dc: H, o: H) -> H;
    fn DeleteObject(o: H) -> i32;
    fn DeleteDC(dc: H) -> i32;
    fn BitBlt(d: H, x: i32, y: i32, w: i32, h: i32, s: H, sx: i32, sy: i32, op: u32) -> i32;
    fn CreateSolidBrush(c: u32) -> H;
    fn CreateFontW(
        h: i32,
        w: i32,
        esc: i32,
        ori: i32,
        weight: i32,
        it: u32,
        un: u32,
        st: u32,
        cs: u32,
        op: u32,
        cp: u32,
        q: u32,
        pf: u32,
        face: *const u16,
    ) -> H;
    fn SetTextColor(dc: H, c: u32) -> u32;
    fn SetBkMode(dc: H, m: i32) -> i32;
    fn GdiFlush() -> i32;
}
#[link(name = "shell32", kind = "raw-dylib")]
extern "system" {
    fn Shell_NotifyIconW(m: u32, d: *mut Nid) -> i32;
    fn SHAppBarMessage(m: u32, d: *mut AppBar) -> usize;
}
#[link(name = "dwmapi", kind = "raw-dylib")]
extern "system" {
    fn DwmSetWindowAttribute(h: H, what: u32, value: *const u32, size: u32) -> i32;
    fn DwmFlush() -> i32;
}
#[link(name = "advapi32", kind = "raw-dylib")]
extern "system" {
    fn GetUserNameW(b: *mut u16, n: *mut u32) -> i32;
    fn RegGetValueW(k: H, s: *const u16, n: *const u16, f: u32, t: H, d: *mut u32, c: *mut u32) -> u32;
    fn RegSetKeyValueW(k: H, s: *const u16, n: *const u16, t: u32, d: *const u32, c: u32) -> u32;
}

/// Null-terminated UTF-16 literal (ASCII only, ~ becomes an ellipsis), stored once in the binary.
macro_rules! w {
    ($s:literal) => {{
        const S: &str = concat!($s, "\0");
        static W: [u16; S.len()] = {
            let b = S.as_bytes();
            let mut o = [0u16; S.len()];
            let mut i = 0;
            while i < b.len() {
                o[i] = if b[i] == b'~' { 0x2026 } else { b[i] as u16 };
                i += 1;
            }
            o
        };
        W.as_ptr()
    }};
}

const WM_ACTIVATE: u32 = 0x0006;
const WM_PAINT: u32 = 0x000F;
const WM_CLOSE: u32 = 0x0010;
const WM_QUIT: u32 = 0x0012;
const WM_SETCURSOR: u32 = 0x0020;
const WM_KEYDOWN: u32 = 0x0100;
const WM_TIMER: u32 = 0x0113;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_MBUTTONUP: u32 = 0x0208;
const WM_CLEAN: u32 = 0x8001; // sent by a second copy started with /clean
const WM_TRAY: u32 = 0x8002; // tray icon mouse events
const WM_SHOWME: u32 = 0x8003; // sent by a second copy of the app

const T_FRAME: usize = 1;
const T_TICK: usize = 2; // every second. The only thing that runs while the panel is closed.
const T_NOW: usize = 3; // not a timer: the main loop asks for a picture
#[cfg(not(feature = "test"))]
const MINUTE: u32 = 60; // ticks
#[cfg(feature = "test")]
const MINUTE: u32 = 1;

const WIDTH: i32 = 280;
const HEIGHT: i32 = 336;
// What can change on its own: him with everything that flies around, the words, and the button or bar.
const TOP: u8 = 1;
const WORDS: u8 = 2;
const BUTTON: u8 = 4;
const ALL: u8 = 7;
const AREAS: [(u8, i32, i32); 3] = [(TOP, 0, 180), (WORDS, 180, 278), (BUTTON, 278, HEIGHT)];

// Colors. GDI+ takes 0xAARRGGBB, GDI text takes 0x00BBGGRR.
const BG: u32 = 0x0020_2020;
const WHITE: u32 = 0x00FF_FFFF;
const GREY: u32 = 0x00B3_B3B3;
const ORANGE: u32 = 0x0084_CAFF;
const C_BUTTON: u32 = 0xFF3A_3A3A;
const C_HOVER: u32 = 0xFF47_4747;
const C_BAR: u32 = 0xFFC8_C8C8;
const C_CROSS: u32 = 0xFF7D_7D7D;

const NAME: *const u16 = w!("TinyMem");
#[cfg(not(feature = "test"))]
const CLASS: *const u16 = NAME;
#[cfg(not(feature = "test"))]
const KEY: *const u16 = w!("Software\\TinyMem");
#[cfg(not(feature = "test"))]
const TASK: &[u8] = b"TinyMem";
#[cfg(feature = "test")]
use test::{CLASS, KEY, TASK};

// What the menu offers, in minutes and in percent. 0 is never. And what it is called in the registry.
const EVERY: [u32; 5] = [0, 5, 10, 30, 60];
const ABOVE: [u32; 4] = [0, 70, 80, 90];
const V_EVERY: *const u16 = w!("Every");
const V_ABOVE: *const u16 = w!("Above");

fn wlen(s: &[u16]) -> usize {
    s.iter().position(|&c| c == 0).unwrap_or(s.len())
}
/// Length of a null-terminated string we did not allocate.
unsafe fn zlen(mut p: *const u16) -> usize {
    let mut n = 0;
    while *p != 0 {
        p = p.add(1);
        n += 1;
    }
    n
}
/// Appends a character to the null-terminated string in `d`, if there is room. (So a 0 changes nothing.)
fn put(d: &mut [u16], c: u16) {
    let n = wlen(d);
    if n + 1 < d.len() {
        d[n] = c;
        d[n + 1] = 0;
    }
}
fn cat(d: &mut [u16], s: &[u8]) {
    for &c in s {
        put(d, c as u16);
    }
}
fn cat_num(d: &mut [u16], mut v: u32) {
    let mut t = [0u8; 10];
    let mut i = t.len();
    loop {
        i -= 1;
        t[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    cat(d, &t[i..]);
}
/// 37 becomes 3.7
fn cat_tenths(d: &mut [u16], v: u32) {
    cat_num(d, v / 10);
    cat(d, b".");
    cat_num(d, v % 10);
}

unsafe fn now() -> i64 {
    let mut c = 0;
    QueryPerformanceCounter(&mut c);
    c
}

unsafe fn memory() -> Memory {
    let mut m: Memory = zeroed();
    m.size = size_of::<Memory>() as u32;
    GlobalMemoryStatusEx(&mut m);
    #[cfg(feature = "test")]
    test::pretend_memory(&mut m);
    m
}
/// How much memory is in use, in percent and in MB.
unsafe fn in_use() -> (u32, i32) {
    let m = memory();
    (m.load, ((m.total - m.free) >> 20) as i32)
}
/// MB in tenths of a GB.
fn tenths(mb: i32) -> u32 {
    (mb as u32 * 10 + 512) / 1024
}

/// Something to draw on.
#[derive(Clone, Copy)]
struct Canvas {
    dc: H,
    bmp: H,
    dots: *mut u32,
}
unsafe fn canvas(w: i32, h: i32) -> Canvas {
    let bih = Bih { size: size_of::<Bih>() as u32, w, h: -h, planes: 1, bits: 32, rest: [0; 6] };
    let dc = CreateCompatibleDC(null_mut());
    let mut dots = null_mut();
    let bmp = CreateDIBSection(dc, &bih, 0, &mut dots, null_mut(), 0);
    SelectObject(dc, bmp);
    SetBkMode(dc, 1); // transparent text
    Canvas { dc, bmp, dots: dots.cast() }
}
unsafe fn font(height: i32, weight: i32, quality: u32) -> H {
    CreateFontW(-height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, quality, 0, w!("Segoe UI"))
}
/// For the number by the clock: one pixel more all around, and behind that room for the finished icon and
/// for the mask that icons want, which stays empty.
unsafe fn small(px: i32) -> Canvas {
    let c = canvas(px + 2, 2 * px + 2);
    SelectObject(c.dc, font(px * 5 / 6, 700, 4)); // smooth, but only in one colour
    SetTextColor(c.dc, WHITE);
    c
}
/// The number as an icon.
unsafe fn dyed(c: &Canvas, px: i32, number: *const u16) -> H {
    if c.dots.is_null() {
        return null_mut();
    }
    // A bit higher than the middle, because there is more room above a digit than below it.
    let (size, up) = (px + 2, px / 12);
    DrawTextW(c.dc, number, -1, &mut Rect { l: 0, t: -up, r: size, b: size - up }, 0x1 | 0x4 | 0x20 | 0x100);
    GdiFlush();
    let all = (size * size) as usize;
    let done = c.dots.add(all);
    blob::dye(c.dots, done, px as usize);
    // Empty again for the next one. (As a plain fill, the compiler would add 1 KB of library to the exe.)
    for i in 0..all {
        c.dots.add(i).write_volatile(0);
    }
    CreateIcon(null_mut(), px, px, 1, 32, done.add((px * px) as usize), done)
}

/// 2.6 of 16 GB in use
fn say(d: &mut [u16], mb: i32, gb: u32) {
    cat_tenths(d, tenths(mb));
    cat(d, b" of ");
    cat_num(d, gb);
    cat(d, b" GB in use");
}

const ME: H = -1isize as H; // this process
/// His own memory goes too, when he only waits.
unsafe fn let_go() {
    SetProcessWorkingSetSize(ME, usize::MAX, usize::MAX);
}

struct App {
    hwnd: H,
    dpi: i32,
    w: i32,
    h: i32,
    visible: bool,
    gdip: bool,
    hidden_at: i64,
    opened_at: i64,
    font: H,
    font_title: H,
    font_button: H,
    bg: H,
    small: Canvas,
    px: i32,    // how big icons by the clock are
    load: u32,  // the number by the clock, in percent
    since: u32, // how many ticks ago the last clean was
    home: H,    // the taskbar where he is
    nid: Nid,
    tools: Tools,
    swirl: Swirl,
    big: Canvas,
    dirty: u8,
    freq: i64,
    last: i64,
    lively: bool, // a picture for every one the screen shows, and not only now and then
    anim: Anim,
    hover: u8,
    gb: u32,  // how much memory this PC has
    shown: F, // how much of it is in use, as far as he says, in MB
    busy: bool,
    time: F, // since he started, or since the last look at the memory
    bar: F,
    result: Option<clean::Outcome>,
    every: u32,
    above: u32,
}
static mut G: App = unsafe { zeroed() };
// Only the window thread dispatches messages. True while it is handling one.
static DISPATCH: AtomicU8 = AtomicU8::new(0);
fn app() -> &'static mut App {
    unsafe { &mut *addr_of_mut!(G) }
}
// Some functions in here are `extern "sysv64"`, which only says how they get called. By the rules of Windows
// each of them would have to save ten registers and bring them back. Like this, only `wndproc` has to,
// because everything starts there, and the exe is 1 KB smaller.
impl App {
    fn s(&self, v: i32) -> i32 {
        v * self.dpi / 96
    }
    fn u(&self) -> F {
        self.dpi as F / 96.0
    }
    fn area(&self, (_, t, b): (u8, i32, i32)) -> Rect {
        Rect { l: 0, t: self.s(t), r: self.w, b: self.s(b) }
    }
    unsafe fn dirty(&mut self, mask: u8) {
        self.dirty |= mask;
        for a in AREAS {
            if mask & a.0 != 0 {
                InvalidateRect(self.hwnd, &self.area(a), 0);
            }
        }
    }

    // ----- Cleaning -----

    /// Every second: is the number by the clock still right, and is it time for a clean? (For 0, never, the
    /// one less is the biggest number there is.)
    unsafe fn tick(&mut self) {
        let (load, mb) = in_use();
        // When Explorer has restarted, there is a new taskbar, and he isn't on it.
        if load != self.load || IsWindow(self.home) == 0 {
            self.tray(load, mb);
        }
        self.since += 1;
        let every = self.since > (self.every * MINUTE).wrapping_sub(1);
        // If something really needs the memory, that doesn't help for long. So at most once a minute.
        let above = load > self.above.wrapping_sub(1) && self.since >= MINUTE;
        if every || above {
            self.clean();
        }
    }
    unsafe fn clean(&mut self) {
        if clean::start() {
            self.since = 0;
            if self.visible {
                self.begin();
            }
        }
    }
    unsafe fn begin(&mut self) {
        self.busy = true;
        self.lively = true;
        self.time = 0.;
        self.bar = 0.;
        self.anim.start();
        self.dirty(ALL);
    }
    unsafe fn finish(&mut self) {
        self.busy = false;
        self.time = 0.;
        let r = clean::outcome();
        self.result = Some(r);
        self.anim.finish(r.worked());
        self.dirty(ALL);
    }

    // ----- The panel -----

    unsafe extern "sysv64" fn frame(&mut self) {
        let t = now();
        let dt = ((t - self.last) as F / self.freq as F).min(0.05);
        self.last = t;
        let mut at: Pt = zeroed();
        GetCursorPos(&mut at);
        let over = WindowFromPoint(at) == self.hwnd;
        ScreenToClient(self.hwnd, &mut at);
        let n = if over { self.hit(at) } else { 0 };
        #[cfg(feature = "test")]
        let n = test::mouse(self, &mut at, n);
        if self.hover != n {
            self.hover = n;
            if n == 1 {
                self.anim.kick(0.85, 0.7);
            }
            self.dirty(BUTTON);
        }
        self.advance(dt, at);
        self.lively = self.anim.lively();
    }
    /// Everything that changes with time.
    unsafe fn advance(&mut self, dt: F, mouse: Pt) {
        let u = self.u();
        // His eyes follow the mouse a little.
        let eye = |v: i32, from: F, most: F| ((v as F / u - from) * 0.087).clamp(-most, most);
        self.anim.step(dt, p(eye(mouse.x, 140., 12.), eye(mouse.y, 127., 8.)));
        self.dirty(TOP);
        self.time += dt;
        let used = in_use().1 as F;
        if self.busy {
            // The number runs down with him.
            self.number(self.shown + (used - self.shown).min(0.) * 8. * dt);
            // The bar glides to the end of the step he is at.
            let goal = [0.45, 0.6, 0.61, 0.62, 0.64, 0.82, 0.97, 0.99].get(clean::at()).copied().unwrap_or(1.);
            self.bar += (goal - self.bar) * if goal < 1. { 2.5 * dt } else { 8. * dt };
            self.dirty(BUTTON);
            // Even a very quick clean shows him spinning for a moment.
            if self.bar > 0.985 && self.time > 1.4 && !clean::busy() {
                self.finish();
            }
        } else if self.time > 1. {
            self.time = 0.;
            self.number(used);
        }
    }
    unsafe fn number(&mut self, mb: F) {
        let was = tenths(whole(self.shown));
        self.shown = mb;
        if was != tenths(whole(mb)) {
            self.dirty(WORDS);
        }
    }
    /// 1 is him, 2 the button, 3 the cross.
    fn hit(&self, p: Pt) -> u8 {
        let at = |v: i32| whole(v as F / self.u());
        match (at(p.x), at(p.y)) {
            (242..=271, 8..=37) => 3,
            (84..=195, 54..=173) => 1,
            (24..=255, 280..=317) if !self.busy => 2,
            _ => 0,
        }
    }
    unsafe extern "sysv64" fn press(&mut self, at: u8) {
        // That soon after opening, the click was still meant for something else.
        if (now() - self.opened_at) * 5 < self.freq * 2 {
            return;
        }
        match at {
            1 => {
                self.anim.poke();
                self.lively = true;
            }
            2 => self.clean(),
            3 => self.hide(),
            _ => {}
        }
    }

    /// Centred text. The top and height are in the 280 x 336 design.
    unsafe fn text(&self, s: *const u16, top: F, height: F, font: H, color: u32) {
        let u = self.u();
        let mut r = Rect { l: 0, t: whole(top * u), r: self.w, b: whole((top + height) * u) };
        SelectObject(self.big.dc, font);
        SetTextColor(self.big.dc, color);
        DrawTextW(self.big.dc, s, -1, &mut r, 0x1 | 0x4 | 0x20 | 0x100 | 0x800); // centred both ways, one line, no clipping, & stays &
    }
    unsafe extern "sysv64" fn render(&mut self) {
        let m = self.dirty;
        self.dirty = 0;
        for a in AREAS {
            if m & a.0 != 0 {
                FillRect(self.big.dc, &self.area(a), self.bg);
            }
        }
        let u = self.u();
        {
            let gx = Gx::new(self.big.dc, &self.tools);
            if m & TOP != 0 {
                self.anim.paint(&gx, &self.swirl);
                gx.place(257. * u, 23. * u, u, 0.);
                gx.pen(if self.hover == 3 { 0xffff_ffff } else { C_CROSS }, 1.4);
                gx.line(-5., -5., 5., 5.);
                gx.line(5., -5., -5., 5.);
            }
            if m & BUTTON != 0 {
                gx.place(0., 0., u, 0.);
                if self.busy {
                    gx.round_rect(C_BUTTON, 24., 295., 232., 8., 4.);
                    gx.round_rect(C_BAR, 24., 295., (232. * self.bar).max(8.), 8., 4.);
                } else {
                    gx.round_rect(if self.hover == 2 { C_HOVER } else { C_BUTTON }, 24., 280., 232., 38., 8.);
                }
            }
        }

        let (mut title, mut button) = (NAME, w!("Clean"));
        let (mut line, mut warn) = ([0; 64], [0; 64]);
        if self.busy {
            title = w!("Cleaning~");
        }
        if let (false, Some(r)) = (self.busy, self.result) {
            (title, button) = (w!("All clean!"), w!("Clean again"));
            if r.mb > 9 {
                cat(&mut line, b"Freed ");
                if r.mb < 1000 {
                    cat_num(&mut line, r.mb as u32);
                    cat(&mut line, b" MB in ");
                } else {
                    cat_tenths(&mut line, tenths(r.mb));
                    cat(&mut line, b" GB in ");
                }
            } else {
                cat(&mut line, b"Nothing big left to free, took ");
            }
            cat_tenths(&mut line, r.tenths);
            cat(&mut line, b" s");
            if r.refused > 0 {
                title = w!("Mostly clean");
                cat(&mut warn, b"Windows refused ");
                cat_num(&mut warn, r.refused);
                cat(&mut warn, b" of 8 steps");
                if !r.worked() {
                    (title, button) = (w!("That didn't work"), w!("Try again"));
                    line[0] = 0;
                }
            }
        } else {
            say(&mut line, whole(self.shown), self.gb);
        }
        if m & BUTTON != 0 && !self.busy {
            self.text(button, 280., 37., self.font_button, WHITE);
        }
        if m & WORDS != 0 {
            // Halfway between his feet and what is below.
            let mut top = if self.busy { 218.5 } else { 211. };
            if line[0] != 0 && warn[0] != 0 {
                top -= 9.;
            }
            self.text(title, top - 9., 25., self.font_title, WHITE);
            top += 20.;
            for (s, color) in [(&line, GREY), (&warn, ORANGE)] {
                if s[0] != 0 {
                    self.text(s.as_ptr(), top, 18., self.font, color);
                    top += 18.;
                }
            }
        }
    }
    unsafe fn layout(&mut self) {
        (self.w, self.h) = (self.s(WIDTH), self.s(HEIGHT));
        let mut wa: Rect = zeroed();
        SystemParametersInfoW(0x30, 0, &mut wa as *mut Rect as H, 0); // SPI_GETWORKAREA
        let mut ab: AppBar = zeroed();
        ab.size = size_of::<AppBar>() as u32;
        ab.edge = 3; // bottom, if the taskbar can't be found
        SHAppBarMessage(5, &mut ab); // ABM_GETTASKBARPOS
        let m = self.s(10);
        let x = if ab.edge == 0 { wa.l + m } else { wa.r - self.w - m };
        let y = if ab.edge == 1 { wa.t + m } else { wa.b - self.h - m };
        #[cfg(feature = "test")]
        let (x, y) = test::place(x, y);
        // HWND_TOPMOST, SWP_NOACTIVATE
        SetWindowPos(self.hwnd, -1isize as H, x, y, self.w, self.h, 0x10);
    }

    /// Everything that only exists while the panel is open.
    unsafe fn prepare(&mut self) {
        if !self.gdip {
            paint::start();
            self.bg = CreateSolidBrush(BG);
            let points = |n, weight| font(n * self.dpi / 72, weight, 5);
            (self.font, self.font_button, self.font_title) = (points(10, 400), points(11, 600), points(14, 600));
            self.gdip = true;
        }
        self.tools = Tools::new();
        let u = self.u();
        self.swirl = Swirl::new(140. * u, 172. * u, 1.56 * u);
        self.big = canvas(self.w, self.h);

        self.anim.open(now() as u32);
        self.busy = false;
        self.result = None;
        self.time = 0.;
        self.shown = in_use().1 as F;
    }
    unsafe extern "sysv64" fn show(&mut self) {
        if !self.visible {
            self.layout();
            self.prepare();
            self.visible = true;
            if clean::busy() {
                self.begin(); // the timer started it
            }
            self.dirty = ALL;
            self.render(); // fully drawn before it appears: no flash
            self.last = now();
            self.opened_at = self.last;
            SetTimer(self.hwnd, T_FRAME, 30, null_mut());
            #[cfg(feature = "test")]
            if test::quiet() {
                ShowWindow(self.hwnd, 4);
                return self.frame();
            }
            ShowWindow(self.hwnd, 5); // SW_SHOW
            self.frame();
        }
        SetForegroundWindow(self.hwnd);
    }
    unsafe fn hide(&mut self) {
        if !self.visible {
            return;
        }
        self.visible = false;
        self.hidden_at = now();
        self.hover = 0;
        self.lively = false;
        KillTimer(self.hwnd, T_FRAME);
        ShowWindow(self.hwnd, 0);
        self.tools.free();
        self.swirl.free();
        DeleteDC(self.big.dc);
        DeleteObject(self.big.bmp);
        let_go();
    }

    // ----- The icon by the clock -----

    unsafe extern "sysv64" fn tray(&mut self, load: u32, mb: i32) {
        self.load = load;
        #[cfg(feature = "test")]
        if test::quiet() {
            return;
        }
        let n = &mut self.nid;
        n.tip[0] = 0;
        cat_num(&mut n.tip, load);
        n.icon = dyed(&self.small, self.px, n.tip.as_ptr());
        cat(&mut n.tip, b"%  ");
        say(&mut n.tip, mb, self.gb);
        self.home = FindWindowW(w!("Shell_TrayWnd"), null());
        // If he isn't there yet, he gets added. At sign-in Explorer may not be ready, then the next tick tries again.
        if Shell_NotifyIconW(1, n) == 0 && Shell_NotifyIconW(0, n) == 0 {
            self.load = u32::MAX;
        }
        DestroyIcon(n.icon);
    }
    unsafe fn menu(&mut self) {
        self.hide();
        let auto = autostart(None);
        let m = CreatePopupMenu();
        AppendMenuW(m, 0, 3, w!("Clean memory"));
        let choices = |name, values: &[u32], now: u32, unit: &[u8], id: usize| {
            let sub = CreatePopupMenu();
            for (i, &v) in values.iter().enumerate() {
                let mut s = [0; 16];
                if v == 0 {
                    cat(&mut s, b"Never");
                } else {
                    cat_num(&mut s, v);
                    cat(&mut s, unit);
                }
                AppendMenuW(sub, if v == now { 8 } else { 0 }, id + i, s.as_ptr());
            }
            AppendMenuW(m, 0x10, sub as usize, name);
        };
        choices(w!("Clean every"), &EVERY, self.every, b" minutes", 10);
        choices(w!("Clean when above"), &ABOVE, self.above, b"%", 20);
        AppendMenuW(m, if auto { 8 } else { 0 }, 1, w!("Start with Windows"));
        AppendMenuW(m, 0, 2, w!("Exit"));
        let mut pt: Pt = zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(self.hwnd);
        let cmd = TrackPopupMenu(m, 0x1a2, pt.x, pt.y, 0, self.hwnd, null()) as usize;
        DestroyMenu(m);
        PostMessageW(self.hwnd, 0, 0, 0);
        self.choose(cmd, auto);
    }
    unsafe fn choose(&mut self, cmd: usize, auto: bool) {
        match cmd {
            1 if autostart(Some(!auto)) == auto => {
                MessageBoxW(null_mut(), w!("Windows did not accept the startup setting."), NAME, 0x30);
            }
            2 => {
                PostMessageW(self.hwnd, WM_QUIT, 0, 0);
            }
            3 => self.clean(),
            10..20 => self.every = EVERY[cmd - 10],
            20..30 => self.above = ABOVE[cmd - 20],
            _ => {}
        }
        if cmd >= 10 {
            save(V_EVERY, self.every);
            save(V_ABOVE, self.above);
            self.since = 0;
        }
    }
}

const HKCU: H = 0x8000_0001u32 as i32 as isize as H;
/// Reads one of the two settings. It stays as it is if there is nothing saved yet.
unsafe fn read(name: *const u16, v: &mut u32) {
    RegGetValueW(HKCU, KEY, name, 16, null_mut(), v, &mut 4);
}
unsafe fn save(name: *const u16, v: u32) {
    RegSetKeyValueW(HKCU, KEY, name, 4, &v, 4);
}

/// Start with Windows. The app needs administrator rights, which the usual Run
/// key can't give, so this is a sign-in task. Returns whether it is set.
unsafe fn autostart(set: Option<bool>) -> bool {
    let mut path = [0u16; 320];
    GetSystemDirectoryW(path.as_mut_ptr(), 260);
    let dir = wlen(&path);
    if let Some(on) = set {
        let mut cmd = [0u16; 400];
        let mut xml = [0u16; 320];
        if on {
            GetModuleFileNameW(null_mut(), xml.as_mut_ptr(), 260);
            let mut doc = [0u16; 1600];
            doc[0] = 0xfeff;
            let mut user = [0u16; 257];
            GetUserNameW(user.as_mut_ptr(), &mut 257);
            cat(&mut doc, b"<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\"><Triggers><LogonTrigger><UserId>");
            cat_xml(&mut doc, &user);
            cat(&mut doc, b"</UserId></LogonTrigger></Triggers><Principals><Principal id=\"A\"><UserId>");
            cat_xml(&mut doc, &user);
            // The defaults would skip or kill the task on battery power.
            cat(&mut doc, b"</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals><Settings><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit></Settings><Actions Context=\"A\"><Exec><Command>");
            cat_xml(&mut doc, &xml);
            cat(&mut doc, b"</Command><Arguments>/tray</Arguments></Exec></Actions></Task>");
            cat(&mut xml, b".xml");
            let f = CreateFileW(xml.as_ptr(), 0x4000_0000, 0, null_mut(), 2, 0x80, null_mut());
            if f as isize == -1 {
                return false;
            }
            WriteFile(f, doc.as_ptr().cast(), wlen(&doc) as u32 * 2, &mut 0, null_mut());
            CloseHandle(f);
            cat(&mut cmd, b"schtasks /create /xml \"");
            for &c in &xml {
                put(&mut cmd, c);
            }
            cat(&mut cmd, b"\"");
        } else {
            cat(&mut cmd, b"schtasks /delete");
        }
        cat(&mut cmd, b" /f /tn ");
        cat(&mut cmd, TASK);
        cat(&mut path, b"\\schtasks.exe");
        let mut si = [0usize; 13];
        si[0] = 104;
        let mut pi = [null_mut(); 3];
        // CREATE_NO_WINDOW
        if CreateProcessW(path.as_ptr(), cmd.as_mut_ptr(), null_mut(), null_mut(), 0, 0x0800_0000, null_mut(), null(), &si, &mut pi) != 0 {
            WaitForSingleObject(pi[0], 15000);
            CloseHandle(pi[0]);
            CloseHandle(pi[1]);
        }
        if on {
            DeleteFileW(xml.as_ptr());
        }
        path[dir] = 0;
    }
    cat(&mut path, b"\\Tasks\\");
    cat(&mut path, TASK);
    GetFileAttributesW(path.as_ptr()) != u32::MAX
}
/// For text inside XML. File and user names can't hold < or >.
fn cat_xml(d: &mut [u16], s: &[u16]) {
    for &c in s {
        put(d, c);
        if c == b'&' as u16 {
            cat(d, b"amp;");
        }
    }
}

unsafe extern "system" fn wndproc(h: H, m: u32, w: usize, l: isize) -> isize {
    // Window calls may send nested messages while App is in use.
    if DISPATCH.load(Ordering::Relaxed) != 0 {
        return DefWindowProcW(h, m, w, l);
    }
    DISPATCH.store(1, Ordering::Relaxed);
    let value = process(h, m, w, l);
    DISPATCH.store(0, Ordering::Relaxed);
    value
}
unsafe fn process(h: H, m: u32, w: usize, l: isize) -> isize {
    let a = app();
    #[cfg(feature = "test")]
    if m == test::WM_ASK {
        return test::answer(a, w, l);
    }
    match m {
        WM_PAINT => {
            let mut ps: Paint = zeroed();
            let dc = BeginPaint(h, &mut ps);
            if a.visible {
                a.render();
                let r = ps.rc;
                BitBlt(dc, r.l, r.t, r.r - r.l, r.b - r.t, a.big.dc, r.l, r.t, 0x00CC_0020);
            }
            EndPaint(h, &ps);
        }
        // Lost focus: tuck away like a flyout.
        WM_ACTIVATE if w & 0xFFFF == 0 => a.hide(),
        WM_CLOSE => a.hide(),
        WM_SETCURSOR if a.visible => {
            SetCursor(LoadCursorW(null_mut(), if a.hover != 0 { 32649 } else { 32512 } as *const u16));
            return 1;
        }
        // Not while a key is only held down, perhaps from opening him.
        WM_KEYDOWN if a.visible && l & 0x4000_0000 == 0 => match w {
            0x1B => a.hide(),
            0x0D | 0x20 if !a.busy => a.press(2),
            _ => {}
        },
        WM_LBUTTONDOWN if a.visible => a.press(a.hit(Pt { x: l as i16 as i32, y: (l >> 16) as i16 as i32 })),
        WM_TIMER => match w {
            T_FRAME if a.visible && !a.lively => a.frame(),
            T_NOW => a.frame(),
            T_TICK => a.tick(),
            _ => {}
        },
        WM_CLEAN => a.clean(),
        WM_SHOWME => a.show(),
        WM_TRAY => match l as u32 {
            WM_LBUTTONUP => {
                // A click on the icon while open first closes the panel (focus loss), so ignore
                // the click that follows right after.
                if a.visible {
                    a.hide();
                } else if (now() - a.hidden_at) * 3 > a.freq {
                    a.show();
                }
            }
            WM_RBUTTONUP => a.menu(),
            WM_MBUTTONUP => a.clean(),
            // Someone is looking: the next tick makes the words fresh, too.
            WM_MOUSEMOVE => a.load = u32::MAX,
            _ => {}
        },
        _ => return DefWindowProcW(h, m, w, l),
    }
    0
}

/// Takes as much stack as drawing will need, right at the start. Later the PC may have no memory left,
/// and then he would crash instead of helping.
#[inline(never)]
unsafe fn stack() {
    core::hint::black_box(&mut core::mem::MaybeUninit::<[u8; 24 << 10]>::uninit());
}

#[inline(always)]
unsafe fn run() -> u32 {
    #[cfg(feature = "test")]
    test::start();
    stack();
    QueryPerformanceFrequency(&mut app().freq);
    let cmd = GetCommandLineW();
    let mut cmd = core::slice::from_raw_parts(cmd, zlen(cmd));
    // PowerShell puts a space behind everything.
    while let [rest @ .., 0x20] = cmd {
        cmd = rest;
    }
    let says = |s: &[u8]| cmd.len() > s.len() && cmd[cmd.len() - s.len()..].iter().zip(s).all(|(&a, &b)| a == b as u16);
    let only_clean = says(b"/clean");

    let other = FindWindowW(CLASS, null());
    if !other.is_null() {
        // Already running: let that one do it.
        AllowSetForegroundWindow(u32::MAX);
        PostMessageW(other, if only_clean { WM_CLEAN } else { WM_SHOWME }, 0, 0);
        return 0;
    }
    if only_clean {
        return clean::run(null_mut());
    }
    // Two started at the very same moment: only one of them gets this.
    if WaitForSingleObject(CreateMutexW(null_mut(), 0, CLASS), 0) == 258 {
        return 1;
    }
    DISPATCH.store(1, Ordering::Relaxed);
    let a = app();
    a.dpi = GetDpiForSystem();
    let wc = WndClass {
        style: 0,
        proc_: wndproc,
        cls_extra: 0,
        wnd_extra: 0,
        inst: null_mut(),
        icon: null_mut(),
        cursor: null_mut(),
        bg: null_mut(),
        menu: null(),
        name: CLASS,
    };
    RegisterClassW(&wc);
    // WS_EX_TOOLWINDOW | WS_EX_TOPMOST, WS_POPUP
    a.hwnd = CreateWindowExW(0x80 | 0x8, CLASS, NAME, 0x8000_0000, 0, 0, 0, 0, null_mut(), null_mut(), null_mut(), null_mut());
    if a.hwnd.is_null() {
        return 1;
    }
    DwmSetWindowAttribute(a.hwnd, 33, &2, 4); // round corners
    let mut kb = memory().total >> 10;
    GetPhysicallyInstalledSystemMemory(&mut kb);
    a.gb = ((kb + (1 << 19)) >> 20) as u32;
    #[cfg(feature = "test")]
    if let Some(time) = test::pictures(a) {
        return time;
    }
    a.px = a.s(16);
    a.small = small(a.px);
    let n = &mut a.nid;
    (n.size, n.hwnd, n.id, n.flags, n.cbmsg) = (size_of::<Nid>() as u32, a.hwnd, 1, 7, WM_TRAY);
    a.every = 10;
    read(V_EVERY, &mut a.every);
    read(V_ABOVE, &mut a.above);
    SetTimer(a.hwnd, T_TICK, 1000, null_mut());
    DISPATCH.store(0, Ordering::Relaxed);
    wndproc(a.hwnd, WM_TIMER, T_TICK, 0); // the first one right away, for the number

    if says(b"/tray") {
        let_go();
    } else {
        PostMessageW(a.hwnd, WM_SHOWME, 0, 0);
    }
    let mut msg: Msg = zeroed();
    loop {
        if PeekMessageW(&mut msg, null_mut(), 0, 0, 1) != 0 {
            if msg.msg == WM_QUIT {
                break;
            }
            DispatchMessageW(&msg);
        } else if app().lively {
            wndproc(app().hwnd, WM_TIMER, T_NOW, 0);
            // Waits until the screen takes the next picture.
            if DwmFlush() != 0 {
                WaitForSingleObject(ME, 15); // just a pause
            }
        } else {
            WaitMessage();
        }
    }
    Shell_NotifyIconW(2, &mut app().nid); // NIM_DELETE
    0
}

// Two things that usually come from Microsoft's C library. This one only says that there are numbers with a point.
#[no_mangle]
static _fltused: i32 = 0;
// And this runs before every function that needs more than a page of stack (rax bytes), and touches all of it.
core::arch::global_asm!(
    ".globl __chkstk",
    "__chkstk:",
    "push rcx",
    "push rax",
    "lea rcx, [rsp + 24]",
    "2:",
    "sub rcx, 4096",
    "test [rcx], ecx",
    "sub rax, 4096",
    "ja 2b",
    "pop rax",
    "pop rcx",
    "ret",
);

#[no_mangle]
pub extern "C" fn start() -> ! {
    unsafe { ExitProcess(run()) }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}
