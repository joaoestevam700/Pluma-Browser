//! Instalar extensões a partir de um pacote (`.crx` ou `.zip`) ou da loja do Chrome.
//!
//! Quem abre o pacote é o `tar.exe` do próprio Windows (ele lê `.zip`); quem baixa é o
//! `curl.exe`. Nada é executado: só se extraem arquivos para uma pasta de trabalho, e a
//! parte que decide o que vale como extensão (`pluma_core::extensions`) confere tudo
//! antes de copiar para a pasta definitiva.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use pluma_core::extensions::{self, MAX_BYTES};

use crate::system::{hidden, system32};

/// `tar.exe` da pasta do sistema (nunca procurado no PATH).
pub fn tar_path() -> Option<PathBuf> {
    let path = system32("tar.exe");
    path.is_file().then_some(path)
}

/// Pasta de trabalho exclusiva desta instalação, dentro dos dados do Pluma.
fn staging(data: &Path) -> Result<PathBuf, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = data
        .join(extensions::STAGING)
        .join(format!("{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|_| "Não consegui criar a pasta de trabalho.".to_string())?;
    Ok(dir)
}

/// Abre o pacote e instala a extensão dele. `keep`: nome fixo da pasta (o número da loja).
pub fn install_archive(
    data: &Path,
    archive: &Path,
    tar: Option<&Path>,
    keep: Option<&str>,
) -> Result<String, String> {
    let size = std::fs::metadata(archive)
        .map_err(|_| "Não consegui ler o arquivo.".to_string())?
        .len();
    if size == 0 {
        return Err("O arquivo está vazio.".to_string());
    }
    if size > MAX_BYTES {
        return Err("O arquivo é grande demais para ser uma extensão.".to_string());
    }
    let bytes = std::fs::read(archive).map_err(|_| "Não consegui ler o arquivo.".to_string())?;
    let zip = extensions::crx_payload(&bytes)
        .ok_or("Esse arquivo não parece ser um pacote de extensão (.crx ou .zip).")?;
    let tar = tar.ok_or("O Windows desta máquina não tem o programa tar.exe, que abre o pacote.")?;
    let work = staging(data)?;
    let result = unpack_and_install(data, &work, zip, tar, keep);
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn unpack_and_install(
    data: &Path,
    work: &Path,
    zip: &[u8],
    tar: &Path,
    keep: Option<&str>,
) -> Result<String, String> {
    let package = work.join("pacote.zip");
    let target = work.join("aberto");
    std::fs::create_dir_all(&target).map_err(|_| "Não consegui criar a pasta de trabalho.".to_string())?;
    std::fs::write(&package, zip).map_err(|_| "Não consegui gravar o pacote.".to_string())?;
    let status = hidden(tar.to_path_buf())
        .arg("-xf")
        .arg(&package)
        .arg("-C")
        .arg(&target)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if !status.is_ok_and(|s| s.success()) {
        return Err("Não consegui abrir o pacote da extensão (arquivo estragado?).".to_string());
    }
    let root = extensions::find_root(&target)
        .ok_or("Não achei o manifest.json dentro do pacote: isso não parece uma extensão.")?;
    extensions::install_dir(data, &root, keep)
}

/// Baixa a extensão da loja do Chrome pelo número dela e instala.
pub fn download_store(
    data: &Path,
    id: &str,
    curl: Option<&Path>,
    tar: Option<&Path>,
) -> Result<String, String> {
    let url = extensions::crx_url(id).ok_or("Número de extensão inválido.")?;
    let curl = curl.ok_or("O Windows desta máquina não tem o programa curl.exe, que baixa a extensão.")?;
    let work = staging(data)?;
    let file = work.join("extensao.crx");
    let status = hidden(curl.to_path_buf())
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "120",
            "--max-filesize",
            "104857600",
            "--output",
        ])
        .arg(&file)
        .arg(&url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let downloaded = status.is_ok_and(|s| s.success()) && file.is_file();
    let result = if !downloaded {
        Err("Não consegui baixar a extensão (sem internet, ou o número não existe na loja).".to_string())
    } else if std::fs::metadata(&file).map_or(true, |m| m.len() == 0) {
        // a loja responde "sem conteúdo" quando a extensão não existe ou pede um Chrome mais novo
        Err("A loja do Chrome não entregou essa extensão (número errado ou extensão incompatível).".to_string())
    } else {
        install_archive(data, &file, tar, Some(id))
    };
    let _ = std::fs::remove_dir_all(&work);
    result
}
