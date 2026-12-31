// SPDX-License-Identifier: GPL-3.0-or-later
//! El tiempo que hace en la ciudad elegida, de open-meteo.com: gratis y sin registrarse. Solo se le manda la ciudad, y
//! solo si hay una escrita y se está viendo ese dato.
use crate::diseno::{apuntar, todos};
use crate::icono::avisar;
use panel_turzx::idioma::tr;
use panel_turzx::trf;
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows::Foundation::Uri;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::core::HSTRING;

/// Con este nombre se guarda, junto a los diseños.
const CLAVE: &str = "ciudad";
const CADA: Duration = Duration::from_secs(15 * 60);
/// Si falla, por ejemplo porque aún no hay internet.
const REINTENTO: Duration = Duration::from_secs(60);
/// Lo que vale una lectura si no llegan más.
const CADUCA: Duration = Duration::from_secs(2 * 3600);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tiempo {
    pub grados: f64,
    pub cielo: &'static str,
}

#[derive(Default)]
struct Estado {
    ciudad: String,
    /// Latitud y longitud, cuando ya se han buscado.
    sitio: Option<(f64, f64)>,
    ultimo: Option<(Instant, Tiempo)>,
    /// Cuándo hay que volver a preguntar; None = ya.
    siguiente: Option<Instant>,
    /// Acaba de escribirse: hay que decir qué ciudad se ha encontrado.
    nueva: bool,
}

static ESTADO: LazyLock<Mutex<Estado>> = LazyLock::new(|| {
    let ciudad = todos().get(CLAVE).and_then(Value::as_str).unwrap_or_default().into();
    Mutex::new(Estado { ciudad, ..Default::default() })
});

pub fn ciudad() -> String {
    ESTADO.lock().unwrap().ciudad.clone()
}

pub fn cambiar(ciudad: &str) -> std::io::Result<()> {
    *ESTADO.lock().unwrap() = Estado { ciudad: ciudad.into(), nueva: true, ..Default::default() };
    apuntar(CLAVE, (!ciudad.is_empty()).then(|| ciudad.into()))
}

/// Lo último que se sabe. No espera a internet: si toca preguntar, lo hace aparte.
pub fn leer() -> Option<Tiempo> {
    let mut e = ESTADO.lock().unwrap();
    if e.ciudad.is_empty() {
        return None;
    }
    if e.siguiente.is_none_or(|t| Instant::now() >= t) {
        e.siguiente = Some(Instant::now() + REINTENTO);
        let (ciudad, sitio) = (e.ciudad.clone(), e.sitio);
        std::thread::spawn(move || preguntar(ciudad, sitio));
    }
    e.ultimo.filter(|u| u.0.elapsed() < CADUCA).map(|u| u.1)
}

fn preguntar(ciudad: String, sitio: Option<(f64, f64)>) {
    let hallado = match sitio {
        Some(s) => Some((s, String::new())),
        None => {
            // se busca lo de delante de la coma; lo de detrás es para elegir entre las que se llaman igual
            let nombre = ciudad.split(',').next().unwrap_or_default().trim();
            let url = |n: &HSTRING| format!("https://geocoding-api.open-meteo.com/v1/search?count=100&language={}&name={n}", tr("es", "en"));
            let Some(r) = Uri::EscapeComponent(&nombre.into()).ok().and_then(|n| pedir(&url(&n))) else { return };
            buscar(&r, &ciudad)
        }
    };
    let ahora = hallado.as_ref().and_then(|((la, lo), _)| {
        interpretar(&pedir(&format!("https://api.open-meteo.com/v1/forecast?latitude={la}&longitude={lo}&current=temperature_2m,weather_code,is_day"))?)
    });
    let mut e = ESTADO.lock().unwrap();
    if e.ciudad != ciudad {
        return; // se ha cambiado mientras tanto
    }
    if let Some((s, nombre)) = &hallado {
        e.sitio = Some(*s);
        if std::mem::take(&mut e.nueva) {
            avisar(&trf!("Se verá el tiempo de {nombre}.", "Showing the weather for {nombre}."));
        }
    } else if std::mem::take(&mut e.nueva) {
        avisar(&trf!("No encuentro la ciudad «{ciudad}».", "City “{ciudad}” not found."));
    }
    if let Some(t) = ahora {
        e.ultimo = Some((Instant::now(), t));
    }
    if ahora.is_some() || hallado.is_none() {
        e.siguiente = Some(Instant::now() + CADA);
    }
}

/// Con el curl que trae Windows: su HttpClient no consigue conectar con uno de los dos servidores.
fn pedir(url: &str) -> Option<Value> {
    let curl = std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("System32/curl.exe");
    let r = Command::new(curl).args(["-q", "-sf", "-m", "20", "--proto", "=https", url]).creation_flags(CREATE_NO_WINDOW.0).output().ok()?;
    serde_json::from_slice(&r.stdout).ok()
}

/// La primera ciudad, que es la más grande, de las que están en lo que se ha escrito tras la coma. Y cómo se llama.
fn buscar(r: &Value, escrito: &str) -> Option<((f64, f64), String)> {
    let detras = escrito.split_once(',').map_or("", |p| p.1).trim().to_lowercase();
    r["results"].as_array()?.iter().find_map(|c| {
        let partes: Vec<_> = ["name", "admin1", "country"].iter().filter_map(|n| c[*n].as_str()).collect();
        let cuadra = partes.iter().skip(1).any(|p| p.to_lowercase().contains(&detras)) || detras.is_empty();
        cuadra.then(|| Some(((c["latitude"].as_f64()?, c["longitude"].as_f64()?), partes.join(", "))))?
    })
}

fn interpretar(r: &Value) -> Option<Tiempo> {
    let a = &r["current"];
    Some(Tiempo { grados: a["temperature_2m"].as_f64()?, cielo: cielo(a["weather_code"].as_u64()?, a["is_day"] != 0) })
}

/// Los códigos son los de la OMM.
pub fn cielo(codigo: u64, de_dia: bool) -> &'static str {
    match codigo {
        0 | 1 if de_dia => tr("Soleado", "Sunny"),
        0 | 1 => tr("Despejado", "Clear"),
        2 => tr("Con nubes", "Cloudy"),
        3 => tr("Nublado", "Overcast"),
        45 | 48 => tr("Niebla", "Fog"),
        51..=57 => tr("Llovizna", "Drizzle"),
        61..=67 | 80..=82 => tr("Lluvia", "Rain"),
        71..=77 | 85 | 86 => tr("Nieve", "Snow"),
        95..=99 => tr("Tormenta", "Storm"),
        _ => tr("Tiempo", "Weather"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn respuestas() {
        let c = |pais, lat| json!({ "name": "Córdoba", "country": pais, "latitude": lat, "longitude": 1.0 });
        let r = json!({ "results": [c("Argentina", -31.0), c("España", 37.0)] });
        assert_eq!(buscar(&r, "Córdoba").unwrap(), ((-31.0, 1.0), "Córdoba, Argentina".into()));
        assert_eq!(buscar(&r, "córdoba , españa").unwrap().0.0, 37.0);
        assert_eq!((buscar(&r, "Córdoba, Francia"), buscar(&json!({ "generationtime_ms": 1 }), "x")), (None, None));
        let t = interpretar(&json!({ "current": { "temperature_2m": -3.6, "weather_code": 0, "is_day": 0 } })).unwrap();
        assert_eq!((t.grados, t.cielo), (-3.6, tr("Despejado", "Clear")));
        assert_eq!(interpretar(&json!({ "error": true })), None);
    }

    /// Pregunta de verdad: cargo test tiempo_de_verdad -- --ignored --nocapture
    #[test]
    #[ignore]
    fn tiempo_de_verdad() {
        crate::datos::iniciar_com();
        *ESTADO.lock().unwrap() = Estado { ciudad: "Córdoba, Argentina".into(), ..Default::default() };
        assert_eq!(leer(), None); // no espera
        std::thread::sleep(Duration::from_secs(6));
        let t = leer().unwrap();
        println!("{:?} {t:?}", ESTADO.lock().unwrap().sitio);
    }
}
