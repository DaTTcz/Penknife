//! Odesílání na pozadí, aby okno nezamrzlo.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use crate::operace::Operace;
use crate::pripojeni::Stroj;
use crate::uloha::Davka;

#[derive(Clone, Debug, PartialEq)]
pub enum Stav {
    /// Ptá se plotru, jestli je připravený.
    Pripravuji,
    /// Plotr má dojet a nástroj v levém držáku se má vyměnit. Čeká na [`Odesilani::pokracuj`].
    Vymena { nastroj: Operace },
    /// Plotr je připravený, řezat začne až po [`Odesilani::pokracuj`].
    Potvrzeni { operace: Vec<Operace> },
    Posilam { odeslano: usize, celkem: usize },
    Hotovo,
    Chyba(String),
}

pub struct Odesilani {
    pub stav: Stav,
    /// Kolikátá dávka z kolika, od 1.
    pub cast: usize,
    pub casti: usize,
    prijem: Receiver<(usize, Stav)>,
    pokyn: Sender<()>,
    stop: Arc<AtomicBool>,
}

impl Odesilani {
    /// `probud` se zavolá po každé změně stavu.
    pub fn spust(
        otevri: impl FnOnce() -> Result<Box<dyn Stroj>, String> + Send + 'static,
        davky: Vec<Davka>,
        probud: impl Fn() + Send + 'static,
    ) -> Odesilani {
        let (hlas, prijem) = channel();
        let (pokyn, pokyny) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (casti, s) = (davky.len(), stop.clone());
        thread::spawn(move || {
            let posledni = std::cell::Cell::new(1);
            let ohlas = |cast, stav| {
                posledni.set(cast);
                let _ = hlas.send((cast, stav));
                probud();
            };
            let mut plotr = None;
            let stav = match beh(otevri, &mut plotr, davky, &ohlas, &pokyny, &s) {
                Ok(()) => Stav::Hotovo,
                Err(e) => Stav::Chyba(e),
            };
            ohlas(posledni.get(), stav);
            // Dokud se `Odesilani` nezahodí, plotr může dojíždět.
            if plotr.as_ref().is_some_and(|p| p.drz_spojeni()) {
                while pokyny.recv().is_ok() {}
            }
        });
        Odesilani { stav: Stav::Pripravuji, cast: 1, casti, prijem, pokyn, stop }
    }

    pub fn aktualizuj(&mut self) {
        while let Ok((c, s)) = self.prijem.try_recv() {
            (self.cast, self.stav) = (c, s);
        }
    }

    pub fn pokracuj(&mut self) {
        self.stav = Stav::Pripravuji; // druhé kliknutí už nic nepotvrdí
        let _ = self.pokyn.send(());
    }

    pub fn zastav(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn skoncilo(&self) -> bool {
        matches!(self.stav, Stav::Hotovo | Stav::Chyba(_))
    }
}

/// Zavřené okno nesmí nechat plotr řezat dál.
impl Drop for Odesilani {
    fn drop(&mut self) {
        self.zastav();
    }
}

fn beh(
    otevri: impl FnOnce() -> Result<Box<dyn Stroj>, String>,
    plotr: &mut Option<Box<dyn Stroj>>,
    davky: Vec<Davka>,
    ohlas: &dyn Fn(usize, Stav),
    pokyny: &Receiver<()>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let zruseno = || Err(t!("Zrušeno, tahle část se neposlala.").to_string());
    let cekej = || loop {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        match pokyny.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(()) => return !stop.load(Ordering::Relaxed),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return false,
        }
    };
    ohlas(1, Stav::Pripravuji);
    let plotr = plotr.insert(otevri()?);
    for (i, d) in davky.iter().enumerate() {
        let cast = i + 1;
        if i > 0 {
            let nastroj = d.operace.first().copied().unwrap_or(Operace::Ryha);
            ohlas(cast, Stav::Vymena { nastroj });
            if !cekej() {
                return zruseno();
            }
            ohlas(cast, Stav::Pripravuji);
        }
        plotr.priprav()?;
        ohlas(cast, Stav::Potvrzeni { operace: d.operace.clone() });
        if !cekej() {
            return zruseno();
        }
        let mut minule = usize::MAX;
        plotr.posli(&d.prikazy, &mut |odeslano, celkem| {
            if minule != odeslano {
                minule = odeslano;
                ohlas(cast, Stav::Posilam { odeslano, celkem });
            }
            !stop.load(Ordering::Relaxed)
        })?;
    }
    Ok(())
}
