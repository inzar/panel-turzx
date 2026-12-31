// SPDX-License-Identifier: GPL-3.0-or-later
//! Ventana para elegir qué parte del vídeo se ve y dónde van la hora, los datos y la música.
use crate::diseno::{self, Caja, Diseno, MINIMO, MUSICA};
use crate::{Letras, bloque, medidas};
use image::{Rgb, RgbImage, imageops};
use panel_turzx::idioma::tr;
use panel_turzx::pantalla::opacidad;
use panel_turzx::trf;
use panel_turzx::video::{Foto, abrir_foto, duracion, fotograma, fotos};
use std::cell::RefCell;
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
/// Temporizador que pasa las fotos.
const PASAR: usize = 1;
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
    dibujos: [Option<RgbImage>; 3],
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
        if self.con_datos { self.diseno.puestas(true).collect() } else { Vec::new() }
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
                let dibujo = letras.map(|l| bloque(i, (cw, ch), &unsafe { GetLocalTime() }, &medidas::ejemplo(vistos), vistos, Some(&crate::cancion()), &l));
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
    }

    /// La foto del pase que se ve.
    fn actual(&self) -> &Path {
        &self.fotos[self.momento % self.fotos.len()]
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

fn rotular(hwnd: HWND) {
    if let Some((titulo, segundos)) = con_vista(|v| (v.cual(), v.diseno.segundos)) {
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
    match msg {
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut p);
            con_vista(|v| v.dibujar(dc));
            let _ = EndPaint(hwnd, &p);
        },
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
        WM_TIMER if unsafe { GetCapture() } != hwnd => pasar(hwnd, 1),
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
        }
        WM_MOUSEWHEEL => {
            let pasos = (wp.0 >> 16) as i16 as f64 / 120.0;
            cambiar(hwnd, |v| v.ajustar(0.0, -10.0 * pasos, 0.05 * pasos));
        }
        WM_COMMAND => match (wp.0 & 0xffff) as i32 {
            ANTERIOR => pasar(hwnd, con_vista(|v| v.fotos.len() - 1).unwrap_or(0)),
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
            id if (VER..VER + 3).contains(&id) => cambiar(hwnd, |v| {
                let i = (id - VER) as usize;
                v.diseno.visibles[i] = !v.diseno.visibles[i]; // la casilla se marca sola
                v.elegida = None;
            }),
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
    let ancho = w.max(px(690.0));
    vista.x = (ancho - w) / 2;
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
        let mut r = RECT { left: 0, top: 0, right: ancho, bottom: h + px(PIE) };
        AdjustWindowRect(&mut r, estilo, false)?;
        let (vw, vh) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - vw) / 2, (GetSystemMetrics(SM_CYSCREEN) - vh) / 2);
        let hwnd = CreateWindowExW(WS_EX_TOPMOST, clase, &HSTRING::from(titulo), estilo, x, (y - px(20.0)).max(0), vw, vh, None, None, Some(programa), None)?;
        let letra = CreateFontW(-px(14.0), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let hijo = |tipo, texto: &HSTRING, extra, id, x, y, w, h| hijo(hwnd, letra, tipo, texto, extra, id, (x, y, w, h));
        let (m, alto, abajo) = (px(12.0), px(30.0), h + px(PIE - 42.0));
        let ayuda = if son_fotos {
            tr("Arrastra la foto para apoyarla en un lado; vale para todas. Arrastra los recuadros y estira sus bordes.", "Drag the photo to rest it on one side; it applies to all. Drag the boxes and stretch their edges.")
        } else if recorta {
            tr("Arrastra la franja y los recuadros; estira sus bordes. Se alinean solos (Mayús: libre). Rueda: agrandar.", "Drag the strip and the boxes; stretch their edges. They snap into line (Shift: free). Wheel: resize.")
        } else {
            tr("Arrastra los recuadros y estira sus bordes. Se alinean solos (Mayús: libre). Rueda: agrandar.", "Drag the boxes and stretch their edges. They snap into line (Shift: free). Wheel: resize.")
        };
        hijo(w!("STATIC"), &ayuda.into(), 0, -1, m, h + px(12.0), ancho - 2 * m, px(22.0))?;
        if con_datos {
            hijo(w!("STATIC"), &tr("Mostrar:", "Show:").into(), 0, -1, m, h + px(43.0), px(60.0), px(22.0))?;
            for (i, nombre) in diseno::nombres().into_iter().enumerate() {
                let x = m + px(66.0) + i as i32 * px(90.0);
                let c = hijo(w!("BUTTON"), &nombre.into(), WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32, VER + i as i32, x, h + px(42.0), px(84.0), px(22.0))?;
                SendMessageW(c, BM_SETCHECK, Some(WPARAM(visibles[i] as usize)), None);
            }
        }
        if son_fotos {
            hijo(w!("STATIC"), &tr("Cada foto:", "Each photo:").into(), 0, -1, m + px(352.0), h + px(43.0), px(76.0), px(22.0))?;
            // el alto incluye la lista desplegada
            let lista = hijo(w!("COMBOBOX"), &HSTRING::new(), WS_TABSTOP.0 | CBS_DROPDOWNLIST as u32, DURACION, m + px(430.0), h + px(40.0), px(120.0), px(220.0))?;
            for s in DURACIONES {
                SendMessageW(lista, CB_ADDSTRING, None, Some(LPARAM(HSTRING::from(trf!("{s} segundos", "{s} seconds")).as_ptr() as isize)));
            }
            let cual = DURACIONES.iter().position(|&s| s >= segundos).unwrap_or(DURACIONES.len() - 1);
            SendMessageW(lista, CB_SETCURSEL, Some(WPARAM(cual)), None);
        }
        let (boton, principal) = (WS_TABSTOP.0, WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32);
        if recorta {
            if son_fotos {
                hijo(w!("BUTTON"), &"◀".into(), boton, ANTERIOR, m, abajo, px(66.0), alto)?;
                hijo(w!("BUTTON"), &"▶".into(), boton, OTRO_MOMENTO, m + px(74.0), abajo, px(66.0), alto)?;
                rotular(hwnd);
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
        origen: None, fotos: Vec::new(), suelta: None, editando: false, segundos: 0.0, momento: 0, foto, x: 0, escala: escala_windows(), con_datos, corte: 0.5, diseno,
        dibujos: [None, None, None], agarre: Agarre::Franja, elegida: None, raton: (0.0, 0.0), inicio: None, aceptado: false, otra_forma: false,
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
    Ok(elegida.map(|v| {
        let (x, y, w, h) = v.franja();
        Eleccion { corte: v.corte, vista: imageops::crop_imm(&v.foto, x, y, w, h).to_image(), diseno: v.diseno, viejo }
    }))
}

/// Coloca los recuadros sobre un vídeo ya guardado. `vista` es su imagen, si se tiene.
pub fn colocar(nombre: &str, vista: Option<RgbImage>, diseno: Diseno) -> io::Result<Option<Diseno>> {
    let ((pw, ph), (mw, mh)) = (diseno.lienzo(), hueco());
    let k = (mw as f64 / pw as f64).min(mh as f64 / ph as f64);
    let (w, h) = ((pw as f64 * k) as u32, (ph as f64 * k) as u32);
    let foto = match vista {
        Some(v) => imageops::resize(&v, w, h, imageops::FilterType::Triangle),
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
    fn apoyar_la_foto() {
        let archivo = std::env::temp_dir().join("turzx-apoyar.png");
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
        v.diseno.visibles[MUSICA] = false; // una caja quitada no se puede agarrar
        assert!(matches!(v.que_hay(en_la_musica), Agarre::Franja));
        v.diseno = Diseno::nuevo(1);
        v.pintar();
    }
}
