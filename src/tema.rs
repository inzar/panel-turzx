// SPDX-License-Identifier: GPL-3.0-or-later
//! Temas del programa original (.turtheme): se abren los que tenga cada uno; aquí no se incluye ninguno.
use crate::datos::{modelo_cpu, modelo_gpu, ram_instalada};
use crate::diseno::carpeta;
use crate::medidas::{self, Dato};
use crate::nrbf::{Archivo, Valor};
use crate::{Color, Letra, Y, escribir, fuente, letra, mezclar};
use ab_glyph::{ScaleFont, VariableFont};
use image::{Rgb, RgbImage, Rgba, RgbaImage, imageops};
use panel_turzx::idioma::tr;
use panel_turzx::pantalla::{ALTO, ANCHO};
use panel_turzx::trf;
use panel_turzx::video::nombre_seguro;
use std::collections::VecDeque;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::SYSTEMTIME;

const EXTENSION: &str = ".turtheme";
/// Detrás del tema original se guarda, en el mismo archivo, lo que él tenía en otras carpetas: su vídeo y sus letras.
/// Cada cosa: largo del nombre (1 byte), nombre, largo (8 bytes) y contenido.
const MARCA: &[u8] = b"\0panel-turzx 1\0";
const VIDEO: &str = "video";
/// Seguido del nombre de la letra. Las de Windows no se copian, solo se apunta dónde están.
const LETRA: &str = "letra:";
const DE_WINDOWS: &str = "windows:";
/// Así empiezan en la pantalla los vídeos de los temas; no salen en la lista de vídeos.
const EN_PANTALLA: &str = "panel-tema_";

/// Los colores con nombre de .NET, desde el 28.
const CON_NOMBRE: [u32; 140] = [
    0xf0f8ff, 0xfaebd7, 0x00ffff, 0x7fffd4, 0xf0ffff, 0xf5f5dc, 0xffe4c4, 0x000000, 0xffebcd, 0x0000ff, 0x8a2be2,
    0xa52a2a, 0xdeb887, 0x5f9ea0, 0x7fff00, 0xd2691e, 0xff7f50, 0x6495ed, 0xfff8dc, 0xdc143c, 0x00ffff, 0x00008b,
    0x008b8b, 0xb8860b, 0xa9a9a9, 0x006400, 0xbdb76b, 0x8b008b, 0x556b2f, 0xff8c00, 0x9932cc, 0x8b0000, 0xe9967a,
    0x8fbc8b, 0x483d8b, 0x2f4f4f, 0x00ced1, 0x9400d3, 0xff1493, 0x00bfff, 0x696969, 0x1e90ff, 0xb22222, 0xfffaf0,
    0x228b22, 0xff00ff, 0xdcdcdc, 0xf8f8ff, 0xffd700, 0xdaa520, 0x808080, 0x008000, 0xadff2f, 0xf0fff0, 0xff69b4,
    0xcd5c5c, 0x4b0082, 0xfffff0, 0xf0e68c, 0xe6e6fa, 0xfff0f5, 0x7cfc00, 0xfffacd, 0xadd8e6, 0xf08080, 0xe0ffff,
    0xfafad2, 0xd3d3d3, 0x90ee90, 0xffb6c1, 0xffa07a, 0x20b2aa, 0x87cefa, 0x778899, 0xb0c4de, 0xffffe0, 0x00ff00,
    0x32cd32, 0xfaf0e6, 0xff00ff, 0x800000, 0x66cdaa, 0x0000cd, 0xba55d3, 0x9370db, 0x3cb371, 0x7b68ee, 0x00fa9a,
    0x48d1cc, 0xc71585, 0x191970, 0xf5fffa, 0xffe4e1, 0xffe4b5, 0xffdead, 0x000080, 0xfdf5e6, 0x808000, 0x6b8e23,
    0xffa500, 0xff4500, 0xda70d6, 0xeee8aa, 0x98fb98, 0xafeeee, 0xdb7093, 0xffefd5, 0xffdab9, 0xcd853f, 0xffc0cb,
    0xdda0dd, 0xb0e0e6, 0x800080, 0xff0000, 0xbc8f8f, 0x4169e1, 0x8b4513, 0xfa8072, 0xf4a460, 0x2e8b57, 0xfff5ee,
    0xa0522d, 0xc0c0c0, 0x87ceeb, 0x6a5acd, 0x708090, 0xfffafa, 0x00ff7f, 0x4682b4, 0xd2b48c, 0x008080, 0xd8bfd8,
    0xff6347, 0x40e0d0, 0xee82ee, 0xf5deb3, 0xffffff, 0xf5f5f5, 0xffff00, 0x9acd32,
];

enum Que {
    Fijo(String),
    /// Uno de medidas, y si lleva la unidad.
    Dato(u32, bool),
    /// Si lleva los segundos.
    Hora(bool),
    /// "Y-M-D" o solo una parte.
    Fecha(String),
    Dia,
    Falta,
}

enum Pieza {
    Imagen(RgbaImage, i64, i64),
    /// alinear: 0 = x es la izquierda, 0.5 = el centro, 1 = la derecha.
    /// y = la línea base.
    Texto { que: Que, x: f32, y: f32, alinear: f32, color: Color, letra: Box<Letra>, negrita: bool },
    /// `hasta`: el color de abajo, o de la derecha si es vertical, cuando va en degradado.
    Barra { dato: Option<u32>, zona: [i32; 4], sentido: u8, borde: i32, radio: i32, color: Color, hasta: Option<Color>, trozos: bool, fondo: Option<Color>, contorno: Option<Color> },
    Arco { dato: Option<u32>, aro: Aro, trozos: bool, reves: bool, color: Color, fondo: Option<Color> },
    /// La imagen, puesta en `sitio` contando desde el centro, da `total` grados a su alrededor cuando el dato está al máximo.
    Aguja { dato: Option<u32>, img: RgbaImage, centro: (f32, f32), sitio: (f32, f32), desde: f32, total: f32 },
    Grafica(Grafica),
}

struct Grafica {
    dato: Option<u32>,
    zona: [i32; 4],
    /// Puntos entre dos lecturas.
    paso: i32,
    /// El valor que llega arriba del todo.
    maximo: f64,
    /// Si lo nuevo sale por la derecha.
    derecha: bool,
    linea: Option<(Color, f32)>,
    relleno: Option<(Color, f32)>,
    marco: Option<(Color, i32)>,
    /// La última lectura, la primera.
    historia: VecDeque<f64>,
}

/// Ángulos en grados, desde arriba y en el sentido del reloj.
struct Aro {
    centro: (f32, f32),
    radio: f32,
    grueso: f32,
    desde: f32,
    total: f32,
}

/// Cuando va a trozos: lo que ocupa cada uno, y cada cuánto empieza el siguiente.
const TROZO: f32 = 15.0;
const PASO: f32 = 19.0;
/// Lo mismo en las barras: 9 puntos y uno de hueco.
const PASO_BARRA: i32 = 10;

pub struct Tema {
    fondo: RgbImage,
    piezas: Vec<Pieza>,
    /// Bytes de su vídeo de fondo, si lo lleva dentro. Va donde estaría `fondo`, que es una foto de él.
    pub video: Option<u64>,
    /// El archivo de vídeo que pide; vacío si no usa.
    pide_video: String,
    /// Los datos del PC que usa.
    pub vistos: u64,
    /// Nombres de las letras que usa.
    letras: Vec<String>,
    /// Lo que lleva y aún no se sabe mostrar.
    faltan: Vec<&'static str>,
}

/// Si lo que se ve es un tema y no un vídeo de la pantalla.
pub fn es(que: &str) -> bool {
    que.ends_with(EXTENSION)
}

pub fn nombre_corto(que: &str) -> &str {
    que.trim_end_matches(EXTENSION)
}

fn temas() -> PathBuf {
    carpeta().join("temas")
}

pub fn archivo(nombre: &str) -> PathBuf {
    temas().join(nombre)
}

/// Los que se han añadido, por orden alfabético.
pub fn lista() -> Vec<String> {
    let archivos = std::fs::read_dir(temas()).into_iter().flatten().flatten();
    let mut t: Vec<_> = archivos.filter_map(|a| a.file_name().into_string().ok()).filter(|n| es(n)).collect();
    t.sort();
    t
}

/// Borra la copia del programa; el archivo original no se toca.
pub fn borrar(nombre: &str) -> io::Result<()> {
    std::fs::remove_file(temas().join(nombre))
}

fn dato(nombre: &str) -> Option<u32> {
    Some(match nombre {
        "CPULOAD" => medidas::CPU,
        "CPUTEMP" => medidas::CPU_TEMP,
        "CPUCLOCK" => medidas::CPU_GHZ,
        "CPUPWR" => medidas::CPU_W,
        "GPULOAD" => medidas::GPU,
        "GPUTEMP" => medidas::GPU_TEMP,
        "GPUCLOCK" => medidas::GPU_GHZ,
        "GPUPWR" => medidas::GPU_W,
        "GPUFAN" => medidas::GPU_VUELTAS,
        "CPUFAN" => medidas::CPU_VENT,
        "WATERPUMP" => medidas::BOMBA,
        "RAM" => medidas::RAM_MB,
        "RAMVALID" => medidas::RAM_LIBRE,
        "RAM_GB" => medidas::RAM_GB,
        "GPURAM" => medidas::VRAM_MB,
        "CPUVOLTAGE" => medidas::CPU_V,
        "GPUVOLTAGE" => medidas::GPU_V,
        // shortcut: dicen qué número de disco, pero se da siempre el de Windows; mirarlo si alguien echa en falta otro
        "HDDTEMP" => medidas::DISCO_TEMP,
        "GPURAMLOAD" => medidas::VRAM,
        "RAMLOAD" => medidas::RAM,
        "DOWNDSPEED" => medidas::BAJADA,
        "UPSPEED" => medidas::SUBIDA,
        "Volume" => medidas::VOLUMEN,
        "Weather" => medidas::TIEMPO,
        _ => return None,
    })
}

/// El dato que muestra un elemento.
fn dato_de(a: &Archivo, m: &Valor) -> Option<u32> {
    match a.texto(m, "DataName") {
        "DRVLOAD" => {
            let letra = a.texto(m, "SubName").bytes().next().filter(u8::is_ascii_uppercase).unwrap_or(b'C');
            Some(medidas::DISCOS + (letra - b'A') as u32)
        }
        // shortcut: dice qué número de disco, pero se da siempre C:, como con HDDTEMP
        "HDDUSED" => Some(medidas::DISCOS + 2),
        n => dato(n),
    }
}

fn color(a: &Archivo, v: &Valor) -> Option<Color> {
    let n = if a.num(v, "state") as u32 & 1 == 1 {
        *CON_NOMBRE.get((a.num(v, "knownColor") as usize).checked_sub(28)?)?
    } else {
        a.num(v, "value") as u32
    };
    Some(Rgb([(n >> 16) as u8, (n >> 8) as u8, n as u8]))
}

/// El color y lo que tapa, de 0 a 1.
fn con_alfa(a: &Archivo, v: &Valor) -> Option<(Color, f32)> {
    let con_nombre = a.num(v, "state") as u32 & 1 == 1;
    let alfa = if con_nombre { 1.0 } else { (a.num(v, "value") as u32 >> 24) as f32 / 255.0 };
    color(a, v).map(|c| (c, alfa)).filter(|c| c.1 > 0.0)
}

/// En la unidad del original: MHz y KB/s.
fn en_original(id: u32, v: f64) -> f64 {
    match id {
        medidas::CPU_GHZ | medidas::GPU_GHZ => v * 1e3,
        medidas::BAJADA | medidas::SUBIDA => v / 1e3,
        _ => v,
    }
}

/// Como el original: sin decimales y con la unidad pegada.
fn escrito(d: Option<&Dato>, id: u32, unidad: bool) -> String {
    let Some((d, v)) = d.and_then(|d| Some((d, d.valor?))) else { return "--".into() };
    let (v, u) = match id {
        medidas::CPU_GHZ | medidas::GPU_GHZ => (en_original(id, v), "M"),
        medidas::RAM_MB | medidas::RAM_LIBRE | medidas::VRAM_MB => (v, "M"),
        medidas::RAM_GB => return format!("{v:.1}{}", if unidad { "G" } else { "" }),
        medidas::CPU_V | medidas::GPU_V => return format!("{v:.2}{}", if unidad { "V" } else { "" }),
        medidas::CPU_VENT | medidas::GPU_VUELTAS | medidas::BOMBA => (v, "R"),
        medidas::CPU_TEMP | medidas::GPU_TEMP | medidas::DISCO_TEMP => (v, "°"),
        medidas::CPU_W | medidas::GPU_W => (v, "W"),
        medidas::TIEMPO => {
            let mut cielo = d.nombre.to_lowercase();
            cielo.get_mut(..1).map(str::make_ascii_uppercase); // ninguno empieza con acento
            return format!("{cielo}  {v:.0}°");
        }
        medidas::BAJADA | medidas::SUBIDA if unidad && v >= 999_500.0 => return format!("{:.1}MB/s", v / 1e6),
        medidas::BAJADA | medidas::SUBIDA => (en_original(id, v), "KB/s"),
        _ => (v, "%"),
    };
    format!("{v:.0}{}", if unidad { u } else { "" })
}

fn texto(que: &Que, ahora: &SYSTEMTIME, datos: &[Dato]) -> String {
    match que {
        Que::Fijo(t) => t.clone(),
        Que::Dato(id, unidad) => escrito(datos.iter().find(|d| d.id == *id), *id, *unidad),
        Que::Hora(true) => format!("{:02}:{:02}:{:02}", ahora.wHour, ahora.wMinute, ahora.wSecond),
        Que::Hora(false) => format!("{:02}:{:02}", ahora.wHour, ahora.wMinute),
        Que::Fecha(partes) => match partes.as_str() {
            "Y" => format!("{}", ahora.wYear),
            "M" => format!("{:02}", ahora.wMonth),
            "D" => format!("{:02}", ahora.wDay),
            _ => format!("{}-{:02}-{:02}", ahora.wYear, ahora.wMonth, ahora.wDay),
        },
        Que::Dia => crate::dias()[ahora.wDayOfWeek as usize % 7].chars().take(3).collect(),
        Que::Falta => "--".into(),
    }
}

/// Lo que va detrás del tema: nombre y sitio en el archivo. Si está cortado, lo que se entienda.
fn paquete(a: &Archivo) -> Vec<(String, Range<usize>)> {
    let mut cosas = Vec::new();
    let Some(mut p) = a.bytes[a.fin..].starts_with(MARCA).then_some(a.fin + MARCA.len()) else { return cosas };
    let mut trozo = |n: usize| {
        let r = p..p.checked_add(n).filter(|f| *f <= a.bytes.len())?;
        p = r.end;
        Some(r)
    };
    let mut una = || {
        let largo = a.bytes[trozo(1)?][0] as usize;
        let nombre = String::from_utf8_lossy(&a.bytes[trozo(largo)?]).into_owned();
        let largo = u64::from_le_bytes(a.bytes[trozo(8)?].try_into().ok()?);
        Some((nombre, trozo(usize::try_from(largo).ok()?)?))
    };
    while let Some(c) = una() {
        cosas.push(c);
    }
    cosas
}

fn empaquetar(archivo: &mut Vec<u8>, nombre: &str, contenido: &[u8]) {
    let n = nombre.len().min(255);
    archivo.push(n as u8);
    archivo.extend_from_slice(&nombre.as_bytes()[..n]);
    archivo.extend_from_slice(&(contenido.len() as u64).to_le_bytes());
    archivo.extend_from_slice(contenido);
}

/// Bahnschrift es una sola letra que cambia de grueso: Windows llama a cada uno de una forma, pero no hay un archivo para cada uno.
fn grueso(nombre: &str) -> Option<f32> {
    match nombre.strip_prefix("Bahnschrift ")? {
        "Light" => Some(300.0),
        "SemiLight" => Some(350.0),
        "SemiBold" => Some(600.0),
        "Bold" => Some(700.0),
        _ => None,
    }
}

/// La letra y a qué distancia de arriba pone Windows la línea base, que no siempre es la que dice ab_glyph.
fn abrir_letra(a: &Archivo, paquete: &[(String, Range<usize>)], nombre: &str, tam: f32) -> Option<(Letra, f32)> {
    paquete.iter().find_map(|(n, r)| {
        let dentro = &a.bytes[r.clone()];
        let bytes = if n.strip_prefix(LETRA) == Some(nombre) {
            dentro.to_vec()
        } else if n.strip_prefix(DE_WINDOWS) == Some(nombre) {
            std::fs::read(buscar_en(&de_windows(), std::str::from_utf8(dentro).ok()?)?).ok()?
        } else {
            return None;
        };
        let f = ttf_parser::Face::parse(&bytes, 0).ok()?;
        let sube = f.tables().os2.map(|o| o.windows_ascender() as f32 * tam / f.units_per_em() as f32);
        let l = letra(bytes, tam).ok()?;
        let sube = sube.unwrap_or(l.ascent());
        Some((l, sube))
    })
}

fn mal() -> io::Error {
    io::Error::other(tr("Este archivo no es un tema o está dañado", "This file is not a theme or is damaged"))
}

/// Si es un vídeo que subió un tema.
pub fn es_de_tema(ruta: &str) -> bool {
    ruta.rsplit('/').next().is_some_and(|n| n.starts_with(EN_PANTALLA))
}

impl Tema {
    pub fn abrir(nombre: &str) -> io::Result<Self> {
        Tema::leer(&Tema::archivo(std::fs::read(temas().join(nombre))?)?)
    }

    fn archivo(bytes: Vec<u8>) -> io::Result<Archivo> {
        Archivo::leer(bytes).ok_or_else(mal)
    }

    /// Nombre de su vídeo en la pantalla, sin carpeta. Lleva el tamaño: si cambia el vídeo, cambia el nombre.
    pub fn en_pantalla(&self, nombre: &str) -> Option<String> {
        Some(format!("{EN_PANTALLA}{}_{}", nombre_seguro(Path::new(nombre)), self.video?))
    }

    /// Copia fuera del tema su vídeo.
    pub fn sacar_video(nombre: &str, destino: &Path) -> io::Result<()> {
        let a = Tema::archivo(std::fs::read(temas().join(nombre))?)?;
        let video = paquete(&a).into_iter().find(|c| c.0 == VIDEO).ok_or_else(mal)?.1;
        std::fs::write(destino, &a.bytes[video])
    }

    fn leer(a: &Archivo) -> io::Result<Self> {
        let r = a.raiz();
        let (w, h) = (a.num(r, "width") as u32, a.num(r, "height") as u32);
        if a.texto(r, "$") != "UsbMonitorL.Theme" {
            return Err(mal());
        }
        if (w, h) != (ANCHO, ALTO) && (w, h) != (ALTO, ANCHO) {
            return Err(io::Error::other(trf!("Este tema es para otra pantalla ({w}x{h})", "This theme is for another screen ({w}x{h})")));
        }
        let cosas = paquete(a);
        let mut t = Tema {
            fondo: RgbImage::new(w, h),
            video: cosas.iter().find(|c| c.0 == VIDEO).map(|c| c.1.len() as u64),
            pide_video: a.texto(r, "videoPath").rsplit(['/', '\\']).next().unwrap_or_default().into(),
            piezas: Vec::new(),
            vistos: 0,
            letras: Vec::new(),
            faltan: Vec::new(),
        };
        let mut foto = !t.pide_video.is_empty(); // aún no ha salido la del vídeo
        for e in a.lista(a.campo(a.campo(a.campo(r, "GraphList"), "items"), "items")) {
            if a.num(e, "hide") != 0.0 {
                continue;
            }
            match a.texto(e, "$").trim_start_matches("UsbMonitorL.") {
                "GraphImage" => t.imagen(a, e, &mut foto),
                // la foto del vídeo; el vídeo ya se mueve solo
                "GraphAnimation" if foto => t.imagen(a, e, &mut foto),
                "GraphItem" => t.escrito(a, &cosas, e)?,
                "GraphStatuBar" => t.barra(a, e),
                "GraphArchBar" => t.arco(a, e),
                "GraphClock" => t.aguja(a, e),
                "GraphLine" => t.grafica(a, e),
                "GraphAnimation" => t.falta(tr("animaciones", "animations")),
                _ => t.falta(tr("otros elementos", "other elements")),
            }
        }
        Ok(t)
    }

    fn falta(&mut self, que: &'static str) {
        if !self.faltan.contains(&que) {
            self.faltan.push(que);
        }
    }

    fn sitio(a: &Archivo, e: &Valor) -> (i32, i32) {
        (a.num(e, "posX").clamp(-9e3, 9e3) as i32, a.num(e, "posY").clamp(-9e3, 9e3) as i32)
    }

    fn imagen(&mut self, a: &Archivo, e: &Valor, foto: &mut bool) {
        let Valor::Bytes(b) = a.campo(a.campo(e, "bitmap"), "Data") else { return };
        let Ok(img) = image::load_from_memory(&a.bytes[b.clone()]) else {
            return self.falta(tr("alguna imagen", "some image"));
        };
        let (img, (x, y)) = (img.into_rgba8(), Tema::sitio(a, e));
        // con vídeo, la imagen que lo taparía entero es una foto de él
        let tapa = || img.pixels().filter(|p| p[3] == 255).count() * 100 >= self.fondo.pixels().len() * 98;
        let es_foto = *foto && self.piezas.is_empty() && tapa();
        if es_foto || (self.pide_video.is_empty() && self.piezas.is_empty()) {
            *foto = false;
            return poner(&mut self.fondo, &img, x as i64, y as i64); // no cambia: se dibuja una sola vez
        }
        // solo lo que se ve: suelen ser del tamaño de la pantalla y casi vacías
        let llenos = img.enumerate_pixels().filter(|p| p.2[3] > 0);
        let Some((x0, y0, x1, y1)) = llenos.fold(None, |r, (x, y, _)| {
            let (a, b, c, d) = r.unwrap_or((x, y, x, y));
            Some((a.min(x), b.min(y), c.max(x), d.max(y)))
        }) else { return };
        let corte = imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
        self.piezas.push(Pieza::Imagen(corte, x as i64 + x0 as i64, y as i64 + y0 as i64));
    }

    fn escrito(&mut self, a: &Archivo, cosas: &[(String, Range<usize>)], e: &Valor) -> io::Result<()> {
        let (m, f) = (a.campo(e, "m_data"), a.campo(e, "fontConfig"));
        let id = dato_de(a, m);
        let que = match a.texto(m, "DataName") {
            "StaticText" => Que::Fijo(a.texto(m, "ValueWithUnit").chars().take(200).collect()),
            "TIME" => Que::Hora(a.texto(m, "SubName").ends_with('s')),
            "DATE" => Que::Fecha(a.texto(m, "SubName").into()),
            "DAY" => Que::Dia,
            // no cambian mientras el programa está abierto
            "CPUMODEL" => modelo_cpu().map_or(Que::Falta, Que::Fijo),
            "GPUMODEL" => modelo_gpu().map_or(Que::Falta, Que::Fijo),
            "RAMMODEL" => ram_instalada().map_or(Que::Falta, |g| Que::Fijo(format!("{g}G"))),
            _ => id.map_or(Que::Falta, |id| Que::Dato(id, a.num(m, "ShowUnit") != 0.0)),
        };
        if matches!(que, Que::Falta) {
            self.falta(match a.texto(m, "DataName") {
                "FPS" => tr("los FPS (se ven como «--»)", "FPS (shown as “--”)"),
                _ => tr("algún otro dato (se ve como «--»)", "some other stat (shown as “--”)"),
            });
        }
        self.vistos |= id.map_or(0, |id| 1 << id);
        let nombre = a.texto(f, "name");
        // en puntos, que a 96 por pulgada son 4/3 de punto de pantalla
        let tam = a.num(f, "size").clamp(1.0, 1000.0) as f32 * 4.0 / 3.0;
        let (letra, sube) = match abrir_letra(a, cosas, nombre, tam) {
            Some(l) => l,
            None => {
                let mut l = fuente("bahnschrift", tam).map_err(|e| io::Error::other(e.to_string()))?;
                l.font.set_variation(b"wght", grueso(nombre).unwrap_or(400.0));
                let sube = l.ascent();
                (l, sube)
            }
        };
        if !self.letras.iter().any(|l| l == nombre) {
            self.letras.push(nombre.into());
        }
        let alinear = (a.num(a.campo(f, "alignment"), "index") as f32 / 2.0).clamp(0.0, 1.0);
        let (x, y) = Tema::sitio(a, e);
        // GDI+ deja un sexto del tamaño de la letra a cada lado
        let x = x as f32 + tam / 6.0 * (1.0 - 2.0 * alinear);
        let color = color(a, a.campo(f, "color")).unwrap_or(Rgb([255; 3]));
        self.piezas.push(Pieza::Texto { que, x, y: (y as f32 + sube).floor(), alinear, color, letra: Box::new(letra), negrita: a.num(f, "isBold") != 0.0 });
        Ok(())
    }

    fn barra(&mut self, a: &Archivo, e: &Valor) {
        let dato = dato_de(a, a.campo(e, "m_data"));
        if dato.is_none() {
            self.falta(tr("alguna barra (sale vacía)", "some bar (shown empty)"));
        }
        self.vistos |= dato.map_or(0, |id| 1 << id);
        let entero = |n: &str| a.num(e, n).clamp(0.0, 4e3) as i32;
        let ((x, y), sentido) = (Tema::sitio(a, e), entero("direction") as u8);
        let (w, h) = if sentido < 2 { (entero("width"), entero("height")) } else { (entero("height"), entero("width")) };
        let si = |n: &str| a.num(e, n) != 0.0;
        let detras = color(a, a.campo(e, "BackColor")).filter(|_| !si("trBack"));
        let (fondo, contorno) = if si("fillBack") { (detras, None) } else { (None, detras.filter(|_| entero("lineWidth") > 0)) };
        let frente = color(a, a.campo(e, "FrontColor")).unwrap_or(Rgb([255; 3]));
        let hasta = color(a, a.campo(e, "GradientColor")).filter(|_| si("useGradient"));
        self.piezas.push(Pieza::Barra { dato, zona: [x, y, w, h], sentido, borde: entero("lineWidth"), radio: entero("radius"), color: frente, hasta, trozos: si("useSubsection"), fondo, contorno });
    }

    // shortcut: sin las puntas redondas ni el borde de las versiones nuevas; hacerlo si se abre un tema que los use
    fn arco(&mut self, a: &Archivo, e: &Valor) {
        let dato = dato_de(a, a.campo(e, "m_data"));
        self.vistos |= dato.map_or(0, |id| 1 << id);
        let n = |c: &str| a.num(e, c).clamp(0.0, 4e3) as f32;
        let ((x, y), radio) = (Tema::sitio(a, e), n("diameter") / 2.0);
        // los temas viejos no dicen cuánto da la vuelta: entera
        let total = Some(n("totalAngel")).filter(|t| *t > 0.0).unwrap_or(360.0).min(360.0);
        let aro = Aro { centro: (x as f32 + radio, y as f32 + radio), radio, grueso: n("archWidth"), desde: n("startPer") * 3.6, total };
        let fondo = color(a, a.campo(e, "BackColor")).filter(|_| a.num(e, "trBack") == 0.0);
        let frente = color(a, a.campo(e, "FrontColor")).unwrap_or(Rgb([255; 3]));
        self.piezas.push(Pieza::Arco { dato, aro, trozos: a.num(e, "useBlock") != 0.0, reves: a.num(e, "revert") != 0.0, color: frente, fondo });
    }

    fn aguja(&mut self, a: &Archivo, e: &Valor) {
        let Valor::Bytes(b) = a.campo(a.campo(e, "bitmap"), "Data") else { return };
        let Ok(img) = image::load_from_memory(&a.bytes[b.clone()]) else {
            return self.falta(tr("alguna imagen", "some image"));
        };
        let dato = dato_de(a, a.campo(e, "m_data"));
        self.vistos |= dato.map_or(0, |id| 1 << id);
        let (n, (x, y)) = (|c: &str| a.num(e, c).clamp(-9e3, 9e3) as f32, Tema::sitio(a, e));
        self.piezas.push(Pieza::Aguja { dato, img: img.into_rgba8(), centro: (n("centerX"), n("centerY")), sitio: (x as f32, y as f32), desde: n("angle"), total: n("endAngle") });
    }

    fn grafica(&mut self, a: &Archivo, e: &Valor) {
        let dato = dato_de(a, a.campo(e, "m_data"));
        self.vistos |= dato.map_or(0, |id| 1 << id);
        let ((x, y), n) = (Tema::sitio(a, e), |c: &str| a.num(e, c).clamp(0.0, 4e3) as i32);
        self.piezas.push(Pieza::Grafica(Grafica {
            dato,
            zona: [x, y, n("width"), n("height")],
            paso: n("columnWidth").max(1),
            maximo: a.num(e, "maxValue").max(1.0),
            derecha: a.num(e, "rollDirection") != 0.0,
            linea: con_alfa(a, a.campo(e, "LineColor")).map(|c| (c.0, n("lineWidth") as f32)),
            relleno: con_alfa(a, a.campo(e, "FillColor")),
            marco: con_alfa(a, a.campo(e, "BorderColor")).map(|c| (c.0, n("borderWidth"))).filter(|m| m.1 > 0),
            historia: VecDeque::new(),
        }));
    }

    /// Añade una lectura a las gráficas.
    pub fn apuntar(&mut self, datos: &[Dato]) {
        for p in &mut self.piezas {
            if let Pieza::Grafica(g) = p {
                let v = datos.iter().find(|d| Some(d.id) == g.dato).and_then(|d| d.valor);
                g.historia.push_front(g.dato.zip(v).map_or(0.0, |(id, v)| en_original(id, v)));
                g.historia.truncate((g.zona[2] / g.paso) as usize + 2);
            }
        }
    }

    /// Llena las gráficas con algo inventado, para la vista previa.
    pub fn inventar(&mut self) {
        for p in &mut self.piezas {
            if let Pieza::Grafica(g) = p {
                let onda = |i: i32| 0.45 + 0.2 * (i as f64 * 0.35).sin() + 0.15 * (i as f64 * 0.9).sin();
                g.historia = (0..g.zona[2] / g.paso + 2).map(|i| g.maximo * onda(i)).collect();
            }
        }
    }

    pub fn tumbado(&self) -> bool {
        self.fondo.width() > self.fondo.height()
    }

    /// La postura más parecida en la que cabe: un tema horizontal no se puede poner de pie.
    pub fn giro(&self, giro: u8) -> u8 {
        if (giro % 2 == 0) == self.tumbado() { giro } else { giro ^ 1 }
    }

    /// El giro con el que está hecho su vídeo, como `Diseno::archivo`.
    pub fn giro_del_video(&self) -> u8 {
        if self.tumbado() { 0 } else { 3 }
    }

    /// Tal como se mira.
    pub fn dibujar(&self, ahora: &SYSTEMTIME, datos: &[Dato]) -> RgbImage {
        self.sobre(self.fondo.clone(), ahora, datos)
    }

    /// Solo lo que va encima del vídeo, con su transparencia: sale de comparar cómo queda sobre negro y sobre blanco.
    pub fn encima(&self, ahora: &SYSTEMTIME, datos: &[Dato]) -> RgbaImage {
        let (w, h) = self.fondo.dimensions();
        let en = |v: u8| self.sobre(RgbImage::from_pixel(w, h, Rgb([v; 3])), ahora, datos);
        let (negro, blanco) = (en(0), en(255));
        RgbaImage::from_fn(w, h, |x, y| {
            let (n, b) = (negro.get_pixel(x, y), blanco.get_pixel(x, y));
            let a = 255 - (0..3).map(|i| b[i].saturating_sub(n[i])).min().unwrap_or(0);
            let c = |i: usize| (n[i] as u32 * 255 / (a as u32).max(1)).min(255) as u8;
            Rgba([c(0), c(1), c(2), a])
        })
    }

    fn sobre(&self, mut img: RgbImage, ahora: &SYSTEMTIME, datos: &[Dato]) -> RgbImage {
        for p in &self.piezas {
            match p {
                Pieza::Imagen(i, x, y) => poner(&mut img, i, *x, *y),
                Pieza::Texto { que, x, y, alinear, color, letra, negrita } => {
                    let t = texto(que, ahora, datos);
                    escribir(&mut img, (*x, *alinear), (*y, Y::Base), &t, *color, letra);
                    if *negrita {
                        // como Windows si la letra no la trae: la misma, un poco corrida
                        escribir(&mut img, (x + letra.height() / 48.0, *alinear), (*y, Y::Base), &t, *color, letra);
                    }
                }
                Pieza::Barra { dato, zona: [x, y, w, h], sentido, borde, radio, color, hasta, trozos, fondo, contorno } => {
                    if let Some(f) = fondo {
                        caja(&mut img, [x - borde, y - borde, w + 2 * borde, h + 2 * borde], *radio, *f);
                    }
                    let d = datos.iter().find(|d| Some(d.id) == *dato);
                    let parte = d.and_then(|d| d.parte).unwrap_or(0.0).clamp(0.0, 1.0);
                    let parte = if *radio > 0 && parte > 0.0 { parte.max(0.08) } else { parte }; // para que quepan las esquinas
                    let (lw, lh) = ((*w as f64 * parte) as i32, (*h as f64 * parte) as i32);
                    let lleno = match sentido {
                        0 => [*x, *y, lw, *h],
                        1 => [x + w - lw, *y, lw, *h],
                        2 => [*x, *y, *w, lh],
                        _ => [*x, y + h - lh, *w, lh],
                    };
                    let [lx, ly, lw, lh] = lleno;
                    if *trozos {
                        for i in (0..if *sentido < 2 { lw } else { lh }).step_by(PASO_BARRA as usize) {
                            let (n, m) = ((PASO_BARRA - 1).min(lw - i), (PASO_BARRA - 1).min(lh - i));
                            let trozo = match sentido {
                                0 => [lx + i, ly, n, lh],
                                1 => [lx + lw - i - n, ly, n, lh],
                                2 => [lx, ly + i, lw, m],
                                _ => [lx, ly + lh - i - m, lw, m],
                            };
                            caja(&mut img, trozo, 0, *color);
                        }
                    } else if let Some(hasta) = hasta {
                        let tono = |px, py| {
                            let t = if *sentido < 2 { (py - ly) as f32 / lh as f32 } else { (px - lx) as f32 / lw as f32 };
                            Rgb([0, 1, 2].map(|c| (color[c] as f32 + (hasta[c] as f32 - color[c] as f32) * t).round() as u8))
                        };
                        caja_con(&mut img, lleno, *radio, tono);
                    } else {
                        caja(&mut img, lleno, *radio, *color);
                    }
                    if let Some(c) = contorno {
                        marco(&mut img, [*x, *y, *w, *h], *borde, *c);
                    }
                }
                Pieza::Arco { dato, aro, trozos, reves, color, fondo } => {
                    if let Some(f) = fondo {
                        arco(&mut img, aro, &[(0.0, aro.total)], *f);
                    }
                    let d = datos.iter().find(|d| Some(d.id) == *dato);
                    let parte = d.and_then(|d| d.parte).unwrap_or(0.0).clamp(0.0, 1.0);
                    let lleno = llenos(aro.total, parte as f32, *trozos, *reves);
                    arco(&mut img, aro, &lleno, *color);
                }
                Pieza::Aguja { dato, img: i, centro, sitio, desde, total } => {
                    let d = datos.iter().find(|d| Some(d.id) == *dato);
                    let parte = d.and_then(|d| d.parte).unwrap_or(0.0).clamp(0.0, 1.0);
                    girada(&mut img, i, *centro, *sitio, desde + total * parte as f32);
                }
                Pieza::Grafica(g) => g.pintar(&mut img),
            }
        }
        img
    }
}

fn poner(img: &mut RgbImage, encima: &RgbaImage, x: i64, y: i64) {
    for (px, py, Rgba([r, g, b, a])) in encima.enumerate_pixels() {
        mezclar(img, (x + px as i64) as i32, (y + py as i64) as i32, Rgb([*r, *g, *b]), *a as f32 / 255.0);
    }
}

impl Grafica {
    fn pintar(&self, img: &mut RgbImage) {
        let [x, y, w, h] = self.zona;
        let alto = |i: usize| self.historia.get(i).map(|v| h as f32 * (1.0 - (v / self.maximo).clamp(0.0, 1.0) as f32));
        // a esa distancia de lo más nuevo
        let en = |lejos: i32| {
            let (i, parte) = ((lejos / self.paso) as usize, (lejos % self.paso) as f32 / self.paso as f32);
            let a = alto(i)?;
            Some(if parte > 0.0 { a + (alto(i + 1)? - a) * parte } else { a })
        };
        for c in 0..w {
            let (Some(a), Some(b)) = (en(c), en(c + 1)) else { break };
            let px = if self.derecha { x + w - 1 - c } else { x + c };
            let mut tramo = |desde: f32, hasta: f32, (color, tapa): (Color, f32)| {
                for f in desde.floor() as i32..hasta.ceil() as i32 {
                    let cubre = hasta.min(f as f32 + 1.0) - desde.max(f as f32);
                    mezclar(img, px, y + f, color, cubre * tapa);
                }
            };
            if let Some(r) = self.relleno {
                tramo((a + b) / 2.0, h as f32, r);
            }
            if let Some((color, grueso)) = self.linea {
                tramo(a.min(b) - grueso / 2.0, a.max(b) + grueso / 2.0, (color, 1.0));
            }
        }
        if let Some((color, g)) = self.marco {
            for lado in [[x, y, w, g], [x, y + h, w + g, g], [x, y, g, h], [x + w, y, g, h]] {
                caja(img, lado, 0, color);
            }
        }
    }
}

/// Pone una imagen girada alrededor de `centro`. `sitio` es su esquina sin girar, contando desde él.
fn girada(img: &mut RgbImage, i: &RgbaImage, (cx, cy): (f32, f32), (sx, sy): (f32, f32), grados: f32) {
    let (sen, cos) = grados.to_radians().sin_cos();
    let (w, h) = (i.width() as f32, i.height() as f32);
    let esquinas = [(sx, sy), (sx + w, sy), (sx, sy + h), (sx + w, sy + h)].map(|(x, y)| (cx + x * cos - y * sen, cy + x * sen + y * cos));
    let tramo = |v: [f32; 4], largo: u32| {
        let (a, b) = v.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        (a - 1.0).max(0.0) as i32..((b + 2.0).max(0.0) as i32).min(largo as i32)
    };
    let (xs, ys) = (tramo(esquinas.map(|e| e.0), img.width()), tramo(esquinas.map(|e| e.1), img.height()));
    for (x, y) in ys.flat_map(|y| xs.clone().map(move |x| (x, y))) {
        let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
        let (u, v) = (dx * cos + dy * sen - sx - 0.5, dy * cos - dx * sen - sy - 0.5);
        // entre los cuatro puntos más cercanos, cada uno con lo que pesa y lo que tapa
        let (mut suma, mut tapa) = ([0.0; 3], 0.0);
        for (px, py) in [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| (u.floor() as i64 + a, v.floor() as i64 + b)) {
            let (Ok(ix), Ok(iy)) = (u32::try_from(px), u32::try_from(py)) else { continue };
            if let Some(p) = i.get_pixel_checked(ix, iy) {
                let peso = (1.0 - (u - px as f32).abs()) * (1.0 - (v - py as f32).abs()) * p[3] as f32 / 255.0;
                (0..3).for_each(|c| suma[c] += p[c] as f32 * peso);
                tapa += peso;
            }
        }
        if tapa > 0.0 {
            mezclar(img, x, y, Rgb(suma.map(|c| (c / tapa).round() as u8)), tapa);
        }
    }
}

/// x, y, ancho y alto, con las esquinas redondeadas.
fn caja(img: &mut RgbImage, zona: [i32; 4], radio: i32, color: Color) {
    caja_con(img, zona, radio, |_, _| color);
}

/// Una raya de `borde` puntos a cada lado del filo, como la pinta Windows: su centro cae en el centro de un punto.
fn marco(img: &mut RgbImage, [x, y, w, h]: [i32; 4], borde: i32, color: Color) {
    for py in (y - borde).max(0)..(y + h + borde + 1).min(img.height() as i32) {
        for px in (x - borde).max(0)..(x + w + borde + 1).min(img.width() as i32) {
            // hacia dentro es negativo
            let lejos = (x - px).max(px - x - w).max(y - py).max(py - y - h);
            mezclar(img, px, py, color, borde as f32 + 0.5 - lejos.abs() as f32);
        }
    }
}

fn caja_con(img: &mut RgbImage, [x, y, w, h]: [i32; 4], radio: i32, color: impl Fn(i32, i32) -> Color) {
    let r = radio.min(w / 2).min(h / 2) as f32;
    for py in y.max(0)..(y + h).min(img.height() as i32) {
        for px in x.max(0)..(x + w).min(img.width() as i32) {
            let (cx, cy) = ((px - x) as f32 + 0.5, (py - y) as f32 + 0.5);
            let lejos = (cx - cx.clamp(r, w as f32 - r)).hypot(cy - cy.clamp(r, h as f32 - r));
            mezclar(img, px, py, color(px, py), if r > 0.0 { r + 0.5 - lejos } else { 1.0 });
        }
    }
}

/// De dónde a dónde se pinta un arco, contando desde su principio. Un trozo sale entero si se llega a su mitad.
fn llenos(total: f32, parte: f32, trozos: bool, reves: bool) -> Vec<(f32, f32)> {
    let hasta = total * parte;
    let todos: Vec<_> = if trozos {
        let desde = (0..).map(|i| i as f32 * PASO).take_while(|d| *d < total);
        desde.map(|d| (d, (d + TROZO).min(total))).filter(|(a, b)| (a + b) / 2.0 <= hasta).collect()
    } else if hasta > 0.0 {
        vec![(0.0, hasta)]
    } else {
        Vec::new()
    };
    if reves { todos.into_iter().map(|(a, b)| (total - b, total - a)).collect() } else { todos }
}

fn arco(img: &mut RgbImage, aro: &Aro, partes: &[(f32, f32)], color: Color) {
    let ((cx, cy), fuera) = (aro.centro, aro.radio + aro.grueso / 2.0 + 1.0);
    let tramo = |c: f32, largo: u32| ((c - fuera).max(0.0) as i32, ((c + fuera).max(0.0) as i32 + 1).min(largo as i32));
    let ((x0, x1), (y0, y1)) = (tramo(cx, img.width()), tramo(cy, img.height()));
    for (x, y) in (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))) {
        let (dx, dy) = (x as f32 - cx, y as f32 - cy); // para Windows, el centro del punto es la coordenada entera
        let lejos = dx.hypot(dy);
        let ancho = aro.grueso / 2.0 + 0.5 - (lejos - aro.radio).abs();
        if ancho <= 0.0 {
            continue;
        }
        let angulo = (dx.atan2(-dy).to_degrees() - aro.desde).rem_euclid(360.0);
        // con el borde suave: lo que falta hasta el final del trozo, en puntos
        let largo = |&(a, b): &(f32, f32)| if b - a >= 360.0 { 1.0 } else { (angulo - a).min(b - angulo).to_radians() * lejos + 0.5 };
        let dentro = partes.iter().map(largo).fold(0.0, f32::max);
        mezclar(img, x, y, color, ancho.min(1.0) * dentro.min(1.0));
    }
}

/// Si la letra de ese archivo se llama así. Los temas usan el nombre de familia o el completo.
fn se_llama(archivo: &Path, nombre: &str) -> bool {
    let Ok(bytes) = std::fs::read(archivo) else { return false };
    let Ok(f) = ttf_parser::Face::parse(&bytes, 0) else { return false };
    let de = |ids: [u16; 2]| f.names().into_iter().filter(move |n| ids.contains(&n.name_id)).filter_map(|n| n.to_string()).collect::<Vec<_>>();
    let (familias, estilos) = (de([1, 16]), de([2, 17]));
    let juntos = familias.iter().flat_map(|a| estilos.iter().map(move |b| format!("{a} {b}")));
    let normal = nombre.to_lowercase();
    familias.iter().cloned().chain(de([4, 4])).chain(juntos).any(|n| n.to_lowercase() == normal)
}

fn dentro(c: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(c).into_iter().flatten().flatten().map(|a| a.path()).collect()
}

fn de_windows() -> Vec<PathBuf> {
    let del_usuario = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Microsoft/Windows/Fonts"));
    del_usuario.into_iter().chain(["C:/Windows/Fonts".into()]).collect()
}

fn buscar_en(carpetas: &[PathBuf], archivo: &str) -> Option<PathBuf> {
    let solo = Path::new(archivo).file_name()?; // sin salirse de la carpeta
    carpetas.iter().map(|c| c.join(solo)).find(|a| a.is_file())
}

/// Los vídeos de un tema están en la carpeta "video" de al lado de la de temas, repartidos por tamaños.
fn buscar_video(tema: &Path, nombre: &str) -> Option<PathBuf> {
    let cerca = tema.ancestors().skip(1).take(4).flat_map(|c| [c.into(), c.join("video/4801920"), c.join("video")]);
    buscar_en(&cerca.collect::<Vec<_>>(), nombre)
}

/// Si un mp4 ya está como lo reproduce la pantalla: H.264 de 480x1920.
// shortcut: los que no, se dan por perdidos; convertirlos con ffmpeg si aparece algún tema así
fn sirve_en_la_pantalla(mp4: &[u8]) -> bool {
    mp4.windows(32).any(|v| v.starts_with(b"avc1") && v[28..32] == [(ALTO >> 8) as u8, ALTO as u8, (ANCHO >> 8) as u8, ANCHO as u8])
}

/// Busca una letra junto al tema, en las carpetas "fonts" que haya cerca.
fn buscar_letra(tema: &Path, nombre: &str) -> Option<PathBuf> {
    let mut sitios: Vec<PathBuf> = Vec::new();
    for c in tema.ancestors().skip(1).take(5).filter(|c| c.parent().is_some()) {
        sitios.push(c.join("fonts"));
        for d in dentro(c).into_iter().filter(|d| d.is_dir()) {
            sitios.push(d.join("fonts"));
            sitios.extend(dentro(&d).into_iter().filter(|d| d.is_dir()).map(|d| d.join("fonts")));
        }
    }
    letra_en(&sitios, nombre)
}

fn letra_en(sitios: &[PathBuf], nombre: &str) -> Option<PathBuf> {
    let sirve = |a: &PathBuf| a.extension().is_some_and(|e| ["ttf", "otf", "ttc"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    sitios.iter().flat_map(|c| dentro(c)).filter(sirve).find(|a| se_llama(a, nombre))
}

/// Copia al programa el tema con su vídeo y sus letras en un solo archivo. Devuelve su nombre y, si algo no va a salir
/// igual, qué.
pub fn anadir(archivo: &Path) -> io::Result<(String, Option<String>)> {
    let mut a = Tema::archivo(std::fs::read(archivo)?)?;
    let tema = Tema::leer(&a)?;
    let nombre = format!("{}{EXTENSION}", archivo.file_stem().unwrap_or_default().to_string_lossy());
    let mut faltan: Vec<String> = tema.faltan.iter().map(|f| f.to_string()).collect();
    // si ya lo trae todo dentro, se queda como está
    if paquete(&a).is_empty() {
        let mut nuevo = a.bytes[..a.fin].to_vec();
        nuevo.extend_from_slice(MARCA);
        for l in &tema.letras {
            if let Some(cerca) = buscar_letra(archivo, l) {
                empaquetar(&mut nuevo, &format!("{LETRA}{l}"), &std::fs::read(cerca)?);
            } else if let Some(n) = letra_en(&de_windows(), l).and_then(|w| w.file_name()?.to_str().map(String::from)) {
                empaquetar(&mut nuevo, &format!("{DE_WINDOWS}{l}"), n.as_bytes());
            }
        }
        if !tema.pide_video.is_empty() {
            let v = &tema.pide_video;
            match buscar_video(archivo, v).map(std::fs::read).transpose()? {
                Some(mp4) if sirve_en_la_pantalla(&mp4) => empaquetar(&mut nuevo, VIDEO, &mp4),
                Some(_) => faltan.push(trf!("el vídeo de fondo («{v}» no tiene el formato de la pantalla)", "the background video (“{v}” is not in the format of the screen)")),
                None => faltan.push(trf!("el vídeo de fondo (no encuentro «{v}»)", "the background video (“{v}” not found)")),
            }
        }
        a = Tema::archivo(nuevo)?;
    }
    let cosas = paquete(&a);
    for l in tema.letras.iter().filter(|l| grueso(l).is_none() && abrir_letra(&a, &cosas, l, 10.0).is_none()) {
        faltan.push(trf!("la letra «{l}» (se usa otra)", "the font “{l}” (another one is used)"));
    }
    std::fs::create_dir_all(temas())?;
    std::fs::write(temas().join(&nombre), &a.bytes)?;
    Ok((nombre, (!faltan.is_empty()).then(|| faltan.join(", "))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valores_y_posturas() {
        let d = |id, v| Dato { id, valor: Some(v), nombre: String::new(), texto: String::new(), parte: None, alerta: false };
        let ver = |id, v, unidad| escrito(Some(&d(id, v)), id, unidad);
        assert_eq!(ver(medidas::CPU_GHZ, 3.16, true), "3160M");
        assert_eq!(ver(medidas::CPU_TEMP, 61.2, true), "61°");
        assert_eq!((ver(medidas::CPU_V, 0.525, true), ver(medidas::RAM_GB, 13.64, true)), ("0.53V".into(), "13.6G".into()));
        assert_eq!((ver(medidas::RAM_MB, 14229.3, true), ver(medidas::CPU_VENT, 0.0, true)), ("14229M".into(), "0R".into()));
        assert_eq!(ver(medidas::GPU, 48.0, false), "48");
        assert_eq!((ver(medidas::BAJADA, 0.0, true), ver(medidas::BAJADA, 5.4e6, true)), ("0KB/s".into(), "5.4MB/s".into()));
        assert_eq!(escrito(None, medidas::CPU, true), "--");
        let t = |w, h| Tema { fondo: RgbImage::new(w, h), piezas: vec![], video: None, pide_video: String::new(), vistos: 0, letras: vec![], faltan: vec![] };
        assert_eq!([0, 1, 2, 3].map(|g| t(ANCHO, ALTO).giro(g)), [0, 0, 2, 2]);
        assert_eq!([0, 1, 2, 3].map(|g| t(ALTO, ANCHO).giro(g)), [1, 1, 3, 3]);
        assert!(Tema::archivo(b"no es un tema".to_vec()).is_err());
        // sobre un vídeo: lo vacío no lo tapa, y a medias se nota
        let mut x = t(ANCHO, ALTO);
        x.piezas.push(Pieza::Imagen(RgbaImage::from_fn(2, 1, |x, _| Rgba([200, 100, 0, [255, 128][x as usize]])), 5, 5));
        let e = x.encima(&SYSTEMTIME::default(), &[]);
        assert_eq!((e.get_pixel(0, 0)[3], e.get_pixel(5, 5)), (0, &Rgba([200, 100, 0, 255])));
        assert!(e.get_pixel(6, 5)[3].abs_diff(128) < 2 && e.get_pixel(6, 5)[0].abs_diff(200) < 3);
    }

    #[test]
    fn arcos() {
        assert_eq!(llenos(360.0, 0.25, false, false), [(0.0, 90.0)]);
        assert_eq!(llenos(360.0, 0.25, false, true), [(270.0, 360.0)]);
        assert_eq!(llenos(360.0, 0.08, true, false), [(0.0, 15.0), (19.0, 34.0)]);
        assert_eq!(llenos(360.0, 1.0, true, false).len(), 19);
        assert!(llenos(360.0, 0.0, false, false).is_empty() && llenos(360.0, 0.0, true, false).is_empty());
        let mut img = RgbImage::new(100, 100);
        let aro = Aro { centro: (50.0, 50.0), radio: 40.0, grueso: 6.0, desde: 0.0, total: 360.0 };
        arco(&mut img, &aro, &[(0.0, 90.0)], Rgb([255; 3])); // de arriba a la derecha
        let en = |x, y| img.get_pixel(x, y)[0];
        assert_eq!((en(78, 21), en(21, 21), en(78, 78), en(50, 50)), (255, 0, 0, 0));
        // que se salga de la pantalla no lo cierra
        arco(&mut img, &Aro { centro: (-500.0, 9e3), radio: 4e3, grueso: 4e3, ..aro }, &[(0.0, 360.0)], Rgb([9; 3]));
    }

    #[test]
    fn barras() {
        let (rojo, azul) = (Rgb([200, 0, 0]), Rgb([0, 0, 200]));
        let pintar = |sentido, trozos, hasta, contorno| {
            let barra = Pieza::Barra { dato: Some(1), zona: [10, 10, 40, 40], sentido, borde: 1, radio: 0, color: rojo, hasta, trozos, fondo: None, contorno };
            let t = Tema { fondo: RgbImage::new(60, 60), piezas: vec![barra], video: None, pide_video: String::new(), vistos: 0, letras: vec![], faltan: vec![] };
            t.dibujar(&SYSTEMTIME::default(), &[Dato { id: 1, valor: None, nombre: String::new(), texto: String::new(), parte: Some(0.6), alerta: false }])
        };
        let negro = Rgb([0; 3]);
        // desde cada lado: un trozo entero, el hueco, y el último cortado donde acaba el dato
        for (s, de) in [|k: u32| (10 + k, 30), |k: u32| (49 - k, 30), |k: u32| (30, 10 + k), |k: u32| (30, 49 - k)].into_iter().enumerate() {
            let i = pintar(s as u8, true, None, None);
            let en = |k| *i.get_pixel(de(k).0, de(k).1);
            assert_eq!([0, 8, 9, 10, 23, 24].map(en), [rojo, rojo, negro, rojo, rojo, negro], "sentido {s}");
        }
        let i = pintar(0, false, Some(azul), None);
        assert!(*i.get_pixel(10, 10) == rojo && i.get_pixel(33, 49)[2] > 190 && *i.get_pixel(34, 49) == negro);
        let i = pintar(0, false, None, Some(azul));
        assert_eq!(([49, 50, 51, 52].map(|x| i.get_pixel(x, 30)[2]), i.get_pixel(30, 45)), ([100, 200, 100, 0], &rojo));
    }

    #[test]
    fn agujas_y_graficas() {
        let blanco = Rgb([255; 3]);
        let mut img = RgbImage::new(100, 100);
        // un punto grueso a la izquierda del centro; con un cuarto de vuelta queda arriba
        let punto = RgbaImage::from_pixel(6, 6, Rgba([255; 4]));
        girada(&mut img, &punto, (50.0, 50.0), (-33.0, -3.0), 90.0);
        let en = |i: &RgbImage, x, y| i.get_pixel(x, y)[0];
        assert_eq!((en(&img, 50, 20), en(&img, 20, 50), en(&img, 80, 50), en(&img, 50, 80)), (255, 0, 0, 0));
        girada(&mut img, &punto, (-900.0, 9e3), (0.0, 0.0), 45.0); // fuera no lo cierra

        let mut g = Grafica { dato: None, zona: [10, 10, 40, 20], paso: 10, maximo: 100.0, derecha: true, linea: None, relleno: Some((blanco, 1.0)), marco: None, historia: [100.0, 100.0, 0.0].into() };
        let pintar = |g: &Grafica| {
            let mut i = RgbImage::new(100, 100);
            g.pintar(&mut i);
            i
        };
        let i = pintar(&g);
        assert_eq!((en(&i, 48, 11), en(&i, 32, 11), en(&i, 32, 29), en(&i, 25, 29), en(&i, 48, 30)), (255, 0, 255, 0, 0));
        g.derecha = false;
        assert_eq!((en(&pintar(&g), 11, 11), en(&pintar(&g), 48, 29)), (255, 0));
        (g.historia, g.zona, g.paso) = ([f64::NAN, 1e300].into(), [-9000, -9000, 0, 0], 1);
        pintar(&g);
        // cada lectura entra por delante, en la unidad del tema, y no crecen sin fin
        g = Grafica { dato: Some(medidas::CPU_GHZ), zona: [0, 0, 40, 20], paso: 10, historia: VecDeque::new(), ..g };
        let mut t = Tema { fondo: RgbImage::new(1, 1), piezas: vec![Pieza::Grafica(g)], video: None, pide_video: String::new(), vistos: 0, letras: vec![], faltan: vec![] };
        for v in 1..50 {
            t.apuntar(&[Dato { id: medidas::CPU_GHZ, valor: Some(v as f64), nombre: String::new(), texto: String::new(), parte: None, alerta: false }]);
        }
        let Pieza::Grafica(g) = &t.piezas[0] else { unreachable!() };
        assert_eq!((g.historia.len(), g.historia[0], g.historia[1]), (6, 49_000.0, 48_000.0));
    }

    #[test]
    fn todo_en_un_archivo() {
        let mut bytes = vec![0, 1, 0, 0, 0];
        bytes.extend([255, 255, 255, 255, 1, 0, 0, 0, 0, 0, 0, 0, 11]); // sin objetos
        let fin = bytes.len();
        assert!(paquete(&Archivo::leer(bytes.clone()).unwrap()).is_empty());
        bytes.extend_from_slice(MARCA);
        empaquetar(&mut bytes, "letra:Una", b"abc");
        empaquetar(&mut bytes, VIDEO, b"defg");
        let a = Archivo::leer(bytes.clone()).unwrap();
        let ver: Vec<_> = paquete(&a).into_iter().map(|(n, r)| (n, a.bytes[r].to_vec())).collect();
        assert_eq!(ver, [("letra:Una".to_string(), b"abc".to_vec()), (VIDEO.to_string(), b"defg".to_vec())]);
        for i in fin..bytes.len() {
            assert!(paquete(&Archivo::leer(bytes[..i].to_vec()).unwrap()).len() < 2); // cortado
        }
        let largo = bytes.len() - 4 - 8;
        bytes[largo..largo + 8].fill(255);
        assert_eq!(paquete(&Archivo::leer(bytes).unwrap()).len(), 1);
        assert_eq!(buscar_en(&["C:/Windows/Fonts".into()], "../notepad.exe"), None);
    }

    /// Añade y dibuja los temas de una carpeta. Con otro LOCALAPPDATA, para no tocar los del programa:
    /// LOCALAPPDATA=otra TEMAS=carpeta SALIDA=carpeta cargo test los_de_la_carpeta -- --ignored --nocapture
    #[test]
    #[ignore]
    fn los_de_la_carpeta() {
        let ahora = SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 30, wDayOfWeek: 3, wHour: 20, wMinute: 48, ..Default::default() };
        for a in std::fs::read_dir(std::env::var("TEMAS").unwrap()).unwrap().flatten() {
            let t = std::time::Instant::now();
            let nombre = a.file_name().into_string().unwrap();
            match anadir(&a.path()) {
                Ok((n, faltan)) => {
                    let leido = t.elapsed();
                    let mut x = Tema::abrir(&n).unwrap();
                    x.inventar();
                    if x.video.is_some() {
                        // sobre magenta, para ver qué deja pasar
                        let e = x.encima(&ahora, &medidas::ejemplo(x.vistos));
                        let mut m = RgbImage::from_pixel(e.width(), e.height(), Rgb([255, 0, 255]));
                        poner(&mut m, &e, 0, 0);
                        m.save(Path::new(&std::env::var("SALIDA").unwrap()).join(format!("{n}.encima.png"))).unwrap();
                    }
                    let t = std::time::Instant::now();
                    let img = x.dibujar(&ahora, &medidas::ejemplo(x.vistos));
                    println!("{nombre}: añadir {leido:?}, dibujar {:?}, faltan {}", t.elapsed(), faltan.unwrap_or_default());
                    img.save(Path::new(&std::env::var("SALIDA").unwrap()).join(nombre + ".png")).unwrap();
                }
                Err(e) => println!("{nombre}: {e}"),
            }
        }
    }
}
