//! Rozložení objektu na samostatné čáry a spojení čar, které se dotýkají konci.

use std::collections::BTreeSet;

use crate::geometrie::{Bod, Cesta, Krok};
use crate::operace::{Barva, Operace};
use crate::projekt::{Lomena, Objekt, Projekt, Zdroj};
use crate::svg::Cara;
use crate::useky;

/// Konce blíž než tohle se berou jako jeden bod.
const DOTYK_MM: f64 = 0.5;

/// Bez operace si čára nechá barvu, aby ji šlo přiřadit.
type Typ = (Option<Operace>, Option<Barva>);

/// Otevřená čára na podložce.
#[derive(Clone)]
struct Kus {
    od: Bod,
    /// Krok bez `M` a `Z`, jeho typ a jestli je to celá rovná strana.
    kroky: Vec<(Krok, Typ, bool)>,
}

fn konec(k: &Krok) -> Option<Bod> {
    match *k {
        Krok::M(p) | Krok::L(p) | Krok::Q(_, p) | Krok::C(_, _, p) => Some(p),
        Krok::Z => None,
    }
}

impl Kus {
    fn konec(&self) -> Bod {
        self.kroky.last().and_then(|k| konec(&k.0)).unwrap_or(self.od)
    }

    fn obraceny(&self) -> Kus {
        let zacatky = std::iter::once(self.od).chain(self.kroky.iter().filter_map(|k| konec(&k.0)));
        let mut kroky: Vec<_> = self
            .kroky
            .iter()
            .zip(zacatky)
            .map(|(&(k, t, rovny), od)| {
                let k = match k {
                    Krok::Q(c, _) => Krok::Q(c, od),
                    Krok::C(c, d, _) => Krok::C(d, c, od),
                    _ => Krok::L(od),
                };
                (k, t, rovny)
            })
            .collect();
        kroky.reverse();
        Kus { od: self.konec(), kroky }
    }

    fn posun_konec(&mut self, kam: Bod) {
        if let Some((Krok::M(p) | Krok::L(p) | Krok::Q(_, p) | Krok::C(_, _, p), ..)) = self.kroky.last_mut() {
            *p = kam;
        }
    }

    fn objekt(&self, nazev: &str, uzavrena: bool) -> Option<Objekt> {
        let prvni = self.kroky.first()?.1;
        let stejne = self.kroky.iter().all(|k| k.1 == prvni);
        if self.kroky.iter().all(|k| k.2 && k.1.0.is_some()) {
            let mut body: Vec<Bod> = std::iter::once(self.od).chain(self.kroky.iter().filter_map(|k| konec(&k.0))).collect();
            if uzavrena {
                body.pop();
            }
            let mut o = Objekt::ze_zdroje(nazev, Zdroj::Lomena(Lomena { body, uzavrena }), prvni.0?);
            if !stejne {
                o.typy = self.kroky.iter().map(|k| k.1.0).collect();
            }
            return Some(o);
        }
        kresba(nazev, self.casti(uzavrena))
    }

    /// Každý typ má vlastní cestu, aby se oblouky s jinou operací neslily do jedné čáry.
    fn casti(&self, uzavrena: bool) -> Vec<(Option<Operace>, Cara)> {
        let mut casti: Vec<(Option<Operace>, Cara)> = Vec::new();
        let (mut od, mut pred) = (self.od, None);
        for (k, typ, _) in &self.kroky {
            if pred != Some(*typ) {
                casti.push((typ.0, Cara { cesta: Cesta(vec![Krok::M(od)]), barva: typ.1 }));
            }
            if let Some(c) = casti.last_mut() {
                c.1.cesta.0.push(*k);
            }
            (od, pred) = (konec(k).unwrap_or(od), Some(*typ));
        }
        if let [c] = casti.as_mut_slice()
            && uzavrena
        {
            c.1.cesta.0.push(Krok::Z);
        }
        casti
    }

    fn uzavreny(&self) -> bool {
        self.kroky.len() > 1 && self.od.vzdalenost(self.konec()) < 0.01
    }
}

/// Jeden objekt z čar, které už leží na podložce.
fn kresba(nazev: &str, casti: Vec<(Option<Operace>, Cara)>) -> Option<Objekt> {
    let prvni = casti.first()?.0;
    let stejne = casti.iter().all(|c| c.0 == prvni);
    let typy = casti.iter().flat_map(|(t, c)| vec![*t; useky::pocet(std::slice::from_ref(c), false)]).collect();
    let o = Objekt::z_kresby(nazev, casti.into_iter().map(|c| c.1).collect())?;
    Some(if stejne { Objekt { operace: prvni, ..o } } else { Objekt { typy, ..o } })
}

impl Projekt {
    /// Každá čára objektu na podložce zvlášť.
    fn kusy(&self, o: &Objekt) -> Vec<(usize, Kus)> {
        let t = o.transformace();
        let z_pera = matches!(o.zdroj, Some(Zdroj::Lomena(_)));
        let kus = |(i, c): (usize, Cara)| {
            let typ = (o.operace_cary(i).or(self.operace(o, c.barva)), c.barva);
            let cesta = c.cesta.po(&t);
            let od = cesta.0.first().and_then(konec)?;
            let rovna = cesta.0.len() == 2 && matches!(cesta.0[1], Krok::L(_));
            let mut kroky: Vec<Krok> = cesta.0[1..].to_vec();
            if let Some(k) = kroky.last_mut().filter(|k| **k == Krok::Z) {
                *k = Krok::L(od);
            }
            if kroky.len() > 1 && kroky.last() == Some(&Krok::L(od)) && konec(&kroky[kroky.len() - 2]) == Some(od) {
                kroky.pop();
            }
            let k = Kus { od, kroky: kroky.into_iter().map(|k| (k, typ, rovna)).collect() };
            (!rovna || od.vzdalenost(k.konec()) > 1e-6).then_some((i, k))
        };
        useky::rozdel(&o.cary, z_pera, |i| i).into_iter().filter_map(kus).collect()
    }

    /// Nahradí objekty jejich jednotlivými čarami. Vrací id nových, prázdné = nebylo co rozložit.
    pub fn rozloz(&mut self, ids: impl Fn(u64) -> bool) -> Vec<u64> {
        let mut nove = Vec::new();
        let vybrane: Vec<Objekt> = self.objekty.iter().filter(|o| ids(o.id)).cloned().collect();
        for o in vybrane {
            let kusy = self.kusy(&o);
            if kusy.len() < 2 {
                continue;
            }
            let cary: Vec<Objekt> = kusy.iter().filter_map(|(_, k)| k.objekt("Čára", k.uzavreny())).collect();
            self.objekty.retain(|p| p.id != o.id);
            nove.extend(cary.into_iter().map(|c| self.pridej(c)));
        }
        nove
    }

    /// Smaže jen některé čáry objektu, čísla dává [`Objekt::jednotlive_cary`].
    /// Vrací id toho, co zbylo: čára z pera se může rozpadnout na dvě.
    pub fn smaz_cary(&mut self, id: u64, cary: &BTreeSet<usize>) -> Vec<u64> {
        let Some(poradi) = self.objekty.iter().position(|o| o.id == id) else { return vec![] };
        let o = self.objekty[poradi].clone();
        let mut celky: Vec<Kus> = Vec::new();
        for (i, mut k) in self.kusy(&o).into_iter().filter(|k| !cary.contains(&k.0)) {
            // Kresba bez vlastní operace se dál řídí barvami.
            k.kroky.iter_mut().for_each(|k| k.1.0 = o.operace_cary(i));
            match celky.last_mut().filter(|c| !c.uzavreny() && c.konec().vzdalenost(k.od) < 1e-6) {
                Some(c) => c.kroky.extend(k.kroky),
                None => celky.push(k),
            }
            // Uzavřený tvar může mít mezeru uprostřed, konec pak navazuje na začátek.
            let n = celky.len();
            let navazuje = |j: &usize| !celky[*j].uzavreny() && celky[n - 1].konec().vzdalenost(celky[*j].od) < 1e-6;
            if let Some(j) = (0..n - 1).find(navazuje).filter(|_| !celky[n - 1].uzavreny())
                && let Some(mut k) = celky.pop()
            {
                k.kroky.append(&mut celky[j].kroky);
                celky[j] = k;
            }
        }
        let nove: Vec<Objekt> = if celky.len() == 1 || matches!(o.zdroj, Some(Zdroj::Lomena(_))) {
            celky.iter().filter_map(|k| k.objekt(&o.nazev, k.uzavreny())).collect()
        } else {
            kresba(&o.nazev, celky.iter().flat_map(|k| k.casti(k.uzavreny())).collect()).into_iter().collect()
        };
        self.objekty.remove(poradi);
        nove.into_iter().map(|o| self.pridej(o)).collect()
    }

    /// Spojí vybrané otevřené čáry, které se dotýkají konci. Ostatní nechá být.
    /// Vrací id výsledků, prázdné = nic se nedotýká.
    pub fn spoj_cary(&mut self, ids: impl Fn(u64) -> bool) -> Vec<u64> {
        let mut zbyva: Vec<(u64, Kus)> = Vec::new();
        for o in self.objekty.iter().filter(|o| ids(o.id)) {
            let mut kusy = self.kusy(o).into_iter().map(|k| k.1);
            let Some(mut k) = kusy.next() else { continue };
            // Objekt musí být jedna souvislá čára.
            let souvisla = kusy.all(|d| {
                let navazuje = k.konec().vzdalenost(d.od) < 1e-6;
                k.kroky.extend(d.kroky);
                navazuje
            });
            if souvisla && k.od.vzdalenost(k.konec()) > 0.01 {
                zbyva.push((o.id, k));
            }
        }
        let (mut nove, mut pryc) = (Vec::new(), Vec::new());
        while !zbyva.is_empty() {
            let (id, mut k) = zbyva.remove(0);
            let mut pouzite = vec![id];
            // Nejdřív se přidává za konec, po obrácení i za původní začátek.
            for _ in 0..2 {
                while k.od.vzdalenost(k.konec()) > DOTYK_MM || pouzite.len() == 1 {
                    let konec = k.konec();
                    let vzdalenosti = zbyva.iter().enumerate().flat_map(|(i, (_, z))| {
                        [(i, false, z.od.vzdalenost(konec)), (i, true, z.konec().vzdalenost(konec))]
                    });
                    let nejblizsi = vzdalenosti.filter(|v| v.2 <= DOTYK_MM).min_by(|a, b| a.2.total_cmp(&b.2));
                    let Some((i, obratit, _)) = nejblizsi else { break };
                    let (id, dalsi) = zbyva.remove(i);
                    pouzite.push(id);
                    k.kroky.extend(if obratit { dalsi.obraceny() } else { dalsi }.kroky);
                }
                k = k.obraceny();
            }
            let uzavrena = k.kroky.len() > 1 && k.od.vzdalenost(k.konec()) <= DOTYK_MM;
            if pouzite.len() == 1 {
                continue;
            }
            if uzavrena {
                k.posun_konec(k.od);
            }
            // Dvě rovné čáry přes sebe nejsou plocha.
            let uzavrena = uzavrena && !(k.kroky.len() == 2 && k.kroky.iter().all(|k| k.2));
            if let Some(o) = k.objekt("Spojená čára", uzavrena) {
                nove.push(o);
                pryc.extend(pouzite);
            }
        }
        self.objekty.retain(|o| !pryc.contains(&o.id));
        nove.into_iter().map(|o| self.pridej(o)).collect()
    }
}
