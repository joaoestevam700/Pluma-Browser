//! Atalhos de teclado. Os códigos são os "virtual keys" do Windows.

/// Devolve o comando do atalho, ou `None` para deixar a página receber a tecla.
pub fn command(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    const TAB: u32 = 0x09;
    const PAGE_UP: u32 = 0x21;
    const PAGE_DOWN: u32 = 0x22;
    const HOME: u32 = 0x24;
    const LEFT: u32 = 0x25;
    const RIGHT: u32 = 0x27;
    const F3: u32 = 0x72;
    const F4: u32 = 0x73;
    const NUMPAD_0: u32 = 0x60;
    const NUMPAD_ADD: u32 = 0x6B;
    const NUMPAD_SUBTRACT: u32 = 0x6D;
    const OEM_PLUS: u32 = 0xBB;
    const OEM_MINUS: u32 = 0xBD;
    const F6: u32 = 0x75;
    const F8: u32 = 0x77;
    const F9: u32 = 0x78;
    const F12: u32 = 0x7B;
    const F11: u32 = 0x7A;
    const NTH: [&str; 9] = [
        "nth\t1", "nth\t2", "nth\t3", "nth\t4", "nth\t5", "nth\t6", "nth\t7", "nth\t8", "nth\t9",
    ];
    let letter = |c: char| key == u32::from(c);

    // Ctrl+Alt é o AltGr dos teclados brasileiros: nunca é atalho.
    if ctrl && alt {
        return None;
    }
    if ctrl {
        return Some(match (shift, key) {
            (false, _) if letter('T') => "new",
            (true, _) if letter('T') => "reopen",
            (true, _) if letter('N') => "private",
            (false, _) if letter('W') => "close",
            (false, F4) => "close",
            (false, _) if letter('L') => "focus-address",
            (false, _) if letter('D') => "bookmark",
            (false, _) if letter('H') => "panel\thistory",
            (false, _) if letter('J') => "panel\tdownloads",
            (false, _) if letter('F') => "find",
            (false, _) if letter('P') => "print",
            // "+" é Ctrl+= em muitos teclados, por isso Shift não importa aqui
            (_, OEM_PLUS | NUMPAD_ADD) => "zoom\tin",
            (_, OEM_MINUS | NUMPAD_SUBTRACT) => "zoom\tout",
            (false, 0x30 | NUMPAD_0) => "zoom\treset",
            (true, _) if letter('O') => "panel\tbookmarks",
            (true, _) if letter('S') => "split",
            // "Página para celular" (o mesmo atalho do modo de aparelhos das ferramentas do Edge)
            (true, _) if letter('M') => "mobile",
            // ferramentas do desenvolvedor (inspecionar), como no Chrome e no Edge
            (true, _) if letter('I') || letter('C') => "devtools",
            // como no Chrome: Ctrl+PgUp/PgDn trocam de aba; com Shift, levam a aba para o lado
            (false, PAGE_UP) => "prev",
            (false, PAGE_DOWN) => "next",
            (true, PAGE_UP) => "tab-shift\t-1",
            (true, PAGE_DOWN) => "tab-shift\t1",
            (false, TAB) => "next",
            (true, TAB) => "prev",
            (false, 0x31..=0x39) => NTH[(key - 0x31) as usize],
            _ => return None,
        });
    }
    if alt {
        return match key {
            LEFT => Some("back"),
            RIGHT => Some("forward"),
            HOME => Some("home"),
            _ if letter('D') => Some("focus-address"),
            _ => None,
        };
    }
    match key {
        F3 if shift => Some("find-prev"),
        F3 => Some("find-next"),
        F6 => Some("focus-address"),
        F8 if shift => Some("translate-undo"),
        F8 => Some("translate"),
        F9 => Some("reader"),
        F12 => Some("devtools"),
        F11 => Some("fullscreen"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::command;

    #[test]
    fn shortcuts() {
        assert_eq!(command('T' as u32, true, false, false), Some("new"));
        assert_eq!(command('T' as u32, true, true, false), Some("reopen"));
        assert_eq!(command(0x09, true, true, false), Some("prev"));
        assert_eq!(command(0x33, true, false, false), Some("nth\t3"));
        assert_eq!(command(0x21, true, false, false), Some("prev"));
        assert_eq!(command(0x22, true, false, false), Some("next"));
        assert_eq!(command(0x21, true, true, false), Some("tab-shift\t-1"));
        assert_eq!(command(0x22, true, true, false), Some("tab-shift\t1"));
        assert_eq!(command(0x22, false, false, false), None, "PgDn sozinho é da página");
        assert_eq!(command(0x25, false, false, true), Some("back"));
        assert_eq!(command('J' as u32, true, false, false), Some("panel\tdownloads"));
        assert_eq!(command('J' as u32, false, false, false), None);
        // AltGr
        assert_eq!(command('W' as u32, true, false, true), None);
        // Digitar texto e atalhos da própria página não são interceptados
        assert_eq!(command('T' as u32, false, false, false), None);
        assert_eq!(command('C' as u32, true, false, false), None);
        assert_eq!(command('F' as u32, true, false, false), Some("find"));
        assert_eq!(command('F' as u32, true, true, false), None);
        assert_eq!(command('F' as u32, false, false, false), None);
        assert_eq!(command(0x77, false, false, false), Some("translate"));
        assert_eq!(command(0x77, false, true, false), Some("translate-undo"));
        assert_eq!(command(0x72, false, false, false), Some("find-next"));
        assert_eq!(command(0x7B, false, false, false), Some("devtools"));
        assert_eq!(command('M' as u32, true, true, false), Some("mobile"));
        assert_eq!(command('M' as u32, true, false, false), None);
        assert_eq!(command('I' as u32, true, true, false), Some("devtools"));
        assert_eq!(command('C' as u32, true, true, false), Some("devtools"));
        assert_eq!(command('I' as u32, true, false, false), None, "Ctrl+I é da página (itálico)");
        assert_eq!(command('C' as u32, true, false, false), None, "Ctrl+C é copiar");
        assert_eq!(command(0x72, false, true, false), Some("find-prev"));
        // zoom: + e - (linha de cima e teclado numérico), 0 volta ao normal
        assert_eq!(command(0xBB, true, false, false), Some("zoom\tin"));
        assert_eq!(command(0xBB, true, true, false), Some("zoom\tin"));
        assert_eq!(command(0x6B, true, false, false), Some("zoom\tin"));
        assert_eq!(command(0xBD, true, false, false), Some("zoom\tout"));
        assert_eq!(command(0x6D, true, false, false), Some("zoom\tout"));
        assert_eq!(command(0x30, true, false, false), Some("zoom\treset"));
        assert_eq!(command(0x60, true, false, false), Some("zoom\treset"));
        // sem Ctrl, as mesmas teclas são digitação normal
        assert_eq!(command(0xBB, false, false, false), None);
        assert_eq!(command(0x30, false, false, false), None);
        // tela dividida
        assert_eq!(command('S' as u32, true, true, false), Some("split"));
        assert_eq!(command('S' as u32, true, false, false), None, "Ctrl+S continua com a página");
        assert_eq!(command('S' as u32, true, true, true), None);
        // AltGr + - (teclados ABNT2) não é atalho
        assert_eq!(command(0xBD, true, false, true), None);
    }
}
