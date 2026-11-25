//! Question 4: Recycle Bin without any permanent deletion.
//!
//! Guard: `PreDeleteItem` returns an error unless the shell announces
//! `TSF_DELETE_RECYCLE_IF_POSSIBLE`, which cancels the operation before the
//! item is touched. `PostDeleteItem` must then hand back the item in the bin.

use super::{case_dir, wide, Report};
use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::Path;
use windows::core::{implement, ComObject, Ref, HRESULT, PCWSTR};
use windows::Win32::Foundation::E_ABORT;
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetVolumeInformationW, GetVolumePathNameW,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::*;

pub fn volume_info(r: &mut Report, root: &Path) -> io::Result<()> {
    r.section("volume (read-only queries)");
    let path = wide(root);
    let mut vol = [0u16; 261];
    unsafe { GetVolumePathNameW(PCWSTR(path.as_ptr()), &mut vol) }.map_err(io::Error::other)?;
    let end = vol.iter().position(|&c| c == 0).unwrap_or(0);
    r.info("volume root", String::from_utf16_lossy(&vol[..end]));
    let drive = unsafe { GetDriveTypeW(PCWSTR(vol.as_ptr())) };
    r.info(
        "GetDriveTypeW",
        format!("{drive} (2 removable, 3 fixed, 4 remote)"),
    );
    let mut fsname = [0u16; 261];
    let mut flags = 0u32;
    match unsafe {
        GetVolumeInformationW(
            PCWSTR(vol.as_ptr()),
            None,
            None,
            None,
            Some(&mut flags),
            Some(&mut fsname),
        )
    } {
        Ok(()) => {
            let end = fsname.iter().position(|&c| c == 0).unwrap_or(0);
            r.info(
                "file system",
                format!(
                    "{}, flags {flags:#010x}",
                    String::from_utf16_lossy(&fsname[..end])
                ),
            );
        }
        Err(e) => r.info("file system", format!("error {e}")),
    }
    let mut bin = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        ..Default::default()
    };
    // The answer says whether the shell knows a bin there, not that a deletion would use it.
    match unsafe { SHQueryRecycleBinW(PCWSTR(vol.as_ptr()), &mut bin) } {
        Ok(()) => r.info("SHQueryRecycleBinW", "succeeded"),
        Err(e) => r.info(
            "SHQueryRecycleBinW",
            format!("failed: {:#010x} {}", e.code().0 as u32, e.message().trim()),
        ),
    }
    Ok(())
}

#[derive(Default)]
struct Seen {
    /// `dwFlags` of every `PreDeleteItem` call.
    pre: Vec<u32>,
    vetoed: bool,
    /// (`dwFlags`, `hrDelete`, an item in the bin was returned) per `PostDeleteItem`.
    post: Vec<(u32, HRESULT, bool)>,
}

#[implement(IFileOperationProgressSink)]
struct Guard {
    /// Cancel everything: proves that the veto itself protects the item.
    veto_all: bool,
    seen: RefCell<Seen>,
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Guard_Impl {
    fn PreDeleteItem(&self, flags: u32, _item: Ref<'_, IShellItem>) -> windows::core::Result<()> {
        let recycles = flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 != 0;
        let mut seen = self.seen.borrow_mut();
        seen.pre.push(flags);
        if self.veto_all || !recycles {
            seen.vetoed = true;
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        flags: u32,
        _item: Ref<'_, IShellItem>,
        result: HRESULT,
        new_item: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        let in_bin = new_item.as_ref().is_some();
        self.seen.borrow_mut().post.push((flags, result, in_bin));
        // Anything permanently deleted cancels what is still pending.
        if result.is_ok() && !in_bin {
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Err(E_ABORT.into())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

struct Outcome {
    seen: Seen,
    performed: windows::core::Result<()>,
    aborted: Option<bool>,
}

/// Queues one item and performs the deletion under the guard. Any failure to
/// set up returns before `PerformOperations`.
fn guarded_delete(path: &Path, veto_all: bool) -> windows::core::Result<Outcome> {
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        op.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOFX_ADDUNDORECORD
                | FOFX_EARLYFAILURE
                | FOF_NOERRORUI
                | FOF_SILENT
                | FOF_NOCONFIRMATION,
        )?;
        let w = wide(path);
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)?;
        let guard = ComObject::new(Guard {
            veto_all,
            seen: RefCell::default(),
        });
        let sink: IFileOperationProgressSink = guard.to_interface();
        let cookie = op.Advise(&sink)?;
        op.DeleteItem(&item, None)?;
        let performed = op.PerformOperations();
        let aborted = op.GetAnyOperationsAborted().ok().map(|b| b.as_bool());
        let _ = op.Unadvise(cookie);
        let seen = guard.seen.take();
        Ok(Outcome {
            seen,
            performed,
            aborted,
        })
    }
}

fn describe(o: &Outcome, still_there: bool) -> String {
    let pre: Vec<String> = o.seen.pre.iter().map(|f| format!("{f:#010x}")).collect();
    let post: Vec<String> = o
        .seen
        .post
        .iter()
        .map(|(f, hr, bin)| {
            format!(
                "(flags {f:#010x}, hr {:#010x}, item in bin {bin})",
                hr.0 as u32
            )
        })
        .collect();
    let performed = match &o.performed {
        Ok(()) => "ok".to_string(),
        Err(e) => format!("{:#010x}", e.code().0 as u32),
    };
    format!(
        "PreDeleteItem flags {pre:?}, vetoed {}, PostDeleteItem {post:?}, PerformOperations {performed}, aborted {:?}, item still at its path {still_there}",
        o.seen.vetoed, o.aborted
    )
}

pub fn run(r: &mut Report, root: &Path) -> io::Result<()> {
    r.section("4. Recycle Bin (--trash)");
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(io::Error::other)?;
    let d = case_dir(root, "recycle")?;
    let file = d.join("rocksy-spike-recycle-me.md");
    fs::write(&file, "created by spike-fs, safe to purge")?;
    let folder = case_dir(&d, "rocksy-spike-recycle-folder")?;
    fs::write(
        folder.join("inner.md"),
        "created by spike-fs, safe to purge",
    )?;

    for (label, path) in [("file", &file), ("folder", &folder)] {
        // Step 1: veto everything. Nothing may move.
        let o = guarded_delete(path, true).map_err(io::Error::other)?;
        let there = path.exists();
        let ok = there && o.seen.vetoed;
        r.check(ok, &format!("veto-probe-{label}"), describe(&o, there));
        if !ok {
            r.info(
                "recycle",
                "the veto was not proven: remaining deletions are not attempted",
            );
            break;
        }
        // Step 2: allow only a deletion announced as a recycle.
        let o = guarded_delete(path, false).map_err(io::Error::other)?;
        let there = path.exists();
        let recycled = !there
            && !o.seen.vetoed
            && !o.seen.post.is_empty()
            && o.seen.post.iter().all(|(_, hr, bin)| hr.is_ok() && *bin);
        let refused = there && o.seen.vetoed;
        let verdict = if recycled {
            "RECYCLED (check it by hand in the Recycle Bin)"
        } else if refused {
            "REFUSED by the guard, item kept (no usable Recycle Bin here)"
        } else if there {
            "NOT DELETED, item kept"
        } else {
            "DANGER: item gone without proof that it is in the Recycle Bin"
        };
        r.check(
            recycled || refused,
            &format!("guarded-recycle-{label}"),
            format!("{verdict}; {}", describe(&o, there)),
        );
    }
    Ok(())
}
