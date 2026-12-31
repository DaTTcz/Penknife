//! Co se s čárou má stát a jak se to pozná z barvy.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Operace {
    Tuzka,
    Ryha,
    Rez,
    /// Čára se vynechá.
    Nic,
}

impl fmt::Display for Operace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Operace::Rez => t!("řez"),
            Operace::Ryha => t!("rýha"),
            Operace::Tuzka => t!("tužka"),
            Operace::Nic => t!("nic"),
        })
    }
}

impl Operace {
    /// Barva, kterou každý projekt pozná bez nastavování.
    pub fn barva(self) -> Option<Barva> {
        match self {
            Operace::Rez => Some(Barva(255, 0, 0)),
            Operace::Ryha => Some(Barva(0, 0, 255)),
            Operace::Tuzka => Some(Barva(0, 128, 0)),
            Operace::Nic => None,
        }
    }
}

impl FromStr for Operace {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_lowercase().as_str() {
            "rez" | "řez" => Ok(Operace::Rez),
            "ryha" | "rýha" => Ok(Operace::Ryha),
            "tuzka" | "tužka" => Ok(Operace::Tuzka),
            "nic" => Ok(Operace::Nic),
            _ => Err(t!("neznámá operace „{0}“ (rez, ryha, tuzka, nic)", s)),
        }
    }
}

/// V souboru projektu jako text `#rrggbb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Barva(pub u8, pub u8, pub u8);

impl From<Barva> for String {
    fn from(b: Barva) -> String {
        b.to_string()
    }
}

impl TryFrom<String> for Barva {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        s.parse()
    }
}

impl fmt::Display for Barva {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
}

impl FromStr for Barva {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let h = s.trim_start_matches('#');
        if h.len() == 6 && h.is_ascii() {
            let b = |i| u8::from_str_radix(&h[i..i + 2], 16);
            if let (Ok(r), Ok(g), Ok(m)) = (b(0), b(2), b(4)) {
                return Ok(Barva(r, g, m));
            }
        }
        Err(t!("barva „{0}“ není ve tvaru #rrggbb", s))
    }
}

impl Barva {
    /// Červená = řez, modrá = rýha, zelená = tužka, i v blízkých odstínech.
    /// Ostatní barvy vrací `None`, o těch rozhoduje uživatel.
    pub fn operace(self) -> Option<Operace> {
        let (r, g, b) = (self.0 as f64, self.1 as f64, self.2 as f64);
        let max = r.max(g).max(b);
        let rozdil = max - r.min(g).min(b);
        if max < 100.0 || rozdil < 0.5 * max {
            return None; // moc tmavá nebo šedivá
        }
        let odstin = if max == r {
            60.0 * ((g - b) / rozdil).rem_euclid(6.0)
        } else if max == g {
            60.0 * ((b - r) / rozdil + 2.0)
        } else {
            60.0 * ((r - g) / rozdil + 4.0)
        };
        let blizko = |cil: f64| {
            let d = (odstin - cil).rem_euclid(360.0);
            d.min(360.0 - d) <= 25.0
        };
        if blizko(0.0) {
            Some(Operace::Rez)
        } else if blizko(240.0) {
            Some(Operace::Ryha)
        } else if blizko(120.0) {
            Some(Operace::Tuzka)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn barvy() {
        let op = |s: &str| s.parse::<Barva>().unwrap().operace();
        for c in ["#ff0000", "#d40000", "#ed1c24"] {
            assert_eq!(op(c), Some(Operace::Rez), "{c}");
        }
        for c in ["#0000ff", "#000080", "#2222dd"] {
            assert_eq!(op(c), Some(Operace::Ryha), "{c}");
        }
        for c in ["#00ff00", "#008000", "#22b14c"] {
            assert_eq!(op(c), Some(Operace::Tuzka), "{c}");
        }
        for c in ["#000000", "#ffffff", "#808080", "#ffff00", "#ff00ff", "#00ffff", "#ff8800"] {
            assert_eq!(op(c), None, "{c}");
        }
        assert!("#ff00".parse::<Barva>().is_err());
        assert!("červená".parse::<Barva>().is_err());
    }
}
