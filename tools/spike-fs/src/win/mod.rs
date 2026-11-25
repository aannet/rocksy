mod rename;
mod reparse;
mod trash;

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const PREFIX: &str = "rocksy-spike-fs-";
const USAGE: &str = "usage: spike-fs <target-folder> [--trash] [--name rocksy-spike-fs-<suffix>]";

/// Plain text report. PASS and FAIL compare with the expected behaviour,
/// INFO is an observation without expectation.
#[derive(Default)]
pub struct Report {
    pass: u32,
    fail: u32,
}

impl Report {
    pub fn section(&self, title: &str) {
        println!("\n== {title}");
    }
    pub fn check(&mut self, ok: bool, what: &str, detail: impl AsRef<str>) {
        if ok {
            self.pass += 1;
        } else {
            self.fail += 1;
        }
        println!(
            "[{}] {what}: {}",
            if ok { "PASS" } else { "FAIL" },
            detail.as_ref()
        );
    }
    pub fn info(&self, what: &str, detail: impl AsRef<str>) {
        println!("[INFO] {what}: {}", detail.as_ref());
    }
}

/// NUL-terminated UTF-16.
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// Names exactly as the directory listing returns them (case included), sorted.
pub fn names(dir: &Path) -> io::Result<Vec<String>> {
    let mut v = Vec::new();
    for e in fs::read_dir(dir)? {
        v.push(e?.file_name().to_string_lossy().into_owned());
    }
    v.sort();
    Ok(v)
}

/// Creates a new scratch directory for one test case.
pub fn case_dir(root: &Path, name: &str) -> io::Result<PathBuf> {
    let d = root.join(name);
    fs::create_dir(&d)?;
    Ok(d)
}

struct Args {
    target: PathBuf,
    trash: bool,
    name: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut target = None;
    let mut trash = false;
    let mut name = None;
    let mut it = std::env::args_os().skip(1);
    while let Some(a) = it.next() {
        match a.to_str() {
            Some("--trash") => trash = true,
            Some("--name") => {
                let n = it
                    .next()
                    .and_then(|n| n.into_string().ok())
                    .ok_or("--name needs a value")?;
                let suffix = n.strip_prefix(PREFIX).unwrap_or("");
                if suffix.is_empty()
                    || !suffix
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-')
                {
                    return Err(format!("--name must be {PREFIX}<letters, digits, dashes>"));
                }
                name = Some(n);
            }
            Some(s) if s.starts_with('-') => return Err(format!("unknown option {s}")),
            _ if target.is_none() => target = Some(PathBuf::from(a)),
            _ => return Err("only one target folder is accepted".into()),
        }
    }
    Ok(Args {
        target: target.ok_or("missing target folder")?,
        trash,
        name,
    })
}

/// Creates (or accepts, if empty) the only folder the program works in.
fn prepare_root(args: &Args) -> Result<PathBuf, String> {
    // `absolute`, not `canonicalize`: the path stays as typed (drive letter kept).
    let target = std::path::absolute(&args.target).map_err(|e| format!("bad target path: {e}"))?;
    if !target.is_dir() {
        return Err("the target folder does not exist or is not a folder".into());
    }
    if target.ancestors().any(|a| a.join(".obsidian").exists()) {
        return Err("the target is inside a vault (.obsidian found): refused".into());
    }
    let name = args.name.clone().unwrap_or_else(|| {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        format!("{PREFIX}{ms}-{}", std::process::id())
    });
    let root = target.join(name);
    match fs::create_dir(&root) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let meta = fs::symlink_metadata(&root)
                .map_err(|e| format!("cannot inspect the subfolder: {e}"))?;
            if !meta.is_dir() || reparse::is_reparse(&root) {
                return Err("the subfolder exists and is not an ordinary folder: refused".into());
            }
        }
        Err(e) => return Err(format!("cannot create the subfolder: {e}")),
    }
    if !names(&root)
        .map_err(|e| format!("cannot list the subfolder: {e}"))?
        .is_empty()
    {
        return Err("the subfolder is not empty: refused".into());
    }
    Ok(root)
}

pub fn run() -> ExitCode {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let root = match prepare_root(&args) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    println!("spike-fs report");
    println!("work folder: {}", root.display());
    println!(
        "recycle test: {}",
        if args.trash {
            "ENABLED (--trash)"
        } else {
            "disabled"
        }
    );

    let mut r = Report::default();
    type Step = fn(&mut Report, &Path) -> io::Result<()>;
    let steps: [(&str, Step); 3] = [
        ("volume", trash::volume_info),
        ("rename", rename::run),
        ("reparse", reparse::run),
    ];
    for (name, step) in steps {
        if let Err(e) = step(&mut r, &root) {
            r.check(false, name, format!("section stopped: {e}"));
        }
    }
    if args.trash {
        if let Err(e) = trash::run(&mut r, &root) {
            r.check(false, "recycle", format!("section stopped: {e}"));
        }
    } else {
        r.section("recycle bin");
        r.info(
            "skipped",
            "no --trash flag: nothing was deleted or sent to the Recycle Bin",
        );
    }
    println!("\nsummary: {} PASS, {} FAIL", r.pass, r.fail);
    println!("the work folder is left in place; delete it by hand after reading the report");
    if r.fail == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
