//! Questions 1 and 2: rename without replacement, case-only rename.

use super::{case_dir, names, wide, Report};
use std::fs;
use std::io;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS};

/// `MoveFileExW` with no flag: no replacement, no copy across volumes.
fn move_no_replace(from: &Path, to: &Path) -> windows::core::Result<()> {
    let (f, t) = (wide(from), wide(to));
    unsafe { MoveFileExW(PCWSTR(f.as_ptr()), PCWSTR(t.as_ptr()), MOVE_FILE_FLAGS(0)) }
}

fn describe<E: std::fmt::Display>(r: &Result<(), E>) -> String {
    match r {
        Ok(()) => "ok".into(),
        Err(e) => format!("error {e}"),
    }
}

fn code(r: &windows::core::Result<()>) -> String {
    match r {
        Ok(()) => "ok".into(),
        Err(e) => {
            // HRESULT_FROM_WIN32: the low word is the Win32 error code.
            let hr = e.code().0 as u32;
            format!(
                "Win32 error {} ({hr:#010x}) {}",
                hr & 0xFFFF,
                e.message().trim()
            )
        }
    }
}

/// Every path below `p` with file contents: equal snapshots mean untouched.
fn snapshot(p: &Path) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    if p.is_dir() {
        for n in names(p)? {
            for s in snapshot(&p.join(&n))? {
                out.push(format!("{n}/{s}"));
            }
        }
        out.push("(dir)".into());
    } else {
        out.push(format!("={}", fs::read_to_string(p)?));
    }
    Ok(out)
}

#[derive(Clone, Copy)]
enum Kind {
    File,
    EmptyDir,
    FullDir,
}

fn make(p: &Path, kind: Kind, content: &str) -> io::Result<()> {
    match kind {
        Kind::File => fs::write(p, content),
        Kind::EmptyDir => fs::create_dir(p),
        Kind::FullDir => {
            fs::create_dir(p)?;
            fs::write(p.join("inner.md"), content)
        }
    }
}

/// The destination exists: the call must fail and both sides stay untouched.
fn refused(
    r: &mut Report,
    dir: &Path,
    label: &str,
    from: (&str, Kind),
    to: (&str, Kind),
) -> io::Result<()> {
    let d = case_dir(dir, label)?;
    let (src, dst) = (d.join(from.0), d.join(to.0));
    make(&src, from.1, "source")?;
    make(&dst, to.1, "destination")?;
    let before = snapshot(&d)?;
    let res = move_no_replace(&src, &dst);
    let untouched = snapshot(&d)? == before;
    r.check(
        res.is_err() && untouched,
        label,
        format!("{}; both sides untouched: {untouched}", code(&res)),
    );
    Ok(())
}

fn moved(r: &mut Report, dir: &Path, label: &str, kind: Kind) -> io::Result<()> {
    let d = case_dir(dir, label)?;
    let (src, dst) = (d.join("old"), d.join("new"));
    make(&src, kind, "source")?;
    let before = snapshot(&src)?;
    let res = move_no_replace(&src, &dst);
    let ok = res.is_ok() && !src.exists() && snapshot(&dst).map(|s| s == before).unwrap_or(false);
    r.check(ok, label, code(&res));
    Ok(())
}

fn case_only(
    r: &mut Report,
    dir: &Path,
    label: &str,
    kind: Kind,
    from: &str,
    to: &str,
) -> io::Result<()> {
    let d = case_dir(dir, label)?;
    make(&d.join(from), kind, "source")?;
    let before = snapshot(&d.join(from))?;
    let res = move_no_replace(&d.join(from), &d.join(to));
    let listed = names(&d)?;
    let same = snapshot(&d.join(to)).map(|s| s == before).unwrap_or(false);
    r.check(
        res.is_ok() && listed == [to] && same,
        label,
        format!(
            "{}; listing after: {listed:?}; content kept: {same}",
            code(&res)
        ),
    );
    Ok(())
}

pub fn run(r: &mut Report, root: &Path) -> io::Result<()> {
    use Kind::*;
    r.section("1. rename without replacement (MoveFileExW, flags 0)");
    let d = case_dir(root, "rename")?;
    moved(r, &d, "file-to-free-name", File)?;
    moved(r, &d, "folder-to-free-name", FullDir)?;
    refused(r, &d, "file-onto-file", ("a.md", File), ("b.md", File))?;
    refused(
        r,
        &d,
        "file-onto-file-other-case",
        ("a.md", File),
        ("B.MD", File),
    )?;
    refused(
        r,
        &d,
        "file-onto-empty-folder",
        ("a.md", File),
        ("b", EmptyDir),
    )?;
    refused(
        r,
        &d,
        "file-onto-full-folder",
        ("a.md", File),
        ("b", FullDir),
    )?;
    refused(r, &d, "folder-onto-file", ("a", FullDir), ("b.md", File))?;
    refused(
        r,
        &d,
        "folder-onto-empty-folder",
        ("a", FullDir),
        ("b", EmptyDir),
    )?;
    refused(
        r,
        &d,
        "folder-onto-full-folder",
        ("a", FullDir),
        ("b", FullDir),
    )?;

    // Same two names, but the destination differs only in case from another entry.
    let c = case_dir(&d, "other-entry-differs-in-case")?;
    fs::write(c.join("a.md"), "source")?;
    fs::write(c.join("target.md"), "destination")?;
    let res = move_no_replace(&c.join("a.md"), &c.join("Target.MD"));
    let kept = fs::read_to_string(c.join("target.md")).ok().as_deref() == Some("destination");
    r.check(
        res.is_err() && kept,
        "onto-name-equal-ignoring-case",
        format!("{}; listing: {:?}", code(&res), names(&c)?),
    );

    let c = case_dir(&d, "folder-into-itself")?;
    make(&c.join("a"), FullDir, "source")?;
    let before = snapshot(&c)?;
    let res = move_no_replace(&c.join("a"), &c.join("a").join("sub"));
    r.check(
        res.is_err() && snapshot(&c)? == before,
        "folder-into-own-subfolder",
        code(&res),
    );

    let c = case_dir(&d, "missing-parent")?;
    fs::write(c.join("a.md"), "source")?;
    let res = move_no_replace(&c.join("a.md"), &c.join("absent").join("a.md"));
    r.check(
        res.is_err() && !c.join("absent").exists(),
        "destination-parent-missing",
        code(&res),
    );

    let c = case_dir(&d, "same-name")?;
    fs::write(c.join("a.md"), "source")?;
    let res = move_no_replace(&c.join("a.md"), &c.join("a.md"));
    r.info(
        "file-onto-itself",
        format!("{}; listing: {:?}", code(&res), names(&c)?),
    );

    let c = case_dir(&d, "std-rename")?;
    fs::write(c.join("a.md"), "source")?;
    fs::write(c.join("b.md"), "destination")?;
    let res = fs::rename(c.join("a.md"), c.join("b.md"));
    r.info(
        "contrast std::fs::rename file-onto-file",
        format!(
            "{}; b.md now holds {:?}",
            describe(&res),
            fs::read_to_string(c.join("b.md")).ok()
        ),
    );

    let c = case_dir(&d, "open-file")?;
    fs::write(c.join("a.md"), "source")?;
    let handle = fs::File::open(c.join("a.md"))?;
    let res = move_no_replace(&c.join("a.md"), &c.join("b.md"));
    drop(handle);
    r.info("rename-file-open-with-share-delete", code(&res));

    let c = case_dir(&d, "open-child")?;
    make(&c.join("a"), FullDir, "source")?;
    let handle = fs::File::open(c.join("a").join("inner.md"))?;
    let res = move_no_replace(&c.join("a"), &c.join("b"));
    drop(handle);
    r.info("rename-folder-with-open-child", code(&res));

    r.section("2. case-only rename");
    let d = case_dir(root, "case")?;
    case_only(r, &d, "case-file", File, "note.md", "Note.md")?;
    case_only(
        r,
        &d,
        "case-file-accented",
        File,
        "\u{e9}t\u{e9}.md",
        "\u{c9}t\u{e9}.md",
    )?;
    case_only(r, &d, "case-extension", File, "note.MD", "note.md")?;
    case_only(r, &d, "case-folder", FullDir, "projects", "Projects")?;
    let c = case_dir(&d, "case-probe")?;
    fs::write(c.join("probe.md"), "x")?;
    r.info(
        "volume lookup ignores case",
        format!("{}", c.join("PROBE.MD").exists()),
    );
    Ok(())
}
