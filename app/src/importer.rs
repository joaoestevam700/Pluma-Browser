//! Lê os arquivos de favoritos de outros navegadores deste computador.
//! Só leitura: nada é alterado nem enviado para fora.

use std::fs;
use std::path::{Path, PathBuf};

use pluma_core::import::{self, Base};

/// Arquivos maiores que isto não são favoritos de ninguém.
const MAX_BYTES: u64 = 30 * 1024 * 1024;
/// Perfis lidos por navegador ("Default", "Profile 1", ...).
const MAX_PROFILES: usize = 20;

fn read(path: &Path) -> Option<String> {
    let size = fs::metadata(path).ok()?.len();
    if size > MAX_BYTES {
        return None;
    }
    // arquivos de outros programas nem sempre são UTF-8 perfeito: o que não der para ler vira "?"
    fs::read(path)
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn base_dir(base: Base) -> Option<PathBuf> {
    let name = match base {
        Base::Local => "LOCALAPPDATA",
        Base::Roaming => "APPDATA",
    };
    std::env::var_os(name).map(PathBuf::from)
}

/// O texto de cada arquivo "Bookmarks" do navegador `kind` (vazio se ele não está instalado).
pub fn browser_files(kind: &str) -> Vec<String> {
    let Some(source) = import::source(kind) else {
        return Vec::new();
    };
    let Some(base) = base_dir(source.base) else {
        return Vec::new();
    };
    let root = base.join(source.dir);
    if !source.profiles {
        return read(&root.join("Bookmarks")).into_iter().collect();
    }
    let Ok(entries) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut profiles: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name == "Default" || name.starts_with("Profile ")
        })
        .map(|e| e.path())
        .collect();
    profiles.sort();
    profiles
        .iter()
        .take(MAX_PROFILES)
        .filter_map(|dir| read(&dir.join("Bookmarks")))
        .collect()
}

/// O texto de um arquivo HTML escolhido pelo usuário.
pub fn html_file(path: &str) -> Vec<String> {
    read(Path::new(path)).into_iter().collect()
}
