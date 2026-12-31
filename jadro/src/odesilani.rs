//! Odesílání na pozadí, aby okno nezamrzlo.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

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
    /// Plotr už z téhle části něco dostal, takže by ji další pokus řezal podruhé.
    pub zacalo: bool,
    prijem: Receiver<(usize, Stav)>,
    pokyn: Sender<()>,
    stop: Arc<AtomicBool>,
}

impl Odesilani {
    /// Začne částí `od` (od 1), předchozí už plotr udělal. `otevri` dostane
    /// funkci, která vrací `false`, když už o spojení nikdo nestojí.
    /// `probud` se zavolá po každé změně stavu.
    pub fn spust(
        otevri: impl FnOnce(&mut dyn FnMut() -> bool) -> Result<Box<dyn Stroj>, String> + Send + 'static,
        davky: Vec<Davka>,
        od: usize,
        probud: impl Fn() + Send + 'static,
    ) -> Odesilani {
        let (hlas, prijem) = channel();
        let (pokyn, pokyny) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (casti, s) = (davky.len(), stop.clone());
        thread::spawn(move || {
            let posledni = std::cell::Cell::new(od);
            let ohlas = |cast, stav| {
                posledni.set(cast);
                let _ = hlas.send((cast, stav));
                probud();
            };
            let mut plotr = None;
            let stav = match beh(otevri, &mut plotr, &davky, od, &ohlas, &pokyny, &s) {
                Ok(()) => Stav::Hotovo,
                Err(e) => Stav::Chyba(e),
            };
            ohlas(posledni.get(), stav);
            // Dokud se `Odesilani` nezahodí, plotr může dojíždět.
            if plotr.as_ref().is_some_and(|p| p.drz_spojeni()) {
                while pokyny.recv().is_ok() {}
            }
        });
        Odesilani { stav: Stav::Pripravuji, cast: od, casti, zacalo: false, prijem, pokyn, stop }
    }

    pub fn aktualizuj(&mut self) {
        while let Ok((c, s)) = self.prijem.try_recv() {
            self.zacalo = match s {
                Stav::Posilam { .. } => true,
                _ => self.zacalo && c == self.cast,
            };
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
    otevri: impl FnOnce(&mut dyn FnMut() -> bool) -> Result<Box<dyn Stroj>, String>,
    plotr: &mut Option<Box<dyn Stroj>>,
    davky: &[Davka],
    od: usize,
    ohlas: &dyn Fn(usize, Stav),
    pokyny: &Receiver<()>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let zruseno = || t!("Zrušeno, tahle část se neposlala.").to_string();
    // Než se člověk rozhodne, spojení se udržuje a pozná se, že spadlo.
    let cekej = |plotr: &mut Box<dyn Stroj>| {
        let mut kontrola = Instant::now();
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(zruseno());
            }
            match pokyny.recv_timeout(Duration::from_millis(100)) {
                Ok(()) if !stop.load(Ordering::Relaxed) => return Ok(()),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                _ => return Err(zruseno()),
            }
            if kontrola.elapsed() > Duration::from_secs(1) {
                kontrola = Instant::now();
                if !plotr.zije() {
                    return Err(t!("Plotr se odpojil.").into());
                }
            }
        }
    };
    ohlas(od, Stav::Pripravuji);
    let plotr = plotr.insert(otevri(&mut || !stop.load(Ordering::Relaxed))?);
    for (i, d) in davky.iter().enumerate().skip(od - 1) {
        let cast = i + 1;
        if cast > od {
            let nastroj = d.operace.first().copied().unwrap_or(Operace::Ryha);
            ohlas(cast, Stav::Vymena { nastroj });
            cekej(plotr)?;
            ohlas(cast, Stav::Pripravuji);
        }
        plotr.priprav()?;
        ohlas(cast, Stav::Potvrzeni { operace: d.operace.clone() });
        cekej(plotr)?;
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
