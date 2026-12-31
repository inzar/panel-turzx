// SPDX-License-Identifier: GPL-3.0-or-later
//! Dónde van la hora, los datos, la música y el tiempo sobre cada vídeo, cuáles se ven, y cómo está puesta la pantalla. Se guarda en el PC.
use crate::medidas;
use panel_turzx::idioma::tr;
use panel_turzx::pantalla::{ALTO, ANCHO, Encima, Zona};
use serde_json::{Map, Value, json};
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;

/// Antes las cajas se guardaban como una escala sobre este ancho y alto.
const TAMANOS: [(f64, f64); 3] = [(530.0, 340.0), (460.0, 420.0), (830.0, 380.0)];
/// De las cajas.
pub fn nombres() -> [&'static str; 4] {
    tr(["Hora", "Datos", "Música", "Tiempo"], ["Clock", "PC stats", "Music", "Weather"])
}

pub const MUSICA: usize = 2;
pub const TIEMPO: usize = 3;
/// Con este nombre se guardan la postura y los recuadros del panel; los vídeos acaban en .mp4.
pub const PANEL: &str = "panel";
/// Dentro de PANEL, los recuadros que se han movido en cada forma.
const FORMAS: [&str; 2] = ["horizontal", "vertical"];
/// Y con este, los datos que se ven.
const VISTOS: &str = "datos";
const DISCO: &str = "disco";
/// Y con este, lo último que se vio.
const ULTIMO: &str = "ultimo";
pub fn giros() -> [&'static str; 4] {
    tr(
        ["horizontal", "vertical", "horizontal al revés", "vertical al revés"],
        ["horizontal", "vertical", "horizontal, flipped", "vertical, flipped"],
    )
}

pub const MINIMO: (f64, f64) = (160.0, 90.0);
static ARCHIVO: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caja {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Columnas en que se reparten los datos que se ven, y escala de las letras: lo que las deje más grandes.
pub fn columnas(w: f64, h: f64, vistos: u64) -> (usize, f64) {
    let (n, ancho) = medidas::hueco(vistos);
    let escala = |c: usize| (w / (ancho * c as f64)).min(h / (84.0 * n.div_ceil(c) as f64));
    (1..=n).map(|c| (c, escala(c))).fold((1, 0.0), |a, b| if b.1 > a.1 { b } else { a })
}

/// Si la fecha va al lado de la hora en vez de debajo, y escala de las letras.
pub fn hora(w: f64, h: f64) -> (bool, f64) {
    let (debajo, al_lado) = ((w / 530.0).min(h / 340.0), (w / 1020.0).min(h / 200.0));
    (al_lado > debajo, al_lado.max(debajo))
}

/// Cómo se reparte el recuadro del tiempo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reparto {
    /// Todo en una fila.
    Fila,
    /// Hoy en una fila y mañana en otra.
    Filas,
    /// Todo de arriba abajo.
    Columna,
}

/// El reparto que deja las letras más grandes, y su escala.
pub fn tiempo(w: f64, h: f64, manana: bool) -> (Reparto, f64) {
    let huecos: &[_] = if manana {
        &[(Reparto::Fila, 850.0, 140.0), (Reparto::Filas, 600.0, 235.0), (Reparto::Columna, 300.0, 470.0)]
    } else {
        &[(Reparto::Fila, 600.0, 140.0), (Reparto::Columna, 300.0, 380.0)]
    };
    huecos.iter().map(|&(r, a, b)| (r, (w / a).min(h / b))).fold((Reparto::Fila, 0.0), |a, b| if b.1 > a.1 { b } else { a })
}

/// Dónde va cada cosa en el recuadro de la música.
pub struct Reproductor {
    pub escala: f64,
    /// x, y, lado.
    pub caratula: (f64, f64, f64),
    pub texto: (f64, f64),
    pub ancho: f64,
    /// Las que puede ocupar el título.
    pub lineas: usize,
    /// De lo alto del texto a la barra, a escala 1.
    pub barra: f64,
}

/// Carátula al lado; en una tira muy ancha, más pequeña y con el título en una línea; en vertical, arriba.
pub fn reproductor(w: f64, h: f64) -> Reproductor {
    if w / h <= 0.95 {
        let e = (w / 460.0).min(h / 560.0);
        let lado = (w - 40.0 * e).min(h - 400.0 * e);
        let y = (h - lado - 400.0 * e) / 2.0 + 20.0 * e;
        let texto = (20.0 * e, y + lado + 20.0 * e);
        return Reproductor { escala: e, caratula: ((w - lado) / 2.0, y, lado), texto, ancho: w - 40.0 * e, lineas: 3, barra: 280.0 };
    }
    let (alto, minimo, lado, lineas, barra) = if w / h >= 3.2 { (200.0, 560.0, 160.0, 1, 116.0) } else { (380.0, 710.0, 340.0, 3, 280.0) };
    let e = (h / alto).min(w / minimo);
    let (x, y) = ((lado + 50.0) * e, (h - alto * e) / 2.0 + 20.0 * e);
    Reproductor { escala: e, caratula: (20.0 * e, y, lado * e), texto: (x, y), ancho: w - x - 20.0 * e, lineas, barra }
}

/// Escala de las letras de una caja de ese tamaño.
pub fn escala(i: usize, w: f64, h: f64, vistos: u64) -> f64 {
    match i {
        0 => hora(w, h).1,
        MUSICA => reproductor(w, h).escala,
        TIEMPO => tiempo(w, h, medidas::esta(vistos, medidas::MANANA)).1,
        _ => columnas(w, h, vistos).1,
    }
}

/// Las posiciones son sobre la pantalla tal como se mira: 1920x480, o 480x1920 si está de pie.
#[derive(Clone, Debug, PartialEq)]
pub struct Diseno {
    /// Cuartos de vuelta a la derecha hasta la posición horizontal normal.
    pub giro: u8,
    /// El giro con el que se convirtió el archivo. Si no es el mismo, la pantalla le da media vuelta al reproducirlo.
    pub archivo: u8,
    /// En el orden de nombres().
    pub cajas: [Caja; 4],
    pub visibles: [bool; 4],
    /// Archivo del PC del que salió el vídeo; vacío si no se sabe.
    pub origen: String,
    /// Lo que dura cada foto, si es un pase.
    pub segundos: u32,
    /// Dónde se apoyan las fotos en lo que sobra: 0 a la izquierda o arriba, 1 a la derecha o abajo.
    pub lado: f64,
    /// Si es el del panel, y entonces si hay ciudad: con el tiempo debajo, la hora sube.
    pub panel: Option<bool>,
    /// Los datos del PC que se ven. Es el mismo en todos y se guarda aparte.
    pub vistos: u64,
}

impl Diseno {
    pub fn nuevo(giro: u8) -> Self {
        let caja = |x, y, w, h| Caja { x, y, w, h };
        let cajas = if giro % 2 == 0 {
            [caja(5.0, 70.0, 530.0, 340.0), caja(1430.0, 20.0, 460.0, 420.0), caja(711.0, 245.0, 498.0, 228.0), caja(711.0, 120.0, 498.0, 115.0)]
        } else {
            [caja(15.0, 60.0, 450.0, 289.0), caja(10.0, 1440.0, 460.0, 420.0), caja(3.0, 1200.0, 473.0, 216.0), caja(15.0, 365.0, 450.0, 115.0)]
        };
        Diseno { giro: giro % 4, archivo: giro % 4, cajas, visibles: [true; 4], origen: String::new(), segundos: 10, lado: 0.5, panel: None, vistos: medidas::VISTOS.load(Relaxed) }
    }

    /// Los recuadros en su sitio inicial.
    pub fn de_serie(&self) -> [Caja; 4] {
        let mut cajas = Diseno::nuevo(self.giro).cajas;
        if let Some(ciudad) = self.panel {
            let caja = |x, y, w, h| Caja { x, y, w, h };
            if self.giro % 2 == 1 {
                cajas[MUSICA] = caja(10.0, 510.0, 460.0, 740.0);
            } else {
                cajas[MUSICA] = caja(550.0, 50.0, 830.0, 380.0);
                (cajas[TIEMPO].x, cajas[TIEMPO].y) = (21.0, 350.0);
                if ciudad && self.visibles[TIEMPO] {
                    cajas[0].y = 10.0;
                }
            }
        }
        cajas
    }

    /// Con otras cajas a la vista. Las que no se han movido siguen en su sitio inicial, que puede cambiar.
    pub fn con_visibles(mut self, visibles: [bool; 4]) -> Self {
        let sin_mover = self.panel.is_some() && self.cajas == self.de_serie();
        self.visibles = visibles;
        if sin_mover {
            self.cajas = self.de_serie();
        }
        self
    }

    /// El del panel, con lo que haya guardado.
    pub fn del_panel(v: &Value, giro: Option<u8>, visibles: Option<[bool; 4]>, ciudad: bool) -> Self {
        let guardados = [0, 1, 2, 3].map(|i| v["visibles"][i].as_bool().unwrap_or(true));
        let giro = giro.unwrap_or(v["giro"].as_u64().unwrap_or(0) as u8);
        let mut d = Diseno { panel: Some(ciudad), visibles: visibles.unwrap_or(guardados), ..Diseno::nuevo(giro) };
        d.cajas = d.de_serie();
        let cajas: Option<Vec<[f64; 4]>> = serde_json::from_value(v[FORMAS[giro as usize % 2]].clone()).ok();
        for (i, [x, y, w, h]) in cajas.into_iter().flatten().enumerate().take(4) {
            d.poner(i, Caja { x, y, w, h });
        }
        d
    }

    /// Lo que se guarda del panel, sin tocar la postura ni los recuadros de la otra forma.
    fn en_el_panel(&self, v: &mut Map<String, Value>) {
        let movidas = self.cajas != self.de_serie();
        v.insert("visibles".into(), json!(self.visibles));
        v.insert(FORMAS[self.giro as usize % 2].into(), if movidas { json!(self.cajas.map(|c| [c.x, c.y, c.w, c.h])) } else { Value::Null });
    }

    /// Lo mismo en otra postura; al pasar de horizontal a vertical las cajas vuelven a su sitio inicial.
    pub fn con_giro(self, giro: u8) -> Self {
        let nuevo = Diseno::nuevo(giro);
        let cajas = if (self.giro + giro) % 2 == 0 { self.cajas } else { nuevo.cajas };
        Diseno { giro: nuevo.giro, cajas, ..self }
    }

    /// Ancho y alto de la pantalla tal como se mira.
    pub fn lienzo(&self) -> (u32, u32) {
        if self.giro % 2 == 0 { (ANCHO, ALTO) } else { (ALTO, ANCHO) }
    }

    /// Mueve y cambia de tamaño una caja sin que se salga de la pantalla.
    pub fn poner(&mut self, i: usize, nueva: Caja) {
        let (w, h) = self.lienzo();
        let dentro = |v: f64, minimo: f64, maximo: f64| v.clamp(minimo, maximo).floor();
        let (cw, ch) = (dentro(nueva.w, MINIMO.0, w as f64), dentro(nueva.h, MINIMO.1, h as f64));
        self.cajas[i] = Caja { x: dentro(nueva.x, 0.0, w as f64 - cw), y: dentro(nueva.y, 0.0, h as f64 - ch), w: cw, h: ch };
    }

    /// Cambia el tamaño de una caja sin cambiar su forma.
    pub fn agrandar(&mut self, i: usize, parte: f64) {
        let ((w, h), c) = (self.lienzo(), self.cajas[i]);
        let parte = parte.max(MINIMO.0 / c.w).max(MINIMO.1 / c.h).min(w as f64 / c.w).min(h as f64 / c.h);
        self.poner(i, Caja { w: c.w * parte, h: c.h * parte, ..c });
    }

    pub fn rect(&self, i: usize) -> Zona {
        let c = self.cajas[i];
        (c.x as u32, c.y as u32, (c.x + c.w) as u32, (c.y + c.h) as u32)
    }

    /// Una zona de lo que se mira, en la imagen horizontal que se manda a la pantalla.
    fn girada(&self, (x0, y0, x1, y1): Zona) -> Zona {
        let (w, h) = self.lienzo();
        match self.giro {
            0 => (x0, y0, x1, y1),
            1 => (h - y1, x0, h - y0, x1),
            2 => (w - x1, h - y1, w - x0, h - y0),
            _ => (y0, w - x1, y1, w - x0),
        }
    }

    /// Las cajas que se ven; la de la música, solo si `suena` algo, y la del tiempo, solo si se sabe.
    pub fn puestas(&self, suena: bool, tiempo: bool) -> impl Iterator<Item = usize> {
        (0..4).filter(move |&i| self.visibles[i] && (i != MUSICA || suena) && (i != TIEMPO || tiempo))
    }

    /// Lleva una caja al primer sitio donde no pise a las demás; si no hay, se queda donde está.
    fn apartar(&mut self, i: usize) {
        let ((w, h), c) = (self.lienzo(), self.cajas[i]);
        let pisa = |x: f64, y: f64| {
            (0..4).filter(|&j| j != i && self.visibles[j]).map(|j| self.cajas[j]).any(|o| x < o.x + o.w && o.x < x + c.w && y < o.y + o.h && o.y < y + c.h)
        };
        let sitios = (0..=h - c.h as u32).step_by(10).flat_map(|y| (0..=w - c.w as u32).step_by(10).map(move |x| (x as f64, y as f64)));
        if let Some((x, y)) = std::iter::once((c.x, c.y)).chain(sitios).find(|s| !pisa(s.0, s.1)) {
            (self.cajas[i].x, self.cajas[i].y) = (x, y);
        }
    }

    /// Lo que tapa el vídeo.
    pub fn encima(&self, suena: bool, tiempo: bool) -> Encima {
        let zonas: Vec<_> = self.puestas(suena, tiempo).map(|i| self.girada(self.rect(i))).collect();
        let ((x, y, ..), c) = (self.rect(MUSICA), self.cajas[MUSICA]);
        let (cx, cy, lado) = reproductor(c.w, c.h).caratula;
        let (x, y) = (x + cx as u32, y + cy as u32);
        let opaca = (x, y, x + lado as u32, y + lado as u32);
        Encima { zonas, opaca: if suena && self.visibles[MUSICA] { self.girada(opaca) } else { Zona::default() } }
    }

    fn a_json(&self) -> Value {
        json!({ "giro": self.giro, "archivo": self.archivo, "cajas": self.cajas.map(|c| [c.x, c.y, c.w, c.h]), "visibles": self.visibles, "origen": self.origen, "segundos": self.segundos, "lado": self.lado })
    }

    fn de_json(v: &Value) -> Option<Self> {
        let mut d = Diseno::nuevo(v["giro"].as_u64()? as u8);
        d.archivo = v["archivo"].as_u64().map_or(d.giro, |a| a as u8);
        d.origen = v["origen"].as_str().unwrap_or_default().into();
        d.segundos = v["segundos"].as_u64().map_or(d.segundos, |s| s.clamp(1, 60) as u32);
        d.lado = v["lado"].as_f64().map_or(d.lado, |l| l.clamp(0.0, 1.0));
        for i in 0..4 {
            d.visibles[i] = v["visibles"][i].as_bool().unwrap_or(true);
            let n = |j: usize| v["cajas"][i][j].as_f64();
            if i >= MUSICA && v["cajas"][i].is_null() {
                // guardado antes de que hubiera música o tiempo
                if i == TIEMPO {
                    d.apartar(i);
                }
                continue;
            }
            let (w, h) = match n(3) {
                Some(h) => (n(2)?, h),
                None => (TAMANOS[i].0 * n(2)?, TAMANOS[i].1 * n(2)?),
            };
            d.poner(i, Caja { x: n(0)?, y: n(1)?, w, h });
        }
        Some(d)
    }
}

pub fn carpeta() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("panel-turzx")
}

pub fn todos() -> Map<String, Value> {
    let texto = std::fs::read(carpeta().join("disenos.json")).unwrap_or_default();
    serde_json::from_slice(&texto).unwrap_or_default()
}

fn nombre(ruta: &str) -> &str {
    ruta.rsplit('/').next().unwrap_or(ruta)
}

/// `ruta` es la del vídeo en la pantalla. Si no se guardó nada para él, el de siempre.
pub fn leer(ruta: &str) -> Diseno {
    if ruta == PANEL {
        return leer_panel(None, None, !crate::tiempo::ciudad().is_empty());
    }
    todos().get(nombre(ruta)).and_then(Diseno::de_json).unwrap_or_else(|| Diseno::nuevo(0))
}

/// Con None, lo guardado.
pub fn leer_panel(giro: Option<u8>, visibles: Option<[bool; 4]>, ciudad: bool) -> Diseno {
    Diseno::del_panel(todos().get(PANEL).unwrap_or(&Value::Null), giro, visibles, ciudad)
}

fn apuntar_panel(f: impl FnOnce(&mut Map<String, Value>)) -> io::Result<()> {
    let mut v = todos().get(PANEL).and_then(Value::as_object).cloned().unwrap_or_default();
    f(&mut v);
    apuntar(PANEL, Some(v.into()))
}

pub fn girar_panel(giro: u8) -> io::Result<()> {
    apuntar_panel(|v| drop(v.insert("giro".into(), giro.into())))
}

/// Si dos vídeos guardados salen del mismo archivo. Sin saber el archivo se mira el nombre, quitando el -2 de los repetidos.
fn mismo((a, da): (&str, &Diseno), (b, db): (&str, &Diseno)) -> bool {
    if !da.origen.is_empty() && !db.origen.is_empty() {
        return da.origen == db.origen;
    }
    let base = |r| {
        let n: &str = nombre(r).trim_end_matches(".mp4");
        n.rsplit_once('-').filter(|(_, fin)| !fin.is_empty() && fin.bytes().all(|c| c.is_ascii_digit())).map_or(n, |(n, _)| n).to_string()
    };
    base(a) == base(b)
}

/// El vídeo que sirve para ver `ruta` en esa postura: él mismo o, entre horizontal y vertical, el más nuevo que salga de
/// lo mismo. Del derecho y del revés vale el mismo archivo.
pub fn version(videos: &[String], ruta: &str, giro: u8) -> Option<String> {
    let este = leer(ruta);
    if este.giro % 2 == giro % 2 {
        return Some(ruta.into());
    }
    videos.iter().rev().find(|v| {
        let d = leer(v);
        d.giro % 2 == giro % 2 && mismo((v, &d), (ruta, &este))
    }).cloned()
}

/// None para olvidarlo.
pub fn guardar(ruta: &str, diseno: Option<&Diseno>) -> io::Result<()> {
    if let Some(d) = diseno.filter(|_| ruta == PANEL) {
        return apuntar_panel(|v| d.en_el_panel(v));
    }
    apuntar(nombre(ruta), diseno.map(Diseno::a_json))
}

/// Los datos que se ven, un bit cada uno.
pub fn leer_vistos() -> u64 {
    // el tiempo era un dato más antes de tener su recuadro
    todos().get(VISTOS).and_then(Value::as_u64).unwrap_or(medidas::DE_SERIE) & !(1 << medidas::TIEMPO)
}

pub fn guardar_vistos(vistos: u64) -> io::Result<()> {
    apuntar(VISTOS, Some(vistos.into()))
}

/// Si no se ha elegido o ya no está, el de Windows.
pub fn leer_disco() -> u32 {
    let de_windows = || std::env::var("SystemDrive").ok()?.bytes().next()?.checked_sub(b'A').map(u32::from);
    let elegido = todos().get(DISCO).and_then(Value::as_u64).map(|d| d as u32).filter(|&d| crate::datos::discos().any(|x| x == d));
    elegido.or_else(de_windows).filter(|d| *d < 26).unwrap_or(2)
}

pub fn leer_texto(clave: &str) -> String {
    todos().get(clave).and_then(Value::as_str).unwrap_or_default().into()
}

pub fn guardar_disco(disco: u32) -> io::Result<()> {
    apuntar(DISCO, Some(disco.into()))
}

/// El vídeo que se estaba viendo (None = el panel) y si llevaba información encima.
pub fn leer_ultimo() -> (Option<String>, bool) {
    let t = todos();
    let u = t.get(ULTIMO);
    let video = u.and_then(|u| u["video"].as_str()).map(String::from);
    (video, u.and_then(|u| u["info"].as_bool()).unwrap_or(true))
}

pub fn guardar_ultimo(video: Option<&str>, info: bool) -> io::Result<()> {
    apuntar(ULTIMO, Some(json!({ "video": video, "info": info })))
}

pub fn apuntar(clave: &str, valor: Option<Value>) -> io::Result<()> {
    let _turno = ARCHIVO.lock().unwrap();
    let mut t = todos();
    match valor {
        Some(v) => t.insert(clave.into(), v),
        None => t.remove(clave),
    };
    let (final_, nuevo) = (carpeta().join("disenos.json"), carpeta().join("disenos.json.nuevo"));
    std::fs::create_dir_all(carpeta())?;
    std::fs::write(&nuevo, serde_json::to_vec_pretty(&t)?)?;
    std::fs::rename(nuevo, final_)
}

/// Imagen del vídeo ya recortado, para colocar las cajas más tarde.
pub fn vista(ruta: &str) -> PathBuf {
    let seguro: String = nombre(ruta).chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
    carpeta().join("vistas").join(seguro + ".png")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_panel() {
        // lo que guardaban las versiones de antes: unas cajas que el panel no usaba
        let mut v = json!({ "giro": 0, "cajas": [[5, 70, 530, 340], [1430, 20, 460, 420], [711, 245, 498, 228]], "visibles": [true, true, true] });
        let leer = |v: &Value, giro, ciudad| Diseno::del_panel(v, giro, None, ciudad);
        for giro in 0..4 {
            for ciudad in [true, false] {
                let d = leer(&v, Some(giro), ciudad);
                assert_eq!(d.cajas, d.de_serie());
                let z = d.encima(true, ciudad).zonas;
                let aparte = |a: &Zona, b: &Zona| a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1;
                assert!(z.iter().enumerate().all(|(i, a)| z[..i].iter().all(|b| aparte(a, b))), "se pisan: {z:?}");
            }
        }
        // sin mover nada, la hora baja al quitar el tiempo, y no cuenta como movida
        let d = leer(&v, None, true).con_visibles([true, true, true, false]);
        assert_eq!((leer(&v, None, true).cajas[0].y, d.cajas[0].y), (10.0, 70.0));
        d.en_el_panel(v.as_object_mut().unwrap());
        assert_eq!((&v["horizontal"], leer(&v, None, true)), (&Value::Null, d));
        // lo movido se queda, sea cual sea la postura que se use entre medias
        let mut d = leer(&v, None, true);
        d.poner(1, Caja { x: 100.0, y: 50.0, w: 300.0, h: 200.0 });
        d.en_el_panel(v.as_object_mut().unwrap());
        v["giro"] = 1.into();
        let mut de_pie = leer(&v, None, true);
        assert_eq!(de_pie.cajas, de_pie.de_serie());
        de_pie.poner(0, Caja { x: 0.0, y: 0.0, w: 200.0, h: 200.0 });
        de_pie.en_el_panel(v.as_object_mut().unwrap());
        assert_eq!((leer(&v, Some(2), true).cajas, leer(&v, None, true).cajas), (d.cajas, de_pie.cajas));
        assert_eq!(leer(&v, Some(0), true).con_visibles([true; 4]).cajas, d.cajas);
    }

    #[test]
    fn cajas_dentro_de_la_pantalla() {
        for giro in 0..4 {
            let mut d = Diseno::nuevo(giro);
            assert_eq!(Diseno::de_json(&d.a_json()).unwrap(), d); // las de serie ya caben
            for (x, y, w, h) in [(-50.0, -9.0, 1.0, 1.0), (9999.0, 9999.0, 9e4, 9e4), (333.3, 77.7, 400.7, 111.1), (9999.0, 9999.0, 170.0, 470.0)] {
                for i in 0..4 {
                    d.poner(i, Caja { x, y, w, h });
                }
                assert!(d.encima(true, true).zonas.iter().all(|&(a, b, c, e)| a < c && b < e && c <= ANCHO && e <= ALTO), "{d:?}");
            }
        }
        assert!(Diseno::de_json(&json!({ "giro": 1 })).is_none());
        let viejo = Diseno::de_json(&json!({ "giro": 0, "cajas": [[11.0, 9.0, 0.4], [1699.0, 12.0, 0.45]] })).unwrap();
        assert_eq!((viejo.cajas[0], viejo.cajas[2]), (Caja { x: 11.0, y: 9.0, w: 212.0, h: 136.0 }, Diseno::nuevo(0).cajas[2]));
        let mut grande = viejo.clone();
        grande.agrandar(0, 1.5);
        assert_eq!((grande.cajas[0].w, grande.cajas[0].h), (318.0, 204.0));
        grande.agrandar(0, 100.0);
        assert!(grande.cajas[0].h == 480.0 && (grande.cajas[0].w - 748.0).abs() < 3.0);
        let mut d = Diseno { visibles: [false, true, true, true], ..viejo };
        assert_eq!(Diseno::de_json(&d.a_json()).unwrap(), d);
        assert_eq!((d.encima(true, true).zonas.len(), d.encima(false, true).zonas.len(), d.encima(false, false).zonas.len()), (3, 2, 1));
        let de_pie = d.clone().con_giro(3);
        assert_eq!((de_pie.cajas, de_pie.visibles), (Diseno::nuevo(3).cajas, d.visibles));
        let vuelto = d.clone().con_giro(2);
        assert_eq!((vuelto.cajas, vuelto.giro, vuelto.archivo), (d.cajas, 2, 0)); // el archivo sigue siendo el mismo
        assert_eq!(Diseno::de_json(&vuelto.a_json()).unwrap(), vuelto);
        assert_eq!(Diseno::de_json(&json!({ "giro": 3, "cajas": [[0, 0, 200, 200], [0, 0, 200, 200]] })).unwrap().archivo, 3); // de antes
        let de = |origen: &str| Diseno { origen: origen.into(), ..Diseno::nuevo(0) };
        assert!(mismo(("/v/uno.mp4", &de("")), ("/v/uno-2.mp4", &de("C:/uno.mkv"))));
        assert!(!mismo(("/v/uno.mp4", &de("C:/otro/uno.mkv")), ("/v/uno-2.mp4", &de("C:/uno.mkv"))));
        assert!(!mismo(("/v/uno.mp4", &de("")), ("/v/uno-dos.mp4", &de(""))));
        // lo guardado sin el recuadro del tiempo: va a un hueco libre, contando solo las cajas que se ven
        let ocupado = |visibles: Value| Diseno::de_json(&json!({ "giro": 0, "visibles": visibles, "cajas": [[0, 0, 600, 480], [1400, 20, 500, 440], [880, 19, 498, 440]] })).unwrap().cajas[TIEMPO];
        assert_eq!((ocupado(json!([false, true, true])).x, ocupado(json!([true, true, false])).x), (0.0, 711.0));
        assert_eq!(ocupado(json!([true, true, true])), Diseno::nuevo(0).cajas[TIEMPO]); // no cabe en ningún lado
        d.visibles = [false; 4];
        assert!(d.encima(true, true) == Encima::default());
    }
}
