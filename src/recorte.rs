// SPDX-License-Identifier: GPL-3.0-or-later
//! Ventana para elegir qué parte del vídeo se ve y dónde van la hora, los datos y la música.
use crate::diseno::{self, Caja, Diseno, MINIMO, MUSICA};
use crate::{Letras, bloque, medidas};
use image::{Rgb, RgbImage, imageops};
use panel_turzx::idioma::tr;
use panel_turzx::pantalla::opacidad;
use panel_turzx::trf;
use panel_turzx::video::{Foto, abrir_foto, duracion, fotograma, fotos, juntar, miniatura};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const OTRO_MOMENTO: i32 = 10;
/// Mayús pulsada, en los avisos del ratón.
const MK_SHIFT: usize = 4;
const POSTURA: i32 = 11;
const DURACION: i32 = 12;
const ANTERIOR: i32 = 13;
const ANTES: i32 = 14;
const DESPUES: i32 = 15;
const QUITAR: i32 = 16;
const ANADIR: i32 = 17;
const RESTABLECER: i32 = 18;
/// Debajo de la foto, las miniaturas de todo el pase: alto de la tira, tamaño de cada una, lo que ocupa con su hueco y margen.
const TIRA: f64 = 84.0;
const MINI: (f64, f64) = (96.0, 60.0);
const CELDA: f64 = 104.0;
const ORILLA: f64 = 12.0;
/// Aviso de que hay una miniatura más.
const OTRA_MINI: u32 = WM_APP + 1;
/// Temporizador que pasa las fotos.
const PASAR: usize = 1;
/// El que mueve el dibujo del tiempo.
const ANIMAR: usize = 2;
/// Segundos que puede durar cada foto.
const DURACIONES: [u32; 6] = [3, 5, 10, 15, 30, 60];
/// Casillas de las cajas, en el orden de diseno::nombres().
const VER: i32 = 20;
/// Alto de lo que va debajo de la foto.
const PIE: f64 = 118.0;
/// Partes del vídeo de las que se saca un fotograma, por turnos.
const MOMENTOS: [f64; 5] = [0.3, 0.5, 0.7, 0.9, 0.1];
const ACENTO: [u8; 4] = [170, 196, 64, 0];
/// Distancia al borde de una caja a la que se puede agarrar.
const BORDE: f64 = 9.0;
/// Cuadrícula invisible, y distancia a la que tira el borde de otra caja; en píxeles de la pantalla.
const CUADRO: f64 = 20.0;
const IMAN: f64 = 12.0;

#[derive(Clone, Copy)]
enum Agarre {
    Franja,
    Mover(usize),
    /// Caja y qué bordes: -1 el izquierdo o el de arriba, 1 el derecho o el de abajo, 0 ninguno.
    Estirar(usize, i8, i8),
}

struct Vista {
    /// Vídeo del PC que se está recortando; None si solo se colocan las cajas.
    origen: Option<PathBuf>,
    /// Las fotos, si es un pase. Se ven enteras: en vez de recortar se elige dónde se apoyan.
    fotos: Vec<PathBuf>,
    /// Las ya hechas; las va dejando otro hilo.
    minis: Arc<Mutex<HashMap<PathBuf, RgbImage>>>,
    /// Lo que se ha corrido la tira, y si se está arrastrando una miniatura.
    desliz: i32,
    ordenando: bool,
    /// De la ventana por dentro.
    ancho: i32,
    /// La que se ve, para poder moverla.
    suelta: Option<Foto>,
    /// Es un pase ya guardado; la postura se cambia en los ajustes.
    editando: bool,
    segundos: f64,
    momento: usize,
    foto: RgbImage,
    /// Dónde queda la foto en la ventana y cuánto se amplía.
    x: i32,
    escala: f64,
    con_datos: bool,
    /// Parte del sobrante que queda antes de la franja, de 0 a 1.
    corte: f64,
    diseno: Diseno,
    /// Las cajas ya dibujadas.
    dibujos: [Option<RgbImage>; 4],
    agarre: Agarre,
    /// Caja que mueven las flechas y agranda la rueda; None = la franja.
    elegida: Option<usize>,
    /// Dónde se pulsó el ratón, y cómo estaba todo.
    raton: (f64, f64),
    inicio: Option<(Diseno, f64)>,
    aceptado: bool,
    /// Se ha cerrado para volver a abrirse con la forma de la otra postura.
    otra_forma: bool,
}

thread_local! {
    static VISTA: RefCell<Option<Vista>> = const { RefCell::new(None) };
}

/// Franja con la forma de la pantalla dentro de una imagen de w x h: x, y, ancho y alto.
fn franja((w, h): (u32, u32), (pw, ph): (u32, u32), corte: f64) -> (u32, u32, u32, u32) {
    let (fw, fh) = if w * ph <= h * pw { (w, w * ph / pw) } else { (h * pw / ph, h) };
    (((w - fw) as f64 * corte) as u32, ((h - fh) as f64 * corte) as u32, fw, fh)
}

/// Lo que hay que mover para que uno de los bordes caiga en una línea cercana o, si no hay, el primero en la cuadrícula.
fn alinear(bordes: &[f64], lineas: &[f64]) -> f64 {
    let cerca = bordes.iter().flat_map(|b| lineas.iter().map(move |l| l - b)).filter(|d| d.abs() <= IMAN);
    cerca.min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or_else(|| (bordes[0] / CUADRO).round() * CUADRO - bordes[0])
}

impl Vista {
    fn franja(&self) -> (u32, u32, u32, u32) {
        franja(self.foto.dimensions(), self.diseno.lienzo(), self.corte)
    }

    /// Píxeles de la foto por cada píxel de la pantalla.
    fn k(&self) -> f64 {
        self.franja().2 as f64 / self.diseno.lienzo().0 as f64
    }

    /// Una caja en píxeles de la foto: x, y, ancho y alto.
    fn caja(&self, i: usize) -> (f64, f64, f64, f64) {
        let ((x, y, ..), k, c) = (self.franja(), self.k(), self.diseno.cajas[i]);
        (x as f64 + c.x * k, y as f64 + c.y * k, c.w * k, c.h * k)
    }

    /// Las cajas que se ven, de abajo arriba.
    fn cajas(&self) -> Vec<usize> {
        if self.con_datos { self.diseno.puestas(true, self.diseno.panel != Some(false)).collect() } else { Vec::new() }
    }

    fn que_hay(&self, (x, y): (f64, f64)) -> Agarre {
        for i in self.cajas().into_iter().rev() {
            let (cx, cy, w, h) = self.caja(i);
            if x < cx - BORDE || y < cy - BORDE || x > cx + w + BORDE || y > cy + h + BORDE {
                continue;
            }
            let lado = |v: f64, largo: f64| if v > largo - BORDE { 1 } else if v < BORDE { -1 } else { 0 };
            return match (lado(x - cx, w), lado(y - cy, h)) {
                (0, 0) => Agarre::Mover(i),
                (h, v) => Agarre::Estirar(i, h, v),
            };
        }
        Agarre::Franja
    }

    /// Los bordes de la pantalla y de las demás cajas: verticales y horizontales.
    fn lineas(&self, menos: usize) -> (Vec<f64>, Vec<f64>) {
        let (w, h) = self.diseno.lienzo();
        let (mut xs, mut ys) = (vec![0.0, w as f64], vec![0.0, h as f64]);
        for c in self.cajas().into_iter().filter(|&i| i != menos).map(|i| self.diseno.cajas[i]) {
            xs.extend([c.x, c.x + c.w]);
            ys.extend([c.y, c.y + c.h]);
        }
        (xs, ys)
    }

    /// dx y dy en píxeles de la foto. Con `iman` las cajas se alinean.
    fn mover(&mut self, agarre: Agarre, dx: f64, dy: f64, iman: bool) {
        let k = self.k();
        match agarre {
            Agarre::Franja if let Some(f) = &self.suelta => {
                let (x, y) = f.sobra();
                let (d, sobra) = if x > 0 { (dx, x as f64) } else { (dy, y as f64) };
                if sobra > 0.0 {
                    let lado = (self.diseno.lado + d / sobra).clamp(0.0, 1.0);
                    let cerca = [0.0, 0.5, 1.0].into_iter().find(|l| iman && (l - lado).abs() * sobra <= IMAN * k);
                    self.diseno.lado = cerca.unwrap_or(lado);
                    self.foto = f.en(self.diseno.lado);
                }
            }
            Agarre::Franja => {
                let ((w, h), (.., fw, fh)) = (self.foto.dimensions(), self.franja());
                // solo sobra en una de las dos direcciones
                let parte = if h > fh { dy / (h - fh) as f64 } else if w > fw { dx / (w - fw) as f64 } else { 0.0 };
                self.corte = (self.corte + parte).clamp(0.0, 1.0);
            }
            Agarre::Mover(i) => {
                let c = self.diseno.cajas[i];
                let (mut x, mut y) = (c.x + dx / k, c.y + dy / k);
                if iman {
                    let (xs, ys) = self.lineas(i);
                    x += alinear(&[x, x + c.w], &xs);
                    y += alinear(&[y, y + c.h], &ys);
                }
                self.diseno.poner(i, Caja { x, y, ..c });
            }
            Agarre::Estirar(i, h, v) => {
                let (c, (w, alto), (xs, ys)) = (self.diseno.cajas[i], self.diseno.lienzo(), self.lineas(i));
                let hasta = |v: f64, lineas: &[f64]| if iman { alinear(&[v], lineas) } else { 0.0 };
                // el borde contrario no se mueve
                let borde = |lado: i8, a: f64, largo: f64, d: f64, minimo: f64, total: f64, lineas: &[f64]| match lado {
                    -1 => {
                        let nuevo = (a + d + hasta(a + d, lineas)).clamp(0.0, (a + largo - minimo).max(0.0)).floor();
                        (nuevo, a + largo - nuevo)
                    }
                    1 => (a, (largo + d + hasta(a + largo + d, lineas)).clamp(minimo, total - a)),
                    _ => (a, largo),
                };
                let (x, w) = borde(h, c.x, c.w, dx / k, MINIMO.0, w as f64, &xs);
                let (y, h) = borde(v, c.y, c.h, dy / k, MINIMO.1, alto as f64, &ys);
                self.diseno.poner(i, Caja { x, y, w, h });
            }
        }
    }

    /// Rueda, flechas y + o -: sobre la caja elegida o la franja.
    fn ajustar(&mut self, dx: f64, dy: f64, tamano: f64) {
        match self.elegida {
            Some(i) if tamano != 0.0 => self.diseno.agrandar(i, 1.0 + tamano),
            Some(i) => self.mover(Agarre::Mover(i), dx, dy, false),
            None => self.mover(Agarre::Franja, dx + dy, dx + dy, false),
        }
    }

    /// La foto con lo que se pierde oscurecido y las cajas encima, como BGRX.
    fn pintar(&mut self) -> Vec<u8> {
        let (x, y, w, h) = self.franja();
        let ancho = self.foto.width() as usize;
        let mut salida = Vec::with_capacity(self.foto.len() / 3 * 4);
        for (px, py, &Rgb([r, g, b])) in self.foto.enumerate_pixels() {
            let dentro = (x..x + w).contains(&px) && (y..y + h).contains(&py);
            let borde = dentro && (px < x + 2 || py < y + 2 || px + 2 >= x + w || py + 2 >= y + h);
            let luz = |v: u8| if dentro { v } else { v / 4 };
            salida.extend_from_slice(&if borde { ACENTO } else { [luz(b), luz(g), luz(r), 0] });
        }
        for i in self.cajas() {
            let (cx, cy, cw, ch) = self.caja(i);
            if self.dibujos[i].as_ref().is_none_or(|d| d.dimensions() != (cw as u32, ch as u32)) {
                // sin fuentes no habría panel; se deja la caja vacía
                let vistos = self.diseno.vistos;
                let letras = Letras::new(diseno::escala(i, cw, ch, vistos) as f32);
                let dibujo = letras.map(|l| bloque(i, (cw, ch), &unsafe { GetLocalTime() }, &medidas::ejemplo(vistos | 1 << medidas::TIEMPO), vistos, Some(&crate::cancion()), &l));
                self.dibujos[i] = Some(dibujo.unwrap_or_default());
            }
            let mut punto = |px: u32, py: u32, f: &dyn Fn(usize, u8) -> u8| {
                let j = (py as usize * ancho + px as usize) * 4;
                if (px as usize) < ancho && j + 3 < salida.len() {
                    (0..3).for_each(|c| salida[j + c] = f(c, salida[j + c]));
                }
            };
            let (ax, ay, lado) = diseno::reproductor(cw, ch).caratula;
            let en = |v: u32, desde: f64| (desde as u32..desde as u32 + lado as u32).contains(&v);
            for (px, py, p) in self.dibujos[i].as_ref().unwrap().enumerate_pixels() {
                let a = if i == MUSICA && en(px, ax) && en(py, ay) { 255 } else { opacidad(p) as u32 };
                punto(cx as u32 + px, cy as u32 + py, &|c, v| ((v as u32 * (255 - a) + p[2 - c] as u32 * a) / 255) as u8);
            }
            // borde de la caja, y marcas en las esquinas y los lados para estirarla
            let (cx, cy, cw, ch) = (cx as u32, cy as u32, cw as u32, ch as u32);
            let grueso = if self.elegida == Some(i) { 2 } else { 1 };
            let marca = |v: u32, largo: u32| v < 7 || v + 7 >= largo || v.abs_diff(largo / 2) < 4;
            for (px, py) in (0..ch).flat_map(|py| (0..cw).map(move |px| (px, py))) {
                let borde = px < grueso || py < grueso || px + grueso >= cw || py + grueso >= ch;
                let lados = px < 7 || px + 7 >= cw || py < 7 || py + 7 >= ch;
                if borde || (lados && marca(px, cw) && marca(py, ch)) {
                    punto(cx + px, cy + py, &|c, _| ACENTO[c]);
                }
            }
        }
        salida
    }

    fn dibujar(&mut self, dc: HDC) {
        let (w, h) = (self.foto.width() as i32, self.foto.height() as i32);
        let px = |v: i32| (v as f64 * self.escala) as i32;
        let sitio = (self.x, 0, px(w), px(h));
        volcar(dc, &self.pintar(), (w, h), sitio);
        if !self.fotos.is_empty() {
            self.pintar_tira(dc);
        }
    }

    /// Vuelve a pintar solo el recuadro del tiempo, sin tocar el resto de la foto ni las miniaturas.
    fn animar(&mut self, dc: HDC) {
        self.dibujos[diseno::TIEMPO] = None;
        let (bits, ancho) = (self.pintar(), self.foto.width() as usize);
        let (x, y, w, h) = self.caja(diseno::TIEMPO);
        // de 4 en 4: con las escalas de Windows, que van de cuarto en cuarto, cae en píxeles enteros
        let (x0, y0) = (x as usize / 4 * 4, y as usize / 4 * 4);
        let x1 = ((x + w) as usize).div_ceil(4).saturating_mul(4).min(ancho);
        let y1 = ((y + h) as usize).div_ceil(4).saturating_mul(4).min(self.foto.height() as usize);
        let trozo: Vec<u8> = (y0..y1).flat_map(|f| &bits[(f * ancho + x0) * 4..(f * ancho + x1) * 4]).copied().collect();
        let (px, py) = (self.px(x0 as f64), self.px(y0 as f64));
        let sitio = (self.x + px, py, self.px(x1 as f64) - px, self.px(y1 as f64) - py);
        volcar(dc, &trozo, ((x1 - x0) as i32, (y1 - y0) as i32), sitio);
    }

    /// La foto del pase que se ve.
    fn actual(&self) -> &Path {
        &self.fotos[self.momento % self.fotos.len()]
    }

    fn px(&self, v: f64) -> i32 {
        (v * self.escala) as i32
    }

    /// Si ese alto de la ventana cae en la tira.
    fn es_tira(&self, y: i32) -> bool {
        let arriba = self.px(self.foto.height() as f64);
        !self.fotos.is_empty() && (arriba..arriba + self.px(TIRA)).contains(&y)
    }

    /// Qué puesto de la tira cae ahí; puede pasarse del final.
    fn puesto(&self, x: i32) -> usize {
        ((x - self.px(ORILLA) + self.desliz).max(0) / self.px(CELDA)) as usize
    }

    /// Corre la tira lo justo para que se vea la foto elegida.
    fn a_la_vista(&mut self) {
        let (celda, n, dentro) = (self.px(CELDA), self.fotos.len(), self.ancho - 2 * self.px(ORILLA));
        let i = (self.momento % n) as i32 * celda;
        self.desliz = self.desliz.min(n as i32 * celda - dentro).max(i + celda - dentro).max(0).min(i);
    }

    /// Lleva la foto elegida al puesto que haya ahí. True si cambia.
    fn arrastrar(&mut self, x: i32) -> bool {
        let (i, j) = (self.momento % self.fotos.len(), self.puesto(x).min(self.fotos.len() - 1));
        if i != j {
            let f = self.fotos.remove(i);
            self.fotos.insert(j, f);
            self.momento = j;
            self.a_la_vista(); // en el borde, así va corriendo
        }
        i != j
    }

    fn pintar_tira(&self, dc: HDC) {
        let mut tira = RgbImage::from_pixel(self.ancho as u32, self.px(TIRA) as u32, Rgb([28, 30, 36]));
        let ((w, h), y) = ((self.px(MINI.0) as u32, self.px(MINI.1) as u32), self.px((TIRA - MINI.1) / 2.0) as i64);
        let minis = self.minis.lock().unwrap();
        for (i, f) in self.fotos.iter().enumerate() {
            let x = (self.px(ORILLA) + i as i32 * self.px(CELDA) - self.desliz) as i64;
            if x + w as i64 <= 0 || x >= self.ancho as i64 {
                continue;
            }
            if i == self.momento % self.fotos.len() {
                let g = self.px(3.0) as u32;
                let [b, v, r, _] = ACENTO;
                imageops::replace(&mut tira, &RgbImage::from_pixel(w + 2 * g, h + 2 * g, Rgb([r, v, b])), x - g as i64, y - g as i64);
            }
            match minis.get(f) {
                Some(m) => imageops::replace(&mut tira, m, x, y),
                None => imageops::replace(&mut tira, &RgbImage::from_pixel(w, h, Rgb([60, 64, 74])), x, y),
            }
        }
        let bits: Vec<u8> = tira.pixels().flat_map(|p| [p[2], p[1], p[0], 0]).collect();
        let (w, h) = (tira.width() as i32, tira.height() as i32);
        volcar(dc, &bits, (w, h), (0, self.px(self.foto.height() as f64), w, h));
    }

    /// Cambia el orden: la foto que se ve pasa a la de al lado, si la hay.
    fn mover_foto(&mut self, pasos: isize) {
        let i = self.momento % self.fotos.len();
        if let Some(j) = i.checked_add_signed(pasos).filter(|&j| j < self.fotos.len()) {
            self.fotos.swap(i, j);
            self.momento = j;
        }
    }

    /// La saca del pase; el archivo no se toca. No se puede si no quedaría un pase: la última, o si solo queda un GIF.
    fn quitar_foto(&mut self) {
        let i = self.momento % self.fotos.len();
        let mut quedan = self.fotos.clone();
        quedan.remove(i);
        if fotos(&juntar(&quedan)).is_some() {
            self.fotos = quedan;
            self.momento = i % self.fotos.len();
            self.poner_foto();
        }
    }

    /// Qué foto es, para el título de la ventana.
    fn cual(&self) -> String {
        let nombre = self.actual().file_name().unwrap_or_default().to_string_lossy();
        let (n, total) = (self.momento % self.fotos.len() + 1, self.fotos.len());
        trf!("Pase de fotos: {n} de {total} ({nombre})", "Photo slideshow: {n} of {total} ({nombre})")
    }

    /// Si no se puede leer se queda la que había.
    fn poner_foto(&mut self) {
        if let Ok(f) = abrir_foto(self.actual(), self.foto.dimensions()) {
            self.foto = f.en(self.diseno.lado);
            self.suelta = Some(f);
        }
    }

    fn otro_momento(&mut self) {
        let Some(origen) = &self.origen else { return };
        self.momento += 1;
        // si ese no se puede leer se queda el que había
        if let Ok(f) = fotograma(origen, self.segundos * MOMENTOS[self.momento % MOMENTOS.len()], self.foto.dimensions())
            && f.dimensions() == self.foto.dimensions()
        {
            self.foto = f;
        }
    }
}

/// La foto como se verá, lo más grande que quepa.
fn en_grande(foto: &Path, diseno: &Diseno) -> io::Result<Foto> {
    let ((mw, mh), tumbada) = (hueco(), diseno.giro % 2 == 0);
    let mh = mh - TIRA as u32;
    let corto = if tumbada { (mw / 4).min(mh) } else { mw.min(mh / 4) };
    abrir_foto(foto, if tumbada { (corto * 4, corto) } else { (corto, corto * 4) })
}

/// Pasa a la foto que esté a esa distancia, y vuelve a contar el tiempo.
fn pasar(hwnd: HWND, cuantas: usize) {
    cambiar(hwnd, |v| {
        v.momento = (v.momento + cuantas) % v.fotos.len();
        v.poner_foto();
    });
    rotular(hwnd);
}

/// Hace en otro hilo las miniaturas que falten. Lo deja si se cierra la ventana.
fn llenar_tira(hwnd: HWND) {
    let Some((minis, fotos, tamano)) = con_vista(|v| (Arc::downgrade(&v.minis), v.fotos.clone(), (v.px(MINI.0) as u32, v.px(MINI.1) as u32))) else { return };
    let ventana = hwnd.0 as isize;
    std::thread::spawn(move || {
        for f in fotos {
            let Some(m) = minis.upgrade() else { return };
            let falta = !m.lock().unwrap().contains_key(&f);
            if falta && let Ok(i) = miniatura(&f, tamano) {
                m.lock().unwrap().insert(f, i);
            }
            let _ = unsafe { PostMessageW(Some(HWND(ventana as _)), OTRA_MINI, WPARAM(0), LPARAM(0)) };
        }
    });
}

/// Pone al día el título, la tira y el tiempo que falta para la siguiente.
fn rotular(hwnd: HWND) {
    let datos = con_vista(|v| {
        if !v.ordenando {
            v.a_la_vista(); // al pulsar no: la foto se iría de debajo del ratón
        }
        (v.cual(), v.diseno.segundos)
    });
    if let Some((titulo, segundos)) = datos {
        unsafe {
            let _ = SetWindowTextW(hwnd, &HSTRING::from(titulo));
            SetTimer(Some(hwnd), PASAR, segundos * 1000, None);
        }
    }
}

fn con_vista<T>(f: impl FnOnce(&mut Vista) -> T) -> Option<T> {
    VISTA.with_borrow_mut(|v| v.as_mut().map(f))
}

fn cambiar(hwnd: HWND, f: impl FnOnce(&mut Vista)) {
    con_vista(f);
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

/// Con el foco en la lista, la rueda y las flechas cambiarían la postura.
fn soltar_lista(hwnd: HWND) {
    let _ = unsafe { GetDlgItem(Some(hwnd), IDOK.0).and_then(|b| SetFocus(Some(b))) };
}

unsafe extern "system" fn mensajes(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // en píxeles de la foto
    let raton = |v: &Vista| ((lp.0 as i16 as f64 - v.x as f64) / v.escala, (lp.0 >> 16) as i16 as f64 / v.escala);
    let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    match msg {
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut p);
            con_vista(|v| v.dibujar(dc));
            let _ = EndPaint(hwnd, &p);
        },
        OTRA_MINI => cambiar(hwnd, |_| ()),
        WM_LBUTTONDOWN if con_vista(|v| v.es_tira(y)) == Some(true) => {
            soltar_lista(hwnd);
            if con_vista(|v| v.puesto(x) < v.fotos.len()) == Some(true) {
                cambiar(hwnd, |v| {
                    v.ordenando = true;
                    v.momento = v.puesto(x);
                    v.poner_foto();
                });
                rotular(hwnd);
                unsafe { SetCapture(hwnd) };
            }
        }
        WM_MOUSEMOVE if unsafe { GetCapture() } == hwnd && con_vista(|v| v.ordenando) == Some(true) => {
            if con_vista(|v| v.arrastrar(x)) == Some(true) {
                cambiar(hwnd, |_| ());
                rotular(hwnd);
            }
        }
        WM_LBUTTONDOWN => {
            soltar_lista(hwnd);
            cambiar(hwnd, |v| {
                v.raton = raton(v);
                v.agarre = v.que_hay(v.raton);
                v.elegida = match v.agarre {
                    Agarre::Franja => None,
                    Agarre::Mover(i) | Agarre::Estirar(i, ..) => Some(i),
                };
                v.inicio = Some((v.diseno.clone(), v.corte));
            });
            unsafe { SetCapture(hwnd) };
        }
        WM_MOUSEMOVE if unsafe { GetCapture() } == hwnd => cambiar(hwnd, |v| {
            // siempre desde el principio: así no se pierden los decimales ni se despega del ratón al topar
            if let Some((diseno, corte)) = v.inicio.clone() {
                (v.diseno, v.corte) = (diseno, corte);
                let r = raton(v);
                v.mover(v.agarre, r.0 - v.raton.0, r.1 - v.raton.1, wp.0 & MK_SHIFT == 0);
            }
        }),
        WM_SETCURSOR if wp.0 == hwnd.0 as usize && lp.0 as u16 as u32 == HTCLIENT => {
            let mut p = POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            let _ = unsafe { ScreenToClient(hwnd, &mut p) };
            let agarre = con_vista(|v| v.que_hay(((p.x - v.x) as f64 / v.escala, p.y as f64 / v.escala)));
            let cursor = match agarre {
                Some(Agarre::Estirar(_, _, 0)) => IDC_SIZEWE,
                Some(Agarre::Estirar(_, 0, _)) => IDC_SIZENS,
                Some(Agarre::Estirar(_, h, v)) => if h == v { IDC_SIZENWSE } else { IDC_SIZENESW },
                _ => IDC_SIZEALL,
            };
            let _ = unsafe { LoadCursorW(None, cursor).map(|c| SetCursor(Some(c))) };
            return LRESULT(1);
        }
        // no mientras se arrastra un recuadro
        WM_TIMER if wp.0 == ANIMAR => {
            con_vista(|v| if v.cajas().contains(&diseno::TIEMPO) {
                unsafe {
                    let dc = GetDC(Some(hwnd));
                    v.animar(dc);
                    ReleaseDC(Some(hwnd), dc);
                }
            });
        }
        WM_TIMER if unsafe { GetCapture() } != hwnd => pasar(hwnd, 1),
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            if con_vista(|v| std::mem::take(&mut v.ordenando)) == Some(true) {
                cambiar(hwnd, Vista::a_la_vista);
            }
        }
        WM_MOUSEWHEEL => {
            let pasos = (wp.0 >> 16) as i16 as f64 / 120.0;
            cambiar(hwnd, |v| v.ajustar(0.0, -10.0 * pasos, 0.05 * pasos));
        }
        WM_COMMAND => match (wp.0 & 0xffff) as i32 {
            ANTERIOR => pasar(hwnd, con_vista(|v| v.fotos.len() - 1).unwrap_or(0)),
            ANADIR => {
                let nuevas = crate::icono::escoger_fotos(hwnd);
                if !nuevas.is_empty() {
                    cambiar(hwnd, |v| {
                        v.momento = v.fotos.len(); // la primera de las nuevas
                        v.fotos.extend(nuevas);
                        v.poner_foto();
                    });
                    rotular(hwnd);
                    llenar_tira(hwnd);
                }
            }
            id @ (ANTES | DESPUES | QUITAR) => {
                cambiar(hwnd, |v| match id {
                    ANTES => v.mover_foto(-1),
                    DESPUES => v.mover_foto(1),
                    _ => v.quitar_foto(),
                });
                rotular(hwnd);
            }
            OTRO_MOMENTO if con_vista(|v| !v.fotos.is_empty()) == Some(true) => pasar(hwnd, 1),
            OTRO_MOMENTO => cambiar(hwnd, Vista::otro_momento),
            POSTURA if (wp.0 >> 16) as u32 == CBN_SELCHANGE => {
                let giro = unsafe { SendMessageW(HWND(lp.0 as _), CB_GETCURSEL, None, None) }.0 as u8;
                cambiar(hwnd, |v| {
                    let otra_forma = v.diseno.giro % 2 != giro % 2;
                    v.diseno = v.diseno.clone().con_giro(giro);
                    if otra_forma {
                        v.corte = 0.5;
                        v.otra_forma = !v.fotos.is_empty();
                    }
                    v.elegida = None;
                });
                if con_vista(|v| v.otra_forma) == Some(true) {
                    let _ = unsafe { DestroyWindow(hwnd) };
                }
            }
            DURACION if (wp.0 >> 16) as u32 == CBN_SELCHANGE => {
                let i = unsafe { SendMessageW(HWND(lp.0 as _), CB_GETCURSEL, None, None) }.0;
                con_vista(|v| v.diseno.segundos = DURACIONES[i as usize % DURACIONES.len()]);
                rotular(hwnd);
            }
            POSTURA | DURACION if (wp.0 >> 16) as u32 == CBN_CLOSEUP => soltar_lista(hwnd),
            id if (VER..VER + 4).contains(&id) => cambiar(hwnd, |v| {
                let i = (id - VER) as usize;
                let mut visibles = v.diseno.visibles;
                visibles[i] = !visibles[i]; // la casilla se marca sola
                v.diseno = v.diseno.clone().con_visibles(visibles);
                v.elegida = None;
            }),
            RESTABLECER => cambiar(hwnd, |v| (v.diseno.cajas, v.elegida) = (v.diseno.de_serie(), None)),
            id if id == IDOK.0 || id == IDCANCEL.0 => {
                con_vista(|v| v.aceptado = id == IDOK.0);
                let _ = unsafe { DestroyWindow(hwnd) };
            }
            _ => {}
        },
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

/// Flechas y + o -; false si la tecla es otra.
fn tecla(hwnd: HWND, k: VIRTUAL_KEY) -> bool {
    let (dx, dy, tamano) = match k {
        VK_UP => (0.0, -4.0, 0.0),
        VK_DOWN => (0.0, 4.0, 0.0),
        VK_LEFT => (-4.0, 0.0, 0.0),
        VK_RIGHT => (4.0, 0.0, 0.0),
        VK_ADD | VK_OEM_PLUS => (0.0, 0.0, 0.05),
        VK_SUBTRACT | VK_OEM_MINUS => (0.0, 0.0, -0.05),
        _ => return false,
    };
    cambiar(hwnd, |v| v.ajustar(dx, dy, tamano));
    true
}

pub fn escala_windows() -> f64 {
    unsafe { GetDpiForSystem() as f64 / 96.0 }
}

/// Dibuja en x, y, ancho y alto una imagen de cuatro bytes por punto: azul, verde, rojo y nada.
pub fn volcar(dc: HDC, bits: &[u8], (w, h): (i32, i32), (x, y, dw, dh): (i32, i32, i32, i32)) {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        SetStretchBltMode(dc, HALFTONE);
        StretchDIBits(dc, x, y, dw, dh, 0, 0, w, h, Some(bits.as_ptr().cast()), &info, DIB_RGB_COLORS, SRCCOPY);
    }
}

/// Un control dentro de una ventana.
#[allow(clippy::too_many_arguments)]
pub fn hijo(padre: HWND, letra: HFONT, tipo: PCWSTR, texto: &HSTRING, extra: u32, id: i32, (x, y, w, h): (i32, i32, i32, i32)) -> windows::core::Result<HWND> {
    unsafe {
        let c = CreateWindowExW(Default::default(), tipo, texto, WS_CHILD | WS_VISIBLE | WINDOW_STYLE(extra), x, y, w, h, Some(padre), Some(HMENU(id as _)), None, None)?;
        SendMessageW(c, WM_SETFONT, Some(WPARAM(letra.0 as usize)), Some(LPARAM(1)));
        Ok(c)
    }
}

/// Lo más grande que puede ser la foto para que la ventana quepa en el monitor.
fn hueco() -> (u32, u32) {
    let mut r = RECT { right: 1280, bottom: 720, ..Default::default() };
    let _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&raw mut r).cast()), Default::default()) };
    let e = escala_windows();
    let cabe = |v: i32, resto: f64, maximo: f64| ((v as f64 / e - resto).min(maximo)).max(200.0) as u32;
    (cabe(r.right - r.left, 40.0, 1200.0), cabe(r.bottom - r.top, 66.0 + PIE, 700.0))
}

/// Abre la ventana y espera a que se cierre. None si se cancela.
fn abrir(titulo: &str, mut vista: Vista) -> io::Result<Option<Vista>> {
    let escala = vista.escala;
    let px = |v: f64| (v * escala) as i32;
    let (w, h) = (px(vista.foto.width() as f64), px(vista.foto.height() as f64));
    let ancho = w.max(px(if vista.fotos.is_empty() { 690.0 } else { 930.0 }));
    vista.x = (ancho - w) / 2;
    vista.ancho = ancho;
    let base = if vista.fotos.is_empty() { h } else { h + px(TIRA) };
    let (segundos, editando) = (vista.diseno.segundos, vista.editando);
    let (son_fotos, recorta, giro, con_datos, visibles) = (!vista.fotos.is_empty(), vista.origen.is_some(), vista.diseno.giro, vista.con_datos, vista.diseno.visibles);
    VISTA.set(Some(vista));
    unsafe {
        let programa = GetModuleHandleW(None)?.into();
        let clase = w!("PanelTurzxRecorte");
        // la segunda vez ya existe y falla sin más
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(mensajes),
            hInstance: programa,
            lpszClassName: clase,
            hCursor: LoadCursorW(None, IDC_SIZEALL)?,
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            ..Default::default()
        });
        let estilo = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut r = RECT { left: 0, top: 0, right: ancho, bottom: base + px(PIE) };
        AdjustWindowRect(&mut r, estilo, false)?;
        let (vw, vh) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - vw) / 2, (GetSystemMetrics(SM_CYSCREEN) - vh) / 2);
        let hwnd = CreateWindowExW(WS_EX_TOPMOST, clase, &HSTRING::from(titulo), estilo, x, (y - px(20.0)).max(0), vw, vh, None, None, Some(programa), None)?;
        let letra = CreateFontW(-px(14.0), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let hijo = |tipo, texto: &HSTRING, extra, id, x, y, w, h| hijo(hwnd, letra, tipo, texto, extra, id, (x, y, w, h));
        let (m, alto, abajo) = (px(12.0), px(30.0), base + px(PIE - 42.0));
        let ayuda = if son_fotos {
            tr("Arrastra las miniaturas para ordenarlas, la foto grande para apoyar todas en un lado, y los recuadros para colocarlos.", "Drag the thumbnails to reorder them, the large photo to rest them all on one side, and the boxes to place them.")
        } else if recorta {
            tr("Arrastra la franja y los recuadros; estira sus bordes. Se alinean solos (Mayús: libre). Rueda: agrandar.", "Drag the strip and the boxes; stretch their edges. They snap into line (Shift: free). Wheel: resize.")
        } else {
            tr("Arrastra los recuadros y estira sus bordes. Se alinean solos (Mayús: libre). Rueda: agrandar.", "Drag the boxes and stretch their edges. They snap into line (Shift: free). Wheel: resize.")
        };
        hijo(w!("STATIC"), &ayuda.into(), 0, -1, m, base + px(12.0), ancho - 2 * m, px(22.0))?;
        if con_datos {
            hijo(w!("STATIC"), &tr("Mostrar:", "Show:").into(), 0, -1, m, base + px(43.0), px(58.0), px(22.0))?;
            for (i, nombre) in diseno::nombres().into_iter().enumerate() {
                let x = m + px(60.0) + i as i32 * px(76.0);
                let c = hijo(w!("BUTTON"), &nombre.into(), WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32, VER + i as i32, x, base + px(42.0), px(74.0), px(22.0))?;
                SendMessageW(c, BM_SETCHECK, Some(WPARAM(visibles[i] as usize)), None);
            }
        }
        if con_datos {
            let (x, y) = if son_fotos { (m + px(546.0), abajo) } else { (ancho - px(192.0), base + px(38.0)) };
            hijo(w!("BUTTON"), &tr("Restablecer recuadros", "Reset boxes").into(), WS_TABSTOP.0, RESTABLECER, x, y, px(if son_fotos { 146.0 } else { 180.0 }), if son_fotos { alto } else { px(28.0) })?;
        }
        if son_fotos {
            hijo(w!("STATIC"), &tr("Cada foto:", "Each photo:").into(), 0, -1, m + px(368.0), base + px(43.0), px(74.0), px(22.0))?;
            // el alto incluye la lista desplegada
            let lista = hijo(w!("COMBOBOX"), &HSTRING::new(), WS_TABSTOP.0 | CBS_DROPDOWNLIST as u32, DURACION, m + px(444.0), base + px(40.0), px(116.0), px(220.0))?;
            for s in DURACIONES {
                SendMessageW(lista, CB_ADDSTRING, None, Some(LPARAM(HSTRING::from(trf!("{s} segundos", "{s} seconds")).as_ptr() as isize)));
            }
            let cual = DURACIONES.iter().position(|&s| s >= segundos).unwrap_or(DURACIONES.len() - 1);
            SendMessageW(lista, CB_SETCURSEL, Some(WPARAM(cual)), None);
            let acciones = [(ANTES, 568.0, 110.0, tr("◀ Poner antes", "◀ Move earlier")), (DESPUES, 684.0, 124.0, tr("Poner después ▶", "Move later ▶")), (QUITAR, 814.0, 90.0, tr("Quitar", "Remove"))];
            for (id, x, w, texto) in acciones {
                hijo(w!("BUTTON"), &texto.into(), WS_TABSTOP.0, id, m + px(x), base + px(39.0), px(w), px(28.0))?;
            }
        }
        let (boton, principal) = (WS_TABSTOP.0, WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32);
        if recorta {
            if son_fotos {
                hijo(w!("BUTTON"), &"◀".into(), boton, ANTERIOR, m, abajo, px(66.0), alto)?;
                hijo(w!("BUTTON"), &"▶".into(), boton, OTRO_MOMENTO, m + px(74.0), abajo, px(66.0), alto)?;
                hijo(w!("BUTTON"), &tr("Añadir fotos…", "Add photos…").into(), boton, ANADIR, m + px(418.0), abajo, px(120.0), alto)?;
                rotular(hwnd);
                llenar_tira(hwnd);
            } else {
                hijo(w!("BUTTON"), &tr("Ver otro momento", "Another frame").into(), boton, OTRO_MOMENTO, m, abajo, px(140.0), alto)?;
            }
        }
        if recorta && !editando {
            hijo(w!("STATIC"), &tr("Postura:", "Orientation:").into(), 0, -1, m + px(156.0), abajo + px(5.0), px(74.0), px(22.0))?;
            // el alto incluye la lista desplegada
            let lista = hijo(w!("COMBOBOX"), &HSTRING::new(), boton | CBS_DROPDOWNLIST as u32, POSTURA, m + px(232.0), abajo + px(2.0), px(170.0), px(200.0))?;
            for nombre in diseno::giros() {
                SendMessageW(lista, CB_ADDSTRING, None, Some(LPARAM(HSTRING::from(nombre).as_ptr() as isize)));
            }
            SendMessageW(lista, CB_SETCURSEL, Some(WPARAM(giro as usize)), None);
        }
        let aceptar = if son_fotos && !editando { tr("Crear pase", "Create") } else if recorta && !editando { tr("Convertir", "Convert") } else { tr("Guardar", "Save") };
        let aceptar = hijo(w!("BUTTON"), &aceptar.into(), principal, IDOK.0, ancho - px(232.0), abajo, px(110.0), alto)?;
        hijo(w!("BUTTON"), &tr("Cancelar", "Cancel").into(), boton, IDCANCEL.0, ancho - px(112.0), abajo, px(100.0), alto)?;
        SetTimer(Some(hwnd), ANIMAR, 100, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(aceptar));
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            // antes que IsDialogMessage, que usaría las flechas para cambiar de botón
            if m.message == WM_KEYDOWN && ![POSTURA, DURACION].iter().any(|&l| GetDlgItem(Some(hwnd), l).ok() == Some(m.hwnd)) && tecla(hwnd, VIRTUAL_KEY(m.wParam.0 as u16)) {
                continue;
            }
            if !IsDialogMessageW(hwnd, &m).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        let _ = DeleteObject(letra.into());
    }
    Ok(VISTA.take().filter(|v| v.aceptado || v.otra_forma))
}

fn nueva(foto: RgbImage, diseno: Diseno, con_datos: bool) -> Vista {
    Vista {
        origen: None, fotos: Vec::new(), minis: Default::default(), desliz: 0, ordenando: false, ancho: 0, suelta: None, editando: false, segundos: 0.0, momento: 0, foto, x: 0, escala: escala_windows(), con_datos, corte: 0.5, diseno,
        dibujos: [None, None, None, None], agarre: Agarre::Franja, elegida: None, raton: (0.0, 0.0), inicio: None, aceptado: false, otra_forma: false,
    }
}

/// Lo que se eligió para un vídeo nuevo.
pub struct Eleccion {
    pub corte: f64,
    pub diseno: Diseno,
    /// El fotograma ya recortado.
    pub vista: RgbImage,
    /// Ruta en la pantalla del pase al que sustituye.
    pub viejo: Option<String>,
}

/// Enseña un vídeo o unas fotos del PC y espera a que se elija qué se ve. None si se cancela.
/// `viejo` es el pase ya guardado que se edita.
pub fn elegir(con_datos: bool, diseno: Diseno, viejo: Option<String>) -> io::Result<Option<Eleccion>> {
    let origen = PathBuf::from(&diseno.origen);
    let (titulo, vista) = if let Some(fotos) = fotos(&diseno.origen) {
        let suelta = en_grande(&fotos[0], &diseno)?;
        let (foto, editando) = (suelta.en(diseno.lado), viejo.is_some());
        (tr("Pase de fotos", "Photo slideshow"), Vista { origen: Some(origen), fotos, suelta: Some(suelta), editando, ..nueva(foto, diseno, con_datos) })
    } else {
        let segundos = duracion(&origen).unwrap_or(0.0);
        let foto = fotograma(&origen, segundos * MOMENTOS[0], hueco())?;
        (tr("Elige qué parte se ve en la pantalla", "Choose what is shown on the screen"), Vista { origen: Some(origen), segundos, ..nueva(foto, diseno, con_datos) })
    };
    let mut elegida = abrir(titulo, vista)?;
    while let Some(v) = elegida.take_if(|v| v.otra_forma) {
        let suelta = en_grande(v.actual(), &v.diseno)?;
        elegida = abrir(titulo, Vista { foto: suelta.en(v.diseno.lado), suelta: Some(suelta), otra_forma: false, ..v })?;
    }
    Ok(elegida.map(|mut v| {
        if !v.fotos.is_empty() {
            v.diseno.origen = juntar(&v.fotos); // puede faltar alguna, o ir en otro orden
        }
        let (x, y, w, h) = v.franja();
        Eleccion { corte: v.corte, vista: imageops::crop_imm(&v.foto, x, y, w, h).to_image(), diseno: v.diseno, viejo }
    }))
}

/// Coloca los recuadros del panel o de un vídeo ya guardado. `vista` es su imagen, si se tiene.
pub fn colocar(nombre: &str, vista: Option<RgbImage>, diseno: Diseno) -> io::Result<Option<Diseno>> {
    let ((pw, ph), (mw, mh)) = (diseno.lienzo(), hueco());
    let k = (mw as f64 / pw as f64).min(mh as f64 / ph as f64);
    let (w, h) = ((pw as f64 * k) as u32, (ph as f64 * k) as u32);
    let foto = match vista {
        Some(v) => imageops::resize(&v, w, h, imageops::FilterType::Triangle),
        None if diseno.panel.is_some() => RgbImage::from_pixel(w, h, panel_turzx::pantalla::FONDO),
        None => RgbImage::from_pixel(w, h, Rgb([90, 100, 120])),
    };
    Ok(abrir(&trf!("Recuadros de «{nombre}»", "Boxes of “{nombre}”"), nueva(foto, diseno, true))?.map(|v| v.diseno))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn franjas() {
        let (tumbada, de_pie) = ((1920, 480), (480, 1920));
        assert_eq!(franja((960, 540), tumbada, 0.0), (0, 0, 960, 240));
        assert_eq!(franja((960, 540), tumbada, 1.0), (0, 300, 960, 240));
        assert_eq!(franja((304, 540), tumbada, 0.5), (0, 232, 304, 76)); // vídeo vertical
        assert_eq!(franja((960, 120), tumbada, 0.5), (240, 0, 480, 120)); // más ancho que la pantalla
        assert_eq!(franja((960, 540), de_pie, 1.0), (825, 0, 135, 540));
    }

    #[test]
    fn ordenar_y_quitar() {
        let mut v = Vista { fotos: ["a.jpg", "b.jpg", "c.jpg"].map(PathBuf::from).to_vec(), momento: 4, ..nueva(RgbImage::new(4, 1), Diseno::nuevo(0), true) };
        v.mover_foto(-1);
        assert_eq!((juntar(&v.fotos), v.actual()), ("b.jpg|a.jpg|c.jpg".into(), Path::new("b.jpg")));
        v.mover_foto(-1); // ya es la primera
        v.quitar_foto();
        assert_eq!((juntar(&v.fotos), v.actual()), ("a.jpg|c.jpg".into(), Path::new("a.jpg")));
        v.mover_foto(1);
        v.quitar_foto(); // la última: se ve la primera
        assert_eq!((juntar(&v.fotos), v.actual()), ("c.jpg".into(), Path::new("c.jpg")));
        v.quitar_foto();
        assert_eq!(v.fotos.len(), 1);
        v.fotos.push("d.gif".into());
        v.quitar_foto(); // un GIF solo sería un vídeo
        assert_eq!(v.fotos.len(), 2);
    }

    #[test]
    fn arrastrar_en_la_tira() {
        let fotos = (0..20).map(|n| PathBuf::from(format!("{n}.jpg"))).collect();
        let mut v = Vista { fotos, escala: 1.0, ancho: 440, ..nueva(RgbImage::new(400, 100), Diseno::nuevo(0), true) }; // caben cuatro
        assert!(v.es_tira(100) && v.es_tira(183) && !v.es_tira(99) && !v.es_tira(184));
        assert!(!v.arrastrar(20) && v.arrastrar(230)); // la primera, al tercer puesto
        assert_eq!((juntar(&v.fotos[..4]), v.momento, v.desliz), ("1.jpg|2.jpg|0.jpg|3.jpg".into(), 2, 0));
        (0..50).for_each(|_| _ = v.arrastrar(439)); // en el borde va corriendo hasta el final
        assert_eq!((v.fotos.last(), v.momento), (Some(&PathBuf::from("0.jpg")), 19));
        assert_eq!(v.desliz, 20 * 104 - 416);
        v.momento = 0;
        v.a_la_vista();
        assert_eq!((v.desliz, v.fotos.len()), (0, 20));
    }

    #[test]
    fn apoyar_la_foto() {
        let archivo = std::env::temp_dir().join(format!("turzx-apoyar-{}.png", std::process::id()));
        RgbImage::new(100, 100).save(&archivo).unwrap();
        let suelta = abrir_foto(&archivo, (960, 240)).unwrap(); // sobran 720, a mitad de tamaño
        let mut v = Vista { suelta: Some(suelta), ..nueva(RgbImage::new(960, 240), Diseno::nuevo(0), true) };
        let mut mover = |dx, iman| {
            v.mover(Agarre::Franja, dx, 0.0, iman);
            v.diseno.lado
        };
        assert_eq!((mover(-180.0, true), mover(177.0, true)), (0.25, 0.5)); // cerca del centro se pega
        assert_eq!((mover(357.0, true), mover(-3.6, false), mover(-9999.0, false)), (1.0, 0.995, 0.0));
        std::fs::remove_file(archivo).unwrap();
    }

    #[test]
    fn mover_y_estirar() {
        let mut v = nueva(RgbImage::new(960, 540), Diseno::nuevo(0), true);
        // la hora ocupa desde (2.5, 185) hasta (267.5, 355)
        assert!(matches!(v.que_hay((100.0, 200.0)), Agarre::Mover(0)));
        assert!(matches!(v.que_hay((267.0, 354.0)), Agarre::Estirar(0, 1, 1)));
        assert!(matches!(v.que_hay((3.0, 270.0)), Agarre::Estirar(0, -1, 0)));
        assert!(matches!(v.que_hay((450.0, 200.0)), Agarre::Franja));
        v.mover(Agarre::Mover(0), 100.0, 10.0, false); // la foto está a mitad de tamaño
        assert_eq!(v.diseno.cajas[0], Caja { x: 205.0, y: 90.0, w: 530.0, h: 340.0 });
        v.mover(Agarre::Estirar(0, 1, 0), -50.0, -99.0, false); // solo a lo ancho
        assert_eq!(v.diseno.cajas[0], Caja { x: 205.0, y: 90.0, w: 430.0, h: 340.0 });
        v.mover(Agarre::Estirar(0, -1, -1), 20.0, -10.0, false); // la esquina de abajo a la derecha no se mueve
        assert_eq!(v.diseno.cajas[0], Caja { x: 245.0, y: 70.0, w: 390.0, h: 360.0 });
        v.mover(Agarre::Estirar(0, -1, 0), 9999.0, 0.0, false);
        assert_eq!(v.diseno.cajas[0], Caja { x: 475.0, y: 70.0, w: 160.0, h: 360.0 });
        v.pintar(); // que no se salga de la imagen
        // con imán: los datos están en x 1430..1890, y 20..440; la música en x 711..1209, y 245..473
        v.diseno = Diseno::nuevo(0);
        v.mover(Agarre::Estirar(0, 1, 1), 85.0, 12.0, true); // 705 y 434: a los bordes de la música y de los datos
        assert_eq!(v.diseno.cajas[0], Caja { x: 5.0, y: 70.0, w: 706.0, h: 370.0 });
        v.mover(Agarre::Estirar(0, 1, 0), -100.0, 0.0, true); // 511: sin nada cerca, a la cuadrícula
        assert_eq!(v.diseno.cajas[0].x + v.diseno.cajas[0].w, 520.0);
        v.mover(Agarre::Mover(MUSICA), 108.0, -110.0, true); // el lado derecho a 1425, pegado a los datos; arriba, a 20
        assert_eq!((v.diseno.cajas[2].x + v.diseno.cajas[2].w, v.diseno.cajas[2].y), (1430.0, 20.0));
        v.diseno = Diseno::nuevo(0);
        let en_la_musica = (450.0, 300.0);
        assert!(matches!(v.que_hay(en_la_musica), Agarre::Mover(MUSICA)));
        (v.diseno.cajas[0].x, v.diseno.cajas[3].y) = (300.0, 0.0);
        v.diseno.cajas = v.diseno.de_serie();
        assert_eq!(v.diseno, Diseno::nuevo(0));
        v.diseno.visibles[MUSICA] = false; // una caja quitada no se puede agarrar
        assert!(matches!(v.que_hay(en_la_musica), Agarre::Franja));
        v.diseno = Diseno::nuevo(1);
        v.pintar();
    }
}
