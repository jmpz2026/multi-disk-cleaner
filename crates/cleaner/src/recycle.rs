//! Recycle Bin through `IFileOperation`. Refuses whenever Windows would delete permanently.

use crate::{wide, Reason};
use std::cell::RefCell;
use std::rc::Rc;
use windows::Win32::Foundation::E_ABORT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows_core::{implement, Ref, Result, HRESULT, PCWSTR};

#[derive(Default)]
struct Seen {
    refused: bool,
    error: Option<HRESULT>,
    bin_path: Option<String>,
}

#[implement(IFileOperationProgressSink)]
struct Sink(Rc<RefCell<Seen>>);

type Item<'a> = Ref<'a, IShellItem>;

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Item) -> Result<()> {
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.0.borrow_mut().refused = true;
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, _: Item, hr: HRESULT, new: Item) -> Result<()> {
        let mut s = self.0.borrow_mut();
        if hr.is_err() {
            s.error = Some(hr);
        }
        if let Some(p) = new.as_ref().and_then(file_path) {
            s.bin_path = Some(p);
        }
        Ok(())
    }
    fn StartOperations(&self) -> Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> Result<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Item, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Result<()> {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostMoveItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Result<()> {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostCopyItem(&self, _: u32, _: Item, _: Item, _: &PCWSTR, _: HRESULT, _: Item) -> Result<()> {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Item, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn PostNewItem(&self, _: u32, _: Item, _: &PCWSTR, _: &PCWSTR, _: u32, _: HRESULT, _: Item) -> Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> Result<()> {
        Ok(())
    }
}

fn file_path(i: &IShellItem) -> Option<String> {
    unsafe {
        let p = i.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

pub enum Moved {
    /// Where it is now inside `$Recycle.Bin`.
    Yes(String),
    Skipped(Reason),
    /// The caller must look at the disk to know what is left.
    Error(String),
}

/// COM for the current thread. Create it on a thread of its own.
pub struct Recycler(std::marker::PhantomData<*const ()>);

impl Recycler {
    pub fn new() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.ok()?;
        Ok(Recycler(std::marker::PhantomData))
    }

    /// `path` must have passed `check::check`, whose result must still be alive.
    pub fn recycle(&self, path: &str) -> Moved {
        let seen = Rc::new(RefCell::new(Seen::default()));
        let result = (|| unsafe {
            let w = wide(path);
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None)?;
            if !file_path(&item).is_some_and(|p| p.eq_ignore_ascii_case(path)) {
                return Ok(false);
            }
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(
                FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_NO_CONNECTED_ELEMENTS
                    | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE,
            )?;
            let sink: IFileOperationProgressSink = Sink(seen.clone()).into();
            op.DeleteItem(&item, &sink)?;
            op.PerformOperations()?;
            Ok::<bool, windows_core::Error>(true)
        })();
        let s = seen.borrow();
        match result {
            _ if s.refused => Moved::Skipped(Reason::WouldDeleteForever),
            Ok(false) => Moved::Skipped(Reason::Redirected),
            Err(e) => Moved::Error(e.to_string()),
            Ok(true) => match (&s.bin_path, s.error) {
                (_, Some(hr)) => Moved::Error(hr.message()),
                (Some(p), None) => Moved::Yes(p.clone()),
                (None, None) => Moved::Error("Windows did not report the item in the Recycle Bin".into()),
            },
        }
    }
}

impl Drop for Recycler {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}
