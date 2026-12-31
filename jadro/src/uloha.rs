//! Sestavení úlohy pro plotr v HPGL podle PROTOCOL.md.

use std::f64::consts::FRAC_PI_2;

use serde::{Deserialize, Serialize};

use crate::geometrie::{Bod, Tvar, bod};
use crate::operace::Operace;
use crate::{JEDNOTEK_NA_MM, PODLOZKA_MM, draha};

/// Zvedne nástroj a vrátí se na počátek.
pub const KONEC: [&str; 4] = ["PU0,0", "SP2", "PU0,0", "PG"];

/// Opatrné meze, ne ověřená maxima stroje. Nejvyšší síly, jaké používá ExactCut.
pub const MEZ_SILY: std::ops::RangeInclusive<u32> = 10..=300;
pub const MEZ_SILY_RYHY: std::ops::RangeInclusive<u32> = 10..=430;
pub const MEZ_RYCHLOSTI: std::ops::RangeInclusive<u32> = 10..=300;

pub fn mez_sily(o: Operace) -> std::ops::RangeInclusive<u32> {
    if o == Operace::Ryha { MEZ_SILY_RYHY } else { MEZ_SILY }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Nastroj {
    /// Přítlak v gramech.
    pub sila: u32,
    pub rychlost: u32,
    pub pruchodu: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub nazev: String,
    pub rez: Nastroj,
    /// Posun ostří za osou držáku v mm.
    pub posun: f64,
    /// `None` = hodnoty ještě nejsou vyzkoušené a musí je zadat uživatel.
    pub ryha: Option<Nastroj>,
    pub tuzka: Option<Nastroj>,
}

impl Default for Material {
    fn default() -> Self {
        Material {
            nazev: "Papír".into(),
            rez: Nastroj { sila: 180, rychlost: 100, pruchodu: 1 },
            posun: 0.40,
            ryha: Some(Nastroj { sila: 300, rychlost: 100, pruchodu: 1 }),
            // Podle 100g papíru, na plotru zatím nevyzkoušené.
            tuzka: Some(Nastroj { sila: 180, rychlost: 150, pruchodu: 1 }),
        }
    }
}

/// Půl kroku plotru. Takhle blízko za okrajem už bod leží na něm.
const NA_OKRAJI: f64 = 0.5 / JEDNOTEK_NA_MM;

fn chybi(o: Operace) -> String {
    format!("{o}: {}", t!("chybí síla a rychlost"))
}

/// Souvislý tah nástroje v mm, tak jak pojede osa držáku.
#[derive(Clone, Debug)]
pub struct Tah {
    pub operace: Operace,
    pub osa: Vec<Bod>,
}

/// Jedna dávka pro plotr. Mezi dávkami se mění nástroj v levém držáku.
#[derive(Clone, Debug)]
pub struct Davka {
    /// V pořadí, jak pojedou.
    pub operace: Vec<Operace>,
    pub tahy: Vec<Tah>,
    pub prikazy: Vec<String>,
}

impl Davka {
    pub fn hpgl(&self) -> String {
        self.prikazy.iter().map(|p| format!("{p};\n")).collect()
    }
}

pub fn sestav(cary: &[(Operace, Tvar)], m: &Material) -> Result<Vec<Davka>, String> {
    if !(0.0..=1.0).contains(&m.posun) {
        return Err(t!("posun ostří musí být 0 až 1 mm").into());
    }
    for (o, t) in cary.iter().filter(|c| c.0 != Operace::Nic) {
        if t.body.iter().any(|&p| draha::za_okrajem(p) > NA_OKRAJI) {
            return Err(t!("{0} přesahuje přes okraj podložky. Posuň objekt celý na podložku nebo ho zmenši.", o));
        }
    }
    let je = |o| cary.iter().any(|c| c.0 == o);
    // Tužka i rýha jsou v levém držáku, takže spolu v jedné dávce být nemůžou.
    let rozdeleni: Vec<Vec<Operace>> = if je(Operace::Tuzka) && je(Operace::Ryha) {
        vec![vec![Operace::Tuzka], vec![Operace::Ryha, Operace::Rez]]
    } else {
        vec![vec![Operace::Tuzka, Operace::Ryha, Operace::Rez]]
    };
    let mut davky = Vec::new();
    for skupina in rozdeleni {
        let operace: Vec<Operace> = skupina.into_iter().filter(|&o| je(o)).collect();
        if !operace.is_empty() {
            davky.push(davka(operace, cary, m)?);
        }
    }
    Ok(davky)
}

/// Posuny ostří ve zkoušce, ve dvou řadách po čtyřech.
pub const ZKOUSKA_POSUNY: [f64; 8] = [0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50, 0.55];
/// Každá síla má dvě řady, shora dolů.
pub const ZKOUSKA_SILY: [u32; 2] = [150, 180];

/// Čtverce 10 × 10 mm, každý s jiným posunem ostří nebo silou, aby šlo
/// na papíru vybrat ten s nejostřejšími rohy. Leží 15 až 70 mm od počátku,
/// takže stačí papír 100 × 100 mm.
pub fn zkouska(rychlost: u32) -> Result<Davka, String> {
    if !MEZ_RYCHLOSTI.contains(&rychlost) {
        return Err(t!("povolená rychlost je 10 až 300").into());
    }
    let op = Operace::Rez;
    let mut d = Davka { operace: vec![op], tahy: Vec::new(), prikazy: vec!["IN".into(), "SP1".into()] };
    let mut smer = FRAC_PI_2;
    for (skupina, sila) in ZKOUSKA_SILY.into_iter().enumerate() {
        d.prikazy.extend([format!("FS{sila}"), format!("VS{rychlost}")]);
        if skupina == 0 {
            d.pridej(op, vec![bod(1.0, 1.0), bod(1.0, 1.75)]);
        }
        for (i, posun) in ZKOUSKA_POSUNY.into_iter().enumerate() {
            let (x, y) = (15.0 + 15.0 * (i % 4) as f64, 15.0 + 15.0 * (2 * skupina + i / 4) as f64);
            // Začátek uprostřed levé strany a směr dolů, kam nůž už míří.
            let body = vec![bod(x, y + 5.0), bod(x, y + 10.0), bod(x + 10.0, y + 10.0), bod(x + 10.0, y), bod(x, y)];
            let tvar = Tvar { rovne: vec![true; body.len()], body, uzavreny: true };
            d.pridej(op, draha::osa_noze(&tvar, posun, &mut smer));
        }
    }
    d.prikazy.extend(KONEC.map(String::from));
    Ok(d)
}

/// Síly rýhy ve zkoušce, shora dolů. Vlevo jeden průchod, vpravo dva.
pub const ZKOUSKA_RYHY: [u32; 4] = [180, 220, 260, 300];
/// Pokračování pro tuhý papír.
pub const ZKOUSKA_SILNE_RYHY: [u32; 4] = [300, 340, 380, 430];

/// Osm kartiček 34 × 16 mm, každá s rýhou uprostřed, aby šlo ohyb vyzkoušet
/// na každé zvlášť. Rýha jde levým nástrojem, obrys nožem.
pub fn zkouska_ryhy(m: &Material, sily: [u32; 4]) -> Result<Davka, String> {
    let (ryha, rez) = (Operace::Ryha, Operace::Rez);
    let (w, h) = (34.0, 16.0);
    let karticky = || {
        sily.into_iter()
            .enumerate()
            .flat_map(move |(r, sila)| [0, 1].map(|s| (12.0 + 40.0 * s as f64, 12.0 + 20.0 * r as f64, sila, s + 1)))
    };
    let mut d = Davka { operace: vec![ryha, rez], tahy: Vec::new(), prikazy: vec!["IN".into(), "SP2".into()] };
    for (x, y, sila, pruchodu) in karticky() {
        d.prikazy.extend([format!("FS{sila}"), "VS100".into()]);
        for _ in 0..pruchodu {
            d.pridej(ryha, vec![bod(x + 1.0, y + h / 2.0), bod(x + w - 1.0, y + h / 2.0)]);
        }
    }
    d.prikazy.extend(["SP1".into(), format!("FS{}", m.rez.sila), format!("VS{}", m.rez.rychlost)]);
    d.pridej(rez, vec![bod(1.0, 1.0), bod(1.0, 1.75)]);
    let mut smer = FRAC_PI_2;
    for (x, y, ..) in karticky() {
        // Začátek na levé straně mimo rýhu a směr dolů, kam nůž už míří.
        let body = vec![bod(x, y + 4.0), bod(x, y + h), bod(x + w, y + h), bod(x + w, y), bod(x, y)];
        let tvar = Tvar { rovne: vec![true; body.len()], body, uzavreny: true };
        d.pridej(rez, draha::osa_noze(&tvar, m.posun, &mut smer));
    }
    d.prikazy.extend(KONEC.map(String::from));
    Ok(d)
}

/// Rychlosti obou kartiček ve zkoušce Bluetooth, zleva.
pub const ZKOUSKA_BT_RYCHLOSTI: [u32; 2] = [20, 200];

/// Zkouška Bluetooth na papír 100 × 100 mm, dvě dávky. První: dvě kartičky
/// 30 × 30 mm s rýhou uprostřed, každá jinou rychlostí. Druhá: husté čáry
/// levým nástrojem, které se mají v půlce zastavit.
pub fn zkouska_bt(m: &Material) -> Result<[Davka; 2], String> {
    let (ryha, rez, a) = (Operace::Ryha, Operace::Rez, 30.0);
    let sila_ryhy = m.ryha.ok_or(chybi(Operace::Ryha))?.sila;
    let karticky = || ZKOUSKA_BT_RYCHLOSTI.into_iter().enumerate().map(|(i, r)| (15.0 + 40.0 * i as f64, 12.0, r));
    let zacatek = |operace, drzak: &str| Davka { operace, tahy: Vec::new(), prikazy: vec!["IN".into(), drzak.into()] };

    let mut d = zacatek(vec![ryha, rez], "SP2");
    d.prikazy.extend([format!("FS{sila_ryhy}"), "VS100".into()]);
    for (x, y, _) in karticky() {
        d.pridej(ryha, vec![bod(x + 1.0, y + a / 2.0), bod(x + a - 1.0, y + a / 2.0)]);
    }
    d.prikazy.extend(["SP1".into(), format!("FS{}", m.rez.sila)]);
    let mut smer = FRAC_PI_2;
    for (i, (x, y, rychlost)) in karticky().enumerate() {
        d.prikazy.push(format!("VS{rychlost}"));
        if i == 0 {
            d.pridej(rez, vec![bod(1.0, 1.0), bod(1.0, 1.75)]);
        }
        let body = vec![bod(x, y + 5.0), bod(x, y + a), bod(x + a, y + a), bod(x + a, y), bod(x, y)];
        let tvar = Tvar { rovne: vec![true; body.len()], body, uzavreny: true };
        d.pridej(rez, draha::osa_noze(&tvar, m.posun, &mut smer));
    }

    // Body po 1 mm, aby se úloha do paměti plotru nevešla celá.
    let mut z = zacatek(vec![ryha], "SP2");
    z.prikazy.extend(["FS150".into(), "VS50".into()]);
    let radek = |r: u32| (0..=80).map(move |i| bod(10.0 + if r.is_multiple_of(2) { i } else { 80 - i } as f64, 52.0 + r as f64));
    z.pridej(ryha, (0..40).flat_map(radek).collect());
    for d in [&mut d, &mut z] {
        d.prikazy.extend(KONEC.map(String::from));
    }
    Ok([d, z])
}

fn davka(operace: Vec<Operace>, cary: &[(Operace, Tvar)], m: &Material) -> Result<Davka, String> {
    let mut d = Davka { operace: operace.clone(), tahy: Vec::new(), prikazy: vec!["IN".into()] };
    for op in operace {
        let (n, drzak) = match op {
            Operace::Rez => (Some(m.rez), 1),
            Operace::Ryha => (m.ryha, 2),
            Operace::Tuzka => (m.tuzka, 2),
            Operace::Nic => continue,
        };
        let n = n.ok_or(chybi(op))?;
        let mez = mez_sily(op);
        if !mez.contains(&n.sila) {
            return Err(t!("{0}: povolená síla je {1} až {2}", op, mez.start(), mez.end()));
        }
        if !MEZ_RYCHLOSTI.contains(&n.rychlost) {
            return Err(t!("{0}: povolená rychlost je 10 až 300", op));
        }
        if !(1..=10).contains(&n.pruchodu) {
            return Err(t!("{0}: povolený počet průchodů je 1 až 10", op));
        }
        d.prikazy.extend([format!("SP{drzak}"), format!("FS{}", n.sila), format!("VS{}", n.rychlost)]);

        let tvary = cary.iter().filter(|c| c.0 == op).map(|c| c.1.clone());
        // Krátký zářez u počátku natočí nůž do směru +Y.
        let mut smer = FRAC_PI_2;
        if op == Operace::Rez {
            let z = draha::misto_zarezu(cary.iter().filter(|c| c.0 != Operace::Nic).map(|c| &c.1), 0.75);
            d.pridej(op, vec![z, bod(z.x, z.y + 0.75)]);
        }
        for tvar in draha::serad(tvary.map(Tvar::zacatek_na_rovne).collect()) {
            let tvar = if op == Operace::Rez { tvar.po_smeru(smer) } else { tvar };
            for _ in 0..n.pruchodu {
                let tahy = match op {
                    Operace::Rez => draha::tahy_noze(&tvar, m.posun, &mut smer),
                    _ => vec![tvar.obrys()],
                };
                for osa in tahy {
                    d.pridej(op, osa);
                }
            }
        }
    }
    // Stejný konec jako ExactCut.
    d.prikazy.extend(KONEC.map(String::from));
    Ok(d)
}

impl Davka {
    /// Osa se nejvýš o kousek přitáhne na okraj, plotr polohu mimo podložku nedostane.
    fn pridej(&mut self, operace: Operace, mut osa: Vec<Bod>) {
        let mut minuly = None;
        for p in &mut osa {
            *p = bod(p.x.clamp(0.0, PODLOZKA_MM), p.y.clamp(0.0, PODLOZKA_MM));
            let b = ((p.x * JEDNOTEK_NA_MM).round() as i64, (p.y * JEDNOTEK_NA_MM).round() as i64);
            if minuly != Some(b) {
                let prikaz = if minuly.is_none() { "PU" } else { "PD" };
                self.prikazy.push(format!("{prikaz}{},{}", b.0, b.1));
            }
            minuly = Some(b);
        }
        self.tahy.push(Tah { operace, osa });
    }
}
