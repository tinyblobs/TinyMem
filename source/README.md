# TinyMem

Gets everything that isn't being used out of the RAM: all eight parts of Mem Reduct, every time. Rust
without the standard library: plain Win32, a few undocumented Windows calls and GDI+, no dependencies.

- `src/clean.rs`: the clean. Eight steps, one pass, on a thread of its own.
- `src/main.rs`: window, the number by the clock, the settings (`HKCU\Software\TinyMem`: `Every` in
  minutes, `Above` in percent, 0 is never) and the sign-in task. One tick a second keeps the number right
  and starts the timed cleans. Apart from that, nothing runs while the panel is closed.
- `src/blob.rs`: the character. `src/paint.rs`: drawing with GDI+.
- `src/test.rs`: only in the test build. Pretend cleans, off the screen, with settings of its own. It also
  draws any state into a picture.
- `res/`: icon and manifest. `tools/icon.ps1` makes the icon, with a test build that draws him.
- `build.rs`: puts the icon, manifest, name and version into the exe.

## Build

Run `build.cmd`. It needs only Rust with `rust-src`: an installed one, or a portable one in a folder called
`rust` next to this app's folder. It builds for the MSVC target, because there the calls go straight into the
DLLs of Windows, but with Rust's own linker, so Visual Studio isn't needed.
The version is in `Cargo.toml` (and `Cargo.lock`). Exit the running TinyMem first.

Test build: the same `cargo build` with `--features test` and the variables that `build.cmd` sets. The top of
`src/test.rs` says what it can do.

## Good to know

- `TinyMem.exe /clean` cleans once without a window, or tells the running one to. Its exit code is how many
  steps Windows refused. `/tray` starts him closed.
- "Start with Windows" is the scheduled task `TinyMem`, because the app needs administrator rights.
- Duplicates are merged first. Otherwise every copy gets written to the page file, and when that is full,
  other pages have to stay in the RAM. It usually takes half a second. After 3 seconds the other steps stop
  waiting for it.
- Working sets are emptied before the changed pages are written, and the standby list goes last. In any
  other order some of it is still there afterwards.

## References

- https://github.com/henrypp/memreduct
- https://ntdoc.m417z.com/system_memory_list_command
- https://learn.microsoft.com/en-us/windows/win32/memory/working-set
