//! Zoom das páginas: os degraus de Ctrl + e Ctrl -.

pub const MIN: u32 = 25;
pub const MAX: u32 = 500;
const STEPS: [u32; 17] = [
    25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500,
];

/// O próximo degrau acima (`up`) ou abaixo de `current`. Valores fora da lista (por exemplo
/// 137%, vindo de Ctrl + roda do mouse) seguem para o degrau vizinho na direção pedida.
pub fn step(current: u32, up: bool) -> u32 {
    let next = if up {
        STEPS.iter().copied().find(|&s| s > current)
    } else {
        STEPS.iter().rev().copied().find(|&s| s < current)
    };
    next.unwrap_or(if up { MAX } else { MIN })
}

/// Limita um valor ao que o WebView2 aceita.
pub fn clamp(percent: u32) -> u32 {
    percent.clamp(MIN, MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_up_and_down() {
        assert_eq!(step(100, true), 110);
        assert_eq!(step(100, false), 90);
        assert_eq!(step(137, true), 150);
        assert_eq!(step(137, false), 125);
        assert_eq!(step(500, true), 500);
        assert_eq!(step(25, false), 25);
        assert_eq!(step(0, false), 25);
        assert_eq!(step(9999, true), 500);
    }

    #[test]
    fn every_step_is_in_range_and_sorted() {
        assert!(STEPS.windows(2).all(|w| w[0] < w[1]));
        assert_eq!((STEPS[0], STEPS[STEPS.len() - 1]), (MIN, MAX));
        assert_eq!(clamp(5), 25);
        assert_eq!(clamp(1000), 500);
        assert_eq!(clamp(120), 120);
    }
}
