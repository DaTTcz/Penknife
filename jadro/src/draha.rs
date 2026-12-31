//! Dráha nástroje: kompenzace vlečeného nože a pořadí tvarů.

use std::f64::consts::TAU;

use crate::geometrie::{Bod, Tvar, bod};

/// O kolik mm se uzavřený řez přejede přes začátek, aby se díl oddělil.
const PRESAH: f64 = 2.0;
/// Oblouk, kterým se nůž v rohu otáčí, má bod nejvýš po 30°.
const KROK_OTOCENI: f64 = TAU / 12.0;

/// Dráha osy držáku z dráhy špičky: `osa = špička + d · směr řezu`.
/// `smer` je směr, kterým nůž míří teď, a po návratu směr na konci řezu.
pub fn osa_noze(tvar: &Tvar, d: f64, smer: &mut f64) -> Vec<Bod> {
    let mut spicka = tvar.obrys();
    if tvar.uzavreny {
        let (mut zbyva, okruh) = (PRESAH, spicka.len());
        for i in 1..okruh {
            let (a, b) = (spicka[i - 1], spicka[i]);
            let delka = a.vzdalenost(b);
            if zbyva <= delka {
                spicka.push(a.mezi(b, zbyva / delka));
                break;
            }
            spicka.push(b);
            zbyva -= delka;
        }
    }

    let mut osa = vec![spicka[0].posun(*smer, d)];
    for u in spicka.windows(2) {
        let (a, b) = (u[0], u[1]);
        if a.vzdalenost(b) < 1e-9 {
            continue;
        }
        let novy = a.smer_k(b);
        let mut zmena = (novy - *smer).rem_euclid(TAU);
        if zmena > TAU / 2.0 {
            zmena -= TAU;
        }
        // Špička stojí v rohu a osa kolem ní opíše oblouk.
        let kroku = (zmena.abs() / KROK_OTOCENI).ceil().max(1.0);
        for k in 1..=kroku as usize {
            osa.push(a.posun(*smer + zmena * k as f64 / kroku, d));
        }
        *smer = novy;
        osa.push(b.posun(novy, d));
    }
    osa
}

/// Nejdřív tvary uvnitř jiných, obrysy nakonec. Mezi stejně hlubokými
/// se bere vždy nejbližší další.
pub fn serad(mut tvary: Vec<Tvar>) -> Vec<Tvar> {
    // Obrys rozdělený na řez a rýhu je otevřený, ale otvory v něm se pořád řežou dřív.
    let obaly: Vec<f64> = tvary.iter().map(|t| if t.body.len() > 2 { t.plocha() } else { 0.0 }).collect();
    let plochy: Vec<f64> = tvary.iter().zip(&obaly).map(|(t, &p)| if t.uzavreny { p } else { 0.0 }).collect();
    let hloubky: Vec<usize> = (0..tvary.len())
        .map(|i| {
            let p = tvary[i].body[0].mezi(tvary[i].body[1], 0.5);
            (0..tvary.len())
                .filter(|&j| j != i && obaly[j] > plochy[i] && tvary[j].obsahuje(p))
                .count()
        })
        .collect();
    let mut zbyva: Vec<(usize, Tvar)> = hloubky.into_iter().zip(tvary.drain(..)).collect();
    let mut poloha = bod(0.0, 0.0);
    let mut serazene = Vec::with_capacity(zbyva.len());
    while let Some(nejhlubsi) = zbyva.iter().map(|z| z.0).max() {
        let i = (0..zbyva.len())
            .filter(|&i| zbyva[i].0 == nejhlubsi)
            .min_by(|&a, &b| {
                let v = |i: usize| poloha.vzdalenost(zbyva[i].1.body[0]);
                v(a).total_cmp(&v(b))
            })
            .unwrap();
        let t = zbyva.remove(i).1;
        poloha = if t.uzavreny { t.body[0] } else { *t.body.last().unwrap() };
        serazene.push(t);
    }
    serazene
}
