//! Przeniesienie do Kosza przez powłokę, z zaporą przed usunięciem na stałe.
use super::{io_err, shell::com};
use std::cell::RefCell;
use std::fs;
use std::io;
use std::rc::Rc;
use windows::core::{implement, Ref, HRESULT, HSTRING, PCWSTR};
use windows::Win32::{Foundation::E_ABORT, System::Com::*, UI::Shell::*};

#[derive(Default)]
struct Seen {
    refused: bool,
    landed: bool,
    hr: i32,
}
#[implement(IFileOperationProgressSink)]
struct Sink(Rc<RefCell<Seen>>);
type R = windows::core::Result<()>;
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> R {
        // bez tej flagi powłoka usunęłaby element na zawsze
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.0.borrow_mut().refused = true;
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, hr: HRESULT, new: Ref<IShellItem>) -> R {
        let mut s = self.0.borrow_mut();
        s.landed = new.is_some();
        s.hr = hr.0;
        Ok(())
    }
    fn StartOperations(&self) -> R {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> R {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> R {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> R {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> R {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> R {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> R {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> R {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> R {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> R {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> R {
        Ok(())
    }
    fn ResetTimer(&self) -> R {
        Ok(())
    }
    fn PauseTimer(&self) -> R {
        Ok(())
    }
    fn ResumeTimer(&self) -> R {
        Ok(())
    }
}
#[derive(Debug)]
pub enum BinErr {
    /// powłoka chciała usunąć na stałe, przerwane
    Refused,
    /// zniknęło, ale nie trafiło do Kosza
    Gone,
    Io(io::Error),
}
/// `path` bez przedrostka `\\?\` (powłoka go nie rozumie).
pub fn to_bin(path: &str) -> Result<(), BinErr> {
    match once(path) {
        // Windows Server 2022 i 2025: folder z plikiem tylko do odczytu w środku przechodzi dopiero za drugim razem (zmierzone)
        Err(BinErr::Io(e)) if e.raw_os_error() == Some(COPYENGINE_E_ACCESS_DENIED_SRC.0) => once(path),
        r => r,
    }
}
fn once(path: &str) -> Result<(), BinErr> {
    com(|| unsafe {
        let seen = Rc::new(RefCell::new(Seen::default()));
        let run = || -> windows::core::Result<()> {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(
                FOF_SILENT
                    | FOF_NOCONFIRMATION
                    | FOF_NOERRORUI
                    | FOF_NOCONFIRMMKDIR
                    | FOF_NO_CONNECTED_ELEMENTS
                    | FOF_ALLOWUNDO
                    | FOFX_RECYCLEONDELETE
                    | FOFX_EARLYFAILURE,
            )?;
            let it: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
            let sink: IFileOperationProgressSink = Sink(seen.clone()).into();
            op.DeleteItem(&it, &sink)?;
            op.PerformOperations()?;
            if op.GetAnyOperationsAborted()?.as_bool() {
                return Err(E_ABORT.into());
            }
            Ok(())
        };
        let r = run();
        let s = seen.borrow();
        let there = fs::symlink_metadata(crate::path::vp(path)).is_ok();
        match r {
            _ if s.refused && there => Err(BinErr::Refused),
            _ if !there && s.landed => Ok(()),
            _ if !there => Err(BinErr::Gone),
            Err(e) if s.hr >= 0 => Err(BinErr::Io(io_err(e))),
            _ => Err(BinErr::Io(io_err(windows::core::Error::from_hresult(HRESULT(s.hr))))),
        }
    })
}
