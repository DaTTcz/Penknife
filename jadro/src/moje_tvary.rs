//! Tvary, kterými si uživatel doplnil nabídku. Leží vedle nastavení, takže
//! přežijí aktualizaci programu.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::geometrie::bod;
use crate::operace::Operace;
use crate::projekt::{Objekt, Projekt, uloz_bezpecne};
use crate::svg::Cara;

#[derive(Serialize, Deserialize)]
struct Soubor {
    tvary: Vec<Objekt>,
}

/// Chybějící soubor = žádné tvary. Poškozený se odloží stranou, aby ho další uložení nepřepsalo.
pub fn nacti(cesta: &Path) -> Result<Vec<Objekt>, String> {
    let data = match std::fs::read(cesta) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        d => d.map_err(|e| format!("{}: {e}", cesta.display()))?,
    };
    serde_json::from_slice::<Soubor>(&data).map(|s| s.tvary).map_err(|e| {
        let stranou = cesta.with_extension("poskozene.json");
        let kam = match std::fs::rename(cesta, &stranou) {
            Ok(()) => t!("Odložil jsem ho do {0}.", stranou.display()),
            Err(e) => t!("Nejde odložit stranou: {0}", e),
        };
        t!("Soubor s vlastními tvary nejde přečíst: {0}. {1}", e, kam)
    })
}

pub fn uloz(cesta: &Path, tvary: &[Objekt]) -> Result<(), String> {
    let chyba = |e: std::io::Error| format!("{}: {e}", cesta.display());
    if let Some(s) = cesta.parent() {
        std::fs::create_dir_all(s).map_err(chyba)?;
    }
    let s = serde_json::to_string(&Soubor { tvary: tvary.to_vec() }).map_err(|e| e.to_string())?;
    uloz_bezpecne(cesta, &s).map_err(chyba)
}

/// Vlastní tvar z vybraných objektů. Jediný zůstane upravitelný, z více se
/// stane jedna kresba. Barvy přiřazené v projektu se převedou na základní.
pub fn z_vyberu(p: &Projekt, vybrane: &[&Objekt]) -> Option<Objekt> {
    if let [o] = vybrane {
        let mut o = p.se_zakladnimi_barvami(o);
        o.stred = bod(0.0, 0.0);
        return Some(o);
    }
    let mut cary = Vec::new();
    for o in vybrane {
        let o = p.se_zakladnimi_barvami(o);
        let t = o.transformace();
        for (typ, c) in o.casti() {
            let operace = typ.or(o.operace);
            if operace != Some(Operace::Nic) {
                cary.push(Cara { cesta: c.cesta.po(&t), barva: operace.map_or(c.barva, Operace::barva) });
            }
        }
    }
    let mut o = Objekt::z_kresby("Vlastní tvar", cary)?;
    o.stred = bod(0.0, 0.0);
    Some(o)
}
