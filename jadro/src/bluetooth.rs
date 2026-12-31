//! Odeslání přes klasický Bluetooth. Průběh popisuje PROTOCOL.md, hledání
//! a spojení je pro Linux v `bt_linux.rs` a pro Windows v `bt_windows.rs`.

use std::fmt;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpStream;
use std::str::FromStr;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::bt;
use crate::pripojeni::Stroj;

/// Sériový port plotru.
pub(crate) const KANAL: u8 = 1;
const PLOCHA: &str = "JS12192,12192;";
/// Konec i zrušení úlohy. Co má plotr v paměti, ještě dojede.
const KONEC_ULOHY: &str = "TB66;";
/// Kolik příkazů je nejvýš v jedné zprávě.
const PRIKAZU_VE_ZPRAVE: usize = 30;
/// Kolikrát poslat zprávu, u které plotru nesedí kontrolní součet.
const POKUSU: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Adresa(pub [u8; 6]);

impl fmt::Display for Adresa {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let casti: Vec<String> = self.0.iter().map(|b| format!("{b:02X}")).collect();
        f.write_str(&casti.join(":"))
    }
}

impl FromStr for Adresa {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let casti: Option<Vec<u8>> = s
            .split(':')
            .map(|c| (c.len() == 2 && c.bytes().all(|b| b.is_ascii_hexdigit())).then(|| u8::from_str_radix(c, 16).ok())?)
            .collect();
        casti.and_then(|c| c.try_into().ok()).map(Adresa).ok_or(t!("adresa Bluetooth má tvar AA:BB:CC:DD:EE:FF").into())
    }
}

impl From<Adresa> for String {
    fn from(a: Adresa) -> String {
        a.to_string()
    }
}

impl TryFrom<String> for Adresa {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        s.parse()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zarizeni {
    pub nazev: String,
    pub adresa: Adresa,
    #[serde(skip)]
    pub sparovane: bool,
}

/// Plotry, o kterých systém ví. `hledat` navíc asi 10 s prohledává okolí.
pub fn najdi(hledat: bool) -> Result<Vec<Zarizeni>, String> {
    if nahrada().is_some() {
        return Ok(vec![Zarizeni { nazev: "Smart3-napodobenina".into(), adresa: Adresa([0; 6]), sparovane: true }]);
    }
    let mut z = bt::zarizeni(hledat)?;
    // Plotr se hlásí jako Smart3-xxxxxx.
    z.retain(|z| z.nazev.to_lowercase().starts_with("smart"));
    z.sort_by(|a, b| b.sparovane.cmp(&a.sparovane).then_with(|| a.nazev.cmp(&b.nazev)));
    Ok(z)
}

/// Místo plotru napodobenina na síti, jen pro zkoušení bez plotru.
fn nahrada() -> Option<String> {
    cfg!(debug_assertions).then(|| std::env::var("PENKNIFE_BT").ok())?
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Zprava<'a> {
    Handshake,
    Query { action: &'a str },
    PltCommand { data: &'a str },
    PltFile { index: usize, total: usize, data: &'a str },
    Bye,
}

#[derive(Serialize)]
struct Obalka<'a> {
    #[serde(flatten)]
    zprava: &'a Zprava<'a>,
    cseq: u64,
}

/// JSON, kontrolní součet CRC-16/X25 a konec řádku.
fn ramec(zprava: &Zprava, cseq: u64) -> Vec<u8> {
    let mut data = serde_json::to_vec(&Obalka { zprava, cseq }).expect("zpráva jde vždy zapsat");
    let mut crc = 0xFFFFu16;
    for b in &data {
        crc ^= *b as u16;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0x8408 } else { crc >> 1 };
        }
    }
    let mut soucet = format!("{:X}", !crc);
    if soucet.len() == 3 {
        soucet.insert(0, '0'); // plotr doplňuje jen tříznakový součet
    }
    data.extend_from_slice(soucet.as_bytes());
    data.extend_from_slice(b"\r\n");
    data
}

pub struct Plotr {
    linka: TcpStream,
    cseq: u64,
    prijato: Vec<u8>,
    spojeno: bool,
    pub cekani_na_odpoved: Duration,
    /// Plotr s plnou pamětí potvrdí data, až když kus dořeže.
    pub cekani_na_potvrzeni: Duration,
    /// Totéž po zastavení.
    pub cekani_po_zastaveni: Duration,
}

impl Plotr {
    pub fn otevri(adresa: Adresa) -> Result<Plotr, String> {
        let linka = match nahrada() {
            Some(n) => TcpStream::connect(n).map_err(|e| e.to_string())?,
            None => bt::pripoj(adresa)?,
        };
        Plotr::z_linky(linka)
    }

    /// `TcpStream` je tu jen obal na soket, plotr žádnou síť nemá.
    pub fn z_linky(linka: TcpStream) -> Result<Plotr, String> {
        linka.set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(Plotr {
            linka,
            cseq: 0,
            prijato: Vec::new(),
            spojeno: false,
            cekani_na_odpoved: Duration::from_secs(8),
            cekani_na_potvrzeni: Duration::from_secs(180),
            cekani_po_zastaveni: Duration::from_secs(60),
        })
    }

    /// Pošle zprávu a počká na odpověď. Opakuje jen po odmítnutém součtu,
    /// nikdy při mlčení, jinak by plotr mohl řezat totéž dvakrát.
    /// Když `dal` vrátí `false`, čekání se jen zkrátí.
    fn zprava(&mut self, z: &Zprava, doba: Duration, dal: &mut dyn FnMut() -> bool) -> Result<Value, String> {
        for _ in 0..POKUSU {
            let cseq = self.cseq;
            self.cseq += 1;
            let mut konec = Instant::now() + doba;
            let mut zastaveno = false;
            let mut cekej = |po_zastaveni: Duration| {
                if !zastaveno && !dal() {
                    zastaveno = true;
                    konec = konec.min(Instant::now() + po_zastaveni);
                }
                std::thread::sleep(Duration::from_millis(5));
                Instant::now() < konec
            };
            let data = ramec(z, cseq);
            let mut zbyva = &data[..];
            while !zbyva.is_empty() {
                match self.linka.write(zbyva) {
                    Ok(n) => zbyva = &zbyva[n..],
                    Err(e) if pockat(&e) => {
                        if !cekej(self.cekani_po_zastaveni) {
                            return Err(t!("Plotr přestal přijímat data.").into());
                        }
                    }
                    Err(e) => return Err(preruseno(&e.to_string())),
                }
            }
            let odpoved = loop {
                if let Some(o) = self.radek() {
                    // Opožděná odpověď na starší zprávu nesmí potvrdit tuhle.
                    if o.get("cseq").is_none_or(|c| *c == cseq) {
                        break o;
                    }
                    continue;
                }
                let mut kus = [0; 1024];
                match self.linka.read(&mut kus) {
                    Ok(0) => return Err(preruseno(t!("plotr ho ukončil"))),
                    Ok(n) => self.prijato.extend_from_slice(&kus[..n]),
                    Err(e) if pockat(&e) => {
                        if !cekej(self.cekani_po_zastaveni) {
                            return Err(t!("Plotr neodpověděl.").into());
                        }
                    }
                    Err(e) => return Err(preruseno(&e.to_string())),
                }
            };
            if odpoved["type"] == "crc" {
                continue;
            }
            if odpoved["success"] == false {
                return Err(t!("Plotr příkaz odmítl.").into());
            }
            return Ok(odpoved);
        }
        Err(t!("Plotr opakovaně odmítá kontrolní součet.").into())
    }

    /// Další celá odpověď. Nečitelné řádky přeskočí.
    fn radek(&mut self) -> Option<Value> {
        while let Some(i) = self.prijato.windows(2).position(|o| o == b"\r\n") {
            let radek: Vec<u8> = self.prijato.drain(..i + 2).collect();
            // Za JSONem může být kontrolní součet.
            if let Some(Ok(v @ Value::Object(_))) = serde_json::Deserializer::from_slice(&radek).into_iter().next() {
                return Some(v);
            }
        }
        None
    }

    fn prikaz(&mut self, data: &str) -> Result<(), String> {
        self.zprava(&Zprava::PltCommand { data }, self.cekani_na_odpoved, &mut || true).map(|_| ())
    }
}

impl Stroj for Plotr {
    fn navaz(&mut self) -> Result<(), String> {
        if !self.spojeno {
            self.zprava(&Zprava::Handshake, self.cekani_na_odpoved, &mut || true)?;
            self.spojeno = true;
        }
        Ok(())
    }

    fn zije(&mut self) -> bool {
        let mut kus = [0; 256];
        match self.linka.read(&mut kus) {
            Ok(0) => false,
            Ok(n) => {
                self.prijato.extend_from_slice(&kus[..n]);
                true
            }
            Err(e) => pockat(&e),
        }
    }

    /// Naváže spojení a zeptá se na stav. Podložkou ani vozíkem nehýbe.
    fn priprav(&mut self) -> Result<(), String> {
        let doba = self.cekani_na_odpoved;
        let nereze = |e| t!("{0} Nic se neřeže.", e);
        self.navaz().map_err(nereze)?;
        self.zprava(&Zprava::Query { action: "queryMaterial" }, doba, &mut || true).map_err(nereze)?;
        Ok(())
    }

    fn posli(&mut self, prikazy: &[String], postup: &mut dyn FnMut(usize, usize) -> bool) -> Result<(), String> {
        let bloky = bloky(prikazy);
        let celkem = bloky.iter().map(String::len).sum();
        let mut odeslano = 0;
        let prvni = |co: &str| prikazy.iter().find(|p| p.starts_with(co)).cloned().unwrap_or_default();
        self.prikaz(&format!("{};{};", prvni("SP"), prvni("FS")))?;
        self.prikaz(PLOCHA)?;
        let total = bloky.len();
        for (index, data) in bloky.iter().enumerate() {
            if !postup(odeslano, celkem) {
                // Bez toho by nůž zůstal zapíchnutý v papíru.
                self.zprava(&Zprava::PltFile { index, total, data: ZVEDNI }, self.cekani_po_zastaveni, &mut || true)
                    .and_then(|_| self.prikaz(KONEC_ULOHY))
                    .map_err(|e| t!("Přerušeno, ale plotr nepotvrdil zvednutí nože. Vypni ho. ({0})", e))?;
                return Err(crate::usb::preruseno().into());
            }
            let v = self.zprava(&Zprava::PltFile { index, total, data }, self.cekani_na_potvrzeni, &mut || {
                postup(odeslano, celkem)
            });
            if let Err(e) = v {
                let _ = self.prikaz(KONEC_ULOHY);
                return Err(t!("{0} Úloha se nedokončila. Jestli plotr stojí s nožem v papíru, vypni ho.", e));
            }
            odeslano += data.len();
        }
        self.prikaz(KONEC_ULOHY).map_err(|e| t!("Data jsou odeslaná, ale konec úlohy se nepotvrdil. {0}", e))?;
        postup(odeslano, celkem);
        Ok(())
    }

    /// Jestli po odpojení plotr dořeže, co má v paměti, není ověřené.
    fn drz_spojeni(&self) -> bool {
        true
    }
}

impl Drop for Plotr {
    fn drop(&mut self) {
        if self.spojeno {
            let _ = self.zprava(&Zprava::Bye, Duration::from_secs(2), &mut || true);
        }
    }
}

fn pockat(e: &std::io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted)
}

fn preruseno(proc: &str) -> String {
    t!("Spojení přes Bluetooth se přerušilo ({0}).", proc)
}

const ZVEDNI: &str = ";PU0,0;SP2;PU0,0";

/// Data úlohy po částech. Zahájení a ukončení mají přes Bluetooth vlastní
/// zprávy, takže `IN` a `PG` v datech nejsou. Středník je mezi částmi, ne na konci.
pub fn bloky(prikazy: &[String]) -> Vec<String> {
    let p: Vec<&str> = prikazy.iter().map(String::as_str).filter(|p| !["IN", "PG"].contains(p)).collect();
    let cast = |(i, c): (usize, &[&str])| format!("{}{}", if i > 0 { ";" } else { "" }, c.join(";"));
    p.chunks(PRIKAZU_VE_ZPRAVE).enumerate().map(cast).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramce_jako_ty_ktere_plotr_prijal() {
        let r = |z, c| String::from_utf8(ramec(&z, c)).unwrap();
        assert_eq!(r(Zprava::Handshake, 0), "{\"type\":\"handshake\",\"cseq\":0}74C5\r\n");
        let q = Zprava::Query { action: "queryMaterial" };
        assert_eq!(r(q, 1), "{\"type\":\"query\",\"action\":\"queryMaterial\",\"cseq\":1}C921\r\n");
        assert_eq!(r(Zprava::Bye, 2), "{\"type\":\"bye\",\"cseq\":2}BFC6\r\n");
        assert_eq!(r(Zprava::PltCommand { data: "TB66;" }, 0), "{\"type\":\"pltCommand\",\"data\":\"TB66;\",\"cseq\":0}C05B\r\n");
        let f = Zprava::PltFile { index: 0, total: 1, data: "PU" };
        assert!(r(f, 5).starts_with("{\"type\":\"pltFile\",\"index\":0,\"total\":1,\"data\":\"PU\",\"cseq\":5}"));
    }

    #[test]
    fn adresa_tam_a_zpet() {
        let a: Adresa = "0a:1B:2c:3D:4e:5F".parse().unwrap();
        assert_eq!(a.to_string(), "0A:1B:2C:3D:4E:5F");
        for s in ["", "0a:1B:2c:3D:4e", "0a:1B:2c:3D:4e:5F:00", "+a:1B:2c:3D:4e:5F", "0a1B2c3D4e5F"] {
            assert!(s.parse::<Adresa>().is_err(), "{s}");
        }
    }
}
