//! Překlad textů programu.
//!
//! České znění je přímo v kódu v makru [`t!`](crate::t) a slouží jako klíč do
//! souborů `jazyky/*.json`. Nový jazyk = nový soubor a řádek v [`JAZYKY`].
//! Text, který v něm chybí, se ukáže anglicky, a když chybí i tam, česky.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Jazyk {
    /// Dvoupísmenný kód jako v nastavení systému.
    pub kod: &'static str,
    /// Jak si jazyk říká sám.
    pub nazev: &'static str,
    texty: &'static str,
}

pub const JAZYKY: &[Jazyk] = &[
    // Čeština je v kódu, soubor nemá.
    Jazyk { kod: "cs", nazev: "Čeština", texty: "{}" },
    Jazyk { kod: "en", nazev: "English", texty: include_str!("../../jazyky/en.json") },
];
const CS: usize = 0;
const EN: usize = 1;

static AKTIVNI: AtomicUsize = AtomicUsize::new(CS);

fn slovnik(i: usize) -> &'static HashMap<String, String> {
    static S: OnceLock<Vec<HashMap<String, String>>> = OnceLock::new();
    &S.get_or_init(|| JAZYKY.iter().map(|j| serde_json::from_str(j.texty).expect("soubor s překladem je platný")).collect())[i]
}

/// Neznámý kód se zapíše jako angličtina. Vrací, jestli se jazyk změnil.
pub fn nastav(kod: &str) -> bool {
    let i = JAZYKY.iter().position(|j| j.kod == kod).unwrap_or(EN);
    AKTIVNI.swap(i, Ordering::Relaxed) != i
}

pub fn aktivni() -> &'static Jazyk {
    &JAZYKY[AKTIVNI.load(Ordering::Relaxed)]
}

/// Jazyk programu pro nastavení systému, třeba `cs_CZ.UTF-8` nebo `en-US`.
pub fn pro_system(system: &str) -> &'static str {
    let kod = system.split(['-', '_', '.', '@']).next().unwrap_or_default().to_lowercase();
    match JAZYKY.iter().find(|j| j.kod == kod) {
        Some(j) => j.kod,
        // Slovákovi je čeština bližší než angličtina.
        None if kod == "sk" => "cs",
        None => "en",
    }
}

pub fn preloz(klic: &'static str) -> &'static str {
    let i = AKTIVNI.load(Ordering::Relaxed);
    if i == CS {
        return klic;
    }
    slovnik(i).get(klic).or_else(|| slovnik(EN).get(klic)).map_or(klic, String::as_str)
}

/// Doplní `{0}`, `{1}`… Překlad je může mít v jiném pořadí.
pub fn dosad(vzor: &str, hodnoty: &[&dyn Display]) -> String {
    let mut s = String::with_capacity(vzor.len() + 16);
    let mut zbytek = vzor;
    while let Some((pred, za)) = zbytek.split_once('{') {
        s += pred;
        let hodnota = za.split_once('}').and_then(|(n, dal)| Some((hodnoty.get(n.parse::<usize>().ok()?)?, dal)));
        zbytek = match hodnota {
            Some((h, dal)) => {
                s += &h.to_string();
                dal
            }
            None => {
                s.push('{');
                za
            }
        };
    }
    s + zbytek
}

/// Názvy, které objektům a materiálům dává program. V souborech zůstávají česky
/// a překládají se až při zobrazení, takže projekt sedí v každém jazyku.
pub fn nazvy() -> impl Iterator<Item = &'static str> {
    let tvary = crate::tvary::NABIDKA.iter().map(|t| t.0);
    let materialy = crate::materialy::TABULKA.iter().map(|m| m.0);
    let ostatni = ["Papír", "Kresba", "Spojená čára", "Společný obrys", "Vlastní tvar", "Spirograf", "Text"];
    tvary.chain(materialy).chain(ostatni)
}

/// Název od uživatele zůstane, jak je.
pub fn nazev(n: &str) -> &str {
    static V: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    V.get_or_init(|| nazvy().map(|n| (n, n)).collect()).get(n).map_or(n, |n| preloz(n))
}

/// Text v jazyku programu: `t!("Uložit")` je `&'static str`, `t!("Část {0}", n)` je `String`.
#[macro_export]
macro_rules! t {
    ($klic:literal) => {
        $crate::jazyk::preloz($klic)
    };
    ($klic:literal, $($h:expr),+ $(,)?) => {
        $crate::jazyk::dosad($crate::jazyk::preloz($klic), &[$(&$h as &dyn ::std::fmt::Display),+])
    };
}

/// Text v konstantě, přeloží se až při použití přes [`preloz`].
#[macro_export]
macro_rules! klic {
    ($klic:literal) => {
        $klic
    };
}
