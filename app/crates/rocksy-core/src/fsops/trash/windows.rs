//! The Windows Recycle Bin, through `IFileOperation` ("Windows implementation"
//! in `docs/specs/tree-operations.md`). Never executed by an agent: its real
//! behaviour is an owner check.
//!
//! This file only talks to the shell. What is allowed and what the result
//! means is decided in `outcome.rs`.

use super::outcome::{
    check_shell_limits, outcome, shell_path, Manifest, ShellReport, DELETE_RECYCLE_IF_POSSIBLE,
};
use super::{unavailable, Trash};
use crate::error::Result;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use windows::core::{implement, ComObject, Ref, HRESULT, PCWSTR};
use windows::Win32::Foundation::E_ABORT;
use windows::Win32::Storage::FileSystem::GetVolumePathNameW;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::{
    FileOperation, IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    SHCreateItemFromParsingName, SHQueryRecycleBinW, FOFX_ADDUNDORECORD, FOFX_EARLYFAILURE,
    FOFX_RECYCLEONDELETE, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHQUERYRBINFO,
    SICHINT_CANONICAL, SICHINT_TEST_FILESYSPATH_IF_NOT_EQUAL, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};

const _: () = assert!(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == DELETE_RECYCLE_IF_POSSIBLE);

/// The Recycle Bin.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsTrash;

impl Trash for WindowsTrash {
    fn trash(&self, path: &Path) -> Result<()> {
        let text = path.to_str().ok_or_else(|| unavailable("path is not valid Unicode", path))?;
        let plain = shell_path(text)?;
        let manifest = Manifest::of(Path::new(&plain))?;
        check_shell_limits(&manifest)?;
        let report = on_apartment_thread(plain, path)?;
        outcome(&report, manifest.state()).into_result(path)
    }
}

fn lock(report: &Mutex<ShellReport>) -> MutexGuard<'_, ShellReport> {
    report.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs the operation on its own single-threaded apartment. An error means
/// that nothing was performed; once `PerformOperations` was called, the report
/// is returned whatever happened, and the disk has the last word.
fn on_apartment_thread(plain: String, path: &Path) -> Result<ShellReport> {
    let report = Arc::new(Mutex::new(ShellReport::default()));
    let performing = Arc::new(AtomicBool::new(false));
    let worker = {
        let (report, performing) = (report.clone(), performing.clone());
        std::thread::Builder::new()
            .name("rocksy-trash".into())
            .spawn(move || recycle(&plain, report, &performing))
            .map_err(|e| unavailable(e, path))?
    };
    let ended = worker.join();
    if !performing.load(Ordering::SeqCst) {
        return Err(match ended {
            Ok(Err(e)) => unavailable(format!("the shell refused: {e}"), path),
            _ => unavailable("the operation could not be prepared", path),
        });
    }
    let report = lock(&report).clone();
    Ok(report)
}

/// Balances `CoInitializeEx`. Declared before the COM objects, so dropped
/// after them.
struct Apartment;

impl Apartment {
    fn enter() -> windows::core::Result<Self> {
        // SAFETY: called on a thread this module has just created.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.ok()?;
        Ok(Apartment)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: matches the successful initialisation of `enter`.
        unsafe { CoUninitialize() }
    }
}

/// A cheap early refusal: no answer about a Recycle Bin on this volume. Its
/// success proves nothing about the deletion.
fn query_recycle_bin(wide: &[u16]) -> windows::core::Result<()> {
    let mut volume = [0u16; 261];
    let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    // SAFETY: `wide` and the volume buffer are NUL-terminated and live through
    // the calls; `info` carries its size.
    unsafe {
        GetVolumePathNameW(PCWSTR(wide.as_ptr()), &mut volume)?;
        SHQueryRecycleBinW(PCWSTR(volume.as_ptr()), &mut info)
    }
}

/// One item, one operation. Any failure before `PerformOperations` returns
/// with nothing done.
fn recycle(plain: &str, report: Arc<Mutex<ShellReport>>, performing: &AtomicBool) -> windows::core::Result<()> {
    let _apartment = Apartment::enter()?;
    // `shell_path` refused any NUL.
    let wide: Vec<u16> = plain.encode_utf16().chain(std::iter::once(0)).collect();
    query_recycle_bin(&wide)?;
    // SAFETY: COM is initialised on this thread; `wide` is NUL-terminated.
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOFX_ADDUNDORECORD
                | FOFX_EARLYFAILURE
                | FOF_NOERRORUI
                | FOF_SILENT
                | FOF_NOCONFIRMATION,
        )?;
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)?;
        let sink: IFileOperationProgressSink =
            ComObject::new(Guard { item: item.clone(), report: report.clone() }).to_interface();
        // Without the guard attached, nothing is queued nor performed.
        let cookie = operation.Advise(&sink)?;
        operation.DeleteItem(&item, None)?;
        performing.store(true, Ordering::SeqCst);
        let performed = operation.PerformOperations().is_ok();
        let aborted = operation.GetAnyOperationsAborted().ok().map(|b| b.as_bool());
        {
            let mut report = lock(&report);
            report.performed = performed;
            report.aborted = aborted;
        }
        let _ = operation.Unadvise(cookie);
    }
    Ok(())
}

/// The progress sink: vetoes and records. Its methods must not panic (they are
/// called from the shell). Every operation other than a deletion is refused.
#[implement(IFileOperationProgressSink)]
struct Guard {
    item: IShellItem,
    report: Arc<Mutex<ShellReport>>,
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Guard_Impl {
    fn PreDeleteItem(&self, flags: u32, item: Ref<'_, IShellItem>) -> windows::core::Result<()> {
        let hint = (SICHINT_CANONICAL.0 | SICHINT_TEST_FILESYSPATH_IF_NOT_EQUAL.0) as u32;
        let for_item = item.as_ref().is_some_and(|other| {
            // SAFETY: both are live shell items of this apartment.
            unsafe { self.item.Compare(other, hint) }.is_ok_and(|order| order == 0)
        });
        if lock(&self.report).pre_delete(flags, for_item) {
            Ok(())
        } else {
            Err(E_ABORT.into())
        }
    }
    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<'_, IShellItem>,
        result: HRESULT,
        new_item: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        if lock(&self.report).post_delete(result.is_ok(), new_item.as_ref().is_some()) {
            Ok(())
        } else {
            Err(E_ABORT.into())
        }
    }
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<'_, IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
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
