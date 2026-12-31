//! Volba připojení. Jak se s plotrem mluví, řeší [`usb`] a [`bluetooth`].

use std::sync::mpsc::Sender;

use serde::{Deserialize, Serialize};

use crate::bluetooth::{self, Zarizeni};
use crate::usb;

/// Plotr připravený přijmout úlohu, ať je připojený jakkoli.
pub trait Stroj: Send {
    /// Pozdraví plotr, když to připojení potřebuje. Ničím nehýbe.
    fn navaz(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// Jestli spojení pořád drží. Plotru nic neposílá a nečeká.
    fn zije(&mut self) -> bool {
        true
    }

    /// Ověří, že plotr odpovídá. Nic neřeže.
    fn priprav(&mut self) -> Result<(), String>;

    /// Pošle dávku. `postup(odesláno, celkem)` vrací `false`, když má přestat.
    /// Po přerušení plotr dojede, co má v paměti, zvedne nástroj a vrátí se na počátek.
    fn posli(&mut self, prikazy: &[String], postup: &mut dyn FnMut(usize, usize) -> bool) -> Result<(), String>;

    /// Spojení má zůstat otevřené, dokud plotr nedojede.
    fn drz_spojeni(&self) -> bool {
        false
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Pripojeni {
    /// Prázdný port znamená, že se plotr najde sám.
    Usb(String),
    Bluetooth(Zarizeni),
}

impl Pripojeni {
    /// `dal` vrací `false`, když už o připojení nikdo nestojí.
    pub fn otevri(&self, dal: &mut dyn FnMut() -> bool) -> Result<Box<dyn Stroj>, String> {
        Ok(match self {
            Pripojeni::Usb(port) => Box::new(usb::Plotr::otevri(port)?),
            Pripojeni::Bluetooth(z) => Box::new(bluetooth::Plotr::otevri(z.adresa, dal)?),
        })
    }
}

/// Otevřené spojení půjčené na jednu úlohu. Po ní se vrátí kanálem `zpet`,
/// po chybě se zavře, protože není jisté, co plotr stihl přijmout.
pub struct Pujceny {
    stroj: Option<Box<dyn Stroj>>,
    zpet: Sender<Box<dyn Stroj>>,
}

impl Pujceny {
    pub fn novy(stroj: Box<dyn Stroj>, zpet: Sender<Box<dyn Stroj>>) -> Pujceny {
        Pujceny { stroj: Some(stroj), zpet }
    }

    fn s_plotrem(&mut self, co: impl FnOnce(&mut dyn Stroj) -> Result<(), String>) -> Result<(), String> {
        let s = self.stroj.as_mut().ok_or(t!("Spojení s plotrem už skončilo."))?;
        let v = co(s.as_mut());
        if v.as_ref().is_err_and(|e| e != usb::preruseno()) {
            self.stroj = None;
        }
        v
    }
}

impl Stroj for Pujceny {
    fn zije(&mut self) -> bool {
        let zije = self.stroj.as_mut().is_some_and(|s| s.zije());
        if !zije {
            self.stroj = None;
        }
        zije
    }

    fn priprav(&mut self) -> Result<(), String> {
        self.s_plotrem(|s| s.priprav())
    }

    fn posli(&mut self, prikazy: &[String], postup: &mut dyn FnMut(usize, usize) -> bool) -> Result<(), String> {
        self.s_plotrem(|s| s.posli(prikazy, postup))
    }

    fn drz_spojeni(&self) -> bool {
        self.stroj.as_ref().is_some_and(|s| s.drz_spojeni())
    }
}

impl Drop for Pujceny {
    fn drop(&mut self) {
        if let Some(s) = self.stroj.take() {
            // Když už ho nikdo nechce, zavře se.
            let _ = self.zpet.send(s);
        }
    }
}
