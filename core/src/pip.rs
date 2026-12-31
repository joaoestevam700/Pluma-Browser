//! Imagem sobre imagem (PiP): o botão da barra acha o vídeo da página e o faz flutuar.
//!
//! O trabalho dentro da página é do `pip.js`. Aqui ficam as partes que precisam de cuidado: a
//! senha de cada operação (para que um site não consiga mandar ordens ao navegador), a conferência
//! de tudo o que volta da página (os sites podem mandar o que quiserem) e os textos de aviso.

use crate::jsonread::{self, Value};
use crate::text::{json, one_line};

pub const PREFIX: &str = "pluma-pip\t";
const MAX_BODY: usize = 16 * 1024;
pub const MAX_ITEMS: usize = 12;
const MAX_TEXT: usize = 80;
const MAX_DEPTH: usize = 8;
const MAX_SIZE: f64 = 20_000.0;

/// O código que vai no começo de toda página e quadro (fica quieto até ser chamado).
pub fn agent() -> &'static str {
    include_str!("pip.js")
}

/// Senha nova para cada operação.
pub fn new_token() -> String {
    crate::instance::random_token()
}

/// Um vídeo da página, como a página o descreveu (já conferido).
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// Caminho de quadros até o vídeo (vazio = a própria página).
    pub path: Vec<u32>,
    pub index: u32,
    pub width: u32,
    pub height: u32,
    pub playing: bool,
    pub muted: bool,
    pub floating: bool,
    pub title: String,
    pub host: String,
}

impl Item {
    pub fn json(&self, n: usize) -> String {
        format!(
            "{{\"n\":{n},\"title\":{},\"host\":{},\"w\":{},\"h\":{},\"on\":{},\"muted\":{},\"pip\":{}}}",
            json(&self.title),
            json(&self.host),
            self.width,
            self.height,
            self.playing,
            self.muted,
            self.floating
        )
    }
}

#[derive(Debug, PartialEq)]
pub enum Message {
    /// Os vídeos achados e quantos o site proíbe.
    Scan { items: Vec<Item>, blocked: u32 },
    /// Onde o vídeo está na janela (em pixels da página), já à vista.
    Ready { x: f64, y: f64, w: f64, h: f64 },
    /// Como terminou.
    Done { ok: bool, why: String },
}

/// Primeira peneira, feita na janela antes de qualquer evento.
pub fn is_candidate(body: &str) -> bool {
    body.len() <= MAX_BODY && body.starts_with(PREFIX)
}

/// `pluma-pip<TAB>senha<TAB>tipo<TAB>json`. `None` para qualquer coisa fora do formato.
pub fn parse(body: &str) -> Option<(&str, Message)> {
    if !is_candidate(body) {
        return None;
    }
    let mut parts = body.strip_prefix(PREFIX)?.splitn(3, '\t');
    let token = parts.next()?;
    let kind = parts.next()?;
    let data = jsonread::parse(parts.next()?)?;
    let message = match kind {
        "scan" => {
            let items = data
                .get("items")?
                .as_array()?
                .iter()
                .take(MAX_ITEMS)
                .filter_map(item)
                .collect();
            let blocked = number(data.get("off")?, 1000.0)? as u32;
            Message::Scan { items, blocked }
        }
        "ready" => {
            let (x, y) = (number(data.get("x")?, MAX_SIZE)?, number(data.get("y")?, MAX_SIZE)?);
            let (w, h) = (number(data.get("w")?, MAX_SIZE)?, number(data.get("h")?, MAX_SIZE)?);
            if w < 1.0 || h < 1.0 {
                return None;
            }
            Message::Ready { x, y, w, h }
        }
        "done" => {
            let ok = matches!(data.get("ok")?, Value::Bool(true));
            let why: String = data
                .get("why")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .take(40)
                .collect();
            Message::Done { ok, why }
        }
        _ => return None,
    };
    Some((token, message))
}

fn number(value: &Value, max: f64) -> Option<f64> {
    match value {
        Value::Number(n) if n.is_finite() && *n >= 0.0 && *n <= max => Some(*n),
        _ => None,
    }
}

fn flag(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Bool(true)))
}

fn text(value: Option<&Value>) -> String {
    let raw = value.and_then(Value::as_str).unwrap_or_default();
    one_line(raw).trim().chars().take(MAX_TEXT).collect()
}

fn item(value: &Value) -> Option<Item> {
    let path = value
        .get("p")?
        .as_array()?
        .iter()
        .map(|n| number(n, 1000.0).map(|n| n as u32))
        .collect::<Option<Vec<u32>>>()?;
    if path.len() > MAX_DEPTH {
        return None;
    }
    Some(Item {
        path,
        index: number(value.get("i")?, 1000.0)? as u32,
        width: number(value.get("w")?, MAX_SIZE)? as u32,
        height: number(value.get("h")?, MAX_SIZE)? as u32,
        playing: flag(value.get("on")),
        muted: flag(value.get("mu")),
        floating: flag(value.get("pip")),
        title: text(value.get("t")),
        host: text(value.get("f")),
    })
}

/// Pedido ao quadro principal. Se o código da página não estiver lá, responde "não achei" em vez de
/// deixar a barra esperando para sempre.
fn call(function: &str, token: &str, args: &str, missing: &str) -> String {
    format!(
        "(function(t){{try{{if(window.__plumaPip){{window.__plumaPip.{function}(t{args});return}}}}catch(e){{}}\
         try{{window.ipc.postMessage('pluma-pip\\t'+t+'\\t{missing}')}}catch(e){{}}}})({});",
        json(token)
    )
}

pub fn scan_script(token: &str) -> String {
    call("scan", token, "", "scan\\t'+JSON.stringify({items:[],off:0})+'")
}

fn path_json(path: &[u32]) -> String {
    let items: Vec<String> = path.iter().map(u32::to_string).collect();
    format!("[{}]", items.join(","))
}

fn aim(function: &str, token: &str, item: &Item) -> String {
    let args = format!(",{},{}", path_json(&item.path), item.index);
    call(function, token, &args, "done\\t'+JSON.stringify({ok:false,why:'missing'})+'")
}

pub fn arm_script(token: &str, item: &Item) -> String {
    aim("arm", token, item)
}

pub fn fallback_script(token: &str, item: &Item) -> String {
    aim("fallback", token, item)
}

/// O motivo de falha pede o plano B (botão sobre o vídeo)? É o caso quando o clique do navegador
/// não chegou ao vídeo ou o Chromium não o contou como clique do usuário.
pub fn needs_fallback(why: &str) -> bool {
    // "drm" na frente (vídeo protegido) não muda o remédio: o clique de verdade ainda pode resolver
    let base = why.strip_prefix("drm").filter(|rest| !rest.is_empty()).unwrap_or(why);
    matches!(base, "NotAllowedError" | "timeout" | "hidden")
}

/// Aviso para a pessoa quando não deu certo. O motivo técnico (se houver) vai entre parênteses, para
/// quem for investigar. Os motivos vêm da página: só letras e números, e aqui nada é executado.
pub fn failure_note(why: &str) -> String {
    // "drm" na frente = o vídeo é protegido (DRM)
    let (drm, base) = match why.strip_prefix("drm") {
        Some(rest) if !rest.is_empty() => (true, rest),
        _ => (false, why),
    };
    let code = if base.is_empty() { String::new() } else { format!(" (código: {why})") };
    match base {
        "missing" => "Esse vídeo saiu da página. Aperte o botão de novo.".to_string(),
        "protected" => "Esse vídeo é protegido (DRM): o navegador recusou deixá-lo flutuar e uma cópia dele não é possível, \
                        porque a proteção impede."
            .to_string(),
        "policy" => format!(
            "O site proibiu o modo flutuante neste player (é uma regra do quadro onde ele fica). O Pluma agora libera \
             esse recurso nos quadros assim que a página carrega: recarregue a página (F5) e tente de novo. Se \
             continuar, a proibição vem do próprio site e não dá para desfazer.{code}"
        ),
        "unsupported" | "NotSupportedError" | "InvalidStateError" | "SecurityError" | "NotAllowedError" if drm => format!(
            "Esse vídeo é protegido (DRM). O Pluma tirou a trava do site e pediu o modo flutuante ao navegador, mas o \
             Windows recusou: vídeos com proteção por hardware às vezes não podem flutuar, e copiar a imagem de um \
             vídeo protegido não é possível.{code}"
        ),
        "unsupported" | "NotSupportedError" | "InvalidStateError" | "SecurityError" => {
            format!("Esse vídeo não aceita ficar flutuando (o site ou o formato não permite).{code}")
        }
        _ => format!("Não consegui fazer o vídeo flutuar.{code}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(kind: &str, data: &str) -> String {
        format!("pluma-pip\tabc\t{kind}\t{data}")
    }

    #[test]
    fn scan_results_are_checked_and_cleaned() {
        let body = message(
            "scan",
            r#"{"items":[
                {"p":[],"i":0,"w":1280,"h":720,"on":true,"mu":false,"pip":false,"t":"  Vídeo\n  principal ","f":""},
                {"p":[1,0],"i":2,"w":640,"h":360,"on":false,"mu":true,"pip":true,"t":"","f":"ext.test"},
                {"p":"x","i":0,"w":1,"h":1},
                {"p":[1],"i":-1,"w":1,"h":1},
                {"p":[1,2,3,4,5,6,7,8,9],"i":0,"w":1,"h":1},
                7
            ],"off":2}"#,
        );
        let (token, Message::Scan { items, blocked }) = parse(&body).unwrap() else {
            panic!("não é uma lista");
        };
        assert_eq!((token, blocked), ("abc", 2));
        assert_eq!(items.len(), 2, "itens fora do formato são descartados");
        assert_eq!(items[0].title, "Vídeo   principal");
        assert!(items[0].playing && !items[0].muted && !items[0].floating);
        assert_eq!(items[1].path, vec![1, 0]);
        assert_eq!((items[1].host.as_str(), items[1].index, items[1].floating), ("ext.test", 2, true));
        assert!(items[0].json(0).contains("\"title\":\"Vídeo   principal\""));
    }

    #[test]
    fn long_hostile_text_is_cut_and_never_breaks_the_json() {
        let hostile = format!("<script>alert(1)</script>\"{}", "x".repeat(500));
        let body = message("scan", &format!(r#"{{"items":[{{"p":[],"i":0,"w":9,"h":9,"t":{},"f":"a"}}],"off":0}}"#, crate::text::json(&hostile)));
        let (_, Message::Scan { items, .. }) = parse(&body).unwrap() else { panic!() };
        assert_eq!(items[0].title.chars().count(), MAX_TEXT);
        let rendered = items[0].json(0);
        assert!(!rendered.contains('<') && jsonread::parse(&rendered).is_some());
    }

    #[test]
    fn ready_and_done_messages() {
        assert_eq!(
            parse(&message("ready", r#"{"x":10,"y":20.5,"w":300,"h":150}"#)).unwrap().1,
            Message::Ready { x: 10.0, y: 20.5, w: 300.0, h: 150.0 }
        );
        for bad in [
            r#"{"x":-1,"y":0,"w":10,"h":10}"#,
            r#"{"x":0,"y":0,"w":0,"h":10}"#,
            r#"{"x":0,"y":0,"w":1e9,"h":10}"#,
            r#"{"x":"1","y":0,"w":10,"h":10}"#,
            r#"{"x":0,"y":0,"w":10}"#,
        ] {
            assert!(parse(&message("ready", bad)).is_none(), "{bad}");
        }
        assert_eq!(
            parse(&message("done", r#"{"ok":false,"why":"NotAllowedError"}"#)).unwrap().1,
            Message::Done { ok: false, why: "NotAllowedError".into() }
        );
        assert_eq!(
            parse(&message("done", r#"{"ok":true,"why":"a b;c\n"}"#)).unwrap().1,
            Message::Done { ok: true, why: "abc".into() }
        );
    }

    #[test]
    fn anything_else_from_a_page_is_ignored() {
        assert!(parse("pluma-pick\tabc\t#x").is_none());
        assert!(parse("pluma-pip\tabc\tscan").is_none());
        assert!(parse(&message("scan", "não é json")).is_none());
        assert!(parse(&message("desconhecido", "{}")).is_none());
        assert!(parse(&message("scan", r#"{"items":[]}"#)).is_none(), "falta a contagem de proibidos");
        let huge = message("scan", &format!("[{}]", "0,".repeat(MAX_BODY)));
        assert!(!is_candidate(&huge));
        assert!(parse(&huge).is_none());
    }

    #[test]
    fn scripts_carry_the_token_and_path_as_data_only() {
        let item = Item {
            path: vec![1, 0],
            index: 3,
            width: 1,
            height: 1,
            playing: true,
            muted: false,
            floating: false,
            title: "x".into(),
            host: String::new(),
        };
        let arm = arm_script("tok123", &item);
        assert!(arm.contains("window.__plumaPip.arm(t,[1,0],3)") && arm.ends_with("(\"tok123\");"), "{arm}");
        assert!(arm.contains("why:'missing'"), "sem o código na página, a barra não fica esperando");
        assert!(fallback_script("t", &item).contains("window.__plumaPip.fallback(t,[1,0],3)"));
        let scan = scan_script("tok123");
        assert!(scan.contains("window.__plumaPip.scan(t)") && scan.contains("scan\\t'+JSON.stringify({items:[],off:0})"));
        // o texto do vídeo nunca entra num script
        assert!(!arm.contains("\"x\""));
        assert_eq!(new_token().len(), 32);
        assert_ne!(new_token(), new_token());
    }

    #[test]
    fn failures_that_deserve_the_button_over_the_video() {
        for why in ["NotAllowedError", "timeout", "hidden", "drmNotAllowedError"] {
            assert!(needs_fallback(why), "{why}");
        }
        for why in ["missing", "unsupported", "InvalidStateError", "protected", "policy", "drmInvalidStateError", ""] {
            assert!(!needs_fallback(why), "{why}");
            assert!(!failure_note(why).is_empty());
        }
    }

    #[test]
    fn a_protected_video_gets_an_honest_note() {
        assert!(failure_note("protected").contains("DRM"));
        assert_ne!(failure_note("protected"), failure_note("unsupported"));
    }

    #[test]
    fn notes_say_the_real_reason() {
        // vídeo protegido recusado pelo motor: diz que tentou, o código técnico aparece
        let drm = failure_note("drmInvalidStateError");
        assert!(drm.contains("DRM") && drm.contains("tirou a trava") && drm.contains("drmInvalidStateError"), "{drm}");
        // proibição do quadro: manda recarregar
        let policy = failure_note("policy");
        assert!(policy.contains("F5") && policy.contains("quadro"), "{policy}");
        // motivo desconhecido: o código aparece, para investigar
        assert!(failure_note("Estranho").contains("Estranho"));
        // sem motivo nenhum: aviso curto, sem "código:"
        assert!(!failure_note("").contains("código"));
        // um site que manda texto esquisito como motivo só consegue letras e números (a conferência é do parse)
        let (_, Message::Done { why, .. }) = parse("pluma-pip\tt\tdone\t{\"ok\":false,\"why\":\"<b>x</b>; drop\"}").unwrap() else {
            panic!("não é um fim");
        };
        assert_eq!(why, "bxbdrop");
    }
}
