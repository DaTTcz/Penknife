//! Skládání objektů na podložku podle skutečného obrysu.
//!
//! Volné místo se hledá v rastru: obsazené buňky a maska objektu rozšířená
//! o mezeru se nesmí protnout. Rastr je vždy o chlup opatrnější, takže se
//! nalezené místo ještě přesně dorazí k sousedům.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::PODLOZKA_MM;
use crate::geometrie::{Bod, Mez, Transformace, Tvar, bod};
use crate::projekt::Objekt;

pub const MEZ_MEZERY: std::ops::RangeInclusive<f64> = 0.0..=30.0;
pub const MEZ_OKRAJE: std::ops::RangeInclusive<f64> = 0.0..=50.0;
/// Víc kusů by zbytečně zahltilo okno i plotr.
pub const NEJVIC_KUSU: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Otaceni {
    Ne,
    /// Po 90°.
    Ctvrt,
    /// Po 15°.
    Libovolne,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Volby {
    pub mezera: f64,
    pub okraj: f64,
    pub otaceni: Otaceni,
}

impl Default for Volby {
    fn default() -> Self {
        Volby { mezera: 2.0, okraj: 5.0, otaceni: Otaceni::Ctvrt }
    }
}

impl Volby {
    pub fn v_mezich(self) -> Self {
        let mez = |v: f64, m: std::ops::RangeInclusive<f64>, jinak: f64| if v.is_finite() { v.clamp(*m.start(), *m.end()) } else { jinak };
        Volby { mezera: mez(self.mezera, MEZ_MEZERY, 2.0), okraj: mez(self.okraj, MEZ_OKRAJE, 5.0), ..self }
    }

    fn uhly(self) -> Vec<f64> {
        match self.otaceni {
            Otaceni::Ne => vec![0.0],
            Otaceni::Ctvrt => (0..4).map(|i| i as f64 * 90.0).collect(),
            // Napřed pravé úhly, při shodě vyhrají.
            Otaceni::Libovolne => (0..4).map(|i| i as f64 * 90.0).chain((0..24).filter(|i| i % 6 != 0).map(|i| i as f64 * 15.0)).collect(),
        }
    }
}

/// Spojení mezi výpočtem na pozadí a oknem.
#[derive(Default)]
pub struct Prubeh {
    /// Zahodit výsledek.
    pub zrusit: AtomicBool,
    /// Skončit s tím nejlepším, co zatím je.
    pub dost: AtomicBool,
    pub tisicin: AtomicUsize,
    /// Kolik kusů se zatím nejlíp vešlo.
    pub kusu: AtomicUsize,
    /// Kolikátá podložka se právě skládá, od nuly.
    pub podlozka: AtomicUsize,
}

impl Prubeh {
    fn konec(&self) -> bool {
        self.zrusit.load(Relaxed) || self.dost.load(Relaxed)
    }
}

/// Strana buňky v mm.
const B: f64 = 0.5;
/// Buňky navíc kolem podložky, ať maska nikdy nevyjde z rastru.
const PAS: i32 = 128;
/// O kolik smí nalezené místo přečnívat, než se dorazí.
const PRESAH: f64 = 2.0 * B;

fn vzdalenost2(a: &[Bod; 2], b: &[Bod; 2]) -> f64 {
    let kriz = |o: Bod, p: Bod, q: Bod| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let (d1, d2) = (kriz(a[0], a[1], b[0]), kriz(a[0], a[1], b[1]));
    let (d3, d4) = (kriz(b[0], b[1], a[0]), kriz(b[0], b[1], a[1]));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    let k = |p: Bod, u: &[Bod; 2]| {
        let q = p.na_usecce(u[0], u[1]);
        (p.x - q.x).powi(2) + (p.y - q.y).powi(2)
    };
    k(a[0], b).min(k(a[1], b)).min(k(b[0], a)).min(k(b[1], a))
}

/// Vynechá body, které od spojnice sousedů nejsou dál než `o`.
fn zjednodus(b: &[Bod], o: f64, ven: &mut Vec<Bod>) {
    let (Some(&a), Some(&z)) = (b.first(), b.last()) else { return };
    let nejdal = (1..b.len().saturating_sub(1)).map(|i| (i, b[i].na_usecce(a, z).vzdalenost(b[i]))).max_by(|p, q| p.1.total_cmp(&q.1));
    match nejdal {
        Some((i, d)) if d > o => {
            zjednodus(&b[..=i], o, ven);
            zjednodus(&b[i..], o, ven);
        }
        _ => ven.push(z),
    }
}

/// Obrys v jednom natočení, levý horní roh v počátku.
#[derive(Clone)]
struct Obrys {
    uhel: f64,
    /// O tolik se otočený objekt musí posunout, aby začínal v počátku.
    od: Bod,
    sirka: f64,
    vyska: f64,
    usecky: Vec<[Bod; 2]>,
    plochy: Vec<Tvar>,
}

impl Obrys {
    fn novy(tvary: &[Tvar], uhel: f64) -> Option<Obrys> {
        let t = Transformace::nova((1.0, 1.0), uhel, bod(0.0, 0.0));
        let mut tvary: Vec<Tvar> = tvary.to_vec();
        for v in &mut tvary {
            v.body.iter_mut().for_each(|b| *b = t.na(*b));
        }
        let m = Mez::z(tvary.iter().flat_map(|t| t.body.iter().copied()))?;
        for v in &mut tvary {
            v.body.iter_mut().for_each(|b| *b = bod(b.x - m.od.x, b.y - m.od.y));
        }
        let usecky = tvary.iter().flat_map(|t| t.obrys().windows(2).map(|u| [u[0], u[1]]).collect::<Vec<_>>()).collect();
        let plochy = tvary.into_iter().filter(|t| t.uzavreny).collect();
        Some(Obrys { uhel, od: m.od, sirka: m.sirka(), vyska: m.vyska(), usecky, plochy })
    }

    fn uvnitr(&self, b: Bod) -> bool {
        self.plochy.iter().any(|p| p.obsahuje(b))
    }

    /// Je `o` posunutý o `d` blíž než `mezera`, nebo se kryjí?
    fn prekazi(&self, o: &Obrys, d: Bod, mezera: f64) -> bool {
        let m = mezera.max(0.01) - 1e-6;
        if d.x > self.sirka + m || d.y > self.vyska + m || d.x + o.sirka < -m || d.y + o.vyska < -m {
            return false;
        }
        let blizko = |u: &[Bod; 2], od: Bod, w: f64, h: f64| {
            u[0].x.max(u[1].x) >= od.x - m && u[0].x.min(u[1].x) <= od.x + w + m && u[0].y.max(u[1].y) >= od.y - m && u[0].y.min(u[1].y) <= od.y + h + m
        };
        let moje: Vec<&[Bod; 2]> = self.usecky.iter().filter(|u| blizko(u, d, o.sirka, o.vyska)).collect();
        for u in &o.usecky {
            let u = u.map(|b| bod(b.x + d.x, b.y + d.y));
            if !blizko(&u, bod(0.0, 0.0), self.sirka, self.vyska) {
                continue;
            }
            let (od, w, h) = (bod(u[0].x.min(u[1].x), u[0].y.min(u[1].y)), (u[0].x - u[1].x).abs(), (u[0].y - u[1].y).abs());
            if moje.iter().any(|v| blizko(v, od, w, h) && vzdalenost2(v, &u) < m * m) {
                return true;
            }
        }
        let prvni = |o: &Obrys| o.usecky.first().map(|u| u[0]);
        prvni(o).is_some_and(|b| self.uvnitr(bod(b.x + d.x, b.y + d.y))) || prvni(self).is_some_and(|b| o.uvnitr(bod(b.x - d.x, b.y - d.y)))
    }

    fn stejny(&self, o: &Obrys) -> bool {
        let m = 0.01;
        (self.sirka - o.sirka).abs() < m
            && (self.vyska - o.vyska).abs() < m
            && self.usecky.len() == o.usecky.len()
            && self.usecky.iter().all(|u| o.usecky.iter().any(|v| u[0].vzdalenost(v[0]) < m || u[0].vzdalenost(v[1]) < m))
    }
}

/// Bitová mapa. Bit (0, 0) leží na buňce `od`.
struct Rastr {
    od: (i32, i32),
    slov: usize,
    radky: Vec<u64>,
}

impl Rastr {
    fn prazdny(od: (i32, i32), sirka: i32, vyska: i32) -> Rastr {
        let slov = (sirka.max(1) as usize).div_ceil(64);
        Rastr { od, slov, radky: vec![0; slov * vyska.max(1) as usize] }
    }

    fn zapni(&mut self, x: i32, y: i32) {
        let (x, y) = (x - self.od.0, y - self.od.1);
        if x >= 0 && y >= 0 && (x as usize) < self.slov * 64 && ((y as usize) + 1) * self.slov <= self.radky.len() {
            self.radky[y as usize * self.slov + x as usize / 64] |= 1 << (x % 64);
        }
    }

    /// Zapne buňky, jejichž střed je uvnitř obrysu nebo k němu má nejvýš `r`.
    fn obtiskni(&mut self, o: &Obrys, kde: Bod, r: f64) {
        let (vyska, stred) = ((self.radky.len() / self.slov) as i32, |i: i32| (i as f64 + 0.5) * B);
        for p in &o.plochy {
            for y in self.od.1..self.od.1 + vyska {
                let sy = stred(y) - kde.y;
                if sy < 0.0 || sy > o.vyska {
                    continue;
                }
                let mut x: Vec<f64> = Vec::new();
                for i in 0..p.body.len() {
                    let (a, b) = (p.body[i], p.body[(i + 1) % p.body.len()]);
                    if (a.y > sy) != (b.y > sy) {
                        x.push(kde.x + a.x + (sy - a.y) / (b.y - a.y) * (b.x - a.x));
                    }
                }
                x.sort_by(f64::total_cmp);
                for d in x.as_chunks::<2>().0 {
                    for i in (d[0] / B - 0.5).ceil() as i32..=(d[1] / B - 0.5).floor() as i32 {
                        self.zapni(i, y);
                    }
                }
            }
        }
        for u in &o.usecky {
            // Dlouhá šikmá úsečka by zbytečně procházela celý svůj obdélník.
            let kusu = (u[0].vzdalenost(u[1]) / 5.0).ceil().max(1.0);
            for i in 0..kusu as usize {
                let [a, b] = [i, i + 1].map(|i| u[0].mezi(u[1], i as f64 / kusu)).map(|b| bod(b.x + kde.x, b.y + kde.y));
                let rozsah = |p: f64, q: f64| ((p.min(q) - r) / B - 0.5).ceil() as i32..=((p.max(q) + r) / B - 0.5).floor() as i32;
                for y in rozsah(a.y, b.y) {
                    for x in rozsah(a.x, b.x) {
                        let s = bod(stred(x), stred(y));
                        if s.na_usecce(a, b).vzdalenost(s) <= r {
                            self.zapni(x, y);
                        }
                    }
                }
            }
        }
    }
}

struct Natoceni {
    obrys: Obrys,
    /// Obrys rozšířený o mezeru.
    maska: Rastr,
}

/// Co se skládá jako jeden kus.
struct Kus {
    plocha: f64,
    natoceni: Vec<Natoceni>,
}

const POLOMER: f64 = B * std::f64::consts::FRAC_1_SQRT_2 + 1e-6;

/// Obrysy objektů na podložce, zjednodušené a bez čar schovaných uvnitř.
fn tvary(objekty: &[&Objekt]) -> Vec<Tvar> {
    let mut v: Vec<Tvar> = Vec::new();
    for mut t in objekty.iter().flat_map(|o| o.tvary()).map(|t| t.1) {
        let o = t.obrys();
        let mut b = vec![o[0]];
        // Uzavřený obrys začíná a končí stejně, proto se dělí na dvě půlky.
        let pul = o.len() / 2;
        zjednodus(&o[..=pul], 0.02, &mut b);
        zjednodus(&o[pul..], 0.02, &mut b);
        if t.uzavreny {
            b.pop();
        }
        t.uzavreny &= b.len() >= 3;
        t.body = b;
        t.rovne.clear();
        v.push(t);
    }
    let uvnitr = |t: &Tvar, v: &Tvar| {
        v.uzavreny
            && t.body.iter().all(|&b| v.obsahuje(b))
            && !t.obrys().windows(2).any(|a| v.obrys().windows(2).any(|b| vzdalenost2(&[a[0], a[1]], &[b[0], b[1]]) == 0.0))
    };
    let nechat: Vec<bool> = (0..v.len()).map(|i| !(0..v.len()).any(|j| i != j && uvnitr(&v[i], &v[j]))).collect();
    let mut i = 0;
    v.retain(|_| {
        i += 1;
        nechat[i - 1]
    });
    v
}

impl Kus {
    fn novy(tvary: &[Tvar], v: Volby) -> Option<Kus> {
        let mut natoceni: Vec<Natoceni> = Vec::new();
        for u in v.uhly() {
            let o = Obrys::novy(tvary, u)?;
            // Čtverec otočený o 90° je pořád stejný.
            if natoceni.iter().any(|n| n.obrys.stejny(&o)) {
                continue;
            }
            let r = v.mezera + POLOMER;
            let kraj = (r / B).ceil() as i32 + 1;
            let velikost = |d: f64| (d / B).ceil() as i32 + 2 * kraj;
            let mut maska = Rastr::prazdny((-kraj, -kraj), velikost(o.sirka), velikost(o.vyska));
            maska.obtiskni(&o, bod(0.0, 0.0), r);
            natoceni.push(Natoceni { obrys: o, maska });
        }
        let plocha = tvary.iter().filter(|t| t.uzavreny).map(Tvar::plocha).sum();
        Some(Kus { plocha, natoceni })
    }
}

#[derive(Clone, Copy, Debug)]
struct Misto {
    natoceni: usize,
    kde: Bod,
}

/// Rozpracovaná podložka. Počátek je v rohu využitelné plochy, ne podložky.
struct Podlozka<'a> {
    strana: f64,
    mezera: f64,
    obsazeno: Rastr,
    polozene: Vec<(&'a Obrys, Bod)>,
}

impl<'a> Podlozka<'a> {
    fn nova(v: Volby, pevne: &'a [Obrys]) -> Self {
        let strana = PODLOZKA_MM - 2.0 * v.okraj;
        let bunek = (strana / B).ceil() as i32 + 2 * PAS;
        let mut p = Podlozka { strana, mezera: v.mezera, obsazeno: Rastr::prazdny((-PAS, -PAS), bunek, bunek), polozene: vec![] };
        for o in pevne {
            p.poloz(o, bod(o.od.x - v.okraj, o.od.y - v.okraj));
        }
        p
    }

    fn poloz(&mut self, o: &'a Obrys, kde: Bod) {
        self.obsazeno.obtiskni(o, kde, POLOMER);
        self.polozene.push((o, kde));
    }

    /// Vrací řádek masky, na kterém se střetla s obsazeným místem.
    fn stret(&self, m: &Rastr, x: i32, y: i32, napred: usize) -> Option<usize> {
        let radku = m.radky.len() / m.slov;
        let (sx, sy) = ((x + m.od.0 + PAS) as usize, (y + m.od.1 + PAS) as usize);
        let (slovo, bit) = (sx / 64, sx % 64);
        let v = &self.obsazeno;
        let radek = |r: usize| {
            let zacatek = (sy + r) * v.slov;
            if zacatek >= v.radky.len() {
                return false;
            }
            let pod = &v.radky[zacatek..zacatek + v.slov];
            m.radky[r * m.slov..(r + 1) * m.slov].iter().enumerate().any(|(i, &s)| {
                let nizsi = pod.get(slovo + i).is_some_and(|p| p & (s << bit) != 0);
                nizsi || bit > 0 && pod.get(slovo + i + 1).is_some_and(|p| p & (s >> (64 - bit)) != 0)
            })
        };
        // Sousední místo se nejspíš střetne na stejném řádku.
        if radek(napred) {
            return Some(napred);
        }
        (0..radku).find(|&r| radek(r))
    }

    fn volno(&self, o: &Obrys, kde: Bod) -> bool {
        kde.x >= 0.0
            && kde.y >= 0.0
            && kde.x + o.sirka <= self.strana + 1e-9
            && kde.y + o.vyska <= self.strana + 1e-9
            && !self.polozene.iter().any(|(p, k)| p.prekazi(o, bod(kde.x - k.x, kde.y - k.y), self.mezera))
    }

    /// První volné místo shora a zleva. `zacni` si pamatuje, kde minule skončilo:
    /// obsazeného místa jen přibývá, takže dřív už volno nebude.
    fn najdi(&self, n: &Natoceni, zacni: &mut Option<(i32, i32)>) -> Option<Bod> {
        let o = &n.obrys;
        let (mut x0, y0) = (*zacni)?;
        let nejdal = |d: f64| ((self.strana + PRESAH - d) / B).floor() as i32;
        let mut napred = 0;
        if o.sirka <= self.strana + 1e-9 && o.vyska <= self.strana + 1e-9 {
            for y in y0..=nejdal(o.vyska) {
                for x in x0..=nejdal(o.sirka) {
                    if let Some(r) = self.stret(&n.maska, x, y, napred) {
                        napred = r;
                        continue;
                    }
                    let (px, py) = (x as f64 * B, y as f64 * B);
                    let kde = bod(px.min(self.strana - o.sirka), py.min(self.strana - o.vyska));
                    if (kde.x < px || kde.y < py) && !self.volno(o, kde) {
                        continue;
                    }
                    *zacni = Some((x, y));
                    return Some(self.doraz(o, kde));
                }
                x0 = 0;
            }
        }
        *zacni = None;
        None
    }

    /// Posune nahoru a doleva těsně k sousedům.
    fn doraz(&self, o: &Obrys, mut kde: Bod) -> Bod {
        for svisle in [true, false, true] {
            let kam = |d: f64| if svisle { bod(kde.x, kde.y - d) } else { bod(kde.x - d, kde.y) };
            let nejvic = (3.0 * B).min(if svisle { kde.y } else { kde.x });
            let (mut jde, mut nejde) = (0.0, nejvic);
            if self.volno(o, kam(nejvic)) {
                jde = nejvic;
            }
            while jde < nejvic && nejde - jde > 0.002 {
                let pul = (jde + nejde) / 2.0;
                if self.volno(o, kam(pul)) { jde = pul } else { nejde = pul }
            }
            kde = kam(jde);
        }
        kde
    }
}

/// Podle čeho se vybírá mezi natočeními.
struct Vyber {
    /// 1 = rozhoduje spodní hrana, 0 = horní.
    spodek: f64,
    /// Znevýhodnění natočení v mm.
    prirazka: Vec<f64>,
}

impl Vyber {
    fn zakladni(natoceni: usize) -> Vyber {
        Vyber { spodek: 1.0, prirazka: vec![0.0; natoceni] }
    }

    fn nahodny(natoceni: usize, n: &mut Nahoda) -> Vyber {
        Vyber { spodek: n.mezi(0.2, 1.0), prirazka: (0..natoceni).map(|_| n.mezi(0.0, 12.0)).collect() }
    }
}

/// Které z natočení položí kus nejvýš, při shodě nejvíc vlevo.
fn nejlepsi(p: &Podlozka, k: &Kus, v: &Vyber, povolena: &[usize], kurzory: &mut [Option<(i32, i32)>]) -> Option<Misto> {
    let mista = povolena.iter().filter_map(|&i| Some(Misto { natoceni: i, kde: p.najdi(&k.natoceni[i], &mut kurzory[i])? }));
    let hrana = |m: &Misto| m.kde.y + v.spodek * k.natoceni[m.natoceni].obrys.vyska + v.prirazka[m.natoceni];
    let cena = |m: &Misto| (hrana(m) * 5.0).round() * 1e4 + m.kde.x;
    mista.min_by(|a, b| cena(a).total_cmp(&cena(b)))
}

fn premisti(o: &Objekt, obrys: &Obrys, kde: Bod, v: Volby) -> Objekt {
    let mut n = o.clone();
    let s = Transformace::nova((1.0, 1.0), obrys.uhel, bod(0.0, 0.0)).na(o.stred);
    n.stred = bod(s.x - obrys.od.x + kde.x + v.okraj, s.y - obrys.od.y + kde.y + v.okraj);
    if obrys.uhel != 0.0 {
        n.uhel = (o.uhel + obrys.uhel + 180.0).rem_euclid(360.0) - 180.0;
    }
    n
}

/// Spustí `f(0)`, `f(1)`… na všech jádrech, dokud nevyprší čas nebo nedojdou.
fn soubezne(pocet: usize, limit: Duration, pr: &Prubeh, f: impl Fn(usize, &dyn Fn() -> bool) + Sync) {
    let (dalsi, od) = (AtomicUsize::new(0), Instant::now());
    let konec = || pr.konec() || od.elapsed() >= limit;
    let vlaken = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8);
    std::thread::scope(|s| {
        for _ in 0..vlaken.min(pocet) {
            s.spawn(|| {
                loop {
                    let i = dalsi.fetch_add(1, Relaxed);
                    // První pokus se dokončí vždy, ať je co ukázat.
                    if i >= pocet || i > 0 && konec() {
                        return;
                    }
                    f(i, &konec);
                    let podil = (i as f64 / pocet as f64).max(od.elapsed().as_secs_f64() / limit.as_secs_f64());
                    pr.tisicin.fetch_max((podil * 1000.0) as usize, Relaxed);
                }
            });
        }
    });
}

/// Co patří k sobě: ohyb přes tvar, výřez uvnitř nebo text na kartičce.
/// Částečně překryté tvary k sobě nepatří, ty se mají rozestrčit.
fn skupiny(objekty: &[Objekt]) -> Vec<Vec<usize>> {
    let obrysy: Vec<Option<Obrys>> = objekty.iter().map(|o| Obrys::novy(&tvary(&[o]), 0.0)).collect();
    let plocha = |o: &Obrys| o.plochy.iter().map(Tvar::plocha).sum::<f64>();
    let mut patri: Vec<usize> = (0..objekty.len()).collect();
    for i in 0..objekty.len() {
        for j in 0..i {
            let (Some(a), Some(b)) = (&obrysy[i], &obrysy[j]) else { continue };
            let (a, b) = if plocha(a) >= plocha(b) { (a, b) } else { (b, a) };
            let d = bod(b.od.x - a.od.x, b.od.y - a.od.y);
            let spolu = a.prekazi(b, d, 0.05)
                && (b.plochy.is_empty()
                    || plocha(b) < 0.98 * plocha(a)
                        && b.usecky.iter().all(|u| {
                            let p = bod(u[0].x + d.x, u[0].y + d.y);
                            a.uvnitr(p) || a.usecky.iter().any(|u| p.na_usecce(u[0], u[1]).vzdalenost(p) < 0.05)
                        }));
            if spolu {
                let (z, na) = (patri[i], patri[j]);
                patri.iter_mut().filter(|p| **p == z).for_each(|p| *p = na);
            }
        }
    }
    let mut v: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, p) in patri.into_iter().enumerate().filter(|(i, _)| obrysy[*i].is_some()) {
        match v.iter_mut().find(|s| s.0 == p) {
            Some(s) => s.1.push(i),
            None => v.push((p, vec![i])),
        }
    }
    v.into_iter().map(|s| s.1).collect()
}

fn pevne_obrysy(pevne: &[Objekt]) -> Vec<Obrys> {
    pevne.iter().filter_map(|o| Obrys::novy(&tvary(&[o]), 0.0)).collect()
}

/// Přeskládá objekty co nejtěsněji shora. `pevne` zůstanou, kde jsou.
/// Vrací objekty na novém místě a zvlášť celky, které se nevešly. `None` = zrušeno.
pub fn usporadej(objekty: &[Objekt], pevne: &[Objekt], v: Volby, limit: Duration, pr: &Prubeh) -> Option<(Vec<Objekt>, Vec<Vec<Objekt>>)> {
    let v = v.v_mezich();
    let skupiny = skupiny(objekty);
    let pevne = pevne_obrysy(pevne);
    // Stejné kusy sdílejí masky i místo, odkud se hledá.
    let mut kusy: Vec<Kus> = Vec::new();
    let mut druh = Vec::new();
    let mut vzory: Vec<Obrys> = Vec::new();
    for s in &skupiny {
        let t = tvary(&s.iter().map(|&i| &objekty[i]).collect::<Vec<_>>());
        let o = Obrys::novy(&t, 0.0)?;
        druh.push(match vzory.iter().position(|x| x.stejny(&o)) {
            Some(i) => i,
            None => {
                vzory.push(o);
                kusy.push(Kus::novy(&t, v)?);
                kusy.len() - 1
            }
        });
        if pr.zrusit.load(Relaxed) {
            return None;
        }
    }
    struct Reseni {
        /// Nepoložená plocha, spodní hrana a součet spodních hran. Menší je lepší.
        cena: (f64, f64, f64),
        mista: Vec<Option<Misto>>,
    }
    let nejlepsi_reseni: Mutex<Option<Reseni>> = Mutex::new(None);
    let zkus = |beh: usize, konec: &dyn Fn() -> bool| {
        let mut nahoda = Nahoda(0x9e37_79b9_7f4a_7c15 ^ (beh as u64 + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9));
        let mut poradi: Vec<(f64, usize)> = (0..druh.len())
            .map(|i| {
                let (k, o) = (&kusy[druh[i]], &vzory[druh[i]]);
                let obdelnik = o.sirka * o.vyska;
                let vaha = match beh {
                    0 => k.plocha.max(0.3 * obdelnik),
                    1 => o.sirka.max(o.vyska),
                    2 => obdelnik,
                    _ => obdelnik * nahoda.mezi(0.5, 1.5),
                };
                (vaha, i)
            })
            .collect();
        poradi.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut p = Podlozka::nova(v, &pevne);
        let mut kurzory: Vec<Vec<Option<(i32, i32)>>> = kusy.iter().map(|k| vec![Some((0, 0)); k.natoceni.len()]).collect();
        // Někdy je lepší držet se pravých úhlů nebo jediného natočení.
        let povolena: Vec<Vec<usize>> = kusy
            .iter()
            .map(|k| match beh % 3 {
                1 => (0..k.natoceni.len().min(4)).collect(),
                2 if beh > 2 => vec![nahoda.mezi(0.0, k.natoceni.len() as f64) as usize],
                _ => (0..k.natoceni.len()).collect(),
            })
            .collect();
        let vyber: Vec<Vyber> = kusy
            .iter()
            .map(|k| if beh < 6 { Vyber::zakladni(k.natoceni.len()) } else { Vyber::nahodny(k.natoceni.len(), &mut nahoda) })
            .collect();
        let mut mista = vec![None; druh.len()];
        let mut cena = (0.0, 0.0f64, 0.0);
        for (_, i) in poradi {
            // První pokus se dokončí vždy, ať je co ukázat.
            if beh > 0 && konec() || pr.zrusit.load(Relaxed) {
                return;
            }
            let k = &kusy[druh[i]];
            let vse: Vec<usize> = (0..k.natoceni.len()).collect();
            let m = nejlepsi(&p, k, &vyber[druh[i]], &povolena[druh[i]], &mut kurzory[druh[i]])
                .or_else(|| nejlepsi(&p, k, &vyber[druh[i]], &vse, &mut kurzory[druh[i]]));
            match m {
                Some(m) => {
                    let o = &k.natoceni[m.natoceni].obrys;
                    p.poloz(o, m.kde);
                    cena.1 = cena.1.max(m.kde.y + o.vyska);
                    cena.2 += m.kde.y + o.vyska;
                }
                None => cena.0 += k.plocha.max(1.0),
            }
            mista[i] = m;
        }
        let mut n = nejlepsi_reseni.lock().unwrap();
        // Půlmilimetrový zisk nestojí za jiné rozložení.
        let klic = |c: (f64, f64, f64)| ((c.0 * 10.0).round(), (c.1 * 2.0).round(), c.2);
        if n.as_ref().is_none_or(|n| klic(cena) < klic(n.cena)) {
            pr.kusu.store(mista.iter().flatten().count(), Relaxed);
            *n = Some(Reseni { cena, mista });
        }
    };
    let pokusu = if druh.len() <= 1 { 3 } else { 100 + 50 * druh.len() };
    soubezne(pokusu, limit, pr, zkus);
    if pr.zrusit.load(Relaxed) {
        return None;
    }
    let mista = nejlepsi_reseni.into_inner().unwrap().map_or(vec![None; skupiny.len()], |r| r.mista);
    let (mut vejde, mut nevejde) = (Vec::new(), Vec::new());
    for (n, s) in skupiny.iter().enumerate() {
        let celek: Vec<&Objekt> = s.iter().map(|&i| &objekty[i]).collect();
        match mista[n] {
            Some(m) => {
                // Shodné kusy ležely jinde, každý má vlastní posun.
                let o = Obrys::novy(&tvary(&celek), kusy[druh[n]].natoceni[m.natoceni].obrys.uhel)?;
                vejde.extend(celek.iter().map(|c| premisti(c, &o, m.kde, v)));
            }
            None => nevejde.push(celek.into_iter().cloned().collect()),
        }
    }
    Some((vejde, nevejde))
}

type Celek = Vec<Objekt>;

/// Totéž na víc podložek: co se nevejde na první, jde na další, nejvýš `nejvic`.
/// `pevne` leží jen na první. Vrací podložky a celky, které se nevejdou nikam.
pub fn usporadej_na_vic(
    objekty: &[Objekt],
    pevne: &[Objekt],
    v: Volby,
    limit: Duration,
    nejvic: usize,
    pr: &Prubeh,
) -> Option<(Vec<Celek>, Vec<Celek>)> {
    let (mut vejde, mut zbytek) = usporadej(objekty, pevne, v, limit, pr)?;
    let mut podlozky = vec![];
    // Prázdná první podložka ještě nic neznamená, mohla být plná pevných objektů.
    while !zbytek.is_empty() && podlozky.len() + 1 < nejvic && !(vejde.is_empty() && (pevne.is_empty() || !podlozky.is_empty())) {
        podlozky.push(vejde);
        pr.podlozka.store(podlozky.len(), Relaxed);
        pr.tisicin.store(0, Relaxed);
        pr.kusu.store(0, Relaxed);
        (vejde, zbytek) = usporadej(&zbytek.concat(), &[], v, limit / 2, pr)?;
    }
    if podlozky.is_empty() || !vejde.is_empty() {
        podlozky.push(vejde);
    }
    Some((podlozky, zbytek))
}

/// Kopie vzoru, kolik se jich na podložku vejde. Každá je celá skupina objektů.
/// Prázdné = nevejde se ani jedna, `None` = zrušeno.
pub fn vypln(vzor: &[Objekt], pevne: &[Objekt], v: Volby, limit: Duration, pr: &Prubeh) -> Option<Vec<Vec<Objekt>>> {
    let v = v.v_mezich();
    let pevne = pevne_obrysy(pevne);
    let t = tvary(&vzor.iter().collect::<Vec<_>>());
    let Some(kus) = Kus::novy(&t, v) else { return Some(vec![]) };
    let n = kus.natoceni.len();
    // Každé natočení samotné, dvojice proti sobě a všechna dohromady.
    let mut sady: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
    if n > 1 {
        sady.insert(0, (0..n).collect());
        for i in 0..n {
            for j in i + 1..n {
                let rozdil = (kus.natoceni[i].obrys.uhel - kus.natoceni[j].obrys.uhel).abs();
                if (rozdil - 180.0).abs() < 1.0 || n <= 4 {
                    sady.push(vec![i, j]);
                }
            }
        }
    }
    let nejvic: Mutex<(usize, f64, Vec<Misto>)> = Mutex::new((0, f64::MAX, vec![]));
    // Po základních sadách ještě náhodné obměny. Jediné natočení obměnit nejde.
    let pokusu = if n > 1 { sady.len() + 4000 } else { 1 };
    soubezne(pokusu, limit, pr, |i, konec| {
        let mut nahoda = Nahoda(0x9e37_79b9_7f4a_7c15 ^ (i as u64 + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9));
        let (sada, vyber) = match sady.get(i) {
            Some(s) => (s, Vyber::zakladni(n)),
            None => (&sady[nahoda.mezi(0.0, sady.len() as f64) as usize], Vyber::nahodny(n, &mut nahoda)),
        };
        let mut p = Podlozka::nova(v, &pevne);
        let mut kurzory = vec![Some((0, 0)); n];
        let (mut mista, mut spodek) = (Vec::new(), 0.0f64);
        while mista.len() < NEJVIC_KUSU && !(konec() && !mista.is_empty()) {
            let Some(m) = nejlepsi(&p, &kus, &vyber, sada, &mut kurzory) else { break };
            let o = &kus.natoceni[m.natoceni].obrys;
            p.poloz(o, m.kde);
            spodek = spodek.max(m.kde.y + o.vyska);
            mista.push(m);
        }
        let mut nej = nejvic.lock().unwrap();
        if mista.len() > nej.0 || mista.len() == nej.0 && spodek < nej.1 - 0.5 {
            pr.kusu.store(mista.len(), Relaxed);
            *nej = (mista.len(), spodek, mista);
        }
    });
    if pr.zrusit.load(Relaxed) {
        return None;
    }
    let mista = nejvic.into_inner().unwrap().2;
    let kopie = |m: &Misto| vzor.iter().map(|o| premisti(o, &kus.natoceni[m.natoceni].obrys, m.kde, v)).collect();
    Some(mista.iter().map(kopie).collect())
}

/// Pokaždé stejná náhoda, ať jde výsledek zopakovat.
struct Nahoda(u64);

impl Nahoda {
    fn mezi(&mut self, a: f64, b: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        a + (b - a) * (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}
