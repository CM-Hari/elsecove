//! The app's own questions, and where to save or which file to open. They hang on the window they belong to.
use super::{Main, run::soon, run::text, window::front};
use crate::common::Question;
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, LPARAM, WPARAM},
        System::{
            ApplicationInstallationAndServicing::{ACTCTXW, ActivateActCtx, CreateActCtxW, DeactivateActCtx},
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            LibraryLoader::{GetProcAddress, LoadLibraryW},
            SystemInformation::GetSystemDirectoryW,
        },
        UI::{
            Controls::{
                EM_SETSEL, TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TD_WARNING_ICON, TDF_ALLOW_DIALOG_CANCELLATION,
                TDF_POSITION_RELATIVE_TO_WINDOW, TDF_SIZE_TO_CONTENT,
            },
            Input::KeyboardAndMouse::SetFocus,
            Shell::{
                Common::COMDLG_FILTERSPEC, FOS_FORCEFILESYSTEM, FOS_NOREADONLYRETURN, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileDialog, IShellItem,
                SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{
                BS_DEFPUSHBUTTON, DLGTEMPLATE, DS_CENTER, DS_MODALFRAME, DS_SETFONT, DialogBoxIndirectParamW, ES_AUTOHSCROLL, EndDialog, GWLP_USERDATA,
                GetDlgItem, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, IDCANCEL, SendMessageW, SetWindowLongPtrW, WM_COMMAND, WM_INITDIALOG,
                WS_BORDER, WS_CAPTION, WS_CHILD, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
            },
        },
    },
    core::{HRESULT, HSTRING, Interface, PCWSTR, Result, s, w},
};

/// Buttons count from here. The system has small numbers of its own.
const FIRST: i32 = 100;
const FIELD: i32 = 50;

/// Asks, and gives the number of the button. Without a window to hang on, the answer is `escape`.
pub fn ask(main: Main, over: Option<HWND>, q: &Question, done: impl Fn(usize) + 'static) {
    asked(main, over, q, None, move |n, _| done(n));
}

struct Words {
    text: HSTRING,
    detail: HSTRING,
    buttons: Vec<HSTRING>,
    usual: usize,
    escape: usize,
    warning: bool,
}

/// Questions as they look today come from a newer part of the system, which a program has to ask for. This one is written down in the system itself.
fn with_new_looks<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let mut folder = [0u16; 260];
        let _ = GetSystemDirectoryW(Some(&mut folder));
        let how = ACTCTXW {
            cbSize: size_of::<ACTCTXW>() as u32,
            // It has a folder (4) and the number of what is written down there (8).
            dwFlags: 4 | 8,
            lpSource: w!("shell32.dll"),
            lpAssemblyDirectory: PCWSTR(folder.as_ptr()),
            lpResourceName: PCWSTR(124 as _),
            ..Default::default()
        };
        let mut cookie = 0;
        let on = CreateActCtxW(&how).is_ok_and(|c: HANDLE| ActivateActCtx(Some(c), &mut cookie).is_ok());
        let out = f();
        if on {
            let _ = DeactivateActCtx(0, cookie);
        }
        out
    }
}

fn plain(over: HWND, q: &Words) -> usize {
    type Show = unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut i32) -> HRESULT;
    let title = super::run::title();
    with_new_looks(|| unsafe {
        let buttons: Vec<_> =
            q.buttons.iter().enumerate().map(|(i, b)| TASKDIALOG_BUTTON { nButtonID: FIRST + i as i32, pszButtonText: PCWSTR(b.as_ptr()) }).collect();
        let how = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hwndParent: over,
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_POSITION_RELATIVE_TO_WINDOW | TDF_SIZE_TO_CONTENT,
            pszWindowTitle: PCWSTR(title.as_ptr()),
            Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: if q.warning { TD_WARNING_ICON } else { PCWSTR::null() } },
            pszMainInstruction: PCWSTR(q.text.as_ptr()),
            pszContent: PCWSTR(q.detail.as_ptr()),
            cButtons: buttons.len() as u32,
            pButtons: buttons.as_ptr(),
            nDefaultButton: FIRST + q.usual as i32,
            ..Default::default()
        };
        let show = LoadLibraryW(w!("comctl32.dll")).ok().and_then(|lib| GetProcAddress(lib, s!("TaskDialogIndirect")));
        let Some(show) = show else { return q.escape };
        let show = std::mem::transmute::<unsafe extern "system" fn() -> isize, Show>(show);
        let mut chosen = 0;
        let shown = show(&how, &mut chosen, std::ptr::null_mut(), std::ptr::null_mut());
        usize::try_from(chosen - FIRST).ok().filter(|n| shown.is_ok() && *n < q.buttons.len()).unwrap_or(q.escape)
    })
}

/// A window with a field, as the system wants it described: numbers and texts in a row, each part starting at a multiple of four bytes.
struct Form(Vec<u16>);

impl Form {
    fn long(&mut self, n: u32) {
        self.0.extend([n as u16, (n >> 16) as u16]);
    }

    fn text(&mut self, t: &HSTRING) {
        self.0.extend(t.iter().copied().chain([0]));
    }

    fn part(&mut self, class: u16, style: u32, at: [i16; 4], id: i32, text: &HSTRING) {
        if self.0.len() % 2 == 1 {
            self.0.push(0);
        }
        self.long(style | WS_CHILD.0 | WS_VISIBLE.0);
        self.long(0);
        self.0.extend(at.map(|n| n as u16));
        self.0.extend([id as u16, 0xffff, class]);
        self.text(text);
        self.0.push(0);
    }
}

/// How many letters fit into a line there, roughly.
const LINE: usize = 52;

unsafe extern "system" fn form(win: HWND, what: u32, w: WPARAM, l: LPARAM) -> isize {
    unsafe {
        match what {
            WM_INITDIALOG => {
                SetWindowLongPtrW(win, GWLP_USERDATA, l.0);
                if let Ok(field) = GetDlgItem(Some(win), FIELD) {
                    let _ = SetFocus(Some(field));
                    // What is there already is only a proposal: typing replaces it.
                    SendMessageW(field, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
                0
            }
            WM_COMMAND => {
                let id = (w.0 & 0xffff) as i32;
                if id >= FIRST || id == IDCANCEL.0 {
                    let typed = GetWindowLongPtrW(win, GWLP_USERDATA) as *mut String;
                    if let Ok(field) = GetDlgItem(Some(win), FIELD)
                        && !typed.is_null()
                    {
                        let mut room = vec![0u16; GetWindowTextLengthW(field) as usize + 1];
                        let n = GetWindowTextW(field, &mut room) as usize;
                        *typed = String::from_utf16_lossy(&room[..n]);
                    }
                    let _ = EndDialog(win, id as isize);
                }
                1
            }
            _ => 0,
        }
    }
}

fn with_field(over: HWND, q: &Words, usual: &HSTRING) -> (usize, String) {
    let detail = q.detail.to_string_lossy();
    let lines = detail.lines().map(|l| l.chars().count() / LINE + 1).sum::<usize>().clamp(1, 20) as i16;
    let (wide, below) = (236, 10 + lines * 8);
    let mut f = Form(Vec::new());
    f.long(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | (DS_MODALFRAME | DS_CENTER | DS_SETFONT) as u32);
    f.long(0);
    f.0.extend([2 + q.buttons.len() as u16, 0, 0, wide as u16, (below + 46) as u16, 0, 0]);
    f.text(&q.text);
    f.0.push(9);
    f.text(&HSTRING::from("Segoe UI"));
    // The classes of the system's own: 0x82 is a text, 0x81 a field and 0x80 a button. "Do not make lines out of &" is 0x80 for a text.
    f.part(0x82, 0x80, [8, 8, wide - 16, lines * 8], -1, &q.detail);
    f.part(0x81, (WS_BORDER | WS_TABSTOP).0 | ES_AUTOHSCROLL as u32, [8, below + 2, wide - 16, 13], FIELD, usual);
    for (i, label) in q.buttons.iter().enumerate() {
        let usual = if i == q.usual { BS_DEFPUSHBUTTON as u32 } else { 0 };
        f.part(0x80, WS_TABSTOP.0 | usual, [wide - 58 * (q.buttons.len() - i) as i16, below + 24, 50, 14], FIRST + i as i32, label);
    }
    // It has to start at a multiple of four bytes itself.
    let room: Vec<u32> = f.0.chunks(2).map(|c| u32::from(c[0]) | u32::from(c.get(1).copied().unwrap_or(0)) << 16).collect();
    let mut typed = String::new();
    let chosen = with_new_looks(|| unsafe {
        DialogBoxIndirectParamW(Some(super::run::module()), room.as_ptr().cast::<DLGTEMPLATE>(), Some(over), Some(form), LPARAM(&raw mut typed as isize))
    });
    let n = usize::try_from(chosen - FIRST as isize).ok().filter(|n| *n < q.buttons.len()).unwrap_or(q.escape);
    (n, typed)
}

pub(super) fn asked(main: Main, over: Option<HWND>, q: &Question, field: Option<&str>, done: impl Fn(usize, String) + 'static) {
    let Some(over) = over.or_else(|| front().map(|f| f.win)) else {
        let no = q.escape;
        return soon(main, move |_| done(no, String::new()));
    };
    let words = Words {
        text: q.text.into(),
        detail: q.detail.into(),
        buttons: q.buttons.iter().map(|b| HSTRING::from(*b)).collect(),
        usual: q.usual,
        escape: q.escape,
        warning: q.warning,
    };
    let field = field.map(HSTRING::from);
    // It goes on only when there is an answer, so whoever asks is not kept waiting.
    soon(main, move |_| {
        let (n, typed) = match &field {
            Some(usual) => with_field(over, &words, usual),
            None => (plain(over, &words), String::new()),
        };
        done(n, typed);
    });
}

fn pick(over: HWND, save: Option<&HSTRING>, folder: Option<&Path>) -> Result<PathBuf> {
    unsafe {
        let panel: IFileDialog = match save {
            Some(_) => CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?,
            None => CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?,
        };
        let how = panel.GetOptions()? | FOS_FORCEFILESYSTEM;
        panel.SetOptions(how | if save.is_some() { FOS_NOREADONLYRETURN } else { FOS_PICKFOLDERS })?;
        if let Some(name) = save {
            // Without kinds of files the field for them stays empty, and a name whose ending Windows hides would lose it.
            let end = Path::new(&name.to_string_lossy()).extension().and_then(|e| e.to_str()).map(str::to_owned);
            let (kind, only) =
                (end.as_ref().map(|e| HSTRING::from(format!("{} (*.{e})", e.to_uppercase()))), end.as_ref().map(|e| HSTRING::from(format!("*.{e}"))));
            let mut kinds = vec![COMDLG_FILTERSPEC { pszName: w!("All files (*.*)"), pszSpec: w!("*.*") }];
            if let (Some(kind), Some(only)) = (&kind, &only) {
                kinds.insert(0, COMDLG_FILTERSPEC { pszName: PCWSTR(kind.as_ptr()), pszSpec: PCWSTR(only.as_ptr()) });
            }
            panel.SetFileTypes(&kinds)?;
            if let Some(end) = end {
                panel.SetDefaultExtension(&HSTRING::from(end))?;
            }
            panel.SetFileName(name)?;
        }
        if let Some(folder) = folder
            && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(folder), None)
        {
            panel.SetFolder(&item)?;
        }
        panel.Show(Some(over))?;
        let chosen = panel.GetResult()?;
        let path = chosen.cast::<IShellItem>()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        Ok(PathBuf::from(text(|t| {
            *t = path;
            Ok(())
        })))
    }
}

/// Asks where to save a file. Nothing means that the person changed their mind.
pub fn save_as(main: Main, over: Option<HWND>, name: &str, folder: Option<&Path>, done: impl Fn(Option<PathBuf>) + 'static) {
    let Some(over) = over.or_else(|| front().map(|f| f.win)) else { return soon(main, move |_| done(None)) };
    let (name, folder) = (HSTRING::from(name), folder.map(Path::to_path_buf));
    soon(main, move |_| done(pick(over, Some(&name), folder.as_deref()).ok()));
}

/// Asks for a folder. Nothing means that the person changed their mind.
pub fn choose_folder(main: Main, over: Option<HWND>, folder: Option<&Path>, done: impl Fn(Option<PathBuf>) + 'static) {
    let Some(over) = over.or_else(|| front().map(|f| f.win)) else { return soon(main, move |_| done(None)) };
    let folder = folder.map(Path::to_path_buf);
    soon(main, move |_| done(pick(over, None, folder.as_deref()).ok()));
}
