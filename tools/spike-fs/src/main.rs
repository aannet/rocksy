//! Spike: file operations Rocksy will need on Windows. Throwaway code.
//!
//! Usage: spike-fs <target-folder> [--trash] [--name rocksy-spike-fs-<suffix>]
//!
//! Everything is created, renamed and (with `--trash` only) recycled inside one
//! new subfolder of the target folder. The program deletes nothing else and
//! never cleans up.

#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    win::run()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("spike-fs is a Windows program: build it with --target x86_64-pc-windows-gnullvm");
    std::process::exit(2);
}
