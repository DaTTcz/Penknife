//! Dráha nástroje: kompenzace vlečeného nože a pořadí tvarů.

use std::f64::consts::TAU;

use crate::PODLOZKA_MM;
use crate::geometrie::{Bod, Tvar, bod};

/// O kolik mm se uzavřený řez přejede přes začátek, aby se díl oddělil.
const PRESAH: f64 = 2.0;
/// Oblouk, kterým se nůž v rohu otáčí, má bod nejvýš po 30°.
const KROK_OTOCENI: f64 = TAU / 12.0;

/// O kolik může osa vyčnívat přes okraj, aby ji stačilo na okraj přitáhnout.
/// Odpovídá jednomu kroku plotru, takže na řezu to není znát.
const U_OKRAJE: f64 = 0.025;

/// Jak daleko je bod za okrajem podložky, uvnitř 0.
pub fn za_okrajem(p: Bod) -> f64 {
    [-p.x, -p.y, p.x - PODLOZKA_MM, p.y - PODLOZKA_MM].into_iter().fold(0.0, f64::max)
}

fn vejde_se(osa: &[Bod]) -> bool {
    osa.iter().all(|&p| za_okrajem(p) <= U_OKRAJE)
}

/// Špička stojí v `p` a osa kolem ní opíše oblouk, kratší stranou.
/// Druhou stranou jen tehdy, když by kratší vedla přes okraj podložky.
fn otoceni(p: Bod, z: f64, na: f64, d: f64) -> Vec<Bod> {
    let mut zmena = (na - z).rem_euclid(TAU);
    if zmena > TAU / 2.0 {
        zmena -= TAU;
    }
    let oblouk = |zmena: f64| -> Vec<Bod> {
        let kroku = (zmena.abs() / KROK_OTOCENI).ceil().max(1.0);
        (1..=kroku as usize).map(|k| p.posun(z + zmena * k as f64 / kroku, d)).collect()
    };
    let kratsi = oblouk(zmena);
    if !vejde_se(&kratsi) {
        let delsi = oblouk(zmena - TAU.copysign(zmena));
        if vejde_se(&delsi) {
            return delsi;
        }
    }
    kratsi
}

/// Dráha osy držáku z dráhy špičky: `osa = špička + d · směr řezu`.
/// `smer` je směr, kterým nůž míří teď, a po návratu směr na konci řezu.
pub fn osa_noze(tvar: &Tvar, d: f64, smer: &mut f64) -> Vec<Bod> {
    let c = Cara::nova(tvar);
    let konec = c.delka() + if tvar.uzavreny { PRESAH } else { 0.0 };
    osa_spicky(&c.usek(0.0, konec), d, smer)
}

fn osa_spicky(spicka: &[Bod], d: f64, smer: &mut f64) -> Vec<Bod> {
    let mut osa = vec![spicka[0].posun(*smer, d)];
    for u in spicka.windows(2) {
        let (a, b) = (u[0], u[1]);
        if a.vzdalenost(b) < 1e-9 {
            continue;
        }
        let novy = a.smer_k(b);
        osa.extend(otoceni(a, *smer, novy, d));
        *smer = novy;
        osa.push(b.posun(novy, d));
    }
    osa
}

/// Řez jednoho tvaru, osa nikdy nevyjede z podložky.
///
/// Osa jede před špičkou, takže řez, který končí na okraji, by ji vytáhl ven.
/// Takový tvar se rozdělí na tahy, které na okraji začínají a vedou od něj.
pub fn tahy_noze(tvar: &Tvar, d: f64, smer: &mut f64) -> Vec<Vec<Bod>> {
    let mut konec = *smer;
    let osa = osa_noze(tvar, d, &mut konec);
    if vejde_se(&osa) {
        *smer = konec;
        return vec![osa];
    }
    let c = Cara::nova(tvar);
    let mut useky = c.od_okraje(d);
    let mut tahy = Vec::new();
    while !useky.is_empty() {
        // Napřed tah, kvůli kterému se nůž nejméně otočí.
        let i = (0..useky.len())
            .max_by(|&a, &b| {
                let shoda = |i: usize| (c.smer(useky[i]) - *smer).cos();
                shoda(a).total_cmp(&shoda(b)).then(b.cmp(&a))
            })
            .unwrap();
        let (od, kam) = useky.remove(i);
        let spicka = c.usek(od, c.s_presahem(od, kam, d));
        let novy = c.smer((od, kam));
        let se_vejde = |p: Bod, smer: f64| {
            za_okrajem(p.posun(smer, d)) <= U_OKRAJE && vejde_se(&otoceni(p, smer, novy, d))
        };
        if !se_vejde(spicka[0], *smer) {
            // Na začátku tahu se nůž otočit nemůže, otočí se jinde na čáře.
            let misto = c.mista().filter(|&p| se_vejde(p, *smer));
            if let Some(p) = misto.min_by(|a, b| a.vzdalenost(spicka[0]).total_cmp(&b.vzdalenost(spicka[0]))) {
                let mut osa = vec![p.posun(*smer, d)];
                osa.extend(otoceni(p, *smer, novy, d));
                tahy.push(osa);
                *smer = novy;
            }
        }
        tahy.push(osa_spicky(&spicka, d, smer));
    }
    tahy
}

/// Dráha špičky měřená délkou od začátku. U uzavřené pokračuje dokola.
struct Cara {
    body: Vec<Bod>,
    /// Vzdálenost každého bodu od začátku po čáře.
    s: Vec<f64>,
    uzavrena: bool,
}

impl Cara {
    fn nova(tvar: &Tvar) -> Cara {
        let mut body = tvar.obrys();
        body.dedup_by(|a, b| a.vzdalenost(*b) < 1e-9);
        let mut s = vec![0.0];
        for u in body.windows(2) {
            s.push(s[s.len() - 1] + u[0].vzdalenost(u[1]));
        }
        Cara { body, s, uzavrena: tvar.uzavreny }
    }

    fn delka(&self) -> f64 {
        self.s[self.s.len() - 1]
    }

    /// Body od `od` do `kam`. Když je `kam` menší, jede se pozpátku.
    fn usek(&self, od: f64, kam: f64) -> Vec<Bod> {
        let (a, b, l) = (od.min(kam), od.max(kam), self.delka());
        let mut body = vec![self.v(a)];
        if self.uzavrena {
            for kolo in (a / l).floor() as i64..=(b / l).floor() as i64 {
                let s = self.s.iter().map(|s| s + kolo as f64 * l);
                // Poslední bod kola je zároveň první bod dalšího.
                body.extend(s.zip(&self.body).skip(1).filter(|(s, _)| *s > a + 1e-9 && *s < b - 1e-9).map(|(_, p)| *p));
            }
        } else {
            body.extend(self.s.iter().zip(&self.body).filter(|(s, _)| **s > a + 1e-9 && **s < b - 1e-9).map(|(_, p)| *p));
        }
        body.push(self.v(b));
        if kam < od {
            body.reverse();
        }
        body
    }

    /// Bod ve vzdálenosti `s` od začátku.
    fn v(&self, s: f64) -> Bod {
        let l = self.delka();
        let s = if self.uzavrena && !(0.0..=l).contains(&s) { s.rem_euclid(l) } else { s.clamp(0.0, l) };
        let i = self.s.partition_point(|&x| x < s).clamp(1, self.s.len() - 1);
        let (a, b) = (self.s[i - 1], self.s[i]);
        self.body[i - 1].mezi(self.body[i], if b > a { (s - a) / (b - a) } else { 0.0 })
    }

    /// Směr, kterým začíná úsek `od`–`kam`.
    fn smer(&self, (od, kam): (f64, f64)) -> f64 {
        let u = self.usek(od, kam);
        u.windows(2).find(|u| u[0].vzdalenost(u[1]) > 1e-9).map_or(0.0, |u| u[0].smer_k(u[1]))
    }

    /// Místa po čáře, nejvýš milimetr od sebe.
    fn mista(&self) -> impl Iterator<Item = Bod> {
        self.body.windows(2).flat_map(|u| {
            let n = u[0].vzdalenost(u[1]).ceil().max(1.0) as usize;
            (0..=n).map(move |i| u[0].mezi(u[1], i as f64 / n as f64))
        })
    }

    /// Rozdělí čáru na úseky, které se dají dořezat bez vyjetí osy z podložky.
    fn od_okraje(&self, d: f64) -> Vec<(f64, f64)> {
        // Každá úsečka a směry, kterými se dá dořezat: tak, jak je nakreslená, a zpátky.
        let mut useky: Vec<(f64, f64, bool, bool)> = Vec::new();
        let mut fronta: Vec<(f64, f64, Bod, Bod)> =
            (1..self.s.len()).rev().map(|i| (self.s[i - 1], self.s[i], self.body[i - 1], self.body[i])).collect();
        while let Some((od, kam, a, b)) = fronta.pop() {
            let smer = a.smer_k(b);
            let jde = |p: Bod, d: f64| za_okrajem(p.posun(smer, d)) <= U_OKRAJE;
            let (tam, zpet) = (jde(b, d), jde(a, -d));
            if tam || zpet {
                useky.push((od, kam, tam, zpet));
            } else if kam - od > 2.0 * d {
                // Od okraje k okraji: z obou stran do prostředka.
                let (s, p) = ((od + kam) / 2.0, a.mezi(b, 0.5));
                fronta.push((s, kam, p, b));
                fronta.push((od, s, a, p));
            } else {
                useky.push((od, kam, true, true));
            }
        }

        let l = self.delka();
        let vyhraneny = |u: &(f64, f64, bool, bool)| u.2 != u.3;
        let Some(prvni) = useky.iter().position(vyhraneny) else { return vec![(0.0, l)] };
        if self.uzavrena {
            // Začne se u úsečky, která má směr daný.
            let mut konec = useky.drain(..prvni).map(|(a, b, t, z)| (a + l, b + l, t, z)).collect();
            useky.append(&mut konec);
        }
        // (od, kam, tam) po sobě jdoucí úseky, které se řežou jedním směrem.
        let mut hotove: Vec<(f64, f64, bool)> = Vec::new();
        let mut volne: Vec<(f64, f64)> = Vec::new();
        for (od, kam, tam, zpet) in useky {
            if tam && zpet {
                volne.push((od, kam));
                continue;
            }
            match hotove.last_mut() {
                Some(u) if u.2 == tam => u.1 = kam,
                Some(u) => {
                    let hranice = stred_nejdelsi(&volne).unwrap_or(od);
                    u.1 = hranice;
                    hotove.push((hranice, kam, tam));
                }
                None => hotove.push((volne.first().map_or(od, |v| v.0), kam, tam)),
            }
            volne.clear();
        }
        let prvni = hotove[0];
        let posledni = hotove.last_mut().unwrap();
        if let Some(v) = volne.last() {
            posledni.1 = v.1;
        }
        if self.uzavrena && hotove.len() > 1 {
            let i = hotove.len() - 1;
            if hotove[i].2 == prvni.2 {
                hotove[0].0 = hotove[i].0 - l;
                hotove.pop();
            } else if let Some(hranice) = stred_nejdelsi(&volne) {
                hotove[i].1 = hranice;
                hotove[0].0 = hranice - l;
            }
        }
        hotove.into_iter().map(|(od, kam, tam)| if tam { (od, kam) } else { (kam, od) }).collect()
    }

    /// Konec úseku prodloužený po čáře, aby se tahy překryly a díl oddělil.
    fn s_presahem(&self, od: f64, kam: f64, d: f64) -> f64 {
        let znak = (kam - od).signum();
        let mut konec = kam;
        for i in 1..=20 {
            let s = kam + znak * PRESAH * i as f64 / 20.0;
            if !self.uzavrena && !(0.0..=self.delka()).contains(&s) {
                break;
            }
            let u = self.usek(konec, s);
            let osa = osa_spicky(&u, d, &mut self.smer((konec, s)));
            if !vejde_se(&osa) {
                break;
            }
            konec = s;
        }
        konec
    }
}

fn stred_nejdelsi(useky: &[(f64, f64)]) -> Option<f64> {
    let u = useky.iter().max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))?;
    Some((u.0 + u.1) / 2.0)
}

/// Místo pro krátký svislý zářez, který natočí nůž. Nejblíž počátku,
/// ale ne v dílu, který se řeže.
pub fn misto_zarezu<'a>(tvary: impl Iterator<Item = &'a Tvar>, delka: f64) -> Bod {
    let vychozi = bod(1.0, 1.0);
    let tvary: Vec<(Vec<Bod>, &Tvar)> = tvary.map(|t| (t.obrys(), t)).collect();
    let volne = |p: &Bod| {
        [0.0, 0.5, 1.0].into_iter().all(|k| {
            let p = bod(p.x, p.y + delka * k);
            tvary.iter().all(|(obrys, t)| {
                !(t.body.len() > 2 && t.obsahuje(p))
                    && obrys.windows(2).all(|u| p.vzdalenost(p.na_usecce(u[0], u[1])) > 0.9)
            })
        })
    };
    if volne(&vychozi) {
        return vychozi;
    }
    let krok = |i: u32| 1.0 + 3.0 * i as f64;
    let mut mista: Vec<Bod> = (0..=101).flat_map(|i| (0..=101).map(move |j| bod(krok(i), krok(j)))).collect();
    mista.sort_by(|a, b| a.vzdalenost(vychozi).total_cmp(&b.vzdalenost(vychozi)));
    mista.into_iter().find(volne).unwrap_or(vychozi)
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
