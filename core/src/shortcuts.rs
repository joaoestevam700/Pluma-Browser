//! Atalhos de teclado. Os códigos são os "virtual keys" do Windows.

/// Devolve o comando do atalho, ou `None` para deixar a página receber a tecla.
pub fn command(key: u32, ctrl: bool, shift: bool, alt: bool) -> Option<&'static str> {
    const TAB: u32 = 0x09;
    const HOME: u32 = 0x24;
    const LEFT: u32 = 0x25;
    const RIGHT: u32 = 0x27;
    const F4: u32 = 0x73;
    const F6: u32 = 0x75;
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
            (true, _) if letter('O') => "panel\tbookmarks",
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
        F6 => Some("focus-address"),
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
        assert_eq!(command(0x25, false, false, true), Some("back"));
        assert_eq!(command('J' as u32, true, false, false), Some("panel\tdownloads"));
        assert_eq!(command('J' as u32, false, false, false), None);
        // AltGr
        assert_eq!(command('W' as u32, true, false, true), None);
        // Digitar texto e atalhos da própria página não são interceptados
        assert_eq!(command('T' as u32, false, false, false), None);
        assert_eq!(command('C' as u32, true, false, false), None);
        assert_eq!(command('F' as u32, true, false, false), None);
    }
}
