// The tie-dye blob with a RAM stick plugged into his head: how he moves and how he is drawn.
// He lives in a 100 x 100 box, with his feet at (50, 91).
use super::paint::*;
use core::arch::x86_64::{_mm_cvtss_f32, _mm_cvtss_si32, _mm_set_ss, _mm_sqrt_ss};
use core::array::from_fn;
use core::mem::zeroed;
use core::ptr::null_mut;

const INK: u32 = 0xff26_104a;
const WHITE: u32 = 0xffff_ffff;
const SHADE: u32 = 0xff1e_0850;
const STAR: u32 = 0xffff_e278;
/// The rainbow he is dyed in. It goes round: after the last colour comes the first.
const RAINBOW: [u32; 8] = [0xff2f55, 0xff7a1a, 0xffd21f, 0x37cf63, 0x12c3e0, 0x2f6bff, 0x8a3cff, 0xff3dae];
/// The left half of his outline, from the top of his head to his feet, as curves.
const HALF: [(F, F); 10] =
    [(50., 32.), (40.5, 32.), (31.5, 35.5), (25.1, 42.5), (18.8, 49.5), (15., 60.), (16., 74.), (17., 88.), (31., 91.), (50., 91.)];
/// The stars of one burst fly off in these directions, up and to the sides.
const WAYS: [(F, F); 4] = [(-0.985, -0.174), (-0.53, -0.848), (0.53, -0.848), (0.985, -0.174)];

// The swirl, in turns per second.
const CALM: F = 0.035;
const WILD: F = 1.25;
// When he is done, the stick pops out of his head, flips and clicks back in (seconds).
const OUT: F = 0.1;
const IN: F = 0.85;

fn sqrt(v: F) -> F {
    unsafe { _mm_cvtss_f32(_mm_sqrt_ss(_mm_set_ss(v))) }
}
pub fn whole(v: F) -> i32 {
    unsafe { v.to_int_unchecked() }
}
/// The closest whole number.
fn near(v: F) -> F {
    unsafe { _mm_cvtss_si32(_mm_set_ss(v)) as F }
}
/// What is left after the whole turns.
fn part(v: F) -> F {
    v - near(v - 0.5)
}
/// The sine of an angle in turns.
fn wave(turns: F) -> F {
    let x = 2. * (turns - near(turns)); // from -1 to 1, half a turn each way
    let y = 4. * x * (1. - x.abs());
    y + 0.225 * (y * y.abs() - y)
}
/// The direction of a point, in turns.
fn angle(x: F, y: F) -> F {
    let (a, b) = (x.abs(), y.abs());
    let z = a.min(b) / a.max(b);
    let t = z * (0.125 + (1. - z) * (0.038945 + 0.010552 * z));
    let t = if b > a { 0.25 - t } else { t };
    let t = if x < 0. { 0.5 - t } else { t };
    if y < 0. { -t } else { t }
}
/// The colour that is `t` of the way from a to b, where 256 is all the way.
fn mix(a: u32, b: u32, t: u32) -> u32 {
    let two = |mask: u32| ((a & mask) * (256 - t) + (b & mask) * t) >> 8 & mask;
    two(0xff00ff) | ((a >> 8 & 0xff) * (256 - t) + (b >> 8 & 0xff) * t) & 0xff00 | 0xff00_0000
}
/// The colour at this place in the rainbow, which goes round once from 0 to 1.
fn hue(at: F) -> u32 {
    let p = part(at) * 8.;
    let k = whole(p);
    let t = p - k as F;
    let t = t * t * (3. - 2. * t);
    let (a, b) = (RAINBOW[k as usize & 7], RAINBOW[k as usize + 1 & 7]);
    [16, 8, 0].iter().fold(0xff, |all, shift| {
        let (x, y) = ((a >> shift & 255) as F, (b >> shift & 255) as F);
        all << 8 | whole(sqrt(x * x + (y * y - x * x) * t)) as u32
    })
}

/// Dyes the number for the clock in his colours and gives it a thin dark edge, so that it can be read on
/// every taskbar. It comes in white on black, with one more pixel all around, and ends up as n x n pixels.
pub unsafe fn dye(from: *const u32, to: *mut u32, n: usize) {
    for i in 0..n * n {
        let (x, y) = (i % n, i / n);
        // The edge is where the nine pixels around here have some of the number, a bit less at the corners.
        let near = |k: usize| *from.add((y + k / 3) * (n + 2) + x + k % 3) & 0xff;
        let edge = (0..9).map(|k| near(k) * if k % 2 == 1 { 154 } else { 90 } >> 8).fold(0, u32::max);
        let inside = near(4);
        let all = inside + (edge * (255 - inside) >> 8);
        let dye = hue((0.65 * x as F + 0.24 * y as F) / n as F + 0.03);
        *to.add(i) = all << 24 | mix(INK, dye, 256 * inside / all.max(1)) & 0xff_ffff;
    }
}

#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn VirtualAlloc(at: H, size: usize, kind: u32, protect: u32) -> *mut u32;
    fn VirtualFree(at: *mut u32, size: usize, kind: u32) -> i32;
}

// ---------------------------------------------------------------------------------------------
// The swirl
// ---------------------------------------------------------------------------------------------

// The pattern only depends on how far a pixel is from the middle and on its angle. So it's worked
// out once, when the panel opens, as rings of colours. After that every ring only has to turn.
const RINGS: usize = 128;
const STEPS: usize = 1024; // colours on a ring
const RING: F = 54. / RINGS as F; // how wide a ring is

/// Only exists while the panel is open.
pub struct Swirl {
    rings: *mut u32,
    /// For each pixel of him standing still: how white it is (8 bits), its ring (8), its angle (16).
    map: *mut u32,
    across: usize,
    down: usize,
    /// What he looks like right now.
    picture: *mut u32,
    wide: usize,
    high: usize,
    left: F,
    top: F,
    // Where he stands in the window, and how big.
    x: F,
    feet: F,
    k: F,
}
impl Swirl {
    pub unsafe fn new(x: F, feet: F, k: F) -> Self {
        let size = |units: F| whole(units * k) as usize;
        let (across, down, wide, high) = (size(72.), size(61.), size(92.), size(79.));
        let rings = VirtualAlloc(null_mut(), (RINGS * STEPS + across * down + wide * high) * 4, 0x3000, 4);
        let map = rings.wrapping_add(RINGS * STEPS);
        let picture = map.wrapping_add(across * down);
        let (left, top) = (whole(x - 46. * k) as F, whole(feet - 78. * k) as F);
        let mut him = Self { rings, map, across, down, picture, wide, high: 0, left, top, x, feet, k };
        if rings.is_null() {
            return him; // the PC is out of memory, so he stays without colours
        }

        let rainbow: [u32; STEPS] = from_fn(|i| hue(i as F / STEPS as F));
        for i in 0..RINGS * STEPS {
            let (r, u) = ((i / STEPS) as F * RING, (i % STEPS) as F / STEPS as F);
            let v = u + 0.028 * wave(3. * u + 0.0493 * r) + 0.014 * wave(9. * u - 0.0875 * r);
            let c = wave(8. * v + 0.175 * wave(2. * u + 0.0668 * r));
            let dye = rainbow[whole(part(v) * STEPS as F) as usize % STEPS];
            // White streaks between the colours, and darker folds.
            *rings.add(i) = if c > 0.72 {
                mix(dye, WHITE, whole((c - 0.72) * (267. + 219. * wave(5. * u + 0.143 * r))) as u32)
            } else if c < -0.7 {
                mix(dye, 0, whole((-0.7 - c) * 141.) as u32)
            } else {
                dye
            };
        }
        for i in 0..across * down {
            let (x, y) = (((i % across) as F + 0.5) / k - 36., ((i / across) as F + 0.5) / k - 35.);
            let (fx, fy) = (x / 29., y / 14.5);
            let y = y * 1.12;
            let ring = whole(sqrt(x * x + y * y) / RING).min(RINGS as i32 - 1);
            // A soft glow behind the face, and light from above.
            let d = sqrt(fx * fx + fy * fy);
            let glow = if d < 0.55 { 0.62 - 0.3156 * d } else { (0.992 - 0.992 * d).max(0.) };
            let light = (-0.0119 * y - 0.126).max(0.);
            let white = whole(255. * (1. - (1. - glow) * (1. - light))) as u32;
            *map.add(i) = white << 24 | (ring as u32) << 16 | whole(angle(x, y) * 65536.) as u32 & 0xffff;
        }
        him.high = high;
        him
    }
    pub unsafe fn free(&self) {
        VirtualFree(self.rings, 0, 0x8000);
    }
    /// Works out the picture for how far the swirl has turned and how he is stretched and leaning.
    unsafe fn stir(&self, a: &Anim) {
        let wind = a.twist - 0.42;
        // The logarithm of how far a ring is from the middle. It's 0 at his edge, so only his middle gets wound up.
        let mut log = -2.6137;
        let turned: [u32; RINGS] = from_fn(|i| {
            let now = log;
            log += RING / (4. + RING * (i as F + 0.5));
            whole((wind * now - a.turn) * 65536.) as u32
        });
        // While it's fast, some of the last picture stays. That blurs it a little, like a real one.
        let fresh = whole(256. - 256. * a.speed.min(1.) / (1. + 45. * a.dt)) as u32;
        let (tall, broad) = (1. + a.s, 1. - 0.6 * a.s);
        for row in 0..self.high {
            // How high up this is when he stands still.
            let up = (self.feet - self.top - row as F - 0.5) / tall;
            let from = whole(60. * self.k - up + 1.) as usize;
            if from == 0 || from > self.down {
                continue;
            }
            let shade = whole((89.8 - 4.214 * up / self.k).max(0.)) as u32;
            let h = up / (60. * self.k);
            let left = self.x - self.left + (40. * a.w * h * h - 36. * broad) * self.k;
            let first = whole(left.max(0.)) + 1;
            let mut at = whole((first as F + 0.5 - left) / broad * 65536.) as u32;
            let step = whole(65536. / broad) as u32;
            let map = self.map.add((from - 1) * self.across);
            for to in first as usize..self.wide {
                let x = (at >> 16) as usize;
                if x >= self.across {
                    break;
                }
                let dot = *map.add(x);
                let ring = (dot >> 16 & 0xff) as usize;
                let angle = (dot.wrapping_add(*turned.get_unchecked(ring)) & 0xffff) as usize / (65536 / STEPS);
                let c = mix(*self.rings.add(ring * STEPS + angle), SHADE, shade);
                let to = self.picture.add(row * self.wide + to);
                *to = mix(*to, mix(c, WHITE, dot >> 24), fresh);
                at += step;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// How he moves
// ---------------------------------------------------------------------------------------------

/// Something in the air.
#[derive(Clone, Copy, Default)]
struct Bit {
    kind: Kind,
    left: F, // 1 when it sets off, 0 when it is gone
    life: F, // seconds
    x: F,
    y: F,
    way: PF, // how far it goes
    size: F,
    spin: F,
    colour: u32,
}
#[derive(Clone, Copy, Default, PartialEq)]
enum Kind {
    #[default]
    Star,
    Colour, // on its way from a chip into him
    Drop,
}

pub struct Anim {
    dt: F, // seconds since the last picture
    pub busy: bool,
    pub eye: PF, // where he looks: up to 12 to the side and 8 up or down
    s: F,        // stretch
    vs: F,
    w: F, // lean
    vw: F,
    twist: F, // how tightly the swirl is wound up
    vt: F,
    speed: F,
    turn: F,
    chips: F, // how far the colours on the stick have moved on
    happy: F, // seconds left
    sad: bool,
    done: F,  // seconds since he finished
    blink: F, // seconds until he closes his eyes. They are closed from 0 to -0.12.
    next: F,  // seconds until the next chip loses its colour
    chip: usize,
    dice: u32,
    bits: [Bit; 20],
}
impl Anim {
    /// Everything from the beginning, with a little wiggle.
    pub unsafe fn open(&mut self, dice: u32) {
        *self = zeroed();
        (self.dt, self.s, self.speed, self.done, self.blink, self.dice) = (1., -0.22, CALM, 9., 2.2, dice);
        self.kick(0., 1.2);
    }
    fn roll(&mut self, from: F, to: F) -> F {
        self.dice = self.dice.wrapping_mul(1664525).wrapping_add(1013904223);
        from + (to - from) * (self.dice >> 16) as F / 65536.
    }
    /// A push up, and one to a random side.
    pub fn kick(&mut self, up: F, side: F) {
        let side = if self.roll(0., 1.) < 0.5 { -side } else { side };
        self.vs = (self.vs + up).clamp(-6., 6.);
        self.vw = (self.vw + side).clamp(-5., 5.);
    }
    pub fn poke(&mut self) {
        self.kick(3.2, 2.2);
        self.sad = false; // that cheers him up
        if !self.busy {
            self.happy = self.happy.max(0.9);
            self.burst();
        }
    }
    pub fn start(&mut self) {
        self.busy = true;
        self.next = 0.4;
        self.kick(3.2, 1.5);
    }
    /// Only if it worked there is something to celebrate.
    pub fn finish(&mut self, worked: bool) {
        self.busy = false;
        self.sad = !worked;
        if worked {
            self.happy = 4.;
            self.done = 0.;
            self.kick(3.2, 1.2);
        }
    }
    #[cfg(feature = "test")]
    pub fn stars(&self) -> usize {
        self.bits.iter().filter(|b| b.left > 0. && b.kind == Kind::Star).count()
    }
    #[cfg(feature = "test")]
    pub fn doze(&mut self) {
        self.blink = 0.;
    }
    #[cfg(feature = "test")]
    pub fn stand(&mut self) {
        (self.s, self.vs, self.w, self.vw) = (0., 0., 0., 0.);
    }
    fn throw(&mut self, bit: Bit) {
        if let Some(free) = self.bits.iter_mut().find(|b| b.left <= 0.) {
            *free = Bit { left: 1., ..bit };
        }
    }
    /// Stars that fly out from behind him, as long as there is room for more.
    fn burst(&mut self) {
        // A random side goes first, or he would throw them all to the left when room is short.
        let first = whole(self.roll(0., 4.)) as usize;
        for i in 0..4 {
            if self.bits.iter().filter(|b| b.left > 0. && b.kind == Kind::Star).count() == 12 {
                return;
            }
            let (x, y) = WAYS[(first + i) % 4];
            let far = self.roll(44., 72.);
            let star = Bit {
                life: self.roll(0.8, 1.35),
                x: 50.,
                y: 58.,
                way: p(x * far + self.roll(-8., 8.), y * far * 0.85 + self.roll(-8., 8.)),
                size: self.roll(4., 7.),
                spin: self.roll(-0.3, 0.3),
                colour: STAR,
                ..Bit::default()
            };
            self.throw(star);
        }
    }
    /// Where a point of him is, now that he is stretched and leaning.
    fn at(&self, x: F, y: F) -> PF {
        let h = (91. - y) / 60.;
        p(50. + (x - 50.) * (1. - 0.6 * self.s) + self.w * 40. * h * h, 91. - (91. - y) * (1. + self.s))
    }
    /// The colour of a chip on the stick. They are always lit, and slide through the rainbow.
    fn lit(&self, chip: usize) -> u32 {
        hue(self.chips + chip as F / 6.)
    }
    /// Whether he needs many pictures a second. Otherwise only the swirl turns, slowly.
    pub fn lively(&self) -> bool {
        self.busy
            || self.speed > 2. * CALM
            || self.done < IN
            || self.bits.iter().any(|b| b.left > 0.)
            || self.s.abs() + self.w.abs() > 0.002
            || self.vs.abs() + self.vw.abs() > 0.03
    }
    pub fn step(&mut self, dt: F, mouse: PF) {
        let a = self;
        a.dt = dt;
        a.speed += ((if a.busy { WILD } else { CALM }) - a.speed) * 1.8 * dt;
        a.turn = part(a.turn + a.speed * dt);
        a.chips = part(a.chips + (0.05 + 0.45 * a.speed) * dt);
        a.happy -= dt;
        a.blink -= dt;
        if a.blink < -0.12 {
            a.blink = a.roll(2.5, 7.);
        }

        let was = a.done;
        a.done += dt;
        if was < IN && a.done >= IN {
            a.kick(-2.4, 0.); // the stick clicks back in
            for i in 0..6 {
                let way = 0.54 + (i as F + a.roll(0.2, 0.8)) * 0.07;
                let (x, y) = (wave(way + 0.25), wave(way));
                let speed = a.roll(58., 82.);
                let drop = Bit {
                    kind: Kind::Drop,
                    life: 1.,
                    x: 50. + 24. * x,
                    y: 46. + 8. * y,
                    way: p(x * speed, y * speed),
                    size: a.roll(1.6, 2.4),
                    colour: hue(i as F / 6.),
                    ..Bit::default()
                };
                a.throw(drop);
            }
        }
        a.next -= dt;
        if a.busy && a.next < 0. {
            a.next = 0.2;
            a.chip = (a.chip + 5) % 12; // 0, 2.5, 5, 1.5, 4, 0.5 ... so never two next to each other
            let chip = a.chip / 2;
            let head = a.at(50., 32.);
            let (x, y) = (head.x + (chip as F - 2.5) * 6.2, head.y - 7.);
            let colour = a.lit(chip);
            a.throw(Bit { kind: Kind::Colour, life: 0.62, x, y, way: p((50. - x) * 0.62, 54. - y), size: 3., colour, ..Bit::default() });
        }
        for i in 0..a.bits.len() {
            let b = &mut a.bits[i];
            if b.left > 0. {
                b.left -= dt / b.life;
                if b.left <= 0. && b.kind == Kind::Colour {
                    a.vs -= 0.3; // gulp
                }
            }
        }

        // He sways along with the swirl, and his eyes go round with it.
        let go = if a.busy { a.speed.min(1.) } else { 0. };
        let round = p(wave(a.turn + 0.25) * 13., wave(a.turn) * 9.);
        let look = p(mouse.x + (round.x - mouse.x) * go, mouse.y + (round.y - mouse.y) * go);
        let soon = (18. * dt).min(1.);
        a.eye.x += (look.x - a.eye.x) * soon;
        a.eye.y += (look.y - a.eye.y) * soon;
        let lean = 0.075 * go * wave(a.turn);

        let mut left = dt;
        while left > 0. {
            let t = left.min(0.008);
            left -= t;
            a.vs += (-260. * a.s - 9. * a.vs) * t;
            a.s = (a.s + a.vs * t).clamp(-0.3, 0.3);
            a.vw += (-170. * (a.w - lean) - 6.5 * a.vw) * t;
            a.w = (a.w + a.vw * t).clamp(-0.3, 0.3);
            a.vt += (22. * (-0.42 * (a.speed - CALM) - a.twist) - 2.6 * a.vt) * t;
            a.twist += a.vt * t;
        }
    }

    // -----------------------------------------------------------------------------------------
    // How he is drawn
    // -----------------------------------------------------------------------------------------

    unsafe extern "sysv64" fn bits(&self, gx: &Gx, stars: bool) {
        for b in self.bits.iter().filter(|b| b.left > 0. && (b.kind == Kind::Star) == stars) {
            let t = 1. - b.left;
            let (way, fall, size) = match b.kind {
                // Fast at first, then they hang in the air, drop a little and shrink away.
                Kind::Star => (1. - 0.75 * b.left * b.left * b.left, 20., (1.8 * b.left).min(1.)),
                Kind::Colour => (t * t, 0., 1. - 0.4 * t),
                Kind::Drop => (t, 65., (3. * b.left).min(1.)),
            };
            let at = p(b.x + b.way.x * way, b.y + b.way.y * way + fall * t * t);
            let r = b.size * size;
            if stars {
                let star: [PF; 8] = from_fn(|i| {
                    let (turn, r) = (b.spin * way + i as F / 8., if i % 2 == 0 { r } else { 0.3 * r });
                    p(at.x + r * wave(turn + 0.25), at.y + r * wave(turn))
                });
                gx.poly(b.colour, &star);
            } else {
                gx.ellipse(b.colour, at, r, r);
                gx.ellipse(0x99ff_ffff, p(at.x + 0.3 * r, at.y - 0.3 * r), 0.28 * r, 0.28 * r);
            }
        }
    }
    /// The RAM stick, centred on 0,0.
    unsafe fn stick(&self, gx: &Gx) {
        gx.pen(0xfff2_bd3f, 1.94);
        for i in 0..15 {
            if i != 9 {
                let x = -18.87 + 2.695 * i as F;
                gx.line(x, 3., x, 7.);
            }
        }
        // Round corners at the top, and a notch in each side.
        gx.shape(
            &[
                [-21.5, -8.25, 3.6, 3.6, 180., 90.],
                [17.9, -8.25, 3.6, 3.6, 270., 90.],
                [20., -4.6, 3., 3., 270., -180.],
                [21.1, 3.56, 0.4, 0.4, 0., 90.],
                [-21.5, 3.56, 0.4, 0.4, 90., 90.],
                [-23., -4.6, 3., 3., 90., -180.],
            ],
            WHITE,
            0xffcd_d9f0,
            -8.25,
            3.96,
        );
        gx.pen(0x66ff_ffff, 1.1);
        for i in 0..6 {
            let x = -17.69 + 6.163 * i as F;
            gx.round_rect(self.lit(i), x, -5.93, 4.56, 7.33, 0.9);
            gx.line(x + 1.3, -4.7, x + 3.26, -4.7);
        }
    }
    unsafe fn face(&self, gx: &Gx) {
        let a = self;
        let happy = a.happy > 0. && !a.busy;
        gx.pen(INK, 2.2);
        for side in [-10., 10.] {
            let c = a.at(50. + side + a.eye.x / 4., 62. + a.eye.y / 4.);
            if happy {
                gx.arc(p(c.x, c.y + 2.), 4., 3.5, 200., 140.); // ^ ^
            } else if a.blink < 0. && !a.busy {
                gx.arc(p(c.x, c.y - 1.), 4., 3., 20., 140.); // u u
            } else {
                let r = if a.busy { 4.4 } else { 3.8 };
                gx.ellipse(INK, c, r, r * (1. + a.s));
                gx.ellipse(WHITE, p(c.x + 1.2, c.y - 1.3), 1.15, 1.15);
            }
        }
        let c = a.at(50. + a.eye.x / 8., 65.4 + a.eye.y / 8.);
        if happy || a.busy {
            let r = if happy { 4.6 } else { 3.6 };
            gx.part(INK, p(c.x, c.y + 1.), r, r, 180.);
        } else {
            let (down, from) = if a.sad { (4., 205.) } else { (0., 25.) };
            gx.pen(INK, 2.3);
            gx.arc(p(c.x, c.y + down), 4.6, 3.7, from, 130.);
        }
    }
    pub unsafe fn paint(&self, gx: &Gx, swirl: &Swirl) {
        let (k, x, y) = (swirl.k, swirl.x - 50. * swirl.k, swirl.feet - 91. * swirl.k);
        gx.place(x, y, k, 0.);
        self.bits(gx, true);

        // The stick is plugged into his head, except when it jumps.
        let head = self.at(50., 32.);
        let up = ((self.done - OUT) / (IN - OUT)).clamp(0., 1.);
        let turn = up * up * (3. - 2. * up);
        gx.place(x + head.x * k, y + (head.y - 5.2 - 100. * up * (1. - up)) * k, k, 28.6 * self.w + 360. * turn);
        self.stick(gx);

        swirl.stir(self);
        let body: [PF; 19] = from_fn(|i| {
            let q = HALF[i.min(18 - i)];
            let q = self.at(if i < 10 { q.0 } else { 100. - q.0 }, q.1);
            p(x + q.x * k, y + q.y * k)
        });
        gx.place(0., 0., 1., 0.);
        gx.cut_out(&body, swirl.picture, swirl.wide, swirl.high, swirl.left, swirl.top);

        gx.place(x, y, k, 0.);
        gx.ellipse(0x99ff_ffff, self.at(24.5, 58.), 2.4, 4.2);
        self.face(gx);
        self.bits(gx, false);
    }
}
