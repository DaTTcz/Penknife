//! Odeslání přes USB tiskárnu. Průběh popisuje PROTOCOL.md, samotné spojení
//! je pro Linux v `spojeni_unix.rs` a pro Windows v `spojeni_windows.rs`.

use std::io;
use std::time::{Duration, Instant};

use crate::pripojeni::Stroj;
use crate::spojeni::Spojeni;
pub use crate::spojeni::najdi;

/// Prázdný port znamená, že si program plotr najde sám.
pub const PORT: &str = "";

/// Plotr zapojený do USB.
#[derive(Clone, Debug, PartialEq)]
pub struct Nalezeny {
    pub port: String,
    pub potiz: Option<Potiz>,
}

/// Proč se k plotru na USB nejde připojit.
#[derive(Clone, Debug, PartialEq)]
pub enum Potiz {
    /// Uživatel není ve skupině, která k plotru smí. `None` = smí jen správce.
    Prava { skupina: Option<String> },
    /// Ve skupině už je, ale platí to až od nového přihlášení.
    Prihlaseni,
    /// Plotr je vidět, ale systém k němu nedal port.
    BezPortu,
}

impl Potiz {
    pub fn popis(&self) -> &'static str {
        match self {
            Potiz::Prava { skupina: Some(_) } => {
                t!("Systém tě k plotru na USB zatím nepustí. Spusť v terminálu tenhle příkaz, pak se odhlas a znovu přihlas:")
            }
            Potiz::Prava { skupina: None } => t!("Systém k plotru na USB pustí jen správce."),
            Potiz::Prihlaseni => t!("Práva k plotru už máš, začnou platit, až se odhlásíš a znovu přihlásíš."),
            Potiz::BezPortu => t!("Plotr na USB je, ale drží ho jiný program. Nemá ho připojený virtuálka?"),
        }
    }

    pub fn prikaz(&self) -> Option<String> {
        match self {
            Potiz::Prava { skupina: Some(s) } => Some(format!("sudo usermod -aG {s} $USER")),
            _ => None,
        }
    }
}

impl std::fmt::Display for Potiz {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.popis())?;
        self.prikaz().map_or(Ok(()), |p| write!(f, " {p}"))
    }
}

/// Jediný plotr na USB, ke kterému se jde připojit.
fn jediny() -> Result<String, String> {
    let mut n = najdi();
    match n.len() {
        0 => Err(t!("Na USB žádný plotr není. Je zapnutý a zapojený kabelem?").into()),
        1 => {
            let n = n.remove(0);
            n.potiz.map_or(Ok(n.port), |p| Err(p.to_string()))
        }
        _ => Err(t!("Na USB je víc plotrů, vyber jeden z nich.").into()),
    }
}

/// Úlohu zastavil uživatel, není to porucha.
pub fn preruseno() -> &'static str {
    t!("Přerušeno. Plotr dojede, co má v paměti, a vrátí se na počátek. Okamžitě ho zastaví jen vypínač.")
}
const PRIPRAVA: &[u8] = b"setmat:1;JS12192,12192;";
const PRIPRAVEN: &[u8] = b"LOADSUCCESS";
/// ExactCut posílá nejvýš 64 B a dělí vždy na konci příkazu.
const BLOK: usize = 64;

pub struct Plotr {
    spojeni: Spojeni,
    pub cekani_na_odpoved: Duration,
    pub cekani_na_zapis: Duration,
    /// Jak dlouho po zastavení čekat, až plotr vezme příkaz ke zvednutí nože.
    pub cekani_po_zastaveni: Duration,
}

impl Plotr {
    pub fn otevri(cesta: &str) -> Result<Plotr, String> {
        let cesta = if cesta.is_empty() { jediny()? } else { cesta.into() };
        Spojeni::otevri(&cesta).map(Plotr::ze_spojeni)
    }

    /// Soubor musí být otevřený jako neblokující.
    #[cfg(unix)]
    pub fn ze_souboru(soubor: std::fs::File) -> Plotr {
        Plotr::ze_spojeni(Spojeni::ze_souboru(soubor))
    }

    fn ze_spojeni(spojeni: Spojeni) -> Plotr {
        Plotr {
            spojeni,
            cekani_na_odpoved: Duration::from_secs(5),
            cekani_na_zapis: Duration::from_secs(60),
            cekani_po_zastaveni: Duration::from_secs(20),
        }
    }

    /// `dal` se ptá aspoň desetkrát za sekundu, i když plotr zrovna nic nepřijímá.
    /// Plná paměť je při řezu běžná, takže zastavení rozepsaný blok nezahodí,
    /// jen zkrátí čekání. Bez toho by se nůž nezvedl.
    fn zapis(&mut self, mut data: &[u8], dal: &mut dyn FnMut() -> bool) -> Result<(), String> {
        let mut konec = Instant::now() + self.cekani_na_zapis;
        let mut zastaveno = false;
        while !data.is_empty() {
            let zbyva = konec.saturating_duration_since(Instant::now());
            if zbyva.is_zero() {
                return Err(if zastaveno {
                    t!("Přerušeno, ale plotr nepřijal příkaz ke zvednutí nože. Vypni ho.").into()
                } else {
                    t!("Plotr přestal přijímat data. Vypni ho.").into()
                });
            }
            let n = self.spojeni.zapis(data, zbyva.min(Duration::from_millis(100))).map_err(chyba)?;
            if n == 0 {
                if !zastaveno && !dal() {
                    zastaveno = true;
                    konec = konec.min(Instant::now() + self.cekani_po_zastaveni);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            data = &data[n..];
        }
        Ok(())
    }

    /// Čte, dokud `staci` neřekne dost nebo nevyprší čas.
    fn cti(&mut self, doba: Duration, staci: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>, String> {
        let konec = Instant::now() + doba;
        let mut data = Vec::new();
        let mut kus = [0; 256];
        while !staci(&data) {
            let zbyva = konec.saturating_duration_since(Instant::now());
            if zbyva.is_zero() {
                break;
            }
            let n = self.spojeni.cti(&mut kus, zbyva).map_err(chyba)?;
            data.extend_from_slice(&kus[..n]);
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(data)
    }

}

impl Stroj for Plotr {
    fn zije(&mut self) -> bool {
        self.spojeni.zije()
    }

    fn priprav(&mut self) -> Result<(), String> {
        // Stará odpověď z minula nesmí platit jako nová.
        self.cti(Duration::from_millis(100), |_| false)?;
        self.zapis(PRIPRAVA, &mut || true)?;
        let r = self.cti(self.cekani_na_odpoved, |d| d.contains(&b';'))?;
        if r.windows(PRIPRAVEN.len()).any(|o| o == PRIPRAVEN) {
            return Ok(());
        }
        Err(if r.is_empty() {
            t!("Plotr neodpověděl, nic se neřeže.").into()
        } else {
            t!("Plotr není připravený ({0}), nic se neřeže.", String::from_utf8_lossy(&r))
        })
    }

    fn posli(&mut self, prikazy: &[String], postup: &mut dyn FnMut(usize, usize) -> bool) -> Result<(), String> {
        let bloky = bloky(prikazy);
        let celkem = bloky.iter().map(Vec::len).sum();
        let mut odeslano = 0;
        for b in &bloky {
            if !postup(odeslano, celkem) {
                // Bez toho by nůž zůstal zapíchnutý v papíru.
                for b in bloky_konce() {
                    self.zapis(&b, &mut || false)?;
                }
                std::thread::sleep(Duration::from_secs(1));
                return Err(preruseno().into());
            }
            self.zapis(b, &mut || postup(odeslano, celkem))?;
            odeslano += b.len();
        }
        // Před zavřením počkat, až si plotr vezme poslední blok.
        self.spojeni.dokonci(self.cekani_na_zapis).map_err(chyba)?;
        std::thread::sleep(Duration::from_secs(1));
        postup(odeslano, celkem);
        Ok(())
    }
}

fn chyba(e: io::Error) -> String {
    t!("Spojení s plotrem selhalo: {0}", e)
}

fn bloky_konce() -> Vec<Vec<u8>> {
    bloky(&crate::uloha::KONEC.map(String::from))
}

pub fn bloky(prikazy: &[String]) -> Vec<Vec<u8>> {
    let mut hotove: Vec<Vec<u8>> = Vec::new();
    for p in prikazy {
        match hotove.last_mut() {
            Some(b) if b.len() + p.len() < BLOK => b.extend_from_slice(p.as_bytes()),
            _ => hotove.push(p.as_bytes().to_vec()),
        }
        hotove.last_mut().unwrap().push(b';');
    }
    hotove
}
