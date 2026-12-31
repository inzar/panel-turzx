// SPDX-License-Identifier: GPL-3.0-or-later
//! Lee los objetos .NET (BinaryFormatter) de un archivo .turtheme como simples datos, sin ejecutar nada.
//! El archivo puede venir de cualquiera: aquí nada puede fallar con un pánico, que cerraría el programa.
use std::collections::HashMap;
use std::ops::Range;

/// Los archivos de verdad no pasan de 10 niveles.
const MAX_NIVEL: u32 = 64;
const MAX_ELEMENTOS: usize = 1_000_000;

#[derive(Clone, Debug)]
pub enum Valor {
    Nada,
    Num(f64),
    Texto(String),
    /// Dónde está en el archivo.
    Bytes(Range<usize>),
    Lista(Vec<Valor>),
    Objeto(HashMap<String, Valor>),
    Ref(i32),
}

/// Clase o tipo de una matriz: los nombres de sus campos y qué son; Some(n) es un tipo básico.
#[derive(Clone)]
struct Clase {
    nombre: String,
    campos: Vec<String>,
    tipos: Vec<Option<u8>>,
}

pub struct Archivo {
    pub bytes: Vec<u8>,
    /// Dónde acaban los objetos; detrás puede haber más cosas.
    pub fin: usize,
    objetos: HashMap<i32, Valor>,
    raiz: i32,
}

struct Lector<'a> {
    b: &'a [u8],
    p: usize,
    clases: HashMap<i32, Clase>,
    objetos: HashMap<i32, Valor>,
    raiz: Option<i32>,
}

enum Registro {
    Valor(Valor),
    Nulos(usize),
    /// No es un valor: cabecera o biblioteca.
    Otro,
    Fin,
}

/// "GraphItem+<posX>k__BackingField" y "_items" quedan en "posX" e "items".
fn campo(n: &str) -> String {
    let n = n.rsplit('+').next().unwrap_or(n);
    n.trim_start_matches(['<', '_']).split('>').next().unwrap_or(n).into()
}

impl Lector<'_> {
    fn trozo(&mut self, n: usize) -> Option<Range<usize>> {
        let fin = self.p.checked_add(n).filter(|f| *f <= self.b.len())?;
        Some(std::mem::replace(&mut self.p, fin)..fin)
    }

    fn fijo<const N: usize>(&mut self) -> Option<[u8; N]> {
        let r = self.trozo(N)?;
        self.b[r].try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        self.fijo::<1>().map(|b| b[0])
    }

    fn i32(&mut self) -> Option<i32> {
        self.fijo().map(i32::from_le_bytes)
    }

    fn cuantos(&mut self) -> Option<usize> {
        usize::try_from(self.i32()?).ok().filter(|n| *n <= self.b.len())
    }

    fn texto(&mut self) -> Option<String> {
        let mut n = 0usize;
        for i in 0..5 {
            let c = self.u8()?;
            n |= ((c & 127) as usize) << (7 * i);
            if c < 128 {
                let r = self.trozo(n)?;
                return Some(String::from_utf8_lossy(&self.b[r]).into());
            }
        }
        None
    }

    fn basico(&mut self, tipo: u8) -> Option<Valor> {
        Some(Valor::Num(match tipo {
            1 | 2 => self.u8()? as f64,
            // un carácter en UTF-8
            3 => {
                let n = match *self.b.get(self.p)? {
                    0..=0x7f => 1,
                    0x80..=0xdf => 2,
                    0xe0..=0xef => 3,
                    _ => 4,
                };
                let r = self.trozo(n)?;
                return Some(Valor::Texto(String::from_utf8_lossy(&self.b[r]).into()));
            }
            5 | 18 => return self.texto().map(Valor::Texto),
            6 => f64::from_le_bytes(self.fijo()?),
            7 => i16::from_le_bytes(self.fijo()?) as f64,
            8 => self.i32()? as f64,
            9 | 12 | 13 => i64::from_le_bytes(self.fijo()?) as f64,
            10 => self.u8()? as i8 as f64,
            11 => f32::from_le_bytes(self.fijo()?) as f64,
            14 => u16::from_le_bytes(self.fijo()?) as f64,
            15 => u32::from_le_bytes(self.fijo()?) as f64,
            16 => u64::from_le_bytes(self.fijo()?) as f64,
            _ => return None,
        }))
    }

    fn tipos(&mut self, n: usize) -> Option<Vec<Option<u8>>> {
        let clases: Vec<u8> = (0..n).map(|_| self.u8()).collect::<Option<_>>()?;
        clases
            .into_iter()
            .map(|c| {
                Some(match c {
                    0 => Some(self.u8()?),
                    7 => self.u8().map(|_| None)?,
                    3 => self.texto().map(|_| None)?,
                    4 => (self.texto()?, self.i32()?, None).2,
                    _ => None,
                })
            })
            .collect()
    }

    fn valor(&mut self, tipo: Option<u8>, nivel: u32) -> Option<Valor> {
        if let Some(t) = tipo {
            return self.basico(t);
        }
        loop {
            match self.registro(nivel + 1)? {
                Registro::Valor(v) => return Some(v),
                Registro::Nulos(1) => return Some(Valor::Nada),
                Registro::Otro => {}
                _ => return None,
            }
        }
    }

    fn objeto(&mut self, id: i32, clase: Clase, nivel: u32) -> Option<Registro> {
        let mut campos = HashMap::from([("$".to_string(), Valor::Texto(clase.nombre))]);
        for (n, t) in clase.campos.into_iter().zip(clase.tipos) {
            let v = self.valor(t, nivel)?;
            campos.insert(n, v);
        }
        self.guardar(id, Valor::Objeto(campos))
    }

    /// Se guarda aparte y se deja una referencia, para no copiarlo.
    fn guardar(&mut self, id: i32, v: Valor) -> Option<Registro> {
        self.objetos.insert(id, v);
        Some(Registro::Valor(Valor::Ref(id)))
    }

    fn registro(&mut self, nivel: u32) -> Option<Registro> {
        if nivel > MAX_NIVEL {
            return None;
        }
        Some(match self.u8()? {
            0 => {
                self.raiz = Some(self.i32()?);
                self.trozo(12)?;
                Registro::Otro
            }
            1 => {
                let (id, de) = (self.i32()?, self.i32()?);
                let clase = self.clases.get(&de)?.clone();
                return self.objeto(id, clase, nivel);
            }
            k @ (4 | 5) => {
                let (id, nombre, n) = (self.i32()?, self.texto()?, self.cuantos()?);
                let campos = (0..n).map(|_| self.texto().map(|t| campo(&t))).collect::<Option<_>>()?;
                let clase = Clase { nombre, campos, tipos: self.tipos(n)? };
                if k == 5 {
                    self.i32()?;
                }
                self.clases.insert(id, clase.clone());
                return self.objeto(id, clase, nivel);
            }
            6 => {
                let (id, t) = (self.i32()?, self.texto()?);
                return self.guardar(id, Valor::Texto(t));
            }
            k @ (7 | 15 | 16 | 17) => {
                let id = self.i32()?;
                let (n, tipo) = if k == 7 {
                    let (forma, rango) = (self.u8()?, self.cuantos()?);
                    let n = (0..rango).map(|_| self.cuantos()).try_fold(1usize, |a, b| a.checked_mul(b?))?;
                    if forma > 2 {
                        self.trozo(rango.checked_mul(4)?)?;
                    }
                    (n, self.tipos(1)?[0])
                } else {
                    (self.cuantos()?, if k == 15 { Some(self.u8()?) } else { None })
                };
                if tipo == Some(2) {
                    let r = self.trozo(n)?;
                    return self.guardar(id, Valor::Bytes(r));
                }
                if n > MAX_ELEMENTOS {
                    return None;
                }
                let mut lista = Vec::new();
                while lista.len() < n {
                    match tipo {
                        Some(t) => lista.push(self.basico(t)?),
                        None => match self.registro(nivel + 1)? {
                            Registro::Valor(v) => lista.push(v),
                            Registro::Nulos(k) if k <= n - lista.len() => lista.resize(lista.len() + k, Valor::Nada),
                            Registro::Otro => {}
                            _ => return None,
                        },
                    }
                }
                return self.guardar(id, Valor::Lista(lista));
            }
            8 => {
                let t = self.u8()?;
                Registro::Valor(self.basico(t)?)
            }
            9 => Registro::Valor(Valor::Ref(self.i32()?)),
            10 => Registro::Nulos(1),
            11 => Registro::Fin,
            12 => {
                self.i32()?;
                self.texto()?;
                Registro::Otro
            }
            13 => Registro::Nulos(self.u8()? as usize),
            14 => Registro::Nulos(self.cuantos()?),
            _ => return None,
        })
    }
}

impl Archivo {
    /// None si no es un archivo de estos o está dañado.
    pub fn leer(bytes: Vec<u8>) -> Option<Self> {
        let mut l = Lector { b: &bytes, p: 0, clases: HashMap::new(), objetos: HashMap::new(), raiz: None };
        while !matches!(l.registro(0)?, Registro::Fin) {}
        let (fin, objetos, raiz) = (l.p, l.objetos, l.raiz?);
        Some(Archivo { bytes, fin, objetos, raiz })
    }

    pub fn raiz(&self) -> &Valor {
        self.objetos.get(&self.raiz).unwrap_or(&Valor::Nada)
    }

    fn ver<'a>(&'a self, v: &'a Valor) -> &'a Valor {
        match v {
            Valor::Ref(id) => self.objetos.get(id).unwrap_or(&Valor::Nada),
            v => v,
        }
    }

    pub fn campo<'a>(&'a self, v: &'a Valor, nombre: &str) -> &'a Valor {
        match self.ver(v) {
            Valor::Objeto(c) => c.get(nombre).map_or(&Valor::Nada, |v| self.ver(v)),
            _ => &Valor::Nada,
        }
    }

    pub fn num(&self, v: &Valor, nombre: &str) -> f64 {
        if let Valor::Num(n) = self.campo(v, nombre) { *n } else { 0.0 }
    }

    pub fn texto<'a>(&'a self, v: &'a Valor, nombre: &str) -> &'a str {
        if let Valor::Texto(t) = self.campo(v, nombre) { t } else { "" }
    }

    /// Los elementos que no son nulos.
    pub fn lista<'a>(&'a self, v: &'a Valor) -> impl Iterator<Item = &'a Valor> {
        let l: &[Valor] = if let Valor::Lista(l) = self.ver(v) { l } else { &[] };
        l.iter().map(|v| self.ver(v)).filter(|v| !matches!(v, Valor::Nada))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un objeto con un número, un texto, bytes y una lista con huecos.
    fn muestra() -> Vec<u8> {
        let mut b = vec![0, 1, 0, 0, 0];
        b.extend([255, 255, 255, 255, 1, 0, 0, 0, 0, 0, 0, 0]);
        b.extend(b"\x05\x01\0\0\0\x04Tema\x04\0\0\0\x14A+<x>k__BackingField\x01t\x04Data\x06_items");
        b.extend([0, 1, 7, 2, 8, 2]); // número, texto, bytes y objeto
        b.extend([2, 0, 0, 0]);
        b.extend([42, 0, 0, 0]);
        b.extend(b"\x06\x03\0\0\0\x04hola\x09\x04\0\0\0\x09\x05\0\0\0");
        b.extend(b"\x0f\x04\0\0\0\x03\0\0\0\x02abc");
        b.extend(b"\x10\x05\0\0\0\x03\0\0\0\x0d\x02\x09\x03\0\0\0\x0b");
        b
    }

    #[test]
    fn lee_y_no_se_rompe() {
        let a = Archivo::leer(muestra()).unwrap();
        let r = a.raiz();
        assert_eq!((a.texto(r, "$"), a.num(r, "x"), a.texto(r, "t")), ("Tema", 42.0, "hola"));
        assert!(matches!(a.campo(r, "Data"), Valor::Bytes(b) if &a.bytes[b.clone()] == b"abc"));
        assert_eq!(a.lista(a.campo(r, "items")).count(), 1);
        // cortado o con un byte cambiado puede no leerse, pero no cerrar el programa
        for i in 0..muestra().len() {
            assert!(Archivo::leer(muestra()[..i].to_vec()).is_none());
            for v in [0, 1, 7, 13, 14, 127, 128, 255] {
                let mut b = muestra();
                b[i] = v;
                if let Some(a) = Archivo::leer(b) {
                    a.lista(a.campo(a.raiz(), "items")).count();
                }
            }
        }
    }
}
