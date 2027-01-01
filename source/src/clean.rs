// The clean: everything Mem Reduct can do, in the order that gets the most out of the RAM.
use super::*;
use core::sync::atomic::AtomicUsize;

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtSetSystemInformation(class: u32, data: *mut c_void, size: u32) -> i32;
    fn RtlAdjustPrivilege(which: u32, on: u8, thread: u8, was: *mut u8) -> i32;
}
#[link(name = "kernel32", kind = "raw-dylib")]
extern "system" {
    fn CreateThread(sa: H, stack: usize, f: unsafe extern "system" fn(H) -> u32, p: H, flags: u32, id: H) -> H;
    fn GetExitCodeThread(h: H, code: *mut i32) -> i32;
    fn FindFirstVolumeW(name: *mut u16, n: u32) -> H;
    fn FindNextVolumeW(h: H, name: *mut u16, n: u32) -> i32;
    fn FindVolumeClose(h: H) -> i32;
    fn FlushFileBuffers(h: H) -> i32;
}

pub const STEPS: u32 = 8;
const PATIENCE: u32 = 3000; // ms
/// Taken all at once. If the PC is too full for more later on, the whole app would crash.
const STACK: usize = 16 << 10;
/// The step he is at, counted from 1, and 0 while he does nothing. (If anything in the app started with
/// another value than 0, the exe would be half a KB bigger.)
static STEP: AtomicUsize = AtomicUsize::new(0);
/// The step he is at, or a huge number while he does nothing.
pub fn at() -> usize {
    STEP.load(Ordering::Acquire).wrapping_sub(1)
}
pub fn go(to: usize) {
    STEP.store(to.wrapping_add(1), Ordering::Release);
}
pub const IDLE: usize = usize::MAX;

/// What came out of it.
#[derive(Clone, Copy)]
pub struct Outcome {
    pub mb: i32,
    pub tenths: u32, // of a second
    pub refused: u32, // steps that Windows didn't let him do
}
impl Outcome {
    pub fn worked(&self) -> bool {
        self.refused <= STEPS / 2
    }
}
pub static mut OUTCOME: Outcome = Outcome { mb: 0, tenths: 0, refused: 0 };

unsafe fn list(mut command: u32) -> i32 {
    NtSetSystemInformation(80, (&mut command as *mut u32).cast(), 4)
}
unsafe fn step(n: usize) -> i32 {
    #[cfg(feature = "test")]
    if n > 0 {
        if let Some(answer) = test::pretend(n) {
            return answer;
        }
    }
    match n {
        // Pages that hold exactly the same become one. First, or the copies get written to the page file too.
        0 => merge(),
        // Every program lets go of all its pages. What it still needs comes right back.
        1 => list(2),
        // So does the file cache.
        2 => NtSetSystemInformation(81, [0, 0, 0, usize::MAX, usize::MAX, 0, 0, 0].as_mut_ptr().cast(), 64),
        // Changes that only exist in the RAM go to the disk: of the registry, of files, and then all others.
        3 => NtSetSystemInformation(155, null_mut(), 0),
        4 => files(),
        5 => list(3),
        // Now nothing needs the copies on the standby list any more.
        6 => list(4),
        _ => list(5),
    }
}
unsafe fn files() -> i32 {
    let mut name = [0u16; 64];
    let find = FindFirstVolumeW(name.as_mut_ptr(), 64);
    if find as isize == -1 {
        return -1;
    }
    let mut answer = -1;
    loop {
        // Without its last backslash, the name means the whole volume.
        let end = wlen(&name) - 1;
        name[end] = 0;
        // It may be a card reader without a card, so it's fine if only some of them work.
        let volume = CreateFileW(name.as_ptr(), 0x10_0002, 3, null_mut(), 3, 0, null_mut());
        if volume as isize != -1 {
            FlushFileBuffers(volume);
            CloseHandle(volume);
            answer = 0;
        }
        if FindNextVolumeW(find, name.as_mut_ptr(), 64) == 0 {
            break;
        }
    }
    FindVolumeClose(find);
    answer
}

/// Merging usually takes half a second, but now and then a lot longer. Then the other steps don't
/// wait for it: it goes on next to them, even if they are done first.
unsafe fn merge() -> i32 {
    unsafe extern "system" fn inside(_: H) -> u32 {
        #[cfg(feature = "test")]
        if let Some(answer) = test::pretend(0) {
            return answer as u32;
        }
        NtSetSystemInformation(130, [0usize; 3].as_mut_ptr().cast(), 24) as u32
    }
    let mut answer = -1;
    let thread = CreateThread(null_mut(), STACK, inside, null_mut(), 0, null_mut());
    WaitForSingleObject(thread, PATIENCE);
    GetExitCodeThread(thread, &mut answer);
    CloseHandle(thread);
    answer
}

/// Cleans, and comes back when it's done. The result is how many steps were refused.
pub unsafe extern "system" fn run(_: H) -> u32 {
    for privilege in [5, 13] {
        RtlAdjustPrivilege(privilege, 1, 0, &mut 0);
    }
    let (before, began) = (in_use().1, now());
    let mut o = Outcome { mb: 0, tenths: 0, refused: 0 };
    for n in 0..STEPS as usize {
        go(n);
        #[cfg(feature = "test")]
        let since = now();
        let answer = step(n);
        #[cfg(feature = "test")]
        test::took(n, since);
        // A step that this Windows doesn't have (not supported) isn't a problem.
        if answer < 0 && answer != 0xc000_00bb_u32 as i32 {
            o.refused += 1;
        }
    }
    o.tenths = blob::whole((now() - began) as F * 10. / app().freq as F) as u32;
    o.mb = before - in_use().1;
    #[cfg(feature = "test")]
    test::pretend_freed(&mut o.mb);
    OUTCOME = o;
    go(IDLE);
    o.refused
}
pub fn busy() -> bool {
    at() != IDLE
}
/// Only when he isn't busy.
pub fn outcome() -> Outcome {
    unsafe { OUTCOME }
}
/// Starts a clean in the background. Says no if there is one already.
pub unsafe fn start() -> bool {
    if busy() {
        return false;
    }
    go(0);
    let thread = CreateThread(null_mut(), STACK, run, null_mut(), 0, null_mut());
    if thread.is_null() {
        run(null_mut()); // no memory left for a thread. Then he can't move for a moment, but it helps.
    }
    CloseHandle(thread);
    true
}
