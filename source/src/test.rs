//! Only in the test build (`--features test`): keeps the tests away from everything real.
//! All of it is controlled by environment variables:
//!   TM_QUIET=1               off the screen, without focus or tray icon, with a pretend mouse
//!   TM_STEPS=300,80,0,..     doesn't clean, only takes this long for each step (ms)
//!   TM_REFUSE=5              these steps are refused (bits: 1 is the first step, 2 the second, 4 the third)
//!   TM_FREED=1126            what it says it freed (MB)
//!   TM_ID=2                  has its own window name and settings, so that two tests can run at once
//!   TM_SCRIPT, TM_FILE, ..   draws pictures into a file and quits, see `pictures`
use super::*;

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn GetEnvironmentVariableW(name: *const u16, b: *mut u16, n: u32) -> u32;
    fn Sleep(ms: u32);
}

/// The names of the window and of the saved settings. With TM_ID, several tests can run at the same time.
static mut NAMES: [[u16; 40]; 2] = [[0; 40]; 2];
pub const CLASS: *const u16 = addr_of_mut!(NAMES) as *const u16;
pub const KEY: *const u16 = CLASS.wrapping_add(40);
pub unsafe fn start() {
    let names = &mut *addr_of_mut!(NAMES);
    cat(&mut names[1], b"Software\\");
    for name in names {
        cat(name, b"TinyMemTest");
        if let Some(id) = env("TM_ID") {
            id.iter().for_each(|&c| put(name, c));
        }
    }
}

pub const TASK: &[u8] = b"TinyMemTest";

/// Asks the window something, or tells it to do something.
pub const WM_ASK: u32 = 0x8010;
const INK: u32 = 0xff26_104a;
static mut MOUSE: Pt = Pt { x: -500, y: 100 };
static mut FRAMES: isize = 0;
static mut CLEANS: isize = 0;
static mut USED: u64 = 0;
static mut LAST: i64 = 0;
static mut WORST: i64 = 0;
static mut TOOK: [i64; 8] = [0; 8];

unsafe fn env(name: &str) -> Option<[u16; 1024]> {
    let (mut n, mut b) = ([0; 32], [0; 1024]);
    cat(&mut n, name.as_bytes());
    if GetEnvironmentVariableW(n.as_ptr(), b.as_mut_ptr(), 1024) == 0 { None } else { Some(b) }
}
/// One number of a list like 300,100,0
unsafe fn number(name: &str, n: usize) -> Option<u32> {
    let s = env(name)?;
    let part = s[..wlen(&s)].split(|&c| c == b',' as u16).nth(n)?;
    Some(part.iter().fold(0, |v, &c| v * 10 + c as u32 - 48))
}
pub unsafe fn quiet() -> bool {
    env("TM_QUIET").is_some()
}
pub unsafe fn place(x: i32, y: i32) -> (i32, i32) {
    if quiet() { (-4000, 100) } else { (x, y) }
}

/// What a step answers, if it isn't done for real.
pub unsafe fn pretend(n: usize) -> Option<i32> {
    if n == 0 {
        CLEANS += 1;
    }
    if number("TM_REFUSE", 0).unwrap_or(0) >> n & 1 == 1 {
        return Some(0xc000_0022_u32 as i32);
    }
    Sleep(number("TM_STEPS", n)?);
    Some(0)
}
pub unsafe fn took(n: usize, since: i64) {
    TOOK[n] = now() - since;
}
pub unsafe fn pretend_freed(mb: &mut i32) {
    if let Some(n) = number("TM_FREED", 0) {
        *mb = n as i32;
    }
}
/// A pretend clean frees pretend memory, a bit more with every step.
pub unsafe fn pretend_memory(m: &mut Memory) {
    if let (Some(all), Some(_)) = (number("TM_FREED", 0), number("TM_STEPS", 0)) {
        let step = clean::at();
        m.free = m.total - ((3700 - (step.min(8) * all as usize / 8) as u64) << 20);
    }
    if USED != 0 {
        m.free = m.total - (USED << 20);
    }
    m.load = ((m.total - m.free) * 100 / m.total) as u32;
}
/// Off the screen there is no real mouse.
pub unsafe fn mouse(a: &App, at: &mut Pt, over: u8) -> u8 {
    FRAMES += 1;
    let t = now();
    if a.lively && LAST != 0 {
        WORST = WORST.max(t - LAST);
    }
    LAST = if a.lively { t } else { 0 };
    if !quiet() {
        return over;
    }
    *at = Pt { x: a.s(MOUSE.x), y: a.s(MOUSE.y) };
    if at.x >= 0 && at.y >= 0 && at.x < a.w && at.y < a.h { a.hit(*at) } else { 0 }
}
pub unsafe fn answer(a: &mut App, what: usize, l: isize) -> isize {
    let r = a.result;
    match what {
        0 => a.visible as isize,
        1 => a.busy as isize,
        2 => clean::busy() as isize,
        3 => r.map_or(-1, |r| r.mb as isize),
        4 => r.map_or(-1, |r| r.tenths as isize),
        5 => r.map_or(-1, |r| r.refused as isize),
        6 => a.every as isize,
        7 => a.above as isize,
        8 => {
            a.choose(l as usize, false);
            0
        }
        9 => {
            MOUSE = Pt { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
            0
        }
        10 => FRAMES,
        11 => CLEANS,
        12 => a.anim.stars() as isize,
        13 => a.shown as isize,
        14 => (a.bar * 1000.) as isize,
        15 => a.lively as isize,
        16 => a.hover as isize,
        17 => a.dpi as isize,
        // The longest wait between two pictures while he was lively, in tenths of a ms, since the last time this was asked.
        18 => {
            let worst = WORST;
            WORST = 0;
            (worst * 10_000 / a.freq) as isize
        }
        // Lets this many MB be in use from now on.
        19 => {
            USED = l as u64;
            0
        }
        20 => in_use().0 as isize,
        // His icon for the clock with this number. With 65536 x 24 on top it is 24 pixels big.
        23 => {
            let px = if l >> 16 == 0 { a.px } else { (l >> 16) as i32 };
            let mut s = [0; 12];
            cat_num(&mut s, l as u32 & 0xffff);
            dyed(&small(px), px, s.as_ptr()) as isize
        }
        // The number he shows by the clock.
        24 => a.load as isize,
        // How long each step of the last clean took, in ms.
        30..38 => (TOOK[what - 30] * 1000 / a.freq) as isize,
        // How much stack the window's thread has taken so far, in bytes.
        22 => {
            let (top, end): (isize, isize);
            core::arch::asm!("mov {}, gs:[8]", "mov {}, gs:[16]", out(reg) top, out(reg) end);
            top - end
        }
        // Start with Windows, under another name: 0 and 1 set it, anything else only asks.
        21 => autostart([Some(false), Some(true)].get(l as usize).copied().flatten()) as isize,
        _ => -1,
    }
}

/// Plays TM_SCRIPT without showing a window, puts the photos it takes next to each other (TM_ACROSS in
/// a row) and saves them as TM_FILE. The answer is how long one frame takes to draw, in microseconds.
///   o open, p photo, w300 let 300 ms pass, s start cleaning, t3 be at step 3, f1126 finish with 1126 MB,
///   T9 after 0.9 s, x2 with 2 refused steps, h2 mouse over the button, m70 n100 mouse at 70,100, k poke,
///   b close his eyes, u3700 let 3700 MB be in use from now on, i512 only him, that big, on black and on white,
///   j512 the same for the smallest icons, with a bigger face and bigger chips
pub unsafe fn pictures(a: &mut App) -> Option<u32> {
    let script = env("TM_SCRIPT")?;
    let script = &script[..wlen(&script)];
    if let Some(dpi) = number("TM_DPI", 0) {
        a.dpi = dpi as i32;
    }
    (a.w, a.h) = (a.s(WIDTH), a.s(HEIGHT));
    let icon = script[0] == b'i' as u16 || script[0] == b'j' as u16;
    let size = script[1..].iter().fold(0, |v, &c| v * 10 + c as i32 - 48);
    let (cw, ch) = if icon { (size, size) } else { (a.w + 4, a.h + 4) };
    let photos = if icon { 2 } else { script.iter().filter(|&&c| c == b'p' as u16).count() as i32 };
    let across = if icon { 2 } else { number("TM_ACROSS", 0).unwrap_or(6) as i32 }.min(photos);
    let (w, h) = (across * cw, (photos + across - 1) / across * ch);
    let bih = Bih { size: size_of::<Bih>() as u32, w, h, planes: 1, bits: 32, rest: [0; 6] };
    let sheet = CreateCompatibleDC(null_mut());
    let mut bits = null_mut();
    let bmp = CreateDIBSection(sheet, &bih, 0, &mut bits, null_mut(), 0);
    SelectObject(sheet, bmp);

    a.prepare();
    a.dirty = ALL;
    let (mut spent, mut frames) = (0, 0);
    if icon {
        FillRect(sheet, &Rect { l: size, t: 0, r: w, b: h }, CreateSolidBrush(WHITE));
        for i in 0..2 {
            let k = size as F / 78.;
            let mut him: Anim = zeroed();
            him.open(1);
            him.step(0., p(0., 0.));
            him.stand();
            let swirl = Swirl::new((i * size) as F + size as F / 2., size as F - 0.5 * k, k);
            let gx = Gx::new(sheet, &a.tools);
            him.paint(&gx, &swirl);
            if script[0] == b'j' as u16 {
                gx.place((i * size) as F + size as F / 2. - 50. * k, size as F - 91.5 * k, k, 0.);
                for i in 0..6 {
                    gx.ellipse(0x30ff_ffff, p(50., 64.), 23. - 2. * i as F, 14. - 1.6 * i as F); // light behind the face
                }
                for side in [-1., 1.] {
                    gx.ellipse(INK, p(50. + 11. * side, 61.), 4.9, 5.6);
                }
                gx.pen(INK, 3.4);
                gx.arc(p(50., 66.), 5.4, 4.6, 15., 150.);
                gx.round_rect(0xffec_f1fc, 29., 20., 42., 9.4, 0.);
                for (i, c) in [0xffff_2f55, 0xffff_b41f, 0xff22_c9a0, 0xff6a_4cff].into_iter().enumerate() {
                    gx.round_rect(c, 31.2 + 9.9 * i as F, 20.6, 7.8, 8.6, 1.);
                }
            }
            drop(gx);
            swirl.free();
        }
    } else {
        let mut o = clean::Outcome { mb: 0, tenths: 9, refused: 0 };
        let mut mouse = Pt { x: a.s(140), y: a.s(127) };
        let (mut i, mut photo) = (0, 0);
        while i < script.len() {
            let what = script[i] as u8;
            i += 1;
            let mut n = 0;
            while i < script.len() && (48..58).contains(&script[i]) {
                n = n * 10 + script[i] as i32 - 48;
                i += 1;
            }
            match what {
                b'o' => {
                    a.anim.open(n as u32 + 7);
                    a.busy = false;
                    a.result = None;
                    a.time = 0.;
                    a.hover = 0;
                    a.dirty(ALL);
                }
                b'w' => {
                    for _ in 0..n / 15 {
                        a.advance(0.015, mouse);
                        let t = now();
                        a.render();
                        spent += now() - t;
                        frames += 1;
                    }
                }
                b'p' => {
                    a.render();
                    BitBlt(sheet, photo % across * cw, photo / across * ch, a.w, a.h, a.big.dc, 0, 0, 0x00CC_0020);
                    photo += 1;
                }
                b's' => {
                    clean::go(0);
                    a.begin();
                }
                b't' => clean::go(n as usize),
                b'f' => {
                    o.mb = n;
                    clean::OUTCOME = o;
                    clean::go(clean::IDLE);
                }
                b'T' => o.tenths = n as u32,
                b'x' => o.refused = n as u32,
                b'h' => {
                    a.hover = n as u8;
                    a.dirty(ALL);
                }
                b'm' => mouse.x = a.s(n),
                b'n' => mouse.y = a.s(n),
                b'k' => a.anim.poke(),
                b'b' => a.anim.doze(),
                b'u' => {
                    USED = n as u64;
                    if !a.busy {
                        a.number(n as F);
                    }
                }
                _ => return Some(1),
            }
        }
    }

    let bytes = (w * h * 4) as u32;
    let head: [u32; 13] = [(54 + bytes) << 16 | 0x4d42, (54 + bytes) >> 16, 54 << 16, 40 << 16, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let file = CreateFileW(env("TM_FILE")?.as_ptr(), 0x4000_0000, 0, null_mut(), 2, 0x80, null_mut());
    // "BM", the size, where the picture starts, and then what the sheet was made with.
    WriteFile(file, head.as_ptr().cast(), 14, &mut 0, null_mut());
    WriteFile(file, (&bih as *const Bih).cast(), 40, &mut 0, null_mut());
    WriteFile(file, bits, bytes, &mut 0, null_mut());
    CloseHandle(file);
    Some((spent * 1_000_000 / a.freq / frames.max(1)) as u32)
}
