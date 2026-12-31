//! Záznam o spojení s plotrem, podle kterého se dá zpětně zjistit, proč spadlo.
//! Je v něm jen čas a průběh, žádné adresy ani data kreseb. Zůstává v počítači.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const NEJVIC: u64 = 200 << 10;
static KAM: OnceLock<Mutex<PathBuf>> = OnceLock::new();

/// Bez zavolání se nic nezapisuje. Příliš dlouhý záznam začne znovu.
pub fn zapni(kam: PathBuf) {
    if kam.metadata().is_ok_and(|m| m.len() > NEJVIC) {
        let _ = std::fs::remove_file(&kam);
    }
    let _ = KAM.set(Mutex::new(kam));
    pis("--- start programu");
}

/// Chyba zápisu nevadí, záznam je jen pomůcka.
pub fn pis(co: &str) {
    let Some(kam) = KAM.get().and_then(|k| k.lock().ok()) else { return };
    let s = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&*kam) {
        let _ = writeln!(f, "{s} {:02}:{:02}:{:02} UTC {co}", s / 3600 % 24, s / 60 % 60, s % 60);
    }
}
