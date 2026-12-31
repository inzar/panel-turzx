// SPDX-License-Identifier: GPL-3.0-or-later
//! Los datos del PC que se pueden enseñar, cuáles se han elegido y sus lecturas.
use crate::datos::{Cpu, Radeon, Red, Sensores, disco, discos, fps_rivatuner, iniciar_com, ram, ram_instalada, temperatura_disco, volumen};
use crate::cuadros;
use crate::tiempo::{self, Cielo, Tiempo};
use panel_turzx::idioma::{espanol, tr};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

// El número de cada dato es su bit en lo que se guarda en el PC: no cambiar los que ya hay.
pub const CPU: u32 = 0;
pub const CPU_TEMP: u32 = 1;
pub const CPU_GHZ: u32 = 2;
pub const CPU_W: u32 = 3;
pub const GPU: u32 = 4;
pub const GPU_TEMP: u32 = 5;
pub const GPU_GHZ: u32 = 6;
pub const GPU_W: u32 = 7;
pub const GPU_VENT: u32 = 8;
pub const VRAM: u32 = 9;
pub const RAM: u32 = 10;
pub const BAJADA: u32 = 11;
pub const SUBIDA: u32 = 12;
pub const VOLUMEN: u32 = 13;
/// Los que no están en el catálogo solo salen en los temas. Memorias en MB, ventiladores en vueltas por minuto.
pub const RAM_MB: u32 = 14;
pub const RAM_LIBRE: u32 = 15;
pub const RAM_GB: u32 = 16;
pub const VRAM_MB: u32 = 17;
pub const CPU_V: u32 = 18;
pub const GPU_V: u32 = 19;
pub const CPU_VENT: u32 = 20;
pub const GPU_VUELTAS: u32 = 21;
pub const DISCO_TEMP: u32 = 22;
pub const BOMBA: u32 = 23;
/// Los grados que hace fuera; el nombre del dato es cómo está el cielo. Va en su recuadro o en los temas.
pub const TIEMPO: u32 = 24;
/// No es un dato: si en el recuadro del tiempo sale también mañana.
pub const MANANA: u32 = 25;
pub const FPS: u32 = 26;
/// Más la letra: C: es 34.
pub const DISCOS: u32 = 32;

pub const DE_SERIE: u64 = 1 << CPU | 1 << CPU_TEMP | 1 << GPU | 1 << GPU_TEMP | 1 << RAM;
/// Lo cambia solo el hilo del panel.
pub static VISTOS: AtomicU64 = AtomicU64::new(DE_SERIE);

/// El disco del que se da la temperatura, y el que se ve en los temas que no dicen cuál. 2 es C:.
pub static DISCO: AtomicU32 = AtomicU32::new(2);

pub struct Dato {
    pub id: u32,
    /// None si no se puede leer.
    pub valor: Option<f64>,
    pub nombre: String,
    pub texto: String,
    /// Lo llena que va la barra, de 0 a 1. Sin barra si no hay un máximo con que comparar.
    pub parte: Option<f64>,
    pub alerta: bool,
    /// Solo en TIEMPO.
    pub tiempo: Option<Tiempo>,
}

/// Todos los que hay en este PC, en el orden en que se ven.
pub fn catalogo() -> &'static [u32] {
    static TODOS: OnceLock<Vec<u32>> = OnceLock::new();
    TODOS.get_or_init(|| {
        let mut t = vec![CPU, CPU_TEMP, CPU_GHZ, CPU_W, CPU_V, CPU_VENT, BOMBA, GPU, GPU_TEMP, GPU_GHZ, GPU_W, GPU_V, GPU_VENT, GPU_VUELTAS, VRAM, FPS, RAM, RAM_GB, DISCO_TEMP];
        // shortcut: un disco que se conecte después no sale hasta reiniciar el programa
        t.extend(discos().map(|d| DISCOS + d));
        t.extend([BAJADA, SUBIDA, VOLUMEN]);
        t
    })
}

pub fn esta(vistos: u64, id: u32) -> bool {
    vistos >> id & 1 == 1
}

fn elegidos(vistos: u64) -> impl Iterator<Item = u32> {
    catalogo().iter().copied().chain((RAM_MB..=TIEMPO).filter(|id| !catalogo().contains(id))).filter(move |&id| esta(vistos, id))
}

/// Cuántos se ven y el ancho que necesita cada uno a escala 1.
pub fn hueco(vistos: u64) -> (usize, f64) {
    (elegidos(vistos).count().max(1), if esta(vistos, BAJADA) || esta(vistos, SUBIDA) { 370.0 } else { 312.0 })
}

pub fn letra(id: u32) -> char {
    (b'A' + (id - DISCOS) as u8) as char
}

/// Para el menú.
pub fn etiqueta(id: u32) -> String {
    match id {
        CPU => tr("CPU: uso", "CPU: usage"),
        CPU_TEMP => tr("CPU: temperatura", "CPU: temperature"),
        CPU_GHZ => tr("CPU: frecuencia", "CPU: clock"),
        CPU_W => tr("CPU: consumo", "CPU: power"),
        GPU => tr("Gráfica: uso", "GPU: usage"),
        GPU_TEMP => tr("Gráfica: temperatura", "GPU: temperature"),
        GPU_GHZ => tr("Gráfica: frecuencia", "GPU: clock"),
        GPU_W => tr("Gráfica: consumo", "GPU: power"),
        GPU_VENT => tr("Gráfica: ventilador", "GPU: fan"),
        VRAM => tr("Gráfica: memoria", "GPU: memory"),
        RAM => tr("Memoria RAM", "RAM"),
        CPU_V => tr("CPU: voltaje", "CPU: voltage"),
        CPU_VENT => tr("CPU: ventilador", "CPU: fan"),
        BOMBA => tr("Bomba de agua", "Water pump"),
        GPU_V => tr("Gráfica: voltaje", "GPU: voltage"),
        GPU_VUELTAS => tr("Gráfica: vueltas", "GPU: fan speed"),
        FPS => tr("FPS del juego", "Game FPS"),
        RAM_GB => tr("RAM en GB", "RAM in GB"),
        DISCO_TEMP => tr("Disco: temperatura", "Disk: temperature"),
        BAJADA => tr("Internet: bajada", "Network: download"),
        SUBIDA => tr("Internet: subida", "Network: upload"),
        VOLUMEN => tr("Volumen", "Volume"),
        _ => return format!("{} {}:", tr("Disco", "Disk"), letra(id)),
    }
    .into()
}

/// Por debajo de 1 GHz, en MHz: la gráfica en reposo baja a unos 20.
fn hercios(ghz: f64) -> String {
    if ghz < 0.9995 { format!("{:.0} MHz", ghz * 1e3) } else { decimal(ghz, "GHz") }
}

fn decimal(v: f64, unidad: &str) -> String {
    let t = format!("{v:.1} {unidad}");
    if espanol() { t.replace('.', ",") } else { t }
}

fn dato(id: u32, valor: Option<f64>) -> Dato {
    // nombre, unidad, máximo de la barra y valor desde el que avisa
    let nunca = f64::INFINITY;
    let (nombre, unidad, maximo, limite) = match id {
        CPU => ("CPU", "%", 100.0, 90.0),
        CPU_TEMP => (tr("TEMP CPU", "CPU TEMP"), "°C", 100.0, 85.0),
        CPU_GHZ => ("CPU", "GHz", 6.0, nunca),
        CPU_W => ("CPU", "W", 200.0, nunca),
        GPU => ("GPU", "%", 100.0, nunca),
        GPU_TEMP => (tr("TEMP GPU", "GPU TEMP"), "°C", 100.0, 85.0),
        GPU_GHZ => ("GPU", "GHz", 3.5, nunca),
        GPU_W => ("GPU", "W", 400.0, nunca),
        GPU_VENT => (tr("VENT. GPU", "GPU FAN"), "%", 100.0, nunca),
        VRAM => ("VRAM", "%", 100.0, 95.0),
        RAM => ("RAM", "%", 100.0, 90.0),
        BAJADA => (tr("BAJADA", "DOWN"), "B/s", nunca, nunca),
        SUBIDA => (tr("SUBIDA", "UP"), "B/s", nunca, nunca),
        VOLUMEN => (tr("VOLUMEN", "VOLUME"), "%", 100.0, nunca),
        TIEMPO => (tr("TIEMPO", "WEATHER"), "°", nunca, nunca),
        // sin nombre, los que solo salen en los temas; de los ventiladores no se sabe el máximo, y se pone uno habitual
        RAM_MB | RAM_LIBRE => ("", "MB", 1024.0 * ram_instalada().unwrap_or(16) as f64, nunca),
        RAM_GB => ("RAM", "GB", ram_instalada().unwrap_or(16) as f64, nunca),
        VRAM_MB => ("", "MB", 16_384.0, nunca),
        CPU_V => ("CPU", "V", 1.5, nunca),
        GPU_V => ("GPU", "V", 1.5, nunca),
        CPU_VENT => (tr("RPM CPU", "CPU RPM"), "rpm", 3000.0, nunca),
        GPU_VUELTAS => (tr("RPM GPU", "GPU RPM"), "rpm", 3000.0, nunca),
        BOMBA => (tr("BOMBA", "PUMP"), "rpm", 3000.0, nunca),
        FPS => ("FPS", "rpm", 240.0, nunca), // sin unidad, como las vueltas
        DISCO_TEMP => (tr("T. DISCO", "DISK T."), "°C", 100.0, 70.0),
        _ => (tr("DISCO", "DISK"), "%", 100.0, 90.0),
    };
    let texto = match (valor, unidad) {
        (None, _) => "—".into(),
        (Some(v), "GHz") => hercios(v),
        (Some(v), "rpm") => format!("{v:.0}"), // la unidad va en el nombre: junto al número no cabe
        (Some(v), "GB") => decimal(v, "GB"),
        (Some(v), "V") => {
            let t = format!("{v:.2} V");
            if espanol() { t.replace('.', ",") } else { t }
        }
        (Some(v), "B/s") if v < 999_500.0 => format!("{:.0} KB/s", v / 1e3),
        (Some(v), "B/s") if v < 99_950_000.0 => decimal(v / 1e6, "MB/s"),
        (Some(v), "B/s") => format!("{:.0} MB/s", v / 1e6),
        (Some(v), "°") => format!("{v:.0}°"),
        (Some(v), _) => format!("{v:.0} {unidad}"),
    };
    let v = valor.unwrap_or(0.0);
    Dato {
        id,
        valor,
        nombre: if id >= DISCOS { format!("{nombre} {}:", letra(id)) } else { nombre.into() },
        texto,
        parte: maximo.is_finite().then_some(v / maximo),
        alerta: v >= limite,
        tiempo: None,
    }
}

fn con_cielo(t: Tiempo) -> Dato {
    Dato { nombre: t.cielo.nombre(t.de_dia).into(), tiempo: Some(t), ..dato(TIEMPO, Some(t.grados)) }
}

/// Valores inventados, para el editor y la vista previa.
pub fn ejemplo(vistos: u64) -> Vec<Dato> {
    elegidos(vistos)
        .map(|id| {
            let v = match id {
                CPU => 23.0,
                CPU_TEMP => 61.0,
                CPU_GHZ => 4.8,
                CPU_W => 65.0,
                GPU_TEMP => 52.0,
                GPU_GHZ => 2.4,
                GPU_W => 180.0,
                RAM => 63.0,
                BAJADA => 12.4e6,
                SUBIDA => 850e3,
                RAM_MB => 10_080.0,
                RAM_LIBRE => 5_920.0,
                RAM_GB => 9.8,
                VRAM_MB => 3250.0,
                CPU_V => 1.1,
                GPU_V => 0.85,
                CPU_VENT | GPU_VUELTAS | BOMBA => 1150.0,
                DISCO_TEMP => 41.0,
                FPS => 144.0,
                TIEMPO => return con_cielo(Tiempo { grados: 21.0, cielo: Cielo::Claro, de_dia: true, hoy: (12.0, 28.0), manana: (Cielo::Lluvia, 11.0, 19.0) }),
                _ => 48.0,
            };
            dato(id, Some(v))
        })
        .collect()
}

pub struct Lector {
    cpu: Cpu,
    red: Red,
    gpu: Option<Radeon>,
}

impl Lector {
    pub fn new() -> Self {
        iniciar_com();
        let mut l = Lector { cpu: Cpu::default(), red: Red::default(), gpu: Radeon::new() };
        l.cpu.leer(); // la CPU y la red se miden entre dos lecturas
        l.red.leer();
        l
    }

    /// Los que se piden. Solo consulta lo que hace falta.
    pub fn leer(&mut self, vistos: u64) -> Vec<Dato> {
        let pide = |ids: &[u32]| ids.iter().any(|&id| esta(vistos, id));
        let otra = self.gpu.is_none() && pide(&[GPU, GPU_TEMP, GPU_GHZ, GPU_W, GPU_V, GPU_VENT, GPU_VUELTAS, VRAM, VRAM_MB]);
        let sensores = (otra || pide(&[CPU_TEMP, CPU_GHZ, CPU_W, CPU_V, CPU_VENT, BOMBA])).then(Sensores::leer).flatten();
        let sensor = |tipo: &str, nombre: &str| sensores.as_ref()?.valor(tipo, nombre);
        let (gpu, vram) = match &self.gpu {
            Some(r) => (r.leer(), r.memoria()),
            None => sensores.as_ref().map(Sensores::gpu).unwrap_or_default(),
        };
        let (uso, red, ram) = (self.cpu.leer(), self.red.leer(), ram());
        elegidos(vistos)
            .map(|id| {
                let v = match id {
                    CPU => uso,
                    CPU_TEMP => sensor("temperature", "Core (Tctl/Tdie)"),
                    CPU_GHZ => sensor("clock", "Cores (Average)").map(|v| v / 1e3),
                    CPU_W => sensor("power", "Package"),
                    GPU => gpu.uso,
                    GPU_TEMP => gpu.temp,
                    GPU_GHZ => gpu.mhz.map(|v| v / 1e3),
                    GPU_W => gpu.vatios,
                    GPU_VENT => gpu.ventilador,
                    VRAM => vram.map(|v| v.0),
                    RAM => ram.as_ref().map(|r| r.uso),
                    BAJADA => red.map(|r| r.0),
                    SUBIDA => red.map(|r| r.1),
                    VOLUMEN => volumen().ok(),
                    RAM_MB => ram.as_ref().map(|r| r.usada),
                    RAM_LIBRE => ram.as_ref().map(|r| r.libre),
                    RAM_GB => ram.as_ref().map(|r| r.usada / 1024.0),
                    VRAM_MB => vram.map(|v| v.1),
                    CPU_V => sensores.as_ref().and_then(Sensores::voltaje),
                    GPU_V => gpu.voltios,
                    CPU_VENT => sensores.as_ref().and_then(Sensores::ventilador),
                    GPU_VUELTAS => gpu.vueltas,
                    BOMBA => sensores.as_ref().and_then(Sensores::bomba),
                    FPS => fps_rivatuner().or_else(cuadros::leer),
                    DISCO_TEMP => temperatura_disco(letra(DISCOS + DISCO.load(Relaxed))),
                    TIEMPO => match tiempo::leer() {
                        Some(t) => return con_cielo(t),
                        None => None,
                    },
                    _ => disco(letra(id)),
                };
                dato(id, v)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Letras, ancho};

    #[test]
    fn el_nombre_no_pisa_el_valor() {
        let l = Letras::new(1.0).unwrap();
        for id in (CPU..TIEMPO).chain([FPS, DISCOS + 22]) {
            let peores: &[f64] = match id {
                CPU_GHZ | GPU_GHZ => &[5.7, 0.888],
                CPU_W | GPU_W => &[450.0],
                CPU_VENT | GPU_VUELTAS | BOMBA => &[4888.0],
                CPU_V | GPU_V => &[1.48],
                RAM_GB => &[188.8],
                BAJADA | SUBIDA => &[0.0, 999_499.0, 999_500.0, 88_888_888.0, 888e6],
                _ => &[100.0],
            };
            let hueco = if [BAJADA, SUBIDA].contains(&id) { 370.0 } else { 312.0 } - 40.0;
            for v in peores {
                let d = dato(id, Some(*v));
                let (a, b) = (ancho(&d.nombre, &l.peq), ancho(&d.texto, &l.num));
                assert!(a + b + 8.0 <= hueco, "{} {}: {a} + {b}", d.nombre, d.texto);
            }
        }
        assert_eq!(dato(BAJADA, Some(999_500.0)).texto, decimal(1.0, "MB/s"));
        assert!(dato(DISCOS + 2, Some(91.0)).alerta && !dato(GPU, Some(100.0)).alerta);
        assert_eq!(dato(DISCOS + 2, None).nombre.chars().last(), Some(':'));
    }

    /// Lo que se lee en este PC: cargo test lecturas -- --ignored --nocapture
    #[test]
    #[ignore]
    fn lecturas() {
        let mut l = Lector::new();
        std::thread::sleep(std::time::Duration::from_secs(1));
        let t = std::time::Instant::now();
        let d = l.leer(u64::MAX);
        println!("en {:?}", t.elapsed());
        d.iter().for_each(|d| println!("{:12} {:12} {:?} {}", d.nombre, d.texto, d.parte, d.alerta));
    }
}
