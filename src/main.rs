// SPDX-License-Identifier: GPL-3.0-or-later
//! Panel para la TURZX de 8,8": hora, lo que suena y estado del PC.
//!
//!   panel-turzx                     muestra el panel, y un icono junto al reloj para elegir un vídeo
//!   panel-turzx --segundos 20       lo muestra 20 s
//!   panel-turzx --imagen foto.png   lo guarda como imagen, sin usar la pantalla
//!
//! La temperatura de la CPU sale de LibreHardwareMonitor, abierto como administrador y con su
//! servidor web en 127.0.0.1:8085; si no está abierto, ese dato aparece como "—".
// Sin consola: no se ve ventana, y un Ctrl+C no corta un envío a medias (atasca la pantalla)
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod ajustes;
mod brillo;
mod cielo;
mod cuadros;
mod datos;
mod diseno;
mod icono;
mod medidas;
mod nrbf;
mod recorte;
mod tema;
mod tiempo;
mod web;

use ab_glyph::{Font, FontVec, Glyph, PxScale, PxScaleFont, ScaleFont, point};
use datos::{Musica, que_suena};
use diseno::{Diseno, MUSICA, Reparto, Reproductor};
use icono::Pedido;
use medidas::{Dato, Lector};
use image::{Pixel, Rgb, RgbImage, RgbaImage, imageops};
use panel_turzx::idioma::tr;
use panel_turzx::pantalla::{ALTO, ANCHO, FONDO, Imagen, MAX_PARCIAL, Pantalla, cambios, opacidad};
use panel_turzx::trf;
use panel_turzx::ventana::Captura;
use tema::Tema;
use tiempo::Tiempo;
use std::io::ErrorKind;
use std::sync::OnceLock;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, channel};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Sesiones;
use windows::Win32::Foundation::{HWND, SYSTEMTIME};
use windows::Win32::UI::WindowsAndMessaging::IsWindow;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

type Color = Rgb<u8>;
type Res<T> = Result<T, Box<dyn std::error::Error>>;
type Letra = PxScaleFont<FontVec>;

const CARRIL: Color = Rgb([38, 43, 54]);
const TEXTO: Color = Rgb([240, 242, 246]);
const SUAVE: Color = Rgb([146, 154, 170]);
const ACENTO: Color = Rgb([64, 196, 170]);
const ALERTA: Color = Rgb([240, 96, 72]);
const ZONAS: [(u32, u32); 3] = [(0, 540), (540, 1400), (1400, ANCHO)]; // se comparan y envían por separado
const _: () = assert!((1400 - 540) * (ALTO * 4 + 5) <= MAX_PARCIAL);

/// Punto del texto que cae en la coordenada y.
enum Y {
    Arriba,
    Medio,
    Base,
}

struct Letras {
    hora: Letra,
    num: Letra,
    fecha: Letra,
    titulo: Letra,
    artista: Letra,
    peq: Letra,
    grados: Letra,
}

fn fuente(nombre: &str, tam: f32) -> Res<Letra> {
    letra(std::fs::read(format!("C:/Windows/Fonts/{nombre}.ttf"))?, tam)
}

fn letra(archivo: Vec<u8>, tam: f32) -> Res<Letra> {
    let f = FontVec::try_from_vec_and_index(archivo, 0)?;
    // ab_glyph mide de ascendente a descendente; el tamaño de letra habitual es el del cuadratín
    let escala = tam * f.height_unscaled() / f.units_per_em().ok_or("fuente sin tamaño")?;
    Ok(f.into_scaled(PxScale::from(escala)))
}

impl Letras {
    fn new(escala: f32) -> Res<Self> {
        let fuente = |nombre: &str, tam: f32| fuente(nombre, tam * escala);
        Ok(Letras {
            hora: fuente("bahnschrift", 200.0)?,
            num: fuente("bahnschrift", 46.0)?,
            fecha: fuente("segoeui", 40.0)?,
            titulo: fuente("seguisb", 44.0)?,
            artista: fuente("segoeui", 34.0)?,
            peq: fuente("bahnschrift", 30.0)?,
            grados: fuente("bahnschrift", 100.0)?,
        })
    }
}

/// Japonés, coreano y chino, por orden de preferencia. Vienen con Windows; se leen la primera vez que hacen falta.
static OTRAS: [(&str, OnceLock<Option<FontVec>>); 3] =
    [("YuGothM.ttc", OnceLock::new()), ("malgun.ttf", OnceLock::new()), ("msyh.ttc", OnceLock::new())];

/// La fuente que tiene esa letra: la pedida o una de las OTRAS.
fn fuente_de(c: char, f: &Letra) -> Option<&FontVec> {
    let tiene = |v: &&FontVec| v.glyph_id(c).0 != 0;
    let leer = |nombre: &str| FontVec::try_from_vec_and_index(std::fs::read(format!("C:/Windows/Fonts/{nombre}")).ok()?, 0).ok();
    let otras = OTRAS.iter().filter_map(|(nombre, v)| v.get_or_init(|| leer(nombre)).as_ref());
    Some(&f.font).filter(tiene).or_else(|| otras.into_iter().find(tiene))
}

/// Tamaño del cuadratín por cada unidad de escala de ab_glyph.
fn cuadratin(f: &FontVec) -> f32 {
    f.units_per_em().unwrap_or(1.0) / f.height_unscaled()
}

/// Fuente, letra y posición x de cada una, y ancho total.
fn colocar<'a>(texto: &str, f: &'a Letra) -> (Vec<(&'a FontVec, Glyph)>, f32) {
    let (mut x, mut previa, mut salida) = (0.0, None, Vec::new());
    for c in texto.chars() {
        let v = fuente_de(c, f).unwrap_or(&f.font);
        let escala = PxScale::from(f.scale.y * cuadratin(&f.font) / cuadratin(v));
        let (g, con) = (v.glyph_id(c), v.as_scaled(escala));
        x += previa.filter(|p: &(&FontVec, _)| std::ptr::eq(p.0, v)).map_or(0.0, |p| con.kern(p.1, g));
        salida.push((v, g.with_scale_and_position(escala, point(x, 0.0))));
        x += con.h_advance(g);
        previa = Some((v, g));
    }
    (salida, x)
}

fn ancho(texto: &str, f: &Letra) -> f32 {
    colocar(texto, f).1
}

fn mezclar(img: &mut RgbImage, x: i32, y: i32, color: Color, parte: f32) {
    if let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y))
        && let Some(p) = img.get_pixel_mut_checked(x, y)
    {
        for i in 0..3 {
            p[i] = (p[i] as f32 + (color[i] as f32 - p[i] as f32) * parte.clamp(0.0, 1.0)).round() as u8;
        }
    }
}

/// `alinear`: 0 = x es la izquierda del texto, 0.5 = el centro, 1 = la derecha.
fn escribir(img: &mut RgbImage, (x, alinear): (f32, f32), (y, ancla): (f32, Y), texto: &str, color: Color, f: &Letra) {
    let base = match ancla {
        Y::Arriba => y + f.ascent(),
        Y::Medio => y + (f.ascent() + f.descent()) / 2.0,
        Y::Base => y,
    };
    let (letras, total) = colocar(texto, f);
    for (v, mut g) in letras {
        g.position = point(x - total * alinear + g.position.x, base.round());
        if let Some(o) = v.outline_glyph(g) {
            let r = o.px_bounds().min;
            o.draw(|px, py, c| mezclar(img, r.x as i32 + px as i32, r.y as i32 + py as i32, color, c));
        }
    }
}

/// Quita emojis, caracteres invisibles y lo que ninguna fuente tiene, que saldría como cuadros.
fn limpio(texto: &str, f: &Letra) -> String {
    let visible = |c: &char| {
        c.is_whitespace()
            || !matches!(c, '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}' | '\u{180e}'
                | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
                | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{fff9}'..='\u{ffff}' | '\u{1f000}'..='\u{1faff}' | '\u{e0000}'..)
                && fuente_de(*c, f).is_some()
    };
    texto.chars().filter(visible).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Trozos que no se pueden partir, con su espacio delante. El japonés y el chino se parten entre letras,
/// pero sin empezar línea con un cierre ni acabarla con una apertura.
fn trozos(texto: &str) -> Vec<String> {
    let suelta = |c: char| matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}');
    let cierra = |c: char| "、。，．・：；？！」』）】〉》〕］｝〜～ー々ぁぃぅぇぉっゃゅょァィゥェォッャュョ,.!?:;)]}…".contains(c);
    let abre = |c: char| "「『（【〈《〔［｛([{".contains(c);
    let mut salida: Vec<String> = Vec::new();
    let mut previa = ' ';
    for c in texto.chars() {
        let corte = c == ' ' || (previa != ' ' && (suelta(previa) || suelta(c)) && !cierra(c) && !abre(previa));
        match salida.last_mut() {
            Some(s) if !corte => s.push(c),
            _ => salida.push(c.into()),
        }
        previa = c;
    }
    salida
}

fn lineas(texto: &str, f: &Letra, max_ancho: f32, maximo: usize) -> Vec<String> {
    let mut salida = vec![String::new()];
    for trozo in trozos(texto) {
        let ultima = salida.last_mut().unwrap();
        let junta = format!("{ultima}{trozo}").trim().to_string();
        if ultima.is_empty() || ancho(&junta, f) <= max_ancho {
            *ultima = junta;
        } else {
            salida.push(trozo.trim().to_string());
        }
    }
    if salida.len() > maximo {
        salida.truncate(maximo);
        salida[maximo - 1].push('…');
    }
    for linea in &mut salida {
        while ancho(linea, f) > max_ancho {
            *linea = linea.trim_end_matches('…').to_string();
            linea.pop();
            linea.push('…');
        }
    }
    salida
}

fn reloj(s: f64) -> String {
    let s = s as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Barra con los extremos redondos.
fn pastilla(img: &mut RgbImage, x0: i32, x1: i32, y: i32, alto: i32, color: Color) {
    let radio = alto as f32 / 2.0;
    for py in y..y + alto {
        for px in x0..x1 {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            let lejos = (cx - cx.clamp(x0 as f32 + radio, x1 as f32 - radio)).hypot(cy - y as f32 - radio);
            mezclar(img, px, py, color, radio + 0.5 - lejos);
        }
    }
}

fn barra(img: &mut RgbImage, x0: i32, x1: i32, y: i32, alto: i32, parte: f64, color: Color) {
    pastilla(img, x0, x1, y, alto, CARRIL);
    let lleno = ((x1 - x0) as f64 * parte.clamp(0.0, 1.0)) as i32;
    if lleno >= alto {
        pastilla(img, x0, x0 + lleno, y, alto, color);
    }
}

fn dias() -> [&'static str; 7] {
    tr(
        ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"],
        ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
    )
}

/// "miércoles, 30 de diciembre" o "Wednesday, December 30".
fn fecha(ahora: &SYSTEMTIME) -> String {
    let meses = tr(
        ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    );
    let (dia, mes, n) = (dias()[ahora.wDayOfWeek as usize], meses[ahora.wMonth as usize - 1], ahora.wDay);
    trf!("{dia}, {n} de {mes}", "{dia}, {mes} {n}")
}

/// La hora, los datos del PC, la música o el tiempo, en el orden de diseno::nombres() y con las letras ya a esa escala.
#[allow(clippy::too_many_arguments)]
fn bloque(cual: usize, (w, h): (f64, f64), ahora: &SYSTEMTIME, datos: &[Dato], vistos: u64, musica: Option<&Musica>, l: &Letras) -> RgbImage {
    let mut img = RgbImage::from_pixel(w as u32, h as u32, FONDO);
    let i = &mut img;
    let escala = diseno::escala(cual, w, h, vistos) as f32;
    let e = |v: f32| v * escala;
    if cual == 0 {
        let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
        // centros de la hora y de la fecha
        let (a, b) = if diseno::hora(w, h).0 { ((cx - e(265.0), cy), (cx + e(245.0), cy)) } else { ((cx, cy - e(40.0)), (cx, cy + e(110.0))) };
        let hora = format!("{:02}:{:02}", ahora.wHour, ahora.wMinute);
        escribir(i, (a.0, 0.5), (a.1, Y::Medio), &hora, TEXTO, &l.hora);
        escribir(i, (b.0, 0.5), (b.1, Y::Medio), &fecha(ahora), SUAVE, &l.fecha);
        return img;
    }
    if cual == MUSICA {
        if let Some(m) = musica {
            reproductor(i, m, l, &diseno::reproductor(w, h));
        } else {
            escribir(i, (w as f32 / 2.0, 0.5), (h as f32 / 2.0, Y::Medio), tr("No suena nada", "Nothing playing"), SUAVE, &l.artista);
        }
        return img;
    }
    if cual == diseno::TIEMPO {
        if let Some(t) = el_tiempo(datos) {
            pronostico(i, (w, h), t, medidas::esta(vistos, medidas::MANANA), ahora, l);
        }
        return img;
    }
    let (columnas, _) = diseno::columnas(w, h, vistos);
    let (cw, ch) = (w as f32 / columnas as f32, h as f32 / medidas::hueco(vistos).0.div_ceil(columnas) as f32);
    for (n, d) in datos.iter().filter(|d| d.id != medidas::TIEMPO).enumerate() {
        let (x0, x1) = ((n % columnas) as f32 * cw + e(20.0), (n % columnas + 1) as f32 * cw - e(20.0));
        let y = (n / columnas) as f32 * ch + (ch - e(84.0)) / 2.0;
        escribir(i, (x0, 0.0), (y + e(52.0), Y::Base), &d.nombre, SUAVE, &l.peq);
        escribir(i, (x1, 1.0), (y + e(52.0), Y::Base), &d.texto, TEXTO, &l.num);
        let color = if d.alerta { ALERTA } else { ACENTO };
        if let Some(parte) = d.parte {
            barra(i, x0 as i32, x1 as i32, (y + e(66.0)) as i32, e(12.0).max(3.0) as i32, parte, color);
        }
    }
    img
}

/// El tiempo que hace, si se pidió y se sabe.
fn el_tiempo(datos: &[Dato]) -> Option<&Tiempo> {
    datos.iter().find_map(|d| d.tiempo.as_ref())
}

/// El recuadro del tiempo.
fn pronostico(i: &mut RgbImage, (w, h): (f64, f64), t: &Tiempo, con_manana: bool, ahora: &SYSTEMTIME, l: &Letras) {
    let (reparto, escala) = diseno::tiempo(w, h, con_manana);
    let e = |v: f32| v * escala as f32;
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let segundo = ahora.wSecond as f32 + ahora.wMilliseconds as f32 / 1000.0;
    let extremos = |(a, b): (f64, f64)| format!("{a:.0}° / {b:.0}°");
    let (grados, nombre, hoy) = (format!("{:.0}°", t.grados), t.cielo.nombre(t.de_dia), extremos(t.hoy));
    let (dia, otro) = (tr("Mañana", "Tomorrow"), extremos((t.manana.1, t.manana.2)));
    let ancho_manana = e(82.0) + ancho(dia, &l.peq).max(ancho(&otro, &l.peq));
    // mañana, con x a su izquierda
    let manana = |i: &mut RgbImage, x: f32, y: f32| {
        cielo::dibujar(i, (x + e(36.0), y), e(36.0), t.manana.0, true, segundo);
        escribir(i, (x + e(82.0), 0.0), (y - e(18.0), Y::Medio), dia, SUAVE, &l.peq);
        escribir(i, (x + e(82.0), 0.0), (y + e(18.0), Y::Medio), &otro, TEXTO, &l.peq);
    };
    let ciudad = tiempo::ciudad();
    let ciudad = limpio(ciudad.split(',').next().unwrap_or_default().trim(), &l.artista);
    if reparto == Reparto::Columna {
        let ciudad = &lineas(&ciudad, &l.artista, w as f32 - e(30.0), 1)[0];
        let arriba = cy - e(if con_manana { 235.0 } else { 190.0 });
        cielo::dibujar(i, (cx, arriba + e(75.0)), e(60.0), t.cielo, t.de_dia, segundo);
        escribir(i, (cx, 0.5), (arriba + e(190.0), Y::Medio), &grados, TEXTO, &l.grados);
        escribir(i, (cx, 0.5), (arriba + e(262.0), Y::Medio), nombre, TEXTO, &l.titulo);
        escribir(i, (cx, 0.5), (arriba + e(306.0), Y::Medio), ciudad, SUAVE, &l.artista);
        escribir(i, (cx, 0.5), (arriba + e(348.0), Y::Medio), &hoy, SUAVE, &l.peq);
        if con_manana {
            manana(i, cx - ancho_manana / 2.0, arriba + e(420.0));
        }
        return;
    }
    let al_lado = con_manana && reparto == Reparto::Fila;
    let texto = e(146.0) + ancho(&grados, &l.grados); // del dibujo al texto
    let resto = if al_lado { e(40.0) + ancho_manana } else { 0.0 };
    let ciudad = &lineas(&ciudad, &l.artista, w as f32 - texto - resto - e(30.0), 1)[0];
    let largo = texto + ancho(nombre, &l.titulo).max(ancho(ciudad, &l.artista)).max(ancho(&hoy, &l.peq));
    let (x, y) = (cx - (largo + resto) / 2.0, if con_manana && !al_lado { cy - e(47.0) } else { cy });
    cielo::dibujar(i, (x + e(56.0), y), e(56.0), t.cielo, t.de_dia, segundo);
    escribir(i, (x + e(126.0), 0.0), (y, Y::Medio), &grados, TEXTO, &l.grados);
    escribir(i, (x + texto, 0.0), (y - e(42.0), Y::Medio), nombre, TEXTO, &l.titulo);
    escribir(i, (x + texto, 0.0), (y + e(2.0), Y::Medio), ciudad, SUAVE, &l.artista);
    escribir(i, (x + texto, 0.0), (y + e(44.0), Y::Medio), &hoy, SUAVE, &l.peq);
    if al_lado {
        manana(i, x + largo + e(40.0), y);
    } else if con_manana {
        manana(i, cx - ancho_manana / 2.0, cy + e(72.0));
    }
}

/// Lo que suena.
fn reproductor(i: &mut RgbImage, m: &Musica, l: &Letras, r: &Reproductor) {
    let e = |v: f32| v * r.escala as f32;
    let (cx, cy, lado) = (r.caratula.0 as i64, r.caratula.1 as i64, r.caratula.2 as u32);
    match &m.caratula {
        Some(c) if c.width() == lado => imageops::replace(i, c, cx, cy),
        Some(c) => imageops::replace(i, &imageops::resize(c, lado, lado, imageops::FilterType::Triangle), cx, cy),
        None => imageops::replace(i, &RgbImage::from_pixel(lado, lado, CARRIL), cx, cy),
    }
    let (x, y0, ancho) = (r.texto.0 as f32, r.texto.1 as f32, r.ancho as f32);
    let mut y = y0;
    for linea in lineas(&limpio(&m.titulo, &l.titulo), &l.titulo, ancho, r.lineas) {
        escribir(i, (x, 0.0), (y, Y::Arriba), &linea, TEXTO, &l.titulo);
        y += e(56.0);
    }
    let artista = &lineas(&limpio(&m.artista, &l.artista), &l.artista, ancho, 1)[0];
    escribir(i, (x, 0.0), (y + e(8.0), Y::Arriba), artista, SUAVE, &l.artista);
    if m.total > 0.0 {
        let (pos, fin, yb) = (m.posicion(), x + ancho, y0 + e(r.barra as f32));
        let color = if m.suena { ACENTO } else { SUAVE };
        barra(i, x as i32, fin as i32, yb as i32, e(12.0).max(3.0) as i32, pos / m.total, color);
        escribir(i, (x, 0.0), (yb + e(28.0), Y::Arriba), &reloj(pos), SUAVE, &l.peq);
        escribir(i, (fin, 1.0), (yb + e(28.0), Y::Arriba), &reloj(m.total), SUAVE, &l.peq);
    }
}

/// Los recuadros colocados para un vídeo.
struct Capa {
    diseno: Diseno,
    letras: [Letras; 4],
}

impl Capa {
    fn new(diseno: Diseno) -> Res<Self> {
        let letras = |i: usize| Letras::new(diseno::escala(i, diseno.cajas[i].w, diseno.cajas[i].h, diseno.vistos) as f32);
        Ok(Capa { letras: [letras(0)?, letras(1)?, letras(2)?, letras(3)?], diseno })
    }

    /// Imagen horizontal para la pantalla; solo importan las zonas de diseno.encima().
    fn dibujar(&self, ahora: &SYSTEMTIME, datos: &[Dato], musica: Option<&Musica>) -> RgbImage {
        self.girar(self.derecha(ahora, datos, musica))
    }

    /// Tal como se mira. En el panel, la caja de la música se ve aunque no suene nada.
    fn derecha(&self, ahora: &SYSTEMTIME, datos: &[Dato], musica: Option<&Musica>) -> RgbImage {
        let (w, h) = self.diseno.lienzo();
        let mut img = RgbImage::from_pixel(w, h, FONDO);
        for i in self.diseno.puestas(musica.is_some() || self.diseno.panel.is_some(), el_tiempo(datos).is_some()) {
            let (x, y, ..) = self.diseno.rect(i);
            let c = self.diseno.cajas[i];
            let b = bloque(i, (c.w, c.h), ahora, datos, self.diseno.vistos, musica, &self.letras[i]);
            imageops::replace(&mut img, &b, x as i64, y as i64);
        }
        img
    }

    fn girar(&self, img: RgbImage) -> RgbImage {
        girar(img, self.diseno.giro)
    }
}

/// De como se mira a la imagen horizontal de la pantalla.
fn girar<P: Pixel<Subpixel = u8> + 'static>(img: Imagen<P>, giro: u8) -> Imagen<P> {
    match giro {
        0 => img,
        1 => imageops::rotate90(&img),
        2 => imageops::rotate180(&img),
        _ => imageops::rotate270(&img),
    }
}

/// Lo que se pide ver: un vídeo, un tema del PC o, con None, el panel. Si el tema no se puede abrir, avisa y va el panel.
fn preparar(que: Option<String>) -> Res<(Option<Puesto>, Option<(String, Tema)>)> {
    match que {
        Some(n) if tema::es(&n) => match Tema::abrir(&n) {
            Ok(t) if t.video.is_some() => Ok((Some(Puesto { tema: Some(t), ..Puesto::new(n)? }), None)),
            Ok(t) => Ok((None, Some((n, t)))),
            Err(e) => {
                icono::avisar(&trf!("No se puede abrir el tema: {e}", "Cannot open the theme: {e}"));
                Ok((None, None))
            }
        },
        Some(v) => Ok((Some(Puesto::new(v)?), None)),
        None => Ok((None, None)),
    }
}

/// Una canción inventada, para el editor y la vista previa.
fn cancion() -> Musica {
    let (titulo, artista) = tr(("Título de la canción", "Artista"), ("Song title", "Artist"));
    Musica { titulo: titulo.into(), artista: artista.into(), caratula: None, suena: false, pos: 80.0, total: 200.0, leido: 0 }
}

/// Cómo quedaría, tal como se mira y con datos inventados: el panel o, si hay `fondo`, la información sobre él.
struct Previa {
    capa: Capa,
    fondo: Option<RgbImage>,
    encima: bool,
    datos: Vec<Dato>,
    cancion: Musica,
}

impl Previa {
    fn new(diseno: Diseno, fondo: Option<RgbImage>, encima: bool, tiempo: bool) -> Res<Self> {
        let datos = medidas::ejemplo(diseno.vistos | (tiempo as u64) << medidas::TIEMPO);
        let (w, h) = diseno.lienzo();
        // el vídeo puede estar recortado para la otra postura
        let fondo = fondo.map(|f| image::DynamicImage::from(f).resize_to_fill(w, h, imageops::FilterType::Triangle).into_rgb8());
        Ok(Previa { capa: Capa::new(diseno)?, fondo, encima, datos, cancion: cancion() })
    }

    /// Si se ve el dibujo del tiempo.
    fn se_mueve(&self) -> bool {
        el_tiempo(&self.datos).is_some() && self.capa.diseno.visibles[diseno::TIEMPO] && (self.fondo.is_none() || self.encima)
    }

    fn dibujar(&self) -> RgbImage {
        let (ahora, capa) = (unsafe { GetLocalTime() }, &self.capa);
        let Some(fondo) = &self.fondo else { return capa.derecha(&ahora, &self.datos, Some(&self.cancion)) };
        let mut img = fondo.clone();
        if !self.encima {
            return img;
        }
        let info = capa.derecha(&ahora, &self.datos, Some(&self.cancion));
        for i in capa.diseno.puestas(true, el_tiempo(&self.datos).is_some()) {
            let (x0, y0, x1, y1) = capa.diseno.rect(i);
            let (c, (cx, cy, lado)) = (capa.diseno.cajas[i], diseno::reproductor(capa.diseno.cajas[i].w, capa.diseno.cajas[i].h).caratula);
            let (ax, ay) = ((c.x + cx) as u32, (c.y + cy) as u32);
            for (x, y) in (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))) {
                let p = info.get_pixel(x, y);
                let tapa = i == MUSICA && (ax..ax + lado as u32).contains(&x) && (ay..ay + lado as u32).contains(&y);
                let a = if tapa { 255 } else { opacidad(p) as u32 };
                let f = img.get_pixel_mut(x, y);
                (0..3).for_each(|k| f[k] = ((f[k] as u32 * (255 - a) + p[k] as u32 * a) / 255) as u8);
            }
        }
        img
    }
}

fn enviar_cambios<P: Pixel<Subpixel = u8> + PartialEq>(p: &mut Pantalla, anterior: &Imagen<P>, actual: &Imagen<P>) -> std::io::Result<u32> {
    let mut enviados = 0;
    for zona in ZONAS.into_iter().filter_map(|z| cambios(anterior, actual, z)) {
        p.parcial(actual, zona)?;
        enviados += 1;
    }
    Ok(enviados)
}

fn enviar(pantalla: &mut Option<Pantalla>, anterior: &RgbImage, actual: &RgbImage) -> std::io::Result<u32> {
    let Some(p) = pantalla else {
        let p = pantalla.insert(Pantalla::new()?);
        p.completa(actual)?;
        icono::ESTADO.lock().unwrap().videos = lista(p)?;
        return Ok(0);
    };
    enviar_cambios(p, anterior, actual)
}

/// Al suspender el PC o soltar el cable.
fn esperar(pantalla: &mut Option<Pantalla>, e: std::io::Error) {
    println!("Sin pantalla, reintento en 5 s: {e}");
    if icono::FALLOS.fetch_add(1, Relaxed) + 1 == icono::MUCHOS_FALLOS {
        icono::avisar(icono::no_responde());
    }
    *pantalla = None;
    sleep(Duration::from_secs(5));
}

/// Lo que hay puesto cuando se ve un vídeo.
struct Puesto {
    /// Del vídeo en la pantalla o, si es el fondo de un tema, el nombre del tema.
    ruta: String,
    tema: Option<Tema>,
    /// Lo que `encima`, si es un tema.
    encima_tema: Option<RgbaImage>,
    /// Postura del tema cuando se empezó a reproducir.
    giro: u8,
    capa: Capa,
    /// Lo último que se dibujó encima; None si hay que mandarlo entero.
    encima: Option<RgbImage>,
    cuadros: u64,
    /// Cuándo se leyeron.
    mirado: Option<Instant>,
}

impl Puesto {
    fn new(ruta: String) -> Res<Self> {
        Ok(Puesto { capa: Capa::new(diseno::leer(&ruta))?, ruta, tema: None, encima_tema: None, giro: 0, encima: None, cuadros: 0, mirado: None })
    }

    /// Mantiene el vídeo en marcha y al día lo de encima. Error si la pantalla no responde o se ha parado.
    fn vigilar(&mut self, pantalla: &mut Option<Pantalla>, datos: Option<&[Dato]>, musica: Option<&Musica>) -> std::io::Result<()> {
        let giro = self.tema.as_ref().map_or(0, |t| t.giro(diseno::leer(&self.ruta).giro));
        if giro != self.giro {
            *pantalla = None; // hay que darle la vuelta al vídeo
            self.giro = giro;
        }
        if pantalla.is_none() {
            let mut p = Pantalla::new()?;
            if icono::ESTADO.lock().unwrap().videos.is_empty() {
                let videos = lista(&mut p)?; // al arrancar con un vídeo aún no se ha pedido la lista
                icono::ESTADO.lock().unwrap().videos = videos;
            }
            match &self.tema {
                Some(t) => {
                    let video = subir_de_tema(&mut p, &self.ruta, t)?;
                    p.reproducir(&video, giro != t.giro_del_video())?;
                }
                None => p.reproducir(&self.ruta, self.capa.diseno.giro != self.capa.diseno.archivo)?,
            }
            *pantalla = Some(p);
            (self.encima, self.encima_tema) = (None, None);
            (self.cuadros, self.mirado) = (u64::MAX, None); // la primera lectura puede ser 0
        }
        let p = pantalla.as_mut().unwrap();
        if let Some(t) = &self.tema {
            let img = girar(t.encima(&unsafe { GetLocalTime() }, datos.unwrap_or_default()), giro);
            match &self.encima_tema {
                Some(antes) => drop(enviar_cambios(p, antes, &img)?),
                None => p.completa(&img)?,
            }
            self.encima_tema = Some(img);
        } else if let Some(datos) = datos {
            let img = self.capa.dibujar(&unsafe { GetLocalTime() }, datos, musica);
            let zonas = Some(self.capa.diseno.encima(musica.is_some(), el_tiempo(datos).is_some()));
            if p.encima != zonas {
                self.encima = None; // la transparencia cambia también donde el color sigue igual
                p.encima = zonas;
            }
            match &self.encima {
                Some(antes) => drop(enviar_cambios(p, antes, &img)?),
                None => p.completa(&img)?,
            }
            self.encima = Some(img);
        }
        if self.mirado.is_some_and(|m| m.elapsed() < Duration::from_millis(500)) {
            return Ok(()); // con una animación se pasa por aquí más a menudo
        }
        self.mirado = Some(Instant::now());
        let ahora = p.fotogramas()?;
        if ahora == self.cuadros {
            return Err(std::io::Error::other(tr("El vídeo se ha parado", "The video has stopped")));
        }
        self.cuadros = ahora;
        Ok(())
    }
}

fn conectada(pantalla: &mut Option<Pantalla>) -> std::io::Result<&mut Pantalla> {
    if pantalla.is_none() {
        *pantalla = Some(Pantalla::new()?);
    }
    Ok(pantalla.as_mut().unwrap())
}

fn borrar(pantalla: &mut Option<Pantalla>, ruta: &str) -> std::io::Result<()> {
    let p = conectada(pantalla)?;
    let completa;
    let ruta = if ruta.contains('/') {
        ruta
    } else {
        // el de un tema, que quizá no se llegó a subir
        let Some(r) = buscar_subido(p, ruta)? else { return Ok(()) };
        completa = r;
        &completa
    };
    p.borrar(ruta)?;
    let _ = diseno::guardar(ruta, None); // si queda escrito no molesta
    let _ = std::fs::remove_file(diseno::vista(ruta));
    icono::ESTADO.lock().unwrap().videos = lista(p)?;
    Ok(())
}

/// Sube un vídeo ya convertido y devuelve su ruta en la pantalla.
/// Los vídeos de la pantalla que puso el usuario, sin los de los temas.
fn lista(p: &mut Pantalla) -> std::io::Result<Vec<String>> {
    Ok(p.videos()?.into_iter().filter(|v| !tema::es_de_tema(v)).collect())
}

fn buscar_subido(p: &mut Pantalla, nombre: &str) -> std::io::Result<Option<String>> {
    Ok(p.videos()?.into_iter().find(|v| v.rsplit('/').next() == Some(&format!("{nombre}.mp4"))))
}

/// Ruta en la pantalla del vídeo de un tema; si no está, lo sube.
fn subir_de_tema(p: &mut Pantalla, nombre: &str, t: &Tema) -> std::io::Result<String> {
    let en_pantalla = t.en_pantalla(nombre).unwrap_or_default();
    if let Some(ruta) = buscar_subido(p, &en_pantalla)? {
        if Some(p.tamano(&ruta)?) == t.video {
            return Ok(ruta);
        }
        p.borrar(&ruta)?; // se quedó a medias
    }
    let copia = std::env::temp_dir().join("panel-turzx-tema.mp4");
    Tema::sacar_video(nombre, &copia)?;
    let mio = icono::ocupar();
    let r = p.subir(&copia, &en_pantalla, &icono::CANCELAR, |parte| icono::progreso(tr("Subiendo el vídeo del tema", "Uploading the theme video"), parte));
    let _ = std::fs::remove_file(&copia);
    if mio {
        icono::acabar(&copia);
    }
    r
}

fn subir(pantalla: &mut Option<Pantalla>, archivo: &std::path::Path, nombre: &str) -> std::io::Result<String> {
    let p = conectada(pantalla)?;
    let ruta = p.subir(archivo, nombre, &icono::CANCELAR, |parte| icono::progreso(tr("Subiendo vídeo", "Uploading video"), parte))?;
    icono::ESTADO.lock().unwrap().videos = lista(p)?;
    Ok(ruta)
}

fn main() -> Res<()> {
    let (mut segundos, mut imagen) = (f64::INFINITY, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let valor = args.next().ok_or("falta un valor")?;
        match a.as_str() {
            "--segundos" => segundos = valor.parse()?,
            "--imagen" => imagen = Some(valor),
            _ => return Err(format!("opción desconocida: {a}").into()),
        }
    }
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }?;
    if imagen.is_some() {
        return trabajar(segundos, imagen, channel().1);
    }
    icono::mostrar(move |pedidos| {
        if let Err(e) = trabajar(segundos, None, pedidos) {
            eprintln!("{e}");
        }
    })?;
    Ok(())
}

/// Muestra el panel, o el vídeo que se pida, hasta que se pide salir.
fn trabajar(segundos: f64, imagen: Option<String>, pedidos: Receiver<Pedido>) -> Res<()> {
    medidas::VISTOS.store(diseno::leer_vistos(), Relaxed);
    medidas::DISCO.store(diseno::leer_disco(), Relaxed);
    brillo::cargar();
    let mut captura = None::<(HWND, Captura)>;
    let (mut capa, gestor) = (Capa::new(diseno::leer(diseno::PANEL))?, Sesiones::RequestAsync()?.join()?);
    let mut lector = Lector::new();
    sleep(Duration::from_millis(200)); // hay datos que se miden entre dos lecturas

    let (inicio, mut lectura) = (Instant::now(), None::<Instant>);
    let (mut musica, mut datos, mut pantalla, mut enviados) = (None, Vec::new(), None::<Pantalla>, 0);
    let mut anterior = RgbImage::new(ANCHO, ALTO);
    let (mut video, mut tema) = (None::<Puesto>, None::<(String, Tema)>);
    let viendo = |v: &Option<Puesto>, t: &Option<(String, Tema)>| v.as_ref().map(|v| v.ruta.clone()).or_else(|| Some(t.as_ref()?.0.clone()));
    if imagen.is_none() {
        let (ultimo, info) = diseno::leer_ultimo();
        icono::DATOS.store(info, Relaxed);
        (video, tema) = preparar(ultimo)?;
        icono::ESTADO.lock().unwrap().actual = viendo(&video, &tema);
    }
    while !icono::SALIR.load(Relaxed) && inicio.elapsed().as_secs_f64() < segundos {
        if icono::DORMIDO.load(Relaxed) {
            if let Some(p) = pantalla.take() {
                p.apagar();
            }
            captura = None;
            icono::SUELTA.store(true, Relaxed);
            sleep(Duration::from_millis(100));
            continue;
        }
        if let Ok(pedido) = pedidos.try_recv() {
            captura = None; // puede cambiar la postura, o hacer falta la imagen entera
            // los que no cambian lo que se ve acaban antes, con un continue
            let ventana = if let Pedido::Clonar(v) = pedido { v } else { 0 };
            match pedido {
                Pedido::Clonar(_) => (video, tema) = (None, None),
                Pedido::Panel => (video, tema) = (None, None),
                Pedido::Ver(que) => (video, tema) = preparar(Some(que))?,
                Pedido::Colocado(ruta) => {
                    if ruta == diseno::PANEL {
                        capa = Capa::new(diseno::leer(diseno::PANEL))?; // con un vídeo puesto se verá al volver al panel
                    }
                    if let Some(v) = video.as_mut().filter(|v| v.ruta == ruta) {
                        v.capa = Capa::new(diseno::leer(&ruta))?;
                        v.encima = None;
                    }
                    continue; // el vídeo sigue por donde iba
                }
                Pedido::Medidas(vistos) => {
                    medidas::VISTOS.store(vistos, Relaxed);
                    if let Err(e) = diseno::guardar_vistos(vistos) {
                        icono::avisar(&e.to_string());
                    }
                    capa = Capa::new(diseno::leer(diseno::PANEL))?; // con otra cantidad cambia el tamaño de las letras
                    if let Some(v) = &mut video {
                        v.capa = Capa::new(diseno::leer(&v.ruta))?;
                        v.encima = None;
                    }
                    lectura = None;
                    continue;
                }
                Pedido::Datos => {
                    icono::DATOS.fetch_xor(true, Relaxed);
                    if video.is_none() {
                        continue;
                    }
                }
                Pedido::Borrar(ruta) => {
                    let puesto = video.as_ref().is_some_and(|v| v.ruta == ruta);
                    if puesto {
                        video = None;
                        pantalla = None; // conectar de nuevo lo para antes de borrarlo
                    }
                    let nueva = pantalla.is_none();
                    let r = borrar(&mut pantalla, &ruta);
                    if let Err(e) = &r {
                        icono::avisar(&e.to_string());
                    }
                    if r.is_ok() && !nueva {
                        continue; // lo que se está viendo sigue igual
                    }
                }
                Pedido::Subir(archivo, nombre, eleccion) => {
                    match subir(&mut pantalla, &archivo, &nombre) {
                        Ok(ruta) => {
                            let guardado = diseno::guardar(&ruta, Some(&eleccion.diseno));
                            icono::avisar(&guardado.map_or_else(|e| trf!("No se pudo guardar dónde va la información: {e}", "Could not save where the info goes: {e}"), |_| tr("Vídeo listo.", "Video ready.").into()));
                            let vista = diseno::vista(&ruta);
                            let _ = std::fs::create_dir_all(vista.with_file_name(""));
                            let _ = eleccion.vista.save(vista); // sin ella se coloca sobre un fondo liso
                            if let Some(v) = eleccion.viejo.filter(|v| *v != ruta) {
                                icono::pedir(Pedido::Borrar(v));
                            }
                            (video, tema) = (Some(Puesto::new(ruta)?), None);
                        }
                        Err(e) if e.kind() == ErrorKind::Interrupted => {}
                        Err(e) => icono::avisar(&e.to_string()),
                    }
                    icono::acabar(&archivo);
                }
            }
            icono::CLONADA.store(ventana, Relaxed);
            web::cerrar(ventana);
            let ruta = viendo(&video, &tema);
            if ventana == 0 {
                // una ventana no se recuerda: al arrancar vuelve lo de antes
                icono::avisar_si(diseno::guardar_ultimo(ruta.as_deref(), icono::DATOS.load(Relaxed)));
            }
            icono::ESTADO.lock().unwrap().actual = ruta;
            pantalla = None; // al conectar de nuevo, la pantalla para lo que tuviera puesto
            lectura = None;
        }
        if let Some(p) = &mut pantalla {
            // shortcut: de noche se sigue mandando todo con la luz apagada; parar si importa el consumo
            if let Err(e) = p.brillo(brillo::actual().a_las(unsafe { GetLocalTime() }.wHour)) {
                esperar(&mut pantalla, e);
            }
        }
        let clonada = HWND(icono::CLONADA.load(Relaxed) as _);
        if !clonada.is_invalid() {
            if !unsafe { IsWindow(Some(clonada)) }.as_bool() {
                icono::CLONADA.store(0, Relaxed); // se cerró: vuelve el panel
                continue;
            }
            let giro = capa.diseno.giro;
            if captura.as_ref().is_some_and(|c| c.0 != clonada) {
                captura = None; // la de antes se cierra primero
            }
            let r = match &mut captura {
                Some(c) => c.1.imagen(if giro % 2 == 0 { (ANCHO, ALTO) } else { (ALTO, ANCHO) }, web::barra(clonada)),
                None => Captura::new(clonada).map(|c| {
                    captura = Some((clonada, c));
                    None
                }),
            };
            let img = match r {
                Ok(i) => i,
                Err(e) => {
                    icono::avisar(&trf!("No se puede copiar esa ventana: {}", "That window cannot be mirrored: {}", e.message()));
                    icono::CLONADA.store(0, Relaxed);
                    continue;
                }
            };
            // sin cambios, o minimizada, se queda lo último que se vio
            if let Some(img) = img {
                let actual = girar(img, giro);
                match enviar(&mut pantalla, &anterior, &actual) {
                    Ok(n) => {
                        icono::FALLOS.store(0, Relaxed);
                        enviados += n;
                    }
                    Err(e) => {
                        captura = None; // al volver hace falta una imagen, aunque la ventana no cambie
                        esperar(&mut pantalla, e);
                    }
                }
                anterior = actual;
            }
            sleep(Duration::from_millis(50));
            continue;
        }
        captura = None;
        if lectura.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            lectura = Some(Instant::now());
            let se_ve = video.as_ref().is_none_or(|v| icono::DATOS.load(Relaxed) && v.capa.diseno.visibles[MUSICA] && v.tema.is_none());
            musica = if se_ve { que_suena(&gestor).ok() } else { None };
            datos = {
                let puesto = tema.as_ref().map(|t| &t.1).or(video.as_ref().and_then(|v| v.tema.as_ref()));
                // solo se pregunta por el tiempo si se va a ver
                let tiempo = video.as_ref().map_or(capa.diseno.visibles[diseno::TIEMPO], |v| icono::DATOS.load(Relaxed) && v.capa.diseno.visibles[diseno::TIEMPO]);
                lector.leer(puesto.map_or(medidas::VISTOS.load(Relaxed) | (tiempo as u64) << medidas::TIEMPO, |t| t.vistos))
            };
            if let Some(t) = tema.as_mut().map(|t| &mut t.1).or(video.as_mut().and_then(|v| v.tema.as_mut())) {
                t.apuntar(&datos);
            }
        }
        // el dibujo del tiempo se mueve: se refresca unas 15 veces por segundo; la pantalla da para 23
        let pausa = |normal: u64, se_ve: bool| Duration::from_millis(if se_ve && el_tiempo(&datos).is_some() { 40 } else { normal });
        if let Some(v) = &mut video {
            match v.vigilar(&mut pantalla, (v.tema.is_some() || icono::DATOS.load(Relaxed)).then_some(&datos), musica.as_ref()) {
                Ok(()) => {
                    icono::FALLOS.store(0, Relaxed);
                    sleep(pausa(500, v.tema.is_none() && icono::DATOS.load(Relaxed) && v.capa.diseno.visibles[diseno::TIEMPO]));
                }
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    icono::avisar(&e.to_string());
                    video = None;
                    icono::ESTADO.lock().unwrap().actual = None;
                }
                Err(e) if [ErrorKind::StorageFull, ErrorKind::Interrupted].contains(&e.kind()) && v.tema.is_some() => {
                    if e.kind() == ErrorKind::StorageFull {
                        icono::avisar(&trf!("El vídeo del tema no cabe en la pantalla; se ve sin él. {e}", "The theme video does not fit on the screen; it is shown without it. {e}"));
                    }
                    tema = video.take().and_then(|v| Some((v.ruta, v.tema?)));
                    pantalla = None;
                }
                Err(e) => esperar(&mut pantalla, e),
            }
            continue;
        }
        let ahora = unsafe { GetLocalTime() };
        let actual = match &tema {
            Some((nombre, t)) => girar(t.dibujar(&ahora, &datos), t.giro(diseno::leer(nombre).giro)),
            None => capa.dibujar(&ahora, &datos, musica.as_ref()),
        };
        if let Some(ruta) = imagen {
            actual.save(ruta)?;
            return Ok(());
        }
        match enviar(&mut pantalla, &anterior, &actual) {
            Ok(n) => {
                icono::FALLOS.store(0, Relaxed);
                enviados += n;
            }
            Err(e) => esperar(&mut pantalla, e),
        }
        anterior = actual;
        sleep(pausa(200, tema.is_none()));
    }
    web::cerrar(0);
    cuadros::parar();
    println!("Panel cerrado: {enviados} actualizaciones en {:.0} s", inicio.elapsed().as_secs_f64());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capa_girada() {
        let ahora = SYSTEMTIME { wMonth: 9, wDay: 30, wDayOfWeek: 3, wHour: 20, wMinute: 48, ..Default::default() };
        let l = Letras::new(1.0).unwrap();
        assert!(ancho(&fecha(&ahora), &l.fecha) < 530.0); // la fecha más larga cabe
        let datos = medidas::ejemplo(medidas::DE_SERIE | 1 << medidas::TIEMPO);
        for giro in 0..4 {
            let capa = Capa::new(Diseno::nuevo(giro)).unwrap();
            let titulo = "palabra ".repeat(40);
            let m = Musica { artista: titulo.clone(), titulo, caratula: None, suena: false, pos: 50.0, total: 100.0, leido: 0 };
            let img = capa.dibujar(&ahora, &datos, Some(&m));
            assert_eq!(img.dimensions(), (ANCHO, ALTO));
            // todo lo dibujado cae dentro de los recuadros, y en los cuatro hay algo
            let encima = capa.diseno.encima(true, true);
            let mut hay = [0; 4];
            for (x, y, _) in img.enumerate_pixels().filter(|p| p.2 != &FONDO) {
                let i = encima.zonas.iter().position(|r| (r.0..r.2).contains(&x) && (r.1..r.3).contains(&y));
                hay[i.expect("fuera de los recuadros")] += 1;
            }
            assert!(hay.iter().all(|n| *n > 900), "giro {giro}: {hay:?}");
            // la zona opaca es justo la carátula
            let (a, b, c, d) = encima.opaca;
            assert!((a..c).all(|x| (b..d).all(|y| *img.get_pixel(x, y) == CARRIL)), "giro {giro}");
            // en el panel hay algo en los cuatro recuadros aunque no suene nada, y ninguno si se quitan
            let panel = |visibles| Capa::new(Diseno::del_panel(&serde_json::Value::Null, Some(giro), Some(visibles), true)).unwrap();
            let (capa, vacio) = (panel([true; 4]), panel([false; 4]).dibujar(&ahora, &datos, Some(&m)));
            for (caja, (a, b, c, d)) in capa.diseno.encima(true, true).zonas.into_iter().enumerate() {
                let img = capa.dibujar(&ahora, &datos, None);
                assert!((a..c).any(|x| (b..d).any(|y| *img.get_pixel(x, y) != FONDO)), "giro {giro}, caja {caja}");
            }
            assert!(vacio.dimensions() == (ANCHO, ALTO) && vacio.pixels().all(|p| *p == FONDO));
        }
    }

    /// Imágenes para mirarlas: SALIDA=carpeta cargo test ver_el_tiempo -- --ignored
    #[test]
    #[ignore]
    fn ver_el_tiempo() {
        let salida = std::path::PathBuf::from(std::env::var_os("SALIDA").unwrap());
        for (giro, manana) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let vistos = medidas::DE_SERIE | manana << medidas::MANANA;
            let d = Diseno { vistos, ..Diseno::nuevo(giro) };
            Previa::new(Diseno { vistos, ..Diseno::del_panel(&serde_json::Value::Null, Some(giro), None, true) }, None, true, true).unwrap().dibujar().save(salida.join(format!("panel{giro}{manana}.png"))).unwrap();
            Previa::new(d, Some(RgbImage::from_pixel(16, 16, Rgb([90, 100, 120]))), true, true).unwrap().dibujar().save(salida.join(format!("video{giro}{manana}.png"))).unwrap();
        }
        // cada cielo en una columna, y en cada fila 0,4 s después
        let mut cielos = RgbImage::from_pixel(1210, 480, FONDO);
        use tiempo::Cielo::*;
        for (n, c) in [Claro, Nubes, Nublado, Niebla, Llovizna, Lluvia, Nieve, Tormenta].into_iter().enumerate() {
            (0..4).for_each(|f| cielo::dibujar(&mut cielos, (60.0 + n as f32 * 120.0, 60.0 + f as f32 * 120.0), 55.0, c, true, 1.0 + f as f32 * 0.4));
        }
        (0..4).for_each(|f| cielo::dibujar(&mut cielos, (1020.0, 60.0 + f as f32 * 120.0), 55.0, Claro, false, 1.0 + f as f32 * 0.4));
        (0..4).for_each(|f| cielo::dibujar(&mut cielos, (1140.0, 60.0 + f as f32 * 120.0), 55.0, Nubes, false, 1.0 + f as f32 * 0.4));
        cielos.save(salida.join("cielos.png")).unwrap();
    }

    #[test]
    fn previa_que_se_mueve() {
        let previa = |fondo: bool, encima, tiempo, visible| {
            let mut d = Diseno::nuevo(0);
            d.visibles[diseno::TIEMPO] = visible;
            Previa::new(d, fondo.then(|| RgbImage::new(16, 16)), encima, tiempo).unwrap().se_mueve()
        };
        assert!(previa(false, false, true, true) && previa(true, true, true, true));
        assert!(!previa(false, true, false, true) && !previa(true, false, true, true) && !previa(true, true, true, false));
    }

    #[test]
    fn cajas_de_cualquier_forma() {
        let ahora = SYSTEMTIME { wMonth: 9, wDay: 30, wDayOfWeek: 3, wHour: 20, wMinute: 48, ..Default::default() };
        let datos = medidas::ejemplo(medidas::DE_SERIE | 1 << medidas::TIEMPO);
        let titulo = "palabra ".repeat(40);
        let m = Musica { artista: titulo.clone(), titulo, caratula: None, suena: false, pos: 50.0, total: 100.0, leido: 0 };
        for w in [160.0, 300.0, 480.0, 900.0, 1920.0] {
            for h in [90.0, 200.0, 480.0, 900.0, 1920.0] {
                for (i, vistos) in [0, 1, 2, 3].map(|i| (i, medidas::DE_SERIE)).into_iter().chain([(diseno::TIEMPO, medidas::DE_SERIE | 1 << medidas::MANANA)]) {
                    let l = Letras::new(diseno::escala(i, w, h, vistos) as f32).unwrap();
                    let b = bloque(i, (w, h), &ahora, &datos, vistos, Some(&m), &l);
                    let (bw, bh) = b.dimensions();
                    let borde = b.enumerate_pixels().filter(|(x, y, p)| (*x == 0 || *y == 0 || x + 1 == bw || y + 1 == bh) && **p != FONDO).count();
                    assert_eq!(borde, 0, "caja {i} de {w}x{h}: toca el borde");
                    assert!(b.pixels().any(|p| *p != FONDO));
                }
                let r = diseno::reproductor(w, h);
                let (x, y, lado) = r.caratula;
                assert!(x >= 0.0 && y >= 0.0 && lado > 20.0 && x + lado <= w && y + lado <= h, "carátula en {w}x{h}");
            }
        }
    }

    #[test]
    fn textos() {
        assert_eq!(reloj(3725.0), "1:02:05");
        let f = fuente("seguisb", 44.0).unwrap();
        assert_eq!(limpio("Hola 🎄 ñ\u{200b}\u{fe0f}", &f), "Hola ñ");
        // japonés, coreano, chino simplificado, ruso y griego se quedan enteros
        for texto in ["米津玄師, 宇多田ヒカル", "「残酷な天使のテーゼ」", "방탄소년단 봄날", "周杰伦 说好不哭", "Кино Ωμέγα"] {
            assert_eq!(limpio(texto, &f), texto);
            assert!(ancho(texto, &f) > 100.0);
        }
        // sin espacios también se reparte en líneas, sin perder letras ni empezar por un cierre
        let largo = "「残酷な天使のテーゼ」、少年よ神話になれ。";
        let l = lineas(largo, &f, 420.0, 3);
        assert!(l.len() > 1 && l.concat() == largo, "{l:?}");
        assert!(l.iter().all(|t| ancho(t, &f) <= 420.0 && !t.starts_with(['、', '。', '」', 'ー']) && !t.ends_with('「')), "{l:?}");
        assert_eq!(trozos("uno (dos) tres"), ["uno", " (dos)", " tres"]);
        for texto in ["palabra ".repeat(40), "x".repeat(200)] {
            let l = lineas(&texto, &f, 420.0, 3);
            assert!(l.len() <= 3 && l.last().unwrap().ends_with('…'));
            assert!(l.iter().all(|t| ancho(t, &f) <= 420.0));
        }
    }
}
