//! Objekty na podložce a uložení projektu.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::PODLOZKA_MM;
use crate::geometrie::{Bod, Cesta, Krok, Mez, Transformace, Tvar, bod};
use crate::operace::{Barva, Operace};
use crate::obrazek::Obrazek;
use crate::skupina::{Jak, Skupina};
use crate::svg::Cara;
use crate::text::Text;
use crate::tvary::Druh;
use crate::uloha::Material;
use crate::useky;

pub const PRIPONA: &str = "penknife";
/// Od verze 2 víc podložek, od verze 3 má každá svůj materiál, od verze 4 spirograf. Starší program
/// novější soubor odmítne, místo aby podložky ztratil nebo řezal špatnou silou.
const VERZE: u32 = 4;

pub fn nazev_barvy(b: Option<Barva>) -> String {
    b.map_or(t!("přechod nebo vzorek").into(), |b| b.to_string())
}

/// Z čeho objekt vznikl. Podle toho jde i po otevření projektu dál upravovat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Zdroj {
    Tvar { druh: Druh, sirka: f64, vyska: f64 },
    Text(Text),
    Obrazek(Obrazek),
    Skupina(Skupina),
    Lomena(Lomena),
}

/// Čára nakreslená perem, body v mm.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lomena {
    pub body: Vec<Bod>,
    pub uzavrena: bool,
}

impl Lomena {
    fn cesta(&self) -> Cesta {
        let mut k: Vec<Krok> = self.body.iter().map(|&b| Krok::L(b)).collect();
        if let Some(Krok::L(b)) = k.first().copied() {
            k[0] = Krok::M(b);
            if self.uzavrena {
                k.push(Krok::Z);
            }
        }
        Cesta(k)
    }

    /// Když konec splynul se začátkem, stane se z čáry uzavřený tvar.
    fn uzavri(&mut self) {
        let (n, b) = (self.body.len(), &self.body);
        if !self.uzavrena && n >= 4 && b[0].vzdalenost(b[n - 1]) < STEJNY_BOD {
            self.body.pop();
            self.uzavrena = true;
        }
    }
}

const STEJNY_BOD: f64 = 1e-3;

impl Zdroj {
    /// Čáry a obdélník, který zabírají. `None` = není co kreslit.
    fn cary(&self) -> Option<(Vec<Cara>, Mez)> {
        let cervena = |cesta| vec![Cara { cesta, barva: Operace::Rez.barva() }];
        let cary = match self {
            &Zdroj::Tvar { druh, sirka, vyska } => {
                return Some((cervena(druh.cesta(sirka, vyska)), Mez { od: bod(0.0, 0.0), kam: bod(sirka, vyska) }));
            }
            Zdroj::Text(t) => cervena(t.cesta()),
            Zdroj::Obrazek(o) => cervena(o.cesta()),
            Zdroj::Skupina(s) => s.cary(),
            Zdroj::Lomena(l) => cervena(l.cesta()),
        };
        let nic = Transformace::posun(bod(0.0, 0.0));
        let mez = Mez::z(cary.iter().flat_map(|c| c.cesta.tvary(&nic)).flat_map(|t| t.body))?;
        Some((cary, mez))
    }
}

/// Jeden importovaný soubor nebo vložený tvar, text či obrázek. Čáry jsou kolem středu [0, 0] v původní velikosti.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Objekt {
    #[serde(default)]
    pub id: u64,
    pub nazev: String,
    pub cary: Arc<Vec<Cara>>,
    /// Šířka a výška v původní velikosti.
    pub puvodni: (f64, f64),
    pub stred: Bod,
    pub meritko: (f64, f64),
    /// Stupně po směru hodin.
    pub uhel: f64,
    /// Převrácení vodorovně a svisle, provede se před otočením.
    #[serde(default, skip_serializing_if = "neprevracene")]
    pub zrcadlo: (bool, bool),
    /// Operace pro celý objekt. Bez ní rozhodují barvy.
    pub operace: Option<Operace>,
    /// Výjimky pro jednotlivé čáry objektu. Prázdné = žádná.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) typy: Vec<Option<Operace>>,
    /// `None` = kresba z SVG, ta se nepřepočítává.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zdroj: Option<Zdroj>,
    /// Kde je střed objektu v souřadnicích zdroje.
    #[serde(default = "nula")]
    pub stred_zdroje: Bod,
}

fn neprevracene(z: &(bool, bool)) -> bool {
    *z == (false, false)
}

fn nula() -> Bod {
    bod(0.0, 0.0)
}

/// Kopie sdílejí čáry, takže se většinou nemusí procházet.
impl PartialEq for Objekt {
    fn eq(&self, o: &Objekt) -> bool {
        (self.id, self.stred, self.meritko, self.uhel, self.zrcadlo, self.operace, self.puvodni, &self.nazev)
            == (o.id, o.stred, o.meritko, o.uhel, o.zrcadlo, o.operace, o.puvodni, &o.nazev)
            && self.typy == o.typy
            && self.zdroj == o.zdroj
            && (Arc::ptr_eq(&self.cary, &o.cary) || self.cary == o.cary)
    }
}

impl Objekt {
    /// Objekt na stejném místě a ve stejné velikosti jako v souboru.
    pub fn z_kresby(nazev: &str, cary: Vec<Cara>) -> Option<Objekt> {
        let nic = Transformace::posun(bod(0.0, 0.0));
        let mez = Mez::z(cary.iter().flat_map(|c| c.cesta.tvary(&nic)).flat_map(|t| t.body))?;
        let s = mez.stred();
        let cary =
            cary.iter().map(|c| Cara { cesta: c.cesta.posunuta(s), barva: c.barva }).collect();
        Some(Objekt {
            id: 0,
            nazev: nazev.into(),
            cary: Arc::new(cary),
            puvodni: (mez.sirka(), mez.vyska()),
            stred: s,
            meritko: (1.0, 1.0),
            uhel: 0.0,
            zrcadlo: (false, false),
            operace: None,
            typy: vec![],
            zdroj: None,
            stred_zdroje: nula(),
        })
    }

    /// Nový objekt s počátkem zdroje v počátku podložky.
    pub fn ze_zdroje(nazev: &str, zdroj: Zdroj, operace: Operace) -> Objekt {
        let mut o = Objekt {
            id: 0,
            nazev: nazev.into(),
            cary: Arc::default(),
            puvodni: (0.0, 0.0),
            stred: nula(),
            meritko: (1.0, 1.0),
            uhel: 0.0,
            zrcadlo: (false, false),
            operace: Some(operace),
            typy: vec![],
            zdroj: None,
            stred_zdroje: nula(),
        };
        o.uprav(zdroj);
        o
    }

    /// Vymění zdroj a přepočítá čáry. Počátek zdroje zůstane na místě, takže
    /// text při psaní neuskočí a obrázek při změně citlivosti také ne.
    pub fn uprav(&mut self, zdroj: Zdroj) {
        let s = self.stred_zdroje;
        let pocatek = self.transformace().na(bod(-s.x, -s.y));
        let (mut cary, mez) = zdroj.cary().unwrap_or((vec![], Mez { od: nula(), kam: nula() }));
        let s = mez.stred();
        cary.iter_mut().for_each(|c| c.cesta = c.cesta.posunuta(s));
        self.cary = Arc::new(cary);
        match &zdroj {
            // Úseky pera se jen přidávají na konec, když se čára uzavře.
            Zdroj::Lomena(_) if !self.typy.is_empty() => self.typy.resize(self.pocet_car(true), None),
            // Různé čáry společného obrysu rozlišují barvy.
            Zdroj::Skupina(_) if self.cary.windows(2).any(|c| c[0].barva != c[1].barva) => self.operace = None,
            _ => {}
        }
        if !self.typy.is_empty() && self.typy.len() != self.pocet_car(matches!(zdroj, Zdroj::Lomena(_))) {
            self.typy.clear(); // změnil se počet stran nebo text
        }
        self.puvodni = (mez.sirka(), mez.vyska());
        self.stred_zdroje = s;
        self.stred = pocatek;
        self.stred = self.transformace().na(s);
        self.zdroj = Some(zdroj);
    }

    /// Změnu velikosti převede z měřítka do zdroje, aby zaoblení, velikost
    /// písma a odstup řezu platily v mm. Volá se, až když uživatel pustí myš.
    pub fn srovnej(&mut self) {
        let (mx, my) = self.meritko;
        let k = mx.max(my);
        let mut zdroj = match &self.zdroj {
            Some(z) if (k - 1.0).abs() > 1e-9 || matches!(z, Zdroj::Tvar { .. } | Zdroj::Lomena(_)) && mx != my => z.clone(),
            _ => return,
        };
        let s = self.stred_zdroje;
        let mut nove = (mx / k, my / k);
        self.stred_zdroje = bod(s.x * k, s.y * k);
        match &mut zdroj {
            Zdroj::Tvar { sirka, vyska, .. } => {
                (*sirka, *vyska) = (*sirka * mx, *vyska * my);
                self.stred_zdroje = bod(s.x * mx, s.y * my);
                nove = (1.0, 1.0);
            }
            Zdroj::Lomena(l) => {
                l.body.iter_mut().for_each(|b| *b = bod(b.x * mx, b.y * my));
                self.stred_zdroje = bod(s.x * mx, s.y * my);
                nove = (1.0, 1.0);
            }
            Zdroj::Text(t) => {
                t.velikost *= k;
                t.mezery *= k;
            }
            Zdroj::Obrazek(o) => o.mm_na_bod *= k,
            Zdroj::Skupina(s) => s.zvetsi(k),
        }
        self.meritko = nove;
        self.uprav(zdroj);
    }

    pub fn transformace(&self) -> Transformace {
        let znamenko = |z: bool| if z { -1.0 } else { 1.0 };
        let ((mx, my), (zx, zy)) = (self.meritko, self.zrcadlo);
        Transformace::nova((mx * znamenko(zx), my * znamenko(zy)), self.uhel, self.stred)
    }

    /// Rohy rámečku od levého horního po směru hodin. Zrcadlení je neprohodí.
    pub fn rohy(&self) -> [Bod; 4] {
        let t = Transformace::nova((1.0, 1.0), self.uhel, self.stred);
        let (w, h) = self.velikost();
        [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| t.na(bod(x / 2.0, y / 2.0)))
    }

    /// Body čáry z pera tak, jak leží na podložce.
    pub fn body_cary(&self) -> Vec<Bod> {
        let Some(Zdroj::Lomena(l)) = &self.zdroj else { return vec![] };
        let (t, s) = (self.transformace(), self.stred_zdroje);
        l.body.iter().map(|b| t.na(bod(b.x - s.x, b.y - s.y))).collect()
    }

    /// Místo na podložce v souřadnicích zdroje.
    fn do_zdroje(&self, b: Bod) -> Bod {
        let nula = Transformace::nova((1.0, 1.0), -self.uhel, bod(0.0, 0.0));
        let v = nula.na(bod(b.x - self.stred.x, b.y - self.stred.y));
        let znamenko = |z: bool| if z { -1.0 } else { 1.0 };
        bod(
            v.x / self.meritko.0 * znamenko(self.zrcadlo.0) + self.stred_zdroje.x,
            v.y / self.meritko.1 * znamenko(self.zrcadlo.1) + self.stred_zdroje.y,
        )
    }

    /// Úseky musí zůstat stejné, jen se uzavře konec.
    fn uprav_caru(&mut self, f: impl FnOnce(&mut Lomena)) {
        if let Some(Zdroj::Lomena(mut l)) = self.zdroj.clone() {
            f(&mut l);
            if Some(&l) != self.lomena() {
                self.uprav(Zdroj::Lomena(l));
            }
        }
    }

    fn lomena(&self) -> Option<&Lomena> {
        match &self.zdroj {
            Some(Zdroj::Lomena(l)) => Some(l),
            _ => None,
        }
    }

    /// Ostatní body čáry zůstanou na místě.
    pub fn presun_bod(&mut self, i: usize, kam: Bod) {
        let b = self.do_zdroje(kam);
        self.uprav_caru(|l| l.body[i] = b);
    }

    /// Volá se po puštění taženého bodu.
    pub fn uzavri_caru(&mut self) {
        self.uprav_caru(Lomena::uzavri);
    }

    /// Čára musí mít aspoň dva body a uzavřený tvar tři.
    pub fn smaz_bod(&mut self, i: usize) {
        let Some((n, uzavrena)) = self.lomena().map(|l| (l.body.len(), l.uzavrena)) else { return };
        if n <= if uzavrena { 3 } else { 2 } {
            return;
        }
        if !self.typy.is_empty() {
            // Zmizí úsek, který z bodu vychází, na konci čáry ten, který do něj vede.
            self.typy.remove(i.min(self.typy.len() - 1));
        }
        self.uprav_caru(|l| {
            l.body.remove(i);
        });
        self.uklid_typy();
    }

    /// Přidá bod na nejbližší úsek, pokud je blíž než `blizko`.
    pub fn pridej_bod(&mut self, kam: Bod, blizko: f64) {
        let mut b = self.body_cary();
        if self.lomena().is_some_and(|l| l.uzavrena) {
            b.push(b[0]);
        }
        let useky = b.windows(2).enumerate().map(|(i, u)| (i, kam.na_usecce(u[0], u[1])));
        let nejblizsi = useky.min_by(|a, b| a.1.vzdalenost(kam).total_cmp(&b.1.vzdalenost(kam)));
        if let Some((i, na)) = nejblizsi.filter(|u| u.1.vzdalenost(kam) <= blizko) {
            let na = self.do_zdroje(na);
            if let Some(&t) = self.typy.get(i) {
                self.typy.insert(i, t);
            }
            self.uprav_caru(|l| l.body.insert(i + 1, na));
        }
    }

    fn pocet_car(&self, kazda: bool) -> usize {
        useky::pocet(&self.cary, kazda)
    }

    pub fn stejne_operace(&self, o: &Objekt) -> bool {
        self.typy == o.typy
    }

    pub fn ma_ruzne_cary(&self) -> bool {
        !self.typy.is_empty()
    }

    /// Operace celého objektu, výjimky u jednotlivých čar zruší.
    pub fn nastav_operaci(&mut self, o: Option<Operace>) {
        self.operace = o;
        self.typy.clear();
    }

    /// Operace jen pro některé čáry, čísla dává [`Objekt::jednotlive_cary`].
    pub fn nastav_cary(&mut self, cary: &BTreeSet<usize>, operace: Operace) {
        let n = self.pocet_car(self.lomena().is_some());
        self.typy.resize(n, None);
        for &i in cary.iter().filter(|&&i| i < n) {
            self.typy[i] = (self.operace != Some(operace)).then_some(operace);
        }
        self.uklid_typy();
    }

    fn uklid_typy(&mut self) {
        if let Some(&Some(prvni)) = self.typy.first()
            && self.typy.iter().all(|t| *t == Some(prvni))
        {
            self.operace = Some(prvni);
            self.typy.clear();
        }
        if self.typy.iter().all(Option::is_none) {
            self.typy.clear();
        }
    }

    /// Operace jedné čáry, pokud ji neurčuje barva.
    pub fn operace_cary(&self, i: usize) -> Option<Operace> {
        self.typy.get(i).copied().flatten().or(self.operace)
    }

    /// Čáry v původní poloze rozdělené podle výjimek.
    pub(crate) fn casti(&self) -> Vec<(Option<Operace>, Cara)> {
        if self.typy.is_empty() {
            return self.cary.iter().map(|c| (None, c.clone())).collect();
        }
        useky::rozdel(&self.cary, self.lomena().is_some(), |i| self.typy.get(i).copied().flatten())
    }

    /// Tvary v mm na podložce, výjimka a barva každého.
    pub fn tvary_casti(&self) -> Vec<(Option<Operace>, Option<Barva>, Tvar)> {
        let t = self.transformace();
        self.casti().iter().flat_map(|(o, c)| c.cesta.tvary(&t).into_iter().map(|t| (*o, c.barva, t))).collect()
    }

    /// Každá čára zvlášť: číslo, barva a tvar na podložce.
    pub fn jednotlive_cary(&self) -> Vec<(usize, Option<Barva>, Tvar)> {
        let t = self.transformace();
        let cary = useky::rozdel(&self.cary, self.lomena().is_some(), |i| i);
        cary.iter().flat_map(|(i, c)| c.cesta.tvary(&t).into_iter().map(|t| (*i, c.barva, t))).collect()
    }

    /// Tvary v mm na podložce.
    pub fn tvary(&self) -> Vec<(Option<Barva>, Tvar)> {
        let t = self.transformace();
        self.cary.iter().flat_map(|c| c.cesta.tvary(&t).into_iter().map(|t| (c.barva, t))).collect()
    }

    pub fn mez(&self) -> Mez {
        Mez::z(self.tvary().into_iter().flat_map(|t| t.1.body)).unwrap_or(Mez { od: self.stred, kam: self.stred })
    }

    /// Šířka a výška před otočením.
    pub fn velikost(&self) -> (f64, f64) {
        (self.puvodni.0 * self.meritko.0, self.puvodni.1 * self.meritko.1)
    }

    /// Nastaví šířku (`osa` 0) nebo výšku (`osa` 1).
    pub fn nastav_velikost(&mut self, osa: usize, mm: f64, zamek: bool) {
        let puvodni = [self.puvodni.0, self.puvodni.1][osa];
        if puvodni < 1e-6 || !mm.is_finite() {
            return; // vodorovná čára nemá výšku, kterou by šlo měnit
        }
        let nove = (mm.max(0.1)) / puvodni;
        let stare = [self.meritko.0, self.meritko.1][osa];
        if zamek {
            let k = nove / stare;
            self.meritko = (self.meritko.0 * k, self.meritko.1 * k);
        } else if osa == 0 {
            self.meritko.0 = nove;
        } else {
            self.meritko.1 = nove;
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Projekt {
    /// Objekty na podložce, se kterou se pracuje.
    pub objekty: Vec<Objekt>,
    /// Všechny podložky v pořadí, místo té aktivní je prázdno. U jediné podložky
    /// je seznam prázdný.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    odlozene: Vec<Vec<Objekt>>,
    #[serde(default, skip_serializing_if = "je_nula")]
    aktivni: usize,
    /// Materiály podložek jako `odlozene`, pro aktivní platí `material`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    materialy: Vec<Material>,
    /// Ruční přiřazení barev. Přednost má před červenou, modrou a zelenou.
    pub barvy: BTreeMap<Barva, Operace>,
    pub material: Material,
}

fn je_nula(n: &usize) -> bool {
    *n == 0
}

fn volne_misto(objekty: &[Objekt], o: &mut Objekt) {
    const OKRAJ: f64 = 5.0;
    const MEZERA: f64 = 2.0;
    let m = o.mez();
    let obsazeno: Vec<Mez> = objekty.iter().map(Objekt::mez).collect();
    let (sirka, vyska) = (m.sirka(), m.vyska());
    let mut cil = bod(OKRAJ, OKRAJ);
    let mut y = OKRAJ;
    'hledani: while y + vyska <= PODLOZKA_MM - OKRAJ {
        let mut x = OKRAJ;
        while x + sirka <= PODLOZKA_MM - OKRAJ {
            let zkus = Mez {
                od: bod(x - MEZERA, y - MEZERA),
                kam: bod(x + sirka + MEZERA, y + vyska + MEZERA),
            };
            match obsazeno.iter().find(|p| p.protina(&zkus)) {
                // Rovnou za překážku, ne po milimetrech.
                Some(p) => x = (p.kam.x + MEZERA + 0.01).max(x + 0.5),
                None => {
                    cil = bod(x, y);
                    break 'hledani;
                }
            }
        }
        y += 2.5;
    }
    o.stred = bod(o.stred.x + cil.x - m.od.x, o.stred.y + cil.y - m.od.y);
}

/// Přepnutí na jinou podložku není změna projektu.
impl PartialEq for Projekt {
    fn eq(&self, p: &Projekt) -> bool {
        self.pocet_podlozek() == p.pocet_podlozek()
            && self.barvy == p.barvy
            && (0..self.pocet_podlozek())
                .all(|i| self.na_podlozce(i) == p.na_podlozce(i) && self.material_podlozky(i) == p.material_podlozky(i))
    }
}

#[derive(Serialize, Deserialize)]
struct Soubor {
    verze: u32,
    #[serde(flatten)]
    projekt: Projekt,
}

impl Projekt {
    pub fn operace(&self, o: &Objekt, b: Option<Barva>) -> Option<Operace> {
        o.operace.or_else(|| self.operace_barvy(b))
    }

    pub fn operace_barvy(&self, b: Option<Barva>) -> Option<Operace> {
        b.and_then(|b| self.barvy.get(&b).copied().or(b.operace()))
    }

    /// Barvy bez operace a počet čar. S nimi se nic nesmí odeslat.
    pub fn nezname_barvy(&self) -> BTreeMap<Option<Barva>, usize> {
        let mut n = BTreeMap::new();
        for o in &self.objekty {
            for (_, c) in o.casti().iter().filter(|(t, c)| t.or(self.operace(o, c.barva)).is_none()) {
                *n.entry(c.barva).or_default() += 1;
            }
        }
        n
    }

    /// Čáry pro [`crate::uloha::sestav`]. Bez neznámých a vynechaných.
    pub fn cary(&self) -> Vec<(Operace, Tvar)> {
        let mut v = Vec::new();
        for o in &self.objekty {
            for (typ, b, t) in o.tvary_casti() {
                if let Some(op) = typ.or(self.operace(o, b)).filter(|&op| op != Operace::Nic) {
                    v.push((op, t));
                }
            }
        }
        v
    }

    pub fn pocet_podlozek(&self) -> usize {
        self.odlozene.len().max(1)
    }

    /// Číslo podložky, se kterou se pracuje, od nuly.
    pub fn aktivni(&self) -> usize {
        self.aktivni
    }

    pub fn na_podlozce(&self, i: usize) -> &[Objekt] {
        if i == self.aktivni { &self.objekty } else { &self.odlozene[i] }
    }

    pub fn material_podlozky(&self, i: usize) -> &Material {
        if i == self.aktivni { &self.material } else { &self.materialy[i] }
    }

    /// Upravený materiál z knihovny na všech podložkách, které ho mají beze změny.
    pub fn vymen_materialy<'a>(&mut self, zmeny: impl Iterator<Item = (&'a Material, &'a Material)>) {
        let zmeny: Vec<_> = zmeny.collect();
        for m in self.materialy.iter_mut().chain([&mut self.material]) {
            if let Some((_, novy)) = zmeny.iter().find(|z| z.0 == m) {
                *m = (*novy).clone();
            }
        }
    }

    fn podlozka_mut(&mut self, i: usize) -> &mut Vec<Objekt> {
        if i == self.aktivni { &mut self.objekty } else { &mut self.odlozene[i] }
    }

    pub fn prepni(&mut self, i: usize) {
        if i < self.odlozene.len() && i != self.aktivni {
            self.odlozene[self.aktivni] = std::mem::take(&mut self.objekty);
            self.objekty = std::mem::take(&mut self.odlozene[i]);
            self.materialy[self.aktivni] = std::mem::replace(&mut self.material, self.materialy[i].clone());
            self.aktivni = i;
        }
    }

    /// Přidá na konec prázdnou podložku s materiálem té aktivní a vrátí její číslo.
    pub fn pridej_podlozku(&mut self) -> usize {
        self.odlozene.resize(self.pocet_podlozek() + 1, vec![]);
        self.materialy.resize(self.odlozene.len(), self.material.clone());
        self.odlozene.len() - 1
    }

    /// Smaže podložku i s objekty. Poslední zbylou nesmaže.
    pub fn smaz_podlozku(&mut self, i: usize) {
        if self.pocet_podlozek() < 2 || i >= self.odlozene.len() {
            return;
        }
        if i == self.aktivni {
            self.prepni(if i == 0 { 1 } else { i - 1 });
        }
        self.odlozene.remove(i);
        self.materialy.remove(i);
        if self.aktivni > i {
            self.aktivni -= 1;
        }
        if self.odlozene.len() == 1 {
            self.odlozene.clear();
            self.materialy.clear();
        }
    }

    /// Přesune objekty z aktivní podložky na jinou. Zůstanou na stejném místě,
    /// jen co leželo mimo podložku, dostane místo na ní.
    pub fn presun_na_podlozku(&mut self, ids: impl Fn(u64) -> bool, kam: usize) {
        if kam == self.aktivni || kam >= self.odlozene.len() {
            return;
        }
        let (presunout, zbytek) = std::mem::take(&mut self.objekty).into_iter().partition(|o| ids(o.id));
        self.objekty = zbytek;
        for mut o in presunout {
            let m = o.mez();
            if m.kam.x < 0.0 || m.kam.y < 0.0 || m.od.x > PODLOZKA_MM || m.od.y > PODLOZKA_MM {
                volne_misto(&self.odlozene[kam], &mut o);
            }
            self.odlozene[kam].push(o);
        }
    }

    /// Přidá objekt a vrátí jeho id.
    pub fn pridej(&mut self, mut o: Objekt) -> u64 {
        o.id = 1 + self.odlozene.iter().flatten().chain(&self.objekty).map(|o| o.id).max().unwrap_or(0);
        self.objekty.push(o);
        self.objekty.last().unwrap().id
    }

    /// Přesune objekt na první volné místo, kde nic nepřekrývá.
    pub fn na_volne_misto(&self, o: &mut Objekt) {
        volne_misto(&self.objekty, o);
    }

    /// Přidá čáru z pera, `typy` má operaci každého úseku. Když končí tam, kde
    /// začíná jiná otevřená čára, spojí se s ní. Vrací id výsledku a čísla nových úseků.
    pub fn pridej_caru(&mut self, mut nova: Lomena, typy: &[Operace]) -> (u64, BTreeSet<usize>) {
        let mut typy: Vec<(Operace, bool)> = typy.iter().map(|&t| (t, true)).collect();
        while !nova.uzavrena {
            let konec = |a: Option<&Bod>, b: Option<&Bod>| matches!((a, b), (Some(a), Some(b)) if a.vzdalenost(*b) < STEJNY_BOD);
            let navazuje = self.objekty.iter().enumerate().find_map(|(i, o)| {
                if o.lomena().is_none_or(|l| l.uzavrena) {
                    return None;
                }
                let mut b = o.body_cary();
                let mut t: Vec<_> = (0..b.len() - 1).map(|i| (o.operace_cary(i).unwrap_or(Operace::Rez), false)).collect();
                let n = &nova.body;
                // Otočí obě tak, aby stará končila tam, kde nová začíná.
                if konec(b.first(), n.first()) || konec(b.first(), n.last()) {
                    b.reverse();
                    t.reverse();
                }
                (konec(b.last(), n.first()) || konec(b.last(), n.last())).then_some((i, b, t))
            });
            let Some((i, mut b, mut t)) = navazuje else { break };
            if !konec(b.last(), nova.body.first()) {
                nova.body.reverse();
                typy.reverse();
            }
            b.pop();
            b.append(&mut nova.body);
            t.append(&mut typy);
            (nova.body, typy) = (b, t);
            nova.uzavri();
            self.objekty.remove(i);
        }
        let nazev = if nova.uzavrena { "Kresba" } else { "Čára" };
        let zaklad = typy.first().map_or(Operace::Rez, |t| t.0);
        let mut o = Objekt::ze_zdroje(nazev, Zdroj::Lomena(nova), zaklad);
        o.typy = typy.iter().map(|t| Some(t.0).filter(|&t| t != zaklad)).collect();
        o.uklid_typy();
        let nove = typy.iter().enumerate().filter(|t| t.1.1).map(|t| t.0).collect();
        (self.pridej(o), nove)
    }

    /// Kopie, která vypadá stejně i v projektu s jiným přiřazením barev.
    pub fn se_zakladnimi_barvami(&self, o: &Objekt) -> Objekt {
        let mut o = Objekt { id: 0, ..o.clone() };
        if o.zdroj.is_none() {
            let barva = |b| self.operace_barvy(b).and_then(Operace::barva).or(b);
            o.cary = Arc::new(o.cary.iter().map(|c| Cara { barva: barva(c.barva), ..c.clone() }).collect());
        }
        o
    }

    /// Vybrané objekty nahradí jedním a vrátí jeho id.
    pub fn spoj(&mut self, ids: impl Fn(u64) -> bool, jak: Jak) -> Result<u64, String> {
        let casti = self.objekty.iter().filter(|o| ids(o.id)).map(|o| self.se_zakladnimi_barvami(o)).collect();
        let s = Skupina::nova(jak, casti)?;
        let mut o = Objekt::ze_zdroje("Společný obrys", Zdroj::Skupina(s), Operace::Rez);
        let Some(prvni) = o.cary.first().map(|c| c.barva) else {
            return Err(match jak {
                Jak::Prunik => t!("Vybrané objekty nemají žádné společné místo."),
                _ => t!("Po odečtení nic nezbylo."),
            }
            .into());
        };
        // Když jsou všechny čáry stejné, má operaci celý objekt, jinak rozhodují barvy.
        o.operace = prvni.and_then(Barva::operace).filter(|_| o.cary.iter().all(|c| c.barva == prvni));
        self.objekty.retain(|o| !ids(o.id));
        Ok(self.pridej(o))
    }

    /// Společný obrys vrátí na původní části. Vrací jejich id.
    pub fn rozdel(&mut self, id: u64) -> Vec<u64> {
        let Some(i) = self.objekty.iter().position(|o| o.id == id) else { return vec![] };
        let Some(Zdroj::Skupina(s)) = &self.objekty[i].zdroj else { return vec![] };
        let casti = s.rozdel(&self.objekty[i]);
        self.objekty.remove(i);
        casti.into_iter().map(|o| self.pridej(o)).collect()
    }

    /// Převrátí výběr jako celek zleva doprava, nebo shora dolů. Zůstane na svém místě.
    pub fn zrcadli(&mut self, ids: impl Fn(u64) -> bool, vodorovne: bool) {
        let mut vybrane: Vec<&mut Objekt> = self.objekty.iter_mut().filter(|o| ids(o.id)).collect();
        let Some(m) = vybrane.iter().map(|o| o.mez()).reduce(Mez::spoj) else { return };
        let s = m.stred();
        for o in &mut vybrane {
            if vodorovne {
                o.zrcadlo.0 ^= true;
                o.stred.x = 2.0 * s.x - o.stred.x;
            } else {
                o.zrcadlo.1 ^= true;
                o.stred.y = 2.0 * s.y - o.stred.y;
            }
            o.uhel = 0.0 - o.uhel;
        }
    }

    /// Rozmnoží objekty do mřížky. Původní jsou vlevo nahoře. Vrací id kopií.
    pub fn rozmnoz(&mut self, ids: &[u64], sloupcu: usize, radku: usize, mezera: f64) -> Vec<u64> {
        let vzor: Vec<Objekt> = self.objekty.iter().filter(|o| ids.contains(&o.id)).cloned().collect();
        let Some(m) = vzor.iter().map(Objekt::mez).reduce(Mez::spoj) else { return vec![] };
        let (dx, dy) = (m.sirka() + mezera, m.vyska() + mezera);
        let mut nove = Vec::new();
        for r in 0..radku {
            for s in 0..sloupcu {
                if (r, s) == (0, 0) {
                    continue;
                }
                for o in &vzor {
                    let mut k = o.clone();
                    k.stred = bod(o.stred.x + dx * s as f64, o.stred.y + dy * r as f64);
                    nove.push(self.pridej(k));
                }
            }
        }
        nove
    }

    pub fn do_json(&self) -> String {
        let mut projekt = self.clone();
        let verze = if self.odlozene.is_empty() {
            1
        } else if (0..self.pocet_podlozek()).all(|i| *self.material_podlozky(i) == self.material) {
            projekt.materialy.clear();
            2
        } else {
            projekt.materialy[self.aktivni] = self.material.clone();
            3
        };
        let zapis = |verze, projekt: &Projekt| {
            serde_json::to_string(&Soubor { verze, projekt: projekt.clone() }).expect("projekt jde vždy zapsat")
        };
        let text = zapis(verze, &projekt);
        // Uvozovky v názvech a textech jsou v JSONu s lomítkem, takže tohle je opravdu tvar.
        if text.contains("\"Spirograf\":{") { zapis(VERZE, &projekt) } else { text }
    }

    pub fn z_json(text: &str) -> Result<Projekt, String> {
        #[derive(Deserialize)]
        struct JenVerze {
            verze: u32,
        }
        let v: JenVerze = serde_json::from_str(text).map_err(|_| t!("Tohle není soubor projektu."))?;
        if v.verze > VERZE {
            return Err(t!("Projekt je z novější verze programu.").into());
        }
        let s: Soubor = serde_json::from_str(text).map_err(|e| t!("Soubor projektu je poškozený: {0}", e))?;
        let mut p = s.projekt;
        if p.materialy.is_empty() {
            // Dřív měly všechny podložky společný.
            p.materialy = vec![p.material.clone(); p.odlozene.len()];
        }
        if p.materialy.len() != p.odlozene.len() || p.aktivni >= p.pocet_podlozek() || p.odlozene.get(p.aktivni).is_some_and(|o| !o.is_empty()) {
            return Err(t!("Soubor projektu je poškozený: nesedí podložky.").into());
        }
        let mut id = 0;
        for i in 0..p.pocet_podlozek() {
            for o in p.podlozka_mut(i) {
                id += 1; // v okně musí být každé jiné
                o.id = id;
            }
        }
        Ok(p)
    }
}

/// Zapíše vedle a přejmenuje, aby výpadek nezničil původní soubor.
pub fn uloz_bezpecne(cesta: &std::path::Path, text: &str) -> std::io::Result<()> {
    let mut vedle = cesta.as_os_str().to_owned();
    vedle.push(".tmp");
    std::fs::write(&vedle, text)?;
    std::fs::rename(&vedle, cesta)
}
