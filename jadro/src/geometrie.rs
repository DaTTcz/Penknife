//! Body, tvary a převod křivek na úsečky.

use serde::{Deserialize, Serialize};

/// V souboru projektu jako dvojice `[x, y]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(into = "(f64, f64)", from = "(f64, f64)")]
pub struct Bod {
    pub x: f64,
    pub y: f64,
}

pub fn bod(x: f64, y: f64) -> Bod {
    Bod { x, y }
}

impl From<Bod> for (f64, f64) {
    fn from(b: Bod) -> Self {
        (b.x, b.y)
    }
}

impl From<(f64, f64)> for Bod {
    fn from((x, y): (f64, f64)) -> Self {
        bod(x, y)
    }
}

/// Lineární převod bodu: měřítko, otočení a posun.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transformace {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub posun: Bod,
}

impl Transformace {
    /// Nejdřív měřítko, potom otočení ve stupních (kladné po směru hodin), nakonec posun.
    pub fn nova(meritko: (f64, f64), stupnu: f64, posun: Bod) -> Self {
        let (s, c) = stupnu.to_radians().sin_cos();
        Transformace { a: c * meritko.0, b: s * meritko.0, c: -s * meritko.1, d: c * meritko.1, posun }
    }
    pub fn posun(posun: Bod) -> Self {
        Self::nova((1.0, 1.0), 0.0, posun)
    }
    pub fn na(&self, p: Bod) -> Bod {
        bod(self.a * p.x + self.c * p.y + self.posun.x, self.b * p.x + self.d * p.y + self.posun.y)
    }
}

/// Obdélník, který obepíná body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mez {
    pub od: Bod,
    pub kam: Bod,
}

impl Mez {
    pub fn z(body: impl IntoIterator<Item = Bod>) -> Option<Mez> {
        body.into_iter().fold(None, |m, p| Some(m.map_or(Mez { od: p, kam: p }, |m| m.spoj(Mez { od: p, kam: p }))))
    }
    pub fn spoj(self, m: Mez) -> Mez {
        Mez {
            od: bod(self.od.x.min(m.od.x), self.od.y.min(m.od.y)),
            kam: bod(self.kam.x.max(m.kam.x), self.kam.y.max(m.kam.y)),
        }
    }
    pub fn sirka(&self) -> f64 {
        self.kam.x - self.od.x
    }
    pub fn vyska(&self) -> f64 {
        self.kam.y - self.od.y
    }
    pub fn stred(&self) -> Bod {
        self.od.mezi(self.kam, 0.5)
    }
    pub fn protina(&self, m: &Mez) -> bool {
        self.od.x < m.kam.x && m.od.x < self.kam.x && self.od.y < m.kam.y && m.od.y < self.kam.y
    }
}

/// Krok cesty tak, jak je v SVG. Křivky zůstávají křivkami, na úsečky se
/// převedou až ve výsledné velikosti, aby zvětšení nesnížilo přesnost.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Krok {
    M(Bod),
    L(Bod),
    Q(Bod, Bod),
    C(Bod, Bod, Bod),
    Z,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cesta(pub Vec<Krok>);

impl Cesta {
    /// Cesta s počátkem v bodě `s`.
    pub fn posunuta(&self, s: Bod) -> Cesta {
        self.po(&Transformace::posun(bod(-s.x, -s.y)))
    }

    pub fn po(&self, t: &Transformace) -> Cesta {
        let presun = |k: &Krok| match *k {
            Krok::M(p) => Krok::M(t.na(p)),
            Krok::L(p) => Krok::L(t.na(p)),
            Krok::Q(c, p) => Krok::Q(t.na(c), t.na(p)),
            Krok::C(c, d, p) => Krok::C(t.na(c), t.na(d), t.na(p)),
            Krok::Z => Krok::Z,
        };
        Cesta(self.0.iter().map(presun).collect())
    }

    pub fn tvary(&self, t: &Transformace) -> Vec<Tvar> {
        let mut s = Stavitel::default();
        for k in &self.0 {
            match *k {
                Krok::M(p) => s.presun(t.na(p)),
                Krok::L(p) => s.cara(t.na(p)),
                Krok::Q(c, p) => s.kvadraticka(t.na(c), t.na(p)),
                Krok::C(c, d, p) => s.kubicka(t.na(c), t.na(d), t.na(p)),
                Krok::Z => s.uzavri(),
            }
        }
        s.hotovo()
    }
}

impl Bod {
    pub fn vzdalenost(self, b: Bod) -> f64 {
        (self.x - b.x).hypot(self.y - b.y)
    }
    /// Bod mezi `self` (t = 0) a `b` (t = 1).
    pub fn mezi(self, b: Bod, t: f64) -> Bod {
        bod(self.x + (b.x - self.x) * t, self.y + (b.y - self.y) * t)
    }
    pub fn posun(self, uhel: f64, d: f64) -> Bod {
        bod(self.x + d * uhel.cos(), self.y + d * uhel.sin())
    }
    /// Nejbližší místo úsečky `a`–`b`.
    pub fn na_usecce(self, a: Bod, b: Bod) -> Bod {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l = dx * dx + dy * dy;
        a.mezi(b, if l > 0.0 { (((self.x - a.x) * dx + (self.y - a.y) * dy) / l).clamp(0.0, 1.0) } else { 0.0 })
    }
    pub fn smer_k(self, b: Bod) -> f64 {
        (b.y - self.y).atan2(b.x - self.x)
    }
}

/// Lomená čára. U uzavřené se první bod na konci neopakuje.
#[derive(Clone, Debug, PartialEq)]
pub struct Tvar {
    pub body: Vec<Bod>,
    /// Pro úsečku začínající v bodě `i`: je v kresbě rovná, ne kousek křivky?
    pub rovne: Vec<bool>,
    pub uzavreny: bool,
}

/// Odchylka úseček od křivky. S přidaným zaokrouhlením na krok plotru
/// (0,025 mm) zůstává celek pod 0,05 mm.
const ODCHYLKA: f64 = 0.02;
const STEJNE: f64 = 1e-6;

impl Tvar {
    /// Uzavřený obrys jako seznam bodů včetně návratu na začátek.
    pub fn obrys(&self) -> Vec<Bod> {
        let mut b = self.body.clone();
        if self.uzavreny {
            b.push(self.body[0]);
        }
        b
    }

    pub fn plocha(&self) -> f64 {
        let n = self.body.len();
        (0..n)
            .map(|i| {
                let (a, b) = (self.body[i], self.body[(i + 1) % n]);
                a.x * b.y - b.x * a.y
            })
            .sum::<f64>()
            .abs()
            / 2.0
    }

    pub fn obsahuje(&self, p: Bod) -> bool {
        let n = self.body.len();
        let mut uvnitr = false;
        for i in 0..n {
            let (a, b) = (self.body[i], self.body[(i + 1) % n]);
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                uvnitr = !uvnitr;
            }
        }
        uvnitr
    }

    /// Obrátí směr objíždění uzavřeného tvaru, když by se nůž na začátku musel
    /// otočit o víc než 90°. Otáčení na místě nechává na hraně zářez.
    pub fn po_smeru(mut self, smer: f64) -> Tvar {
        let prvni = self.body[0].smer_k(self.body[1]);
        if self.uzavreny && (prvni - smer).cos() < 0.0 {
            self.body[1..].reverse();
            self.rovne.reverse();
        }
        self
    }

    /// Přesune začátek uzavřeného tvaru doprostřed nejdelší rovné strany,
    /// aby se začátek a konec řezu nepotkaly u rohu.
    pub fn zacatek_na_rovne(mut self) -> Tvar {
        if !self.uzavreny {
            return self;
        }
        let n = self.body.len();
        let delka = |i: usize| self.body[i].vzdalenost(self.body[(i + 1) % n]);
        let Some(i) = (0..n)
            .filter(|&i| self.rovne[i])
            .max_by(|&a, &b| delka(a).total_cmp(&delka(b)).then(b.cmp(&a)))
        else {
            return self;
        };
        let stred = self.body[i].mezi(self.body[(i + 1) % n], 0.5);
        self.body.rotate_left((i + 1) % n);
        self.rovne.rotate_left((i + 1) % n);
        self.body.insert(0, stred);
        self.rovne.insert(0, true);
        self
    }
}

/// Skládá tvary z příkazů cesty.
#[derive(Default)]
pub struct Stavitel {
    hotove: Vec<Tvar>,
    body: Vec<Bod>,
    rovne: Vec<bool>,
}

impl Stavitel {
    pub fn presun(&mut self, p: Bod) {
        self.ukonci(false);
        self.body.push(p);
    }

    pub fn cara(&mut self, p: Bod) {
        self.usecka(p, true);
    }

    fn usecka(&mut self, p: Bod, rovna: bool) {
        if self.body.last().is_some_and(|q| q.vzdalenost(p) > STEJNE) {
            self.body.push(p);
            self.rovne.push(rovna);
        }
    }

    pub fn kvadraticka(&mut self, c: Bod, p: Bod) {
        let Some(&a) = self.body.last() else { return };
        // Přesný převod na kubickou.
        self.kubicka(a.mezi(c, 2.0 / 3.0), p.mezi(c, 2.0 / 3.0), p);
    }

    pub fn kubicka(&mut self, c1: Bod, c2: Bod, p: Bod) {
        let Some(&a) = self.body.last() else { return };
        // Odchylka tětivy je nejvýš max|B''| / (8 n²).
        let druha = |a: Bod, b: Bod, c: Bod| (a.x - 2.0 * b.x + c.x).hypot(a.y - 2.0 * b.y + c.y);
        let m = 6.0 * druha(a, c1, c2).max(druha(c1, c2, p));
        let n = (m / (8.0 * ODCHYLKA)).sqrt().ceil().clamp(1.0, 10_000.0) as usize;
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let (ab, bc, cd) = (a.mezi(c1, t), c1.mezi(c2, t), c2.mezi(p, t));
            self.usecka(ab.mezi(bc, t).mezi(bc.mezi(cd, t), t), n == 1);
        }
    }

    pub fn uzavri(&mut self) {
        let zacatek = self.body.first().copied();
        self.ukonci(true);
        // Po uzavření pokračuje cesta podle SVG z jejího začátku.
        self.body.extend(zacatek);
    }

    fn ukonci(&mut self, uzavreny: bool) {
        let mut body = std::mem::take(&mut self.body);
        let mut rovne = std::mem::take(&mut self.rovne);
        if body.len() < 2 {
            return;
        }
        let mut uzavreny = uzavreny;
        // Čára, která se vrátila na začátek, je uzavřená, i když to v SVG nestojí.
        if body.len() > 3 && body[0].vzdalenost(body[body.len() - 1]) < 0.01 {
            body.pop();
            uzavreny = true;
        } else if uzavreny {
            rovne.push(true);
        }
        if body.len() < 3 {
            uzavreny = false; // tam a zpět není plocha
            rovne.truncate(body.len() - 1);
        }
        self.hotove.push(Tvar { body, rovne, uzavreny });
    }

    pub fn hotovo(mut self) -> Vec<Tvar> {
        self.ukonci(false);
        self.hotove
    }
}
