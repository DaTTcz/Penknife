//! Nastavení programu, které se pamatuje mezi spuštěními.

use std::path::PathBuf;

use jadro::bluetooth::Zarizeni;
use jadro::pripojeni::Pripojeni;
use jadro::projekt::uloz_bezpecne;
use jadro::usb;
use serde::{Deserialize, Serialize};

use crate::vzhled::Vzhled;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Nastaveni {
    /// Naposledy byl plotr připojený přes Bluetooth.
    pub bluetooth: bool,
    /// Poslední plotr s Bluetooth.
    pub plotr: Option<Zarizeni>,
    pub kdeconnect: crate::kdeconnect::Volba,
    pub vzhled: Vzhled,
    /// Kód jazyka, `None` = podle systému.
    pub jazyk: Option<String>,
    /// Rozteč hlavních čar mřížky podložky v mm.
    pub mrizka: f64,
    pub mrizka_vedlejsi: f64,
    /// Mezery a otáčení při skládání na podložku.
    pub skladani: jadro::skladani::Volby,
}

pub const MEZ_MRIZKY: std::ops::RangeInclusive<f64> = 0.5..=100.0;

impl Default for Nastaveni {
    fn default() -> Self {
        Nastaveni {
            bluetooth: false,
            plotr: None,
            kdeconnect: Default::default(),
            vzhled: Vzhled::System,
            jazyk: None,
            mrizka: 10.0,
            mrizka_vedlejsi: 1.0,
            skladani: Default::default(),
        }
    }
}

impl Nastaveni {
    /// Vedlejší čáry nikdy nejsou řidší než hlavní.
    pub fn srovnej_mrizku(&mut self) {
        self.mrizka = self.mrizka.clamp(*MEZ_MRIZKY.start(), *MEZ_MRIZKY.end());
        self.mrizka_vedlejsi = self.mrizka_vedlejsi.clamp(*MEZ_MRIZKY.start(), self.mrizka);
    }

    /// Hlavní a vedlejší rozteč.
    pub fn roztece(&self) -> [f64; 2] {
        [self.mrizka, self.mrizka_vedlejsi]
    }

    fn cesta() -> Option<PathBuf> {
        Some(dirs::config_dir()?.join("penknife").join("nastaveni.json"))
    }

    /// Chybějící nebo poškozený soubor znamená výchozí nastavení, nic důležitého v něm není.
    pub fn nacti() -> Self {
        let data = Self::cesta().and_then(|c| std::fs::read(c).ok());
        let mut n: Nastaveni = data.and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        n.srovnej_mrizku();
        n.skladani = n.skladani.v_mezich();
        n
    }

    pub fn uloz(&self) -> Result<(), String> {
        let cesta = Self::cesta().ok_or(t!("Nenašel jsem složku pro nastavení."))?;
        if let Some(s) = cesta.parent() {
            std::fs::create_dir_all(s).map_err(|e| format!("{}: {e}", s.display()))?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        uloz_bezpecne(&cesta, &text).map_err(|e| format!("{}: {e}", cesta.display()))
    }

    /// Naposledy použitý plotr, jinak jakýkoli na USB.
    pub fn pripojeni(&self) -> Pripojeni {
        match &self.plotr {
            Some(z) if self.bluetooth => Pripojeni::Bluetooth(z.clone()),
            _ => Pripojeni::Usb(std::env::var("PENKNIFE_PORT").unwrap_or(usb::PORT.into())),
        }
    }

    pub fn zapamatuj(&mut self, p: &Pripojeni) -> Result<(), String> {
        let mut n = self.clone();
        n.bluetooth = matches!(p, Pripojeni::Bluetooth(_));
        if let Pripojeni::Bluetooth(z) = p {
            n.plotr = Some(z.clone());
        }
        if n == *self {
            return Ok(());
        }
        *self = n;
        self.uloz()
    }
}
