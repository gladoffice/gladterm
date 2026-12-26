// Added by GladTerm. The source of a file drag to other programs, with the copy
// action only. See NOTICE.md.
use std::{mem::ManuallyDrop, os::windows::ffi::OsStrExt as _};

use gpui::FileDragPaths;
use gpui_util::ResultExt as _;
use windows::{
    Win32::{
        Foundation::{
            DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, DV_E_FORMATETC,
            E_NOTIMPL, HGLOBAL, OLE_E_ADVISENOTSUPPORTED, S_OK,
        },
        System::{
            Com::{
                DATADIR_GET, DVASPECT_CONTENT, FORMATETC, IAdviseSink, IDataObject,
                IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, STGMEDIUM, STGMEDIUM_0,
                TYMED_HGLOBAL,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::{
                CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, DoDragDrop, IDropSource,
                IDropSource_Impl,
            },
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::Shell::SHCreateStdEnumFmtEtc,
    },
    core::{BOOL, HRESULT, Owned, Ref, Result, implement},
};

/// The bytes of `CF_HDROP`: a `DROPFILES` header and names that end with a zero.
pub(crate) fn file_list(paths: &FileDragPaths) -> Vec<u8> {
    const HEADER: u32 = 20;
    // The offset of the names, a point, no window frame and UTF-16 names.
    let header = [HEADER, 0, 0, 0, 1].map(u32::to_le_bytes);
    let names = paths.entries().iter().flat_map(|(path, _)| {
        // Few programs understand a path that starts with \\?\.
        let name = dunce::simplified(path).as_os_str();
        name.encode_wide().chain([0]).collect::<Vec<_>>()
    });
    let names = names.chain([0]).flat_map(u16::to_le_bytes);
    header.into_iter().flatten().chain(names).collect()
}

/// Run the drag until the button is released or Escape is pressed. This has a
/// message loop, so nothing of GPUI may be borrowed.
pub(crate) fn drag_files(list: Vec<u8>) {
    let data: IDataObject = Files(list).into();
    let source: IDropSource = Source.into();
    let mut effect = DROPEFFECT_NONE;
    unsafe { DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect) }
        .ok()
        .log_err();
}

#[implement(IDropSource)]
struct Source;

#[allow(non_snake_case)]
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            DRAGDROP_S_CANCEL
        } else if keys.contains(MK_LBUTTON) {
            S_OK
        } else {
            DRAGDROP_S_DROP
        }
    }

    fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

#[implement(IDataObject)]
struct Files(Vec<u8>);

fn format() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

#[allow(non_snake_case)]
impl IDataObject_Impl for Files_Impl {
    fn GetData(&self, wanted: *const FORMATETC) -> Result<STGMEDIUM> {
        self.QueryGetData(wanted).ok()?;
        unsafe {
            let memory = Owned::new(GlobalAlloc(GMEM_MOVEABLE, self.0.len())?);
            let to = GlobalLock(*memory);
            if to.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(self.0.as_ptr(), to.cast(), self.0.len());
            GlobalUnlock(*memory).ok();
            let handle: HGLOBAL = *memory;
            // The receiver frees it.
            std::mem::forget(memory);
            Ok(STGMEDIUM {
                tymed: TYMED_HGLOBAL.0 as u32,
                u: STGMEDIUM_0 { hGlobal: handle },
                pUnkForRelease: ManuallyDrop::new(None),
            })
        }
    }

    fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn QueryGetData(&self, wanted: *const FORMATETC) -> HRESULT {
        let Some(wanted) = (unsafe { wanted.as_ref() }) else {
            return DV_E_FORMATETC;
        };
        let own = format();
        if wanted.cfFormat == own.cfFormat
            && wanted.dwAspect == own.dwAspect
            && wanted.tymed & own.tymed != 0
        {
            S_OK
        } else {
            DV_E_FORMATETC
        }
    }

    fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, to: *mut FORMATETC) -> HRESULT {
        if let Some(to) = unsafe { to.as_mut() } {
            to.ptd = std::ptr::null_mut();
        }
        E_NOTIMPL
    }

    fn SetData(&self, _: *const FORMATETC, _: *const STGMEDIUM, _: BOOL) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
        if direction != DATADIR_GET.0 as u32 {
            return Err(E_NOTIMPL.into());
        }
        unsafe { SHCreateStdEnumFmtEtc(&[format()]) }
    }

    fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn DUnadvise(&self, _: u32) -> Result<()> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }

    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        Err(OLE_E_ADVISENOTSUPPORTED.into())
    }
}
