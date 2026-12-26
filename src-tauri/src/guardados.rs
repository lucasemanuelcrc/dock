//! Arquivos na prateleira (só o caminho, nunca o conteúdo) e textos copiados (só na memória).

use serde::Serialize;
use std::path::Path;

pub const MAX_ARQUIVOS: usize = 30;
pub const MAX_COPIAS: usize = 20;
pub const MAX_LETRAS: usize = 10_000;

#[derive(Clone, Serialize)]
pub struct Arquivo {
    pub path: String,
    pub name: String,
    pub dir: bool,
    pub image: bool,
    pub missing: bool,
}

pub fn descrever(path: &str) -> Arquivo {
    let p = Path::new(path);
    Arquivo {
        path: path.into(),
        name: p.file_name().map_or_else(|| path.into(), |n| n.to_string_lossy().into_owned()),
        dir: p.is_dir(),
        image: p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "jpeg", "gif", "webp", "bmp"].contains(&e.to_lowercase().as_str())),
        missing: !p.exists(),
    }
}

/// Põe no topo, sem repetir; o mais antigo sai quando passa do limite.
pub fn no_topo(lista: &mut Vec<String>, item: String, limite: usize) {
    lista.retain(|i| *i != item);
    lista.insert(0, item);
    lista.truncate(limite);
}

/// Texto grande demais não entra: colar um pedaço cortado seria pior que não guardar.
pub fn vale_guardar(texto: &str) -> bool {
    !texto.trim().is_empty() && texto.chars().count() <= MAX_LETRAS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sem_repetir_com_limite() {
        let mut l = vec![];
        for i in ["a", "b", "a", "c"] {
            no_topo(&mut l, i.into(), 2);
        }
        assert_eq!(l, ["c", "a"]);
        assert!(vale_guardar("oi"));
        assert!(!vale_guardar("  \n"));
        assert!(!vale_guardar(&"é".repeat(MAX_LETRAS + 1)));
        let a = descrever("C:\\nao\\existe.txt");
        assert_eq!((a.name.as_str(), a.missing, a.image), ("existe.txt", true, false));
        assert!(descrever("C:\\x\\Foto.JPG").image);
    }
}
