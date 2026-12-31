// SPDX-License-Identifier: GPL-3.0-or-later
//! El dibujo animado de cómo está el cielo.
use crate::tiempo::Cielo;
use crate::{Color, mezclar};
use image::{Rgb, RgbImage};
use std::f32::consts::TAU;

const SOL: Color = Rgb([255, 196, 60]);
const LUNA: Color = Rgb([236, 232, 204]);
const NUBE: Color = Rgb([214, 222, 236]);
const NUBARRON: Color = Rgb([132, 144, 168]);
const GOTA: Color = Rgb([92, 172, 250]);

type Punto = (f32, f32);

fn disco(p: Punto, c: Punto, r: f32) -> f32 {
    (p.0 - c.0).hypot(p.1 - c.1) - r
}

/// Una raya de punta redonda.
fn palo(p: Punto, a: Punto, b: Punto, grueso: f32) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let k = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    disco(p, (a.0 + dx * k, a.1 + dy * k), grueso)
}

fn nube(p: Punto, c: Punto, k: f32) -> f32 {
    let p = ((p.0 - c.0) / k, (p.1 - c.1) / k);
    let bultos = disco(p, (-0.42, 0.06), 0.26).min(disco(p, (-0.04, -0.12), 0.4)).min(disco(p, (0.42, 0.02), 0.3));
    bultos.min(palo(p, (-0.46, 0.14), (0.5, 0.14), 0.18)) * k
}

/// `radio` es la mitad del lado. `t` son los segundos del minuto: todo se repite cada 60 sin saltos.
pub fn dibujar(img: &mut RgbImage, (cx, cy): Punto, radio: f32, cielo: Cielo, de_dia: bool, t: f32) {
    // cada forma da la distancia a su borde, negativa por dentro, con el dibujo entre -1 y 1
    let mut pintar = |color: Color, fuerza: f32, forma: &dyn Fn(Punto) -> f32| {
        for y in (cy - radio) as i32..(cy + radio) as i32 {
            for x in (cx - radio) as i32..(cx + radio) as i32 {
                let p = ((x as f32 + 0.5 - cx) / radio, (y as f32 + 0.5 - cy) / radio);
                mezclar(img, x, y, color, (0.5 - forma(p) * radio).clamp(0.0, 1.0) * fuerza);
            }
        }
    };
    // vaivén de -1 a 1, tantas veces por minuto
    let vaiven = |veces: f32| (t / 60.0 * TAU * veces).sin();
    let mut astro = |c: Punto, k: f32| {
        if de_dia {
            pintar(SOL, 1.0, &|p| disco(p, c, 0.42 * k));
            for i in 0..8 {
                let (s, co) = ((i as f32 + t / 5.0) / 8.0 * TAU).sin_cos();
                let largo = (0.8 + 0.06 * vaiven(30.0)) * k;
                pintar(SOL, 1.0, &|p| palo(p, (c.0 + co * 0.6 * k, c.1 + s * 0.6 * k), (c.0 + co * largo, c.1 + s * largo), 0.055 * k));
            }
        } else {
            pintar(LUNA, 1.0, &|p| disco(p, c, 0.6 * k).max(-disco(p, (c.0 + 0.3 * k, c.1 - 0.2 * k), 0.52 * k)));
            for (i, (x, y)) in [(0.35, -0.5), (0.62, 0.05), (0.2, 0.0)].into_iter().enumerate() {
                let brillo = 0.55 + 0.45 * (t / 60.0 * TAU * 20.0 + i as f32 * 2.1).sin();
                pintar(LUNA, brillo, &|p| disco(p, (c.0 + x * k, c.1 + y * k), 0.07 * k));
            }
        }
    };
    let deriva = 0.06 * vaiven(12.0);
    match cielo {
        Cielo::Claro => return astro((0.0, 0.0), 1.0),
        Cielo::Nubes => {
            astro((0.28, -0.3), 0.68);
            return pintar(NUBE, 1.0, &|p| nube(p, (-0.1 + deriva, 0.3), 0.95));
        }
        Cielo::Nublado | Cielo::Nada => {
            pintar(NUBARRON, 1.0, &|p| nube(p, (0.22 - deriva, -0.22), 0.85));
            return pintar(NUBE, 1.0, &|p| nube(p, (-0.1 + deriva, 0.24), 0.95));
        }
        Cielo::Niebla => {
            for i in 0..3 {
                let (x, y) = (deriva * if i % 2 == 0 { 2.0 } else { -2.0 }, 0.36 + i as f32 * 0.24);
                pintar(NUBARRON, 1.0, &|p| palo(p, (x - 0.6, y), (x + 0.6, y), 0.06));
            }
        }
        _ => {}
    }
    // lo que cae sale de detrás de la nube y se desvanece abajo
    let cae = |i: usize, por_segundo: f32| (t * por_segundo + i as f32 * 0.618).fract();
    let queda = |fase: f32| ((1.0 - fase) * 5.0).min(1.0);
    let gotas = match cielo { Cielo::Llovizna => 3, Cielo::Lluvia => 6, Cielo::Tormenta => 4, _ => 0 };
    for i in 0..gotas {
        let fase = cae(i, 0.8);
        let (x, y) = (-0.5 + (i as f32 + 0.5) / gotas as f32, -0.1 + 0.9 * fase);
        pintar(GOTA, queda(fase), &|p| palo(p, (x + 0.05, y), (x, y + 0.14), 0.045));
    }
    if cielo == Cielo::Nieve {
        for i in 0..5 {
            let fase = cae(i, 0.25);
            let x = -0.4 + 0.2 * i as f32 + 0.07 * (fase * TAU).sin();
            pintar(NUBE, queda(fase), &|p| disco(p, (x, -0.1 + fase), 0.075));
        }
    }
    if cielo == Cielo::Tormenta {
        // dos destellos seguidos cada tres segundos
        let fuerza = if [0.3..0.65, 0.9..1.4].iter().any(|r| r.contains(&(t % 3.0))) { 1.0 } else { 0.35 };
        let rayo = [(0.12, 0.1), (-0.1, 0.48), (0.12, 0.5), (-0.06, 0.88)];
        pintar(SOL, fuerza, &|p| rayo.windows(2).map(|l| palo(p, l[0], l[1], 0.055)).fold(9.0, f32::min));
    }
    let color = if matches!(cielo, Cielo::Lluvia | Cielo::Tormenta) { NUBARRON } else { NUBE };
    pintar(color, 1.0, &|p| nube(p, (deriva, -0.2), 1.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_mueve_y_no_se_sale() {
        use Cielo::*;
        for cielo in [Claro, Nubes, Nublado, Niebla, Llovizna, Lluvia, Nieve, Tormenta, Nada] {
            for de_dia in [true, false] {
                let pintar = |t| {
                    let mut i = RgbImage::new(140, 140);
                    dibujar(&mut i, (70.0, 70.0), 50.0, cielo, de_dia, t);
                    i
                };
                let a = pintar(1.0);
                assert!(a.enumerate_pixels().all(|(x, y, p)| *p == Rgb([0; 3]) || (20..120).contains(&x) && (20..120).contains(&y)));
                assert!(a.pixels().filter(|p| **p != Rgb([0; 3])).count() > 1000, "{cielo:?}");
                assert_ne!(a, pintar(1.8), "{cielo:?} de día {de_dia}");
                // al cambiar de minuto no salta
                let lejos = pintar(59.999).iter().zip(pintar(0.0).iter()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                assert!(lejos < 12, "{cielo:?} salta {lejos}");
            }
        }
    }
}
