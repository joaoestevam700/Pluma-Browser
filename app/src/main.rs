// Sem janela de console na versão final.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
mod dialogs;
#[cfg(windows)]
mod extensions;
#[cfg(windows)]
mod importer;
#[cfg(windows)]
mod selfupdate;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod updater;
#[cfg(windows)]
mod webview2;
#[cfg(windows)]
mod window;

fn main() {
    #[cfg(windows)]
    window::run();

    #[cfg(not(windows))]
    eprintln!("O Pluma roda no Windows.");
}
