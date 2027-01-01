// Drawing with GDI+. One brush, one pen and one path live as long as the panel is open.
// (What `extern "sysv64"` is good for: see `App` in main.rs.)
use core::ffi::c_void;
use core::ptr::null_mut;

pub type H = *mut c_void;
pub type F = f32;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PF {
    pub x: F,
    pub y: F,
}
pub const fn p(x: F, y: F) -> PF {
    PF { x, y }
}
#[repr(C)]
struct Input {
    ver: u32,
    cb: H,
    no_bg_thread: i32,
    no_codecs: i32,
}

#[link(name = "gdiplus", kind = "raw-dylib")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const Input, hooks: H) -> i32;
    fn GdipCreateFromHDC(dc: H, g: *mut H) -> i32;
    fn GdipDeleteGraphics(g: H) -> i32;
    fn GdipSetSmoothingMode(g: H, m: i32) -> i32;
    fn GdipResetWorldTransform(g: H) -> i32;
    fn GdipTranslateWorldTransform(g: H, x: F, y: F, order: i32) -> i32;
    fn GdipRotateWorldTransform(g: H, degrees: F, order: i32) -> i32;
    fn GdipScaleWorldTransform(g: H, x: F, y: F, order: i32) -> i32;
    fn GdipCreateSolidFill(c: u32, b: *mut H) -> i32;
    fn GdipSetSolidFillColor(b: H, c: u32) -> i32;
    fn GdipCreateLineBrush(a: *const PF, b: *const PF, c1: u32, c2: u32, wrap: i32, o: *mut H) -> i32;
    fn GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, format: i32, data: *mut u32, o: *mut H) -> i32;
    fn GdipCreateTexture(image: H, wrap: i32, o: *mut H) -> i32;
    fn GdipTranslateTextureTransform(b: H, x: F, y: F, order: i32) -> i32;
    fn GdipDisposeImage(image: H) -> i32;
    fn GdipDeleteBrush(b: H) -> i32;
    fn GdipCreatePen1(c: u32, w: F, unit: i32, p: *mut H) -> i32;
    fn GdipSetPenLineCap197819(p: H, start: i32, end: i32, dash: i32) -> i32;
    fn GdipSetPenColor(p: H, c: u32) -> i32;
    fn GdipSetPenWidth(p: H, w: F) -> i32;
    fn GdipDeletePen(p: H) -> i32;
    fn GdipFillPolygon(g: H, b: H, p: *const PF, n: i32, mode: i32) -> i32;
    fn GdipDrawLine(g: H, p: H, x1: F, y1: F, x2: F, y2: F) -> i32;
    fn GdipDrawArc(g: H, p: H, x: F, y: F, w: F, h: F, start: F, sweep: F) -> i32;
    fn GdipCreatePath(mode: i32, p: *mut H) -> i32;
    fn GdipAddPathArc(p: H, x: F, y: F, w: F, h: F, start: F, sweep: F) -> i32;
    fn GdipAddPathBeziers(p: H, points: *const PF, n: i32) -> i32;
    fn GdipClosePathFigure(p: H) -> i32;
    fn GdipFillPath(g: H, b: H, p: H) -> i32;
    fn GdipDeletePath(p: H) -> i32;
    fn GdipResetPath(p: H) -> i32;
}

/// Once, before anything is drawn.
pub unsafe fn start() {
    // Without the thread that GDI+ would start for itself. It only matters for drawing right on the screen.
    let input = Input { ver: 1, cb: null_mut(), no_bg_thread: 1, no_codecs: 0 };
    GdiplusStartup(&mut 0, &input, [0usize; 2].as_mut_ptr().cast());
}

pub struct Tools {
    b: H,
    p: H,
    path: H,
}
impl Tools {
    pub unsafe fn new() -> Self {
        let mut t = Tools { b: null_mut(), p: null_mut(), path: null_mut() };
        GdipCreateSolidFill(0, &mut t.b);
        GdipCreatePen1(0, 1., 0, &mut t.p);
        GdipSetPenLineCap197819(t.p, 2, 2, 0); // round ends
        GdipCreatePath(0, &mut t.path);
        t
    }
    pub unsafe fn free(&self) {
        GdipDeleteBrush(self.b);
        GdipDeletePen(self.p);
        GdipDeletePath(self.path);
    }
}

/// A graphics context. It has to end before GDI writes text to the same device context.
pub struct Gx<'a> {
    g: H,
    tools: &'a Tools,
}
impl<'a> Gx<'a> {
    pub unsafe fn new(dc: H, tools: &'a Tools) -> Self {
        let mut g = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        GdipSetSmoothingMode(g, 4);
        Self { g, tools }
    }
    /// From here on, 0,0 is at x,y and everything is drawn this much bigger and turned by these degrees.
    pub unsafe extern "sysv64" fn place(&self, x: F, y: F, size: F, turn: F) {
        GdipResetWorldTransform(self.g);
        GdipTranslateWorldTransform(self.g, x, y, 0);
        GdipRotateWorldTransform(self.g, turn, 0);
        GdipScaleWorldTransform(self.g, size, size, 0);
    }
    /// For the lines and arcs that follow.
    pub unsafe fn pen(&self, c: u32, w: F) {
        GdipSetPenColor(self.tools.p, c);
        GdipSetPenWidth(self.tools.p, w);
    }
    pub unsafe fn ellipse(&self, c: u32, at: PF, rx: F, ry: F) {
        self.part(c, at, rx, ry, 360.);
    }
    /// An ellipse, or with 180 degrees only its lower half.
    pub unsafe fn part(&self, c: u32, at: PF, rx: F, ry: F, degrees: F) {
        self.shape(&[[at.x - rx, at.y - ry, 2. * rx, 2. * ry, 0., degrees]], c, c, 0., 0.);
    }
    pub unsafe extern "sysv64" fn line(&self, x1: F, y1: F, x2: F, y2: F) {
        GdipDrawLine(self.g, self.tools.p, x1, y1, x2, y2);
    }
    pub unsafe fn arc(&self, at: PF, rx: F, ry: F, start: F, sweep: F) {
        GdipDrawArc(self.g, self.tools.p, at.x - rx, at.y - ry, 2. * rx, 2. * ry, start, sweep);
    }
    pub unsafe fn poly(&self, c: u32, points: &[PF]) {
        GdipSetSolidFillColor(self.tools.b, c);
        GdipFillPolygon(self.g, self.tools.b, points.as_ptr(), points.len() as i32, 0);
    }
    /// An outline made of arcs (x, y, width, height, start, sweep) with straight lines between them.
    /// Its colour runs from `top` at y = `from` to `bottom` at y = `to`.
    pub unsafe fn shape(&self, arcs: &[[F; 6]], top: u32, bottom: u32, from: F, to: F) {
        let path = self.tools.path;
        GdipResetPath(path);
        for a in arcs {
            GdipAddPathArc(path, a[0], a[1], a[2], a[3], a[4], a[5]);
        }
        GdipClosePathFigure(path);
        let mut grad = null_mut();
        if top != bottom && GdipCreateLineBrush(&p(0., from), &p(0., to), top, bottom, 1, &mut grad) == 0 {
            GdipFillPath(self.g, grad, path);
            GdipDeleteBrush(grad);
        } else {
            GdipSetSolidFillColor(self.tools.b, top);
            GdipFillPath(self.g, self.tools.b, path);
        }
    }
    pub unsafe extern "sysv64" fn round_rect(&self, c: u32, l: F, t: F, w: F, h: F, rad: F) {
        let d = 2. * rad;
        let (r, b) = (l + w - d, t + h - d);
        self.shape(&[[l, t, d, d, 180., 90.], [r, t, d, d, 270., 90.], [r, b, d, d, 0., 90.], [l, b, d, d, 90., 90.]], c, c, 0., 0.);
    }
    /// Cuts an outline made of curves out of a picture whose corner is at x,y.
    pub unsafe fn cut_out(&self, curves: &[PF], picture: *mut u32, w: usize, h: usize, x: F, y: F) {
        let (mut image, mut brush) = (null_mut(), null_mut());
        GdipCreateBitmapFromScan0(w as i32, h as i32, w as i32 * 4, 0x22009, picture, &mut image); // 32 bit RGB
        GdipCreateTexture(image, 0, &mut brush);
        GdipTranslateTextureTransform(brush, x, y, 0);
        GdipResetPath(self.tools.path);
        GdipAddPathBeziers(self.tools.path, curves.as_ptr(), curves.len() as i32);
        GdipFillPath(self.g, brush, self.tools.path);
        GdipDeleteBrush(brush);
        GdipDisposeImage(image);
    }
}
impl Drop for Gx<'_> {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.g);
        }
    }
}
