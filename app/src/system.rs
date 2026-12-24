//! Integração com o Windows feita por programas do próprio sistema (`reg.exe` e PowerShell):
//! navegador padrão e instalação. Nada aqui usa a internet.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use pluma_core::defaults;

/// O instalador vai dentro do próprio programa: assim ele existe mesmo que o zip venha sem ele.
const INSTALLER: &str = include_str!("instalar.ps1");

/// `CREATE_NO_WINDOW`: o programa roda sem piscar uma janela preta.
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

pub(crate) fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("windir"))
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
}

/// Programa da pasta System32. Nunca é procurado no PATH nem na pasta atual.
pub(crate) fn system32(relative: &str) -> PathBuf {
    windows_dir().join("System32").join(relative)
}

pub(crate) fn hidden(program: PathBuf) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(NO_WINDOW);
    command
}

/// Mostra uma pasta no Explorador de Arquivos.
pub fn show_folder(folder: &Path) {
    let _ = Command::new(windows_dir().join("explorer.exe")).arg(folder).spawn();
}

/// O Windows diz que o Pluma é o navegador escolhido para links?
pub fn is_default() -> bool {
    hidden(system32("reg.exe"))
        .args(defaults::status_query())
        .output()
        .is_ok_and(|out| defaults::is_default(&String::from_utf8_lossy(&out.stdout)))
}

/// Registra o Pluma (este `pluma.exe`) entre os navegadores que o Windows deixa escolher.
pub fn register(exe: &Path) -> bool {
    let Some(text) = exe.to_str() else {
        return false;
    };
    let commands = defaults::registration(text.strip_prefix(r"\\?\").unwrap_or(text));
    !commands.is_empty()
        && commands.iter().all(|args| {
            hidden(system32("reg.exe"))
                .args(args)
                .output()
                .is_ok_and(|out| out.status.success())
        })
}

/// Abre a tela do Windows onde o usuário confirma o Pluma como padrão.
pub fn open_default_apps() {
    let _ = Command::new(windows_dir().join("explorer.exe"))
        .arg(defaults::SETTINGS_URI)
        .spawn();
}

/// O programa está na pasta onde o instalador o coloca?
pub fn is_installed_copy(exe: &Path) -> bool {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return false;
    };
    let wanted = PathBuf::from(local).join("Programs").join("Pluma");
    exe.parent().is_some_and(|dir| {
        dir.to_string_lossy()
            .trim_end_matches('\\')
            .eq_ignore_ascii_case(&wanted.to_string_lossy())
    })
}

/// Texto entre aspas para a linha de comando do Windows. Barras invertidas no fim viram
/// duplas, senão a última aspa seria lida como parte do caminho.
fn quoted(path: &Path) -> String {
    let text = path.to_string_lossy();
    let slashes = text.len() - text.trim_end_matches('\\').len();
    format!("\"{text}{}\"", "\\".repeat(slashes))
}

/// Linha que o `cmd.exe` recebe para abrir o instalador numa janela de console nova
/// (o `start` cria o console; sem ele o PowerShell ficaria sem teclado e sem tela).
fn installer_command_line(powershell: &Path, script: &Path, from: &Path) -> String {
    format!(
        "/c start \"Instalador do Pluma\" {} -NoProfile -ExecutionPolicy Bypass -File {} -Origem {}",
        quoted(powershell),
        quoted(script),
        quoted(from)
    )
}

/// Grava o instalador numa pasta temporária e o abre numa janela de console, apontando para a
/// pasta onde este `pluma.exe` está (com as listas ao lado).
pub fn install_self(exe: &Path) -> bool {
    let Some(from) = exe.parent() else {
        return false;
    };
    let dir = std::env::temp_dir().join("Pluma-instalador");
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let script = dir.join("Instalar-Pluma.ps1");
    // o PowerShell 5 só lê acentos corretamente se o arquivo UTF-8 começar com a marca BOM
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(INSTALLER.trim_start_matches('\u{feff}').as_bytes());
    if std::fs::write(&script, bytes).is_err() {
        return false;
    }
    let powershell = system32(r"WindowsPowerShell\v1.0\powershell.exe");
    if !powershell.is_file() {
        return false;
    }
    let line = installer_command_line(&powershell, &script, from);
    let mut command = hidden(system32("cmd.exe"));
    #[cfg(windows)]
    command.raw_arg(line);
    // fora do Windows (só nos testes) não existe linha de comando crua
    #[cfg(not(windows))]
    command.arg(line);
    command.spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_every_path() {
        let line = installer_command_line(
            Path::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"),
            Path::new(r"C:\Users\Ana Maria\AppData\Local\Temp\Pluma-instalador\Instalar-Pluma.ps1"),
            Path::new(r"D:\Meus Programas & Cia\Pluma"),
        );
        assert_eq!(
            line,
            r#"/c start "Instalador do Pluma" "C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "C:\Users\Ana Maria\AppData\Local\Temp\Pluma-instalador\Instalar-Pluma.ps1" -Origem "D:\Meus Programas & Cia\Pluma""#
        );
        // raiz do disco: a barra final é dobrada para não "comer" a aspa
        assert_eq!(quoted(Path::new(r"C:\")), r#""C:\\""#);
        assert_eq!(quoted(Path::new(r"C:\a b")), r#""C:\a b""#);
    }
}
