//! Onde a ilha fica. `ax`/`ay` vão de 0 a 1 dentro da área livre: a janela cresce sempre para dentro da tela.

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Posicao {
    /// cima | baixo | esquerda | direita | movel
    pub modo: String,
    pub ax: f64,
    pub ay: f64,
    pub travado: bool,
}

impl Default for Posicao {
    fn default() -> Self {
        Self { modo: "cima".into(), ax: 0.5, ay: 0.0, travado: false }
    }
}

impl Posicao {
    /// Muda o modo; "movel" continua de onde a ilha está.
    pub fn usar(&mut self, modo: &str) {
        (self.ax, self.ay) = match modo {
            "cima" => (0.5, 0.0),
            "baixo" => (0.5, 1.0),
            "esquerda" => (0.0, 0.5),
            "direita" => (1.0, 0.5),
            "movel" => (self.ax, self.ay),
            _ => return,
        };
        self.modo = modo.into();
    }
}

pub fn lugar(a: f64, inicio: i32, area: u32, tamanho: u32) -> i32 {
    inicio + ((area as f64 - tamanho as f64).max(0.0) * a.clamp(0.0, 1.0)).round() as i32
}

/// Fração correspondente a uma coordenada, grudando no começo, meio e fim quando chega perto.
pub fn fracao(pos: f64, inicio: i32, area: u32, tamanho: u32) -> f64 {
    let livre = (area as f64 - tamanho as f64).max(1.0);
    let px = (pos - inicio as f64).clamp(0.0, livre);
    [0.0, 0.5, 1.0].into_iter().find(|alvo| (px - livre * alvo).abs() <= 24.0).unwrap_or(px / livre)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cresce_para_dentro_e_gruda_no_alinhamento() {
        assert_eq!(lugar(0.5, 0, 1920, 156), 882);
        assert_eq!(lugar(1.0, 0, 1040, 400), 640);
        assert_eq!(lugar(0.0, 100, 1040, 400), 100);
        assert_eq!(fracao(870.0, 0, 1920, 156), 0.5);
        assert_eq!(fracao(10.0, 0, 1920, 156), 0.0);
        assert_eq!(fracao(-50.0, 0, 1920, 156), 0.0);
        assert_eq!(fracao(441.0, 0, 1920, 156), 0.25);
        let mut p = Posicao::default();
        p.usar("direita");
        assert_eq!((p.ax, p.ay), (1.0, 0.5));
        p.usar("movel");
        assert_eq!((p.modo.as_str(), p.ax), ("movel", 1.0));
        p.usar("qualquer");
        assert_eq!(p.modo, "movel");
    }
}
