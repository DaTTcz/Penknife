//! Jednotlivé čáry uvnitř objektu. Rovná strana je samostatná čára, navazující
//! oblouky (třeba celý kruh) jsou jedna. Čísluje se od nuly přes celý objekt.

use crate::geometrie::{Bod, Cesta, Krok};
use crate::svg::Cara;

struct Podcesta {
    od: Bod,
    /// Krok bez `M` a `Z` a číslo čáry, do které patří.
    dily: Vec<(Krok, usize)>,
    uzavrena: bool,
}

fn konec(k: &Krok) -> Bod {
    match *k {
        Krok::M(p) | Krok::L(p) | Krok::Q(_, p) | Krok::C(_, _, p) => p,
        Krok::Z => unreachable!("Z se převádí na úsečku"),
    }
}

/// Směr na začátku a na konci kroku.
fn smery(od: Bod, k: &Krok) -> (f64, f64) {
    let b: Vec<Bod> = match *k {
        Krok::Q(c, p) => vec![od, c, p],
        Krok::C(c, d, p) => vec![od, c, d, p],
        _ => vec![od, konec(k)],
    };
    let (prvni, posledni) = (b[0], b[b.len() - 1]);
    let ven = b.iter().find(|p| p.vzdalenost(prvni) > 1e-9).unwrap_or(&posledni);
    let dovnitr = b.iter().rev().find(|p| p.vzdalenost(posledni) > 1e-9).unwrap_or(&prvni);
    (prvni.smer_k(*ven), dovnitr.smer_k(posledni))
}

/// `kazdy` = nic neslučovat, každý krok je vlastní čára.
fn rozeber(cesta: &Cesta, kazdy: bool, pocet: &mut usize) -> Vec<Podcesta> {
    let mut v: Vec<(Bod, Vec<Krok>, bool)> = Vec::new();
    for k in &cesta.0 {
        match (*k, v.last_mut()) {
            (Krok::M(p), _) => v.push((p, vec![], false)),
            (_, None) => {}
            (Krok::Z, Some(p)) => {
                if kazdy || p.1.last().is_some_and(|k| konec(k).vzdalenost(p.0) > 1e-6) {
                    p.1.push(Krok::L(p.0));
                }
                p.2 = true;
                let od = p.0;
                v.push((od, vec![], false));
            }
            (k, Some(p)) => p.1.push(k),
        }
    }
    v.retain(|p| !p.1.is_empty());
    v.into_iter()
        .map(|(od, kroky, uzavrena)| {
            // Stejně jako při řezu: čára vrácená na začátek je uzavřená.
            let uzavrena = uzavrena || kroky.len() > 2 && konec(&kroky[kroky.len() - 1]).vzdalenost(od) < 0.01;
            let zacatky: Vec<Bod> = std::iter::once(od).chain(kroky.iter().map(konec)).collect();
            let delky: Vec<f64> = kroky.iter().zip(&zacatky).map(|(k, z)| z.vzdalenost(konec(k))).collect();
            let obvod: f64 = delky.iter().sum();
            // Křivka rozdělená na krátké úsečky (text, obrázek) je pořád jedna čára.
            let kriva = |i: usize| !matches!(kroky[i], Krok::L(_)) || delky[i] < 0.05 * obvod;
            let navazuje = |i: usize, j: usize| {
                let zmena = smery(zacatky[j], &kroky[j]).0 - smery(zacatky[i], &kroky[i]).1;
                !kazdy && kriva(i) && kriva(j) && zmena.cos() > 25f64.to_radians().cos()
            };
            let prvni = *pocet;
            let mut cisla = vec![prvni];
            for i in 1..kroky.len() {
                cisla.push(cisla[i - 1] + usize::from(!navazuje(i - 1, i)));
            }
            let posledni = cisla[kroky.len() - 1];
            *pocet = posledni + 1;
            if uzavrena && posledni != prvni && navazuje(kroky.len() - 1, 0) {
                cisla.iter_mut().filter(|c| **c == posledni).for_each(|c| *c = prvni);
                *pocet = posledni;
            }
            Podcesta { od, dily: kroky.into_iter().zip(cisla).collect(), uzavrena }
        })
        .collect()
}

pub fn pocet(cary: &[Cara], kazdy: bool) -> usize {
    let mut n = 0;
    cary.iter().for_each(|c| {
        rozeber(&c.cesta, kazdy, &mut n);
    });
    n
}

/// Rozdělí cesty tam, kde se mění `typ` čáry. Co má typ všude stejný, zůstane vcelku i uzavřené.
pub fn rozdel<T: PartialEq + Copy>(cary: &[Cara], kazdy: bool, typ: impl Fn(usize) -> T) -> Vec<(T, Cara)> {
    let (mut v, mut n) = (Vec::new(), 0);
    for c in cary {
        for p in rozeber(&c.cesta, kazdy, &mut n) {
            let typy: Vec<T> = p.dily.iter().map(|d| typ(d.1)).collect();
            let m = p.dily.len();
            let zmena = (0..m).find(|&i| typy[i] != typy[(i + m - 1) % m]);
            // Uzavřená začne tam, kde se typ mění, ať se zbytečně nepřeruší na svém začátku.
            let start = if p.uzavrena { zmena.unwrap_or(0) } else { 0 };
            for (j, i) in (0..m).map(|j| (j, (j + start) % m)) {
                if j == 0 || typy[i] != typy[(i + m - 1) % m] {
                    let od = if i == 0 { p.od } else { konec(&p.dily[i - 1].0) };
                    v.push((typy[i], Cara { cesta: Cesta(vec![Krok::M(od)]), barva: c.barva }));
                }
                v.last_mut().unwrap().1.cesta.0.push(p.dily[i].0);
            }
            if p.uzavrena && zmena.is_none() {
                v.last_mut().unwrap().1.cesta.0.push(Krok::Z);
            }
        }
    }
    v
}
