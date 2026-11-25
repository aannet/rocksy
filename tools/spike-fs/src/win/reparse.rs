//! Question 3: detection of junctions and symbolic links.

use super::{case_dir, names, wide, Report};
use std::fs;
use std::io;
use std::os::windows::fs::{symlink_dir, symlink_file, MetadataExt};
use std::path::Path;
use std::process::Command;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::{
    FindClose, FindFirstFileW, MoveFileExW, FILE_ATTRIBUTE_REPARSE_POINT, MOVE_FILE_FLAGS,
    WIN32_FIND_DATAW,
};

const TAG_MOUNT_POINT: u32 = 0xA000_0003;
const TAG_SYMLINK: u32 = 0xA000_000C;

/// Attributes of the entry itself (`symlink_metadata` does not follow links).
fn attributes(p: &Path) -> io::Result<u32> {
    Ok(fs::symlink_metadata(p)?.file_attributes())
}

pub fn is_reparse(p: &Path) -> bool {
    attributes(p)
        .map(|a| a & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0)
        .unwrap_or(false)
}

/// Reparse tag from the directory entry; `None` when not a reparse point.
fn reparse_tag(p: &Path) -> windows::core::Result<Option<u32>> {
    let w = wide(p);
    let mut data = WIN32_FIND_DATAW::default();
    unsafe {
        let h = FindFirstFileW(PCWSTR(w.as_ptr()), &mut data)?;
        let _ = FindClose(h);
    }
    Ok((data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0).then_some(data.dwReserved0))
}

fn describe(p: &Path) -> String {
    let meta = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) => return format!("metadata error {e}"),
    };
    let tag = match reparse_tag(p) {
        Ok(None) => "none".to_string(),
        Ok(Some(TAG_MOUNT_POINT)) => "mount point (junction)".to_string(),
        Ok(Some(TAG_SYMLINK)) => "symbolic link".to_string(),
        Ok(Some(t)) => format!("{t:#010x}"),
        Err(e) => format!("error {e}"),
    };
    format!(
        "attributes {:#010x}, reparse point {}, tag {tag}, std is_symlink {}, is_dir {}",
        meta.file_attributes(),
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0,
        meta.file_type().is_symlink(),
        meta.is_dir(),
    )
}

/// An ordinary entry must carry no reparse flag.
fn ordinary(r: &mut Report, label: &str, p: &Path) {
    r.check(!is_reparse(p), label, describe(p));
}

fn link(r: &mut Report, label: &str, p: &Path, tag: u32) {
    let ok = is_reparse(p)
        && matches!(reparse_tag(p), Ok(Some(t)) if t == tag)
        && fs::symlink_metadata(p)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
    r.check(ok, label, describe(p));
}

pub fn run(r: &mut Report, root: &Path) -> io::Result<()> {
    r.section("3. reparse points (junctions, symbolic links)");
    let d = case_dir(root, "reparse")?;
    let target = case_dir(&d, "target-dir")?;
    fs::write(target.join("inner.md"), "inner")?;
    fs::write(d.join("file.md"), "ordinary")?;
    fs::write(d.join("empty.md"), "")?;
    ordinary(r, "ordinary-file", &d.join("file.md"));
    ordinary(r, "ordinary-empty-file", &d.join("empty.md"));
    ordinary(r, "ordinary-folder", &target);
    match fs::hard_link(d.join("file.md"), d.join("hard.md")) {
        Ok(()) => ordinary(
            r,
            "hard-link (expected: looks ordinary)",
            &d.join("hard.md"),
        ),
        Err(e) => r.info("hard-link", format!("not created: {e}")),
    }

    // Relative names only, run from inside the folder: no cmd.exe quoting issue.
    let out = Command::new("cmd.exe")
        .args(["/d", "/c", "mklink", "/J", "junction", "target-dir"])
        .current_dir(&d)
        .output();
    let junction = d.join("junction");
    match out {
        Ok(o) if o.status.success() => {
            link(r, "junction", &junction, TAG_MOUNT_POINT);
            let through = junction.join("inner.md");
            r.info("file reached through the junction", describe(&through));
            r.info(
                "canonicalize through the junction resolves to target-dir",
                format!(
                    "{}",
                    fs::canonicalize(&through)
                        .map(|p| p.parent().is_some_and(|p| p.ends_with("target-dir")))
                        .unwrap_or(false)
                ),
            );
            // Renaming a junction must move the link, not its target.
            let renamed = d.join("junction-renamed");
            let (f, t) = (wide(&junction), wide(&renamed));
            let res =
                unsafe { MoveFileExW(PCWSTR(f.as_ptr()), PCWSTR(t.as_ptr()), MOVE_FILE_FLAGS(0)) };
            r.check(
                res.is_ok() && is_reparse(&renamed) && target.join("inner.md").exists(),
                "rename-junction-moves-the-link-only",
                format!("{res:?}; listing: {:?}", names(&d)?),
            );
        }
        Ok(o) => r.info(
            "junction",
            format!("not created: {}", String::from_utf8_lossy(&o.stderr).trim()),
        ),
        Err(e) => r.info("junction", format!("not created: {e}")),
    }
    match symlink_dir("target-dir", d.join("symlink-dir")) {
        Ok(()) => link(r, "symlink-to-folder", &d.join("symlink-dir"), TAG_SYMLINK),
        Err(e) => r.info(
            "symlink-to-folder",
            format!("not created (needs developer mode or elevation): {e}"),
        ),
    }
    match symlink_file("file.md", d.join("symlink-file.md")) {
        Ok(()) => link(
            r,
            "symlink-to-file",
            &d.join("symlink-file.md"),
            TAG_SYMLINK,
        ),
        Err(e) => r.info(
            "symlink-to-file",
            format!("not created (needs developer mode or elevation): {e}"),
        ),
    }
    Ok(())
}
