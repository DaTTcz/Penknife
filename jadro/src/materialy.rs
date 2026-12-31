//! Knihovna materiálů na disku.

use std::path::Path;

use crate::projekt::uloz_bezpecne;
use crate::uloha::{Material, Nastroj};

/// Název, síla a rychlost řezu, síla rýhy (0 = nezná se).
/// Hodnoty používá ExactCut, u nás jsou vyzkoušené jen ty pro první materiál.
pub(crate) const TABULKA: [(&str, u32, u32, u32); 30] = [
    ("Kancelářský papír A4", 180, 300, 0),
    ("Křídový papír 130 g", 170, 300, 0),
    ("Křídový papír 200 g", 220, 150, 400),
    ("Křídový papír 250 g", 260, 100, 410),
    ("Lesklý fotopapír 210 g", 220, 150, 380),
    ("Lesklý fotopapír 230 g", 250, 100, 390),
    ("Kraftový papír 100 g", 180, 150, 0),
    ("Kraftový papír 150 g", 200, 150, 350),
    ("Kraftový papír 250 g", 260, 100, 400),
    ("Strukturovaný papír 100 g", 190, 200, 300),
    ("Strukturovaný papír 150 g", 200, 100, 350),
    ("Strukturovaný papír 230 g", 230, 50, 400),
    ("Barevný karton 200 g", 210, 100, 350),
    ("Karton 250 g", 270, 100, 400),
    ("Karton 300 g", 300, 50, 430),
    ("Třpytivý karton", 280, 50, 0),
    ("Samolepicí karton", 240, 100, 0),
    ("Vinyl běžný", 180, 300, 0),
    ("Vinyl lesklý", 200, 200, 0),
    ("Vinyl matný 1", 180, 300, 0),
    ("Vinyl matný 2", 185, 300, 0),
    ("Vinyl perleťový", 190, 250, 0),
    ("Vinyl z tvrdého plastu", 260, 150, 0),
    ("Vinyl přenosový", 190, 300, 0),
    ("Přenosová fólie", 240, 100, 0),
    ("Nažehlovací fólie černá", 180, 250, 0),
    ("Nažehlovací fólie barevná", 190, 200, 0),
    ("Nažehlovací fólie matná zlatá", 210, 300, 0),
    ("Nažehlovací fólie třpytivá", 220, 200, 0),
    ("Nažehlovací fólie laserová", 240, 200, 0),
];

pub fn vychozi() -> Vec<Material> {
    let z_tabulky = TABULKA.map(|(nazev, sila, rychlost, ryha)| Material {
        nazev: nazev.into(),
        rez: Nastroj { sila, rychlost, pruchodu: 1 },
        // Rychlost rýhy ExactCut neuvádí, 100 je vyzkoušená na papíru.
        ryha: (ryha > 0).then_some(Nastroj { sila: ryha, rychlost: 100, pruchodu: 1 }),
        // Pro tužku ExactCut u papírů hodnoty nemá.
        tuzka: None,
        ..Default::default()
    });
    std::iter::once(Material::default()).chain(z_tabulky).collect()
}

/// Chybějící soubor znamená první spuštění.
pub fn nacti(cesta: &Path) -> Result<Vec<Material>, String> {
    match std::fs::read_to_string(cesta) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vychozi()),
        Err(e) => Err(format!("{}: {e}", cesta.display())),
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{}: {e}", cesta.display())),
    }
}

pub fn uloz(cesta: &Path, m: &[Material]) -> Result<(), String> {
    if let Some(d) = cesta.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let t = serde_json::to_string_pretty(m).expect("materiály jdou vždy zapsat");
    uloz_bezpecne(cesta, &t).map_err(|e| format!("{}: {e}", cesta.display()))
}
