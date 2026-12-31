//! Společný obrys z více objektů. Původní části zůstávají uložené, takže jde
//! změnit způsob spojení i všechno zase rozdělit.

use serde::{Deserialize, Serialize};

use crate::geometrie::{Bod, Transformace, Tvar, bod};
use crate::operace::{Barva, Operace};
use crate::plochy;
use crate::projekt::Objekt;
use crate::svg::Cara;
use crate::useky;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Jak {
    Sjednotit,
    /// Od největší části se odečtou ostatní.
    Odecist,
    Prunik,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skupina {
    pub jak: Jak,
    /// Největší je první.
    casti: Vec<Objekt>,
}

/// Plocha jedné části a její čáry, které k ploše nepatří (otevřené nebo s jinou operací).
struct Rozbor {
    obrysy: Vec<Vec<Bod>>,
    operace: Operace,
    ostatni: Vec<Cara>,
    /// Čáry obrysu, které mají jinou operaci než zbytek.
    vyjimky: Vec<(Operace, Tvar)>,
}

fn rozeber(o: &Objekt) -> Rozbor {
    let t = o.transformace();
    let operace = |b: Option<Barva>| o.operace.or_else(|| b.and_then(Barva::operace));
    let cary: Vec<_> = o
        .cary
        .iter()
        .map(|c| (operace(c.barva), Cara { cesta: c.cesta.po(&t), barva: operace(c.barva).and_then(Operace::barva).or(c.barva) }))
        .filter(|c| c.0 != Some(Operace::Nic))
        .collect();
    let obrysy: Vec<_> = cary.iter().map(|c| plochy::obrysy(&c.1.cesta)).collect();
    let mozne = || cary.iter().zip(&obrysy).filter(|(_, o)| !o.is_empty()).filter_map(|(c, _)| c.0);
    let hlavni = mozne().find(|&o| o == Operace::Rez).or_else(|| mozne().next());
    let mut r = Rozbor { obrysy: vec![], operace: hlavni.unwrap_or(Operace::Rez), ostatni: vec![], vyjimky: vec![] };
    for (typ, _, t) in if o.ma_ruzne_cary() { o.tvary_casti() } else { vec![] } {
        r.vyjimky.extend(typ.filter(|t| hlavni.is_some_and(|h| h != *t)).map(|typ| (typ, t)));
    }
    for ((operace, cara), o) in cary.into_iter().zip(obrysy) {
        if hlavni.is_some() && operace == hlavni && !o.is_empty() {
            r.obrysy.extend(o);
        } else {
            r.ostatni.push(cara);
        }
    }
    r
}

/// Úseky společného obrysu, které vedou po výjimce, od ní převezmou operaci.
fn podle_vyjimek(obrys: Vec<Cara>, vyjimky: &[(Operace, Tvar)]) -> Vec<Cara> {
    if vyjimky.is_empty() {
        return obrys;
    }
    let na_care = |b: Bod, t: &Tvar| t.obrys().windows(2).any(|u| b.na_usecce(u[0], u[1]).vzdalenost(b) < 0.03);
    let typ = |c: &Cara| {
        let t = c.cesta.tvary(&Transformace::posun(bod(0.0, 0.0))).pop()?;
        let (a, b) = (t.body[0], *t.body.last()?);
        let lezi = |v: &&(Operace, Tvar)| [a, a.mezi(b, 0.5), b].into_iter().all(|b| na_care(b, &v.1));
        vyjimky.iter().find(lezi).map(|v| v.0)
    };
    let typy: Vec<Option<Operace>> = useky::rozdel(&obrys, true, |i| i).iter().map(|c| typ(&c.1)).collect();
    let casti = useky::rozdel(&obrys, true, |i| typy[i]);
    let casti = casti.into_iter().filter(|c| c.0 != Some(Operace::Nic));
    casti.map(|(t, c)| Cara { barva: t.map_or(c.barva, Operace::barva), ..c }).collect()
}

impl Skupina {
    pub fn nova(jak: Jak, casti: Vec<Objekt>) -> Result<Skupina, String> {
        let mut s: Vec<(f64, Objekt)> = casti.into_iter().map(|o| (plochy::plocha(&rozeber(&o).obrysy), o)).collect();
        if s.iter().filter(|c| c.0 > 0.0).count() < 2 {
            return Err(t!("Společný obrys jde udělat jen z uzavřených tvarů, vyber aspoň dva.").into());
        }
        s.sort_by(|a, b| b.0.total_cmp(&a.0));
        Ok(Skupina { jak, casti: s.into_iter().map(|c| c.1).collect() })
    }

    /// Prázdné = nezbyla žádná plocha.
    pub fn cary(&self) -> Vec<Cara> {
        let mut casti: Vec<Rozbor> = self.casti.iter().map(rozeber).collect();
        let plochy: Vec<_> = casti.iter_mut().map(|c| std::mem::take(&mut c.obrysy)).filter(|o| !o.is_empty()).collect();
        let cesta = plochy::slouci(plochy, self.jak);
        if cesta.0.is_empty() {
            return vec![];
        }
        let rez = casti.iter().any(|c| c.operace == Operace::Rez);
        let operace = if rez { Operace::Rez } else { casti[0].operace };
        let vyjimky: Vec<_> = casti.iter_mut().flat_map(|c| std::mem::take(&mut c.vyjimky)).collect();
        // Z odečtených částí nezůstane nic, ani jejich vnitřní čáry.
        let zustane = if self.jak == Jak::Odecist { 1 } else { casti.len() };
        let ostatni = casti.into_iter().take(zustane).flat_map(|c| c.ostatni);
        let obrys = vec![Cara { cesta, barva: operace.barva() }];
        podle_vyjimek(obrys, &vyjimky).into_iter().chain(ostatni).collect()
    }

    /// Zvětší části i jejich rozestupy.
    pub(crate) fn zvetsi(&mut self, k: f64) {
        for o in &mut self.casti {
            o.stred = bod(o.stred.x * k, o.stred.y * k);
            o.meritko = (o.meritko.0 * k, o.meritko.1 * k);
            o.srovnej();
        }
    }

    /// Původní části tam, kde jsou po posunutí, otočení a zvětšení celku `o`.
    pub(crate) fn rozdel(&self, o: &Objekt) -> Vec<Objekt> {
        let s = o.stred_zdroje;
        let celek = o.transformace();
        let na_podlozku = |b: Bod| celek.na(bod(b.x - s.x, b.y - s.y));
        let (mx, my) = o.meritko;
        let cast = |c: &Objekt| {
            let mut n = c.clone();
            n.stred = na_podlozku(c.stred);
            if (mx - my).abs() < 1e-9 || c.uhel == 0.0 {
                let prevraceny = o.zrcadlo.0 != o.zrcadlo.1;
                n.uhel = o.uhel + if prevraceny { -c.uhel } else { c.uhel };
                n.meritko = (c.meritko.0 * mx, c.meritko.1 * my);
                n.zrcadlo = (c.zrcadlo.0 != o.zrcadlo.0, c.zrcadlo.1 != o.zrcadlo.1);
                n.srovnej();
                return n;
            }
            // Otočená část roztažená jen jedním směrem se zkosí, zůstane z ní kresba.
            let t = c.transformace();
            let posun = Transformace::posun(bod(-s.x, -s.y));
            let ruzne = c.ma_ruzne_cary();
            let barva = |typ: Option<Operace>, k: &Cara| if ruzne { typ.or(c.operace).map_or(k.barva, Operace::barva) } else { k.barva };
            let cary = c.casti();
            let cary = cary.iter().map(|(typ, k)| Cara { cesta: k.cesta.po(&t).po(&posun).po(&celek), barva: barva(*typ, k) });
            let kresba = Objekt::z_kresby(&c.nazev, cary.collect());
            kresba.map(|k| Objekt { operace: c.operace.filter(|_| !ruzne), ..k }).unwrap_or(n)
        };
        self.casti.iter().map(cast).collect()
    }
}
