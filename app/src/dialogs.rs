//! As janelas "Salvar como" e "Abrir arquivo" do Windows (as caixas clássicas do sistema).

use std::ffi::c_void;

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY,
    OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

/// Espaço para caminhos longos. O Windows grava o caminho escolhido aqui.
const BUFFER: usize = 32768;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn pointer(text: &[u16]) -> PCWSTR {
    if text.len() <= 1 {
        PCWSTR::null()
    } else {
        PCWSTR(text.as_ptr())
    }
}

/// O caminho que o Windows deixou no buffer (termina no primeiro nulo).
fn chosen(buffer: &[u16]) -> Option<String> {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    (end > 0).then(|| String::from_utf16_lossy(&buffer[..end]))
}

/// "Salvar como". `folder` é onde a janela abre, `name` o nome sugerido e `filter` o texto de
/// filtro já com os separadores nulos (veja `pluma_core::downloads::dialog_filter`).
/// Devolve `None` quando a pessoa cancela.
pub fn save_file(
    owner: isize,
    folder: &str,
    name: &str,
    filter: &str,
    extension: &str,
) -> Option<String> {
    let filter = wide(filter);
    let folder = wide(folder);
    let extension = wide(extension);
    let title = wide("Salvar como");
    let mut buffer = vec![0u16; BUFFER];
    for (slot, unit) in buffer.iter_mut().zip(name.encode_utf16().take(259)) {
        *slot = unit;
    }
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner as *mut c_void),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: BUFFER as u32,
        lpstrInitialDir: pointer(&folder),
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: pointer(&extension),
        // NOCHANGEDIR: a janela não pode mudar a pasta de trabalho do navegador.
        Flags: OFN_EXPLORER
            | OFN_PATHMUSTEXIST
            | OFN_OVERWRITEPROMPT
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if unsafe { GetSaveFileNameW(&mut dialog) }.as_bool() {
        chosen(&buffer)
    } else {
        None
    }
}

/// "Abrir arquivo" (um arquivo que já existe). `filter` segue o mesmo formato de `save_file`.
pub fn open_file(owner: isize, title: &str, filter: &str) -> Option<String> {
    let filter = wide(filter);
    let title = wide(title);
    let mut buffer = vec![0u16; BUFFER];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner as *mut c_void),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: BUFFER as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_EXPLORER
            | OFN_PATHMUSTEXIST
            | OFN_FILEMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
        chosen(&buffer)
    } else {
        None
    }
}
