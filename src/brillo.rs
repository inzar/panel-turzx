// SPDX-License-Identifier: GPL-3.0-or-later
//! Brillo de la pantalla y las horas a las que se apaga.
use crate::diseno::{apuntar, todos};
use serde_json::{Value, json};
use std::sync::Mutex;

/// Con este nombre se guarda, junto a los diseños.
const CLAVE: &str = "brillo";
pub const NIVELES: [u8; 5] = [100, 75, 50, 25, 10];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brillo {
    /// En %. None = no se ha elegido: se deja el que tenga la pantalla.
    pub nivel: Option<u8>,
    /// Si se apaga entre esas dos horas.
    pub apagar: bool,
    pub desde: u16,
    pub hasta: u16,
}

const DE_SERIE: Brillo = Brillo { nivel: None, apagar: false, desde: 23, hasta: 7 };
static ACTUAL: Mutex<Brillo> = Mutex::new(DE_SERIE);

impl Brillo {
    fn de_json(v: &Value) -> Self {
        let hora = |n: &str, serie| v[n].as_u64().filter(|h| *h < 24).map_or(serie, |h| h as u16);
        Brillo {
            nivel: v["nivel"].as_u64().map(|n| n.min(100) as u8),
            apagar: v["apagar"].as_bool().unwrap_or(false),
            desde: hora("desde", DE_SERIE.desde),
            hasta: hora("hasta", DE_SERIE.hasta),
        }
    }

    /// El que toca a esa hora, en %. El horario puede pasar de medianoche.
    pub fn a_las(&self, hora: u16) -> Option<u8> {
        let dentro = if self.desde <= self.hasta { (self.desde..self.hasta).contains(&hora) } else { hora >= self.desde || hora < self.hasta };
        if self.apagar && dentro { Some(0) } else { self.nivel }
    }
}

pub fn actual() -> Brillo {
    *ACTUAL.lock().unwrap()
}

pub fn cargar() {
    *ACTUAL.lock().unwrap() = todos().get(CLAVE).map_or(DE_SERIE, Brillo::de_json);
}

pub fn cambiar(b: Brillo) -> std::io::Result<()> {
    *ACTUAL.lock().unwrap() = b;
    apuntar(CLAVE, Some(json!({ "nivel": b.nivel, "apagar": b.apagar, "desde": b.desde, "hasta": b.hasta })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horario() {
        let noche = Brillo { nivel: Some(50), apagar: true, desde: 23, hasta: 7 };
        let apagada = |b: Brillo| (0..24).filter(|h| b.a_las(*h) == Some(0)).collect::<Vec<_>>();
        assert_eq!(apagada(noche), [0, 1, 2, 3, 4, 5, 6, 23]);
        assert_eq!(noche.a_las(7), Some(50));
        assert_eq!(apagada(Brillo { desde: 1, hasta: 4, ..noche }), [1, 2, 3]);
        assert!(apagada(Brillo { desde: 5, hasta: 5, ..noche }).is_empty()); // la misma hora: nunca
        assert!(apagada(Brillo { apagar: false, ..noche }).is_empty());
        assert_eq!(Brillo::de_json(&json!({ "desde": 99 })), DE_SERIE);
    }
}
