//! Uma única janela do Pluma por usuário.
//!
//! Quando o Pluma é o navegador padrão, cada link clicado em outro programa chama
//! `pluma.exe "endereço"`. Em vez de abrir uma segunda cópia (que brigaria com a primeira pelos
//! mesmos arquivos de histórico e abas), a cópia nova entrega o endereço à que já está aberta
//! e fecha.
//!
//! A conversa é por uma porta local (`127.0.0.1`, que só este computador alcança). A cópia
//! aberta escolhe uma porta livre e guarda, em `instancia.txt` na pasta de dados, o número da
//! porta e uma senha aleatória. Quem não souber a senha (por exemplo uma página da internet
//! tentando mandar um pedido para a porta) é ignorado. Só entram endereços `http`, `https` e
//! `file`.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const FILE: &str = "instancia.txt";
const MAGIC: &str = "PLUMA1";
const MAX_URL: usize = 8192;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const IO_TIMEOUT: Duration = Duration::from_millis(2500);
const MAX_CLIENTS: usize = 8;

/// Endereço que o Pluma aceita receber de fora.
pub fn acceptable(url: &str) -> bool {
    let url = url.trim();
    if url.is_empty() || url.len() > MAX_URL || url.chars().any(char::is_control) {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    ["http://", "https://", "file:///", "file://"]
        .iter()
        .any(|p| lower.starts_with(p))
}

pub enum Role {
    /// Esta é a primeira cópia: abre a janela e atende as outras.
    Primary(Server),
    /// Já havia outra cópia aberta e ela recebeu o pedido: esta pode fechar.
    Forwarded,
}

pub struct Server {
    listener: Option<TcpListener>,
    token: String,
    file: PathBuf,
}

/// Descobre se já existe uma cópia aberta. Se existir, entrega a ela `url` (vazio = só trazer a
/// janela para a frente) e devolve `Forwarded`; `before_forward` roda um instante antes (o
/// Windows usa para permitir que a janela aberta vá para a frente).
pub fn start(dir: &Path, url: &str, before_forward: impl FnOnce()) -> Role {
    let url = if acceptable(url) { url.trim() } else { "" };
    if let Some((port, token)) = read_file(dir) {
        if reachable(port) {
            before_forward();
            if forward(port, &token, url) {
                return Role::Forwarded;
            }
        }
    }
    match Server::bind(dir) {
        Some(server) => Role::Primary(server),
        // sem porta local não há como conversar: abre uma janela própria mesmo
        None => Role::Primary(Server {
            listener: None,
            token: String::new(),
            file: PathBuf::new(),
        }),
    }
}

/// Espera (até `limit`) a cópia que está fechando largar a porta. Quem acabou de ser aberto por
/// uma atualização usa isto: a cópia antiga ainda está saindo, e sem esperar ela entregaria o
/// pedido à cópia que vai morrer. `true` = não há mais cópia respondendo.
pub fn wait_until_free(dir: &Path, limit: Duration) -> bool {
    let started = std::time::Instant::now();
    loop {
        match read_file(dir) {
            Some((port, _)) if reachable(port) => {}
            _ => return true,
        }
        if started.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn read_file(dir: &Path) -> Option<(u16, String)> {
    let text = fs::read_to_string(dir.join(FILE)).ok()?;
    let mut lines = text.lines();
    let port = lines.next()?.trim().parse::<u16>().ok()?;
    let token = lines.next()?.trim().to_string();
    (port != 0 && token.len() >= 16).then_some((port, token))
}

fn address(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

fn reachable(port: u16) -> bool {
    TcpStream::connect_timeout(&address(port), CONNECT_TIMEOUT).is_ok()
}

fn forward(port: u16, token: &str, url: &str) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(&address(port), CONNECT_TIMEOUT) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    if stream
        .write_all(format!("{MAGIC} {token}\n{url}\n").as_bytes())
        .is_err()
    {
        return false;
    }
    let mut reply = String::new();
    let _ = BufReader::new(stream.take(16)).read_line(&mut reply);
    reply.trim() == "OK"
}

/// Senha de 128 bits. `RandomState` é semeado pelo sistema operacional a cada fio.
pub(crate) fn random_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let part = || {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        hasher.write_u32(std::process::id());
        hasher.finish()
    };
    format!("{:016x}{:016x}", part(), part())
}

impl Server {
    fn bind(dir: &Path) -> Option<Server> {
        let listener = TcpListener::bind(address(0)).ok()?;
        let port = listener.local_addr().ok()?.port();
        let token = random_token();
        let file = dir.join(FILE);
        // grava num arquivo temporário e troca, para ninguém ler o arquivo pela metade
        let temporary = dir.join(format!("{FILE}.novo"));
        fs::write(&temporary, format!("{port}\n{token}\n")).ok()?;
        fs::rename(&temporary, &file).ok()?;
        Some(Server {
            listener: Some(listener),
            token,
            file,
        })
    }

    /// Atende as outras cópias em outro fio. `on_url` recebe cada pedido: o endereço (vazio =
    /// só trazer a janela para a frente).
    pub fn serve(&self, on_url: impl FnMut(String) + Send + 'static) {
        let Some(Ok(listener)) = self.listener.as_ref().map(TcpListener::try_clone) else {
            return;
        };
        let token = self.token.clone();
        let on_url = Arc::new(Mutex::new(on_url));
        let active = Arc::new(AtomicUsize::new(0));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if active.fetch_add(1, Ordering::SeqCst) >= MAX_CLIENTS {
                    active.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let (token, on_url, active) = (token.clone(), Arc::clone(&on_url), Arc::clone(&active));
                std::thread::spawn(move || {
                    handle(stream, &token, &|url| {
                        if let Ok(mut notify) = on_url.lock() {
                            notify(url);
                        }
                    });
                    active.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
    }

    /// Ao fechar: tira o arquivo, para a próxima abertura não procurar quem já saiu.
    pub fn forget(&self) {
        if self.token.is_empty() {
            return;
        }
        if read_file(self.file.parent().unwrap_or(Path::new("."))).is_some_and(|(_, t)| t == self.token) {
            let _ = fs::remove_file(&self.file);
        }
    }
}

fn handle(stream: TcpStream, token: &str, on_url: &dyn Fn(String)) {
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
    // nunca lê mais que o necessário, mesmo que mandem lixo sem parar
    let mut reader = BufReader::new((&stream).take(MAX_URL as u64 + 256));
    let mut head = String::new();
    if reader.read_line(&mut head).is_err() || head.trim_end() != format!("{MAGIC} {token}") {
        return;
    }
    let mut url = String::new();
    if reader.read_line(&mut url).is_err() {
        return;
    }
    let url = url.trim();
    let _ = (&stream).write_all(b"OK\n");
    if url.is_empty() {
        on_url(String::new());
    } else if acceptable(url) {
        on_url(url.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pluma-instancia-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn serve(dir: &Path) -> (Server, mpsc::Receiver<String>) {
        let Role::Primary(server) = start(dir, "", || {}) else {
            panic!("a primeira cópia deveria ser a principal");
        };
        let (tx, rx) = mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        server.serve(move |url| {
            let _ = tx.lock().unwrap().send(url);
        });
        (server, rx)
    }

    const WAIT: Duration = Duration::from_secs(3);

    #[test]
    fn waiting_ends_when_the_old_copy_is_gone() {
        let dir = temp_dir("esperar");
        // ninguém aberto: não espera
        assert!(wait_until_free(&dir, Duration::from_millis(50)));
        let (first, _received) = serve(&dir);
        // cópia ainda de pé: esgota o tempo e diz que não ficou livre
        assert!(!wait_until_free(&dir, Duration::from_millis(300)));
        // a cópia sai (o fio que atende não importa: o arquivo some e a porta deixa de ser lida)
        first.forget();
        assert!(wait_until_free(&dir, Duration::from_millis(300)));
    }

    #[test]
    fn only_web_and_file_addresses_are_accepted() {
        assert!(acceptable("https://exemplo.com/a?b=1"));
        assert!(acceptable("HTTP://exemplo.com"));
        assert!(acceptable("file:///C:/a/b.html"));
        assert!(!acceptable(""));
        assert!(!acceptable("javascript:alert(1)"));
        assert!(!acceptable("data:text/html,oi"));
        assert!(!acceptable("about:blank"));
        assert!(!acceptable("ftp://x.com/"));
        assert!(!acceptable("https://x.com/\nhttps://y.com/"));
        assert!(!acceptable(&format!("https://x.com/{}", "a".repeat(MAX_URL))));
    }

    #[test]
    fn second_copy_hands_its_link_to_the_first() {
        let dir = temp_dir("entrega");
        let (first, received) = serve(&dir);
        let mut warned = false;
        let role = start(&dir, "https://exemplo.com/pagina", || warned = true);
        assert!(matches!(role, Role::Forwarded));
        assert!(warned, "avisa o Windows antes de entregar");
        assert_eq!(received.recv_timeout(WAIT).unwrap(), "https://exemplo.com/pagina");
        // sem endereço: só traz a janela para a frente
        assert!(matches!(start(&dir, "", || {}), Role::Forwarded));
        assert_eq!(received.recv_timeout(WAIT).unwrap(), "");
        // endereço perigoso vira "só traz a janela"
        assert!(matches!(start(&dir, "javascript:alert(1)", || {}), Role::Forwarded));
        assert_eq!(received.recv_timeout(WAIT).unwrap(), "");
        first.forget();
        assert!(!dir.join(FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stale_file_does_not_stop_a_new_start() {
        let dir = temp_dir("velho");
        // porta onde ninguém atende
        let port = {
            let l = TcpListener::bind(address(0)).unwrap();
            l.local_addr().unwrap().port()
        };
        fs::write(dir.join(FILE), format!("{port}\n{}\n", "ab".repeat(16))).unwrap();
        let Role::Primary(server) = start(&dir, "https://x.com/", || panic!("não há ninguém para avisar")) else {
            panic!("com o arquivo velho a cópia nova deveria virar a principal");
        };
        let (new_port, token) = read_file(&dir).unwrap();
        assert_ne!(token, "ab".repeat(16), "o arquivo foi refeito");
        assert_ne!(new_port, 0);
        server.forget();
        // lixo no arquivo também não atrapalha
        fs::write(dir.join(FILE), "lixo").unwrap();
        assert!(matches!(start(&dir, "", || {}), Role::Primary(_)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn strangers_without_the_password_are_ignored() {
        let dir = temp_dir("estranho");
        let (first, received) = serve(&dir);
        let (port, token) = read_file(&dir).unwrap();
        let talk = |text: &str| {
            let mut stream = TcpStream::connect(address(port)).unwrap();
            stream.set_read_timeout(Some(Duration::from_millis(800))).unwrap();
            let _ = stream.write_all(text.as_bytes());
            let mut reply = String::new();
            let _ = BufReader::new(stream).read_line(&mut reply);
            reply
        };
        // senha errada, pedido de página da web e lixo: sem resposta e sem efeito
        assert_eq!(talk(&format!("{MAGIC} errada\nhttps://mal.com/\n")), "");
        assert_eq!(talk("POST / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\nhttps://mal.com/"), "");
        assert_eq!(talk("GET / HTTP/1.1\r\n\r\n"), "");
        assert_eq!(talk(&format!("{} {token}\nhttps://mal.com/\n", "PLUMA0")), "");
        assert!(received.recv_timeout(Duration::from_millis(300)).is_err());
        // com a senha certa entra, mas só endereços aceitos
        assert_eq!(talk(&format!("{MAGIC} {token}\nhttps://bom.com/\n")), "OK\n");
        assert_eq!(received.recv_timeout(WAIT).unwrap(), "https://bom.com/");
        assert_eq!(talk(&format!("{MAGIC} {token}\njavascript:alert(1)\n")), "OK\n");
        assert!(received.recv_timeout(Duration::from_millis(300)).is_err());
        // um pedido enorme é cortado sem derrubar o servidor (a resposta pode se perder)
        let _ = talk(&format!("{MAGIC} {token}\n{}\n", "a".repeat(100_000)));
        assert!(received.recv_timeout(Duration::from_millis(300)).is_err());
        assert_eq!(talk(&format!("{MAGIC} {token}\nhttps://depois.com/\n")), "OK\n");
        assert_eq!(received.recv_timeout(WAIT).unwrap(), "https://depois.com/");
        first.forget();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tokens_are_long_and_different() {
        let a = random_token();
        let b = random_token();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
}
