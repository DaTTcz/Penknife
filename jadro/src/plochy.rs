//! Práce s plochami: spojení překrytých tvarů a odstup od okraje.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};

use crate::geometrie::{Bod, Cesta, Krok, Mez, Transformace, Tvar, bod};
use crate::skupina::Jak;

/// Kolikrát jemněji se dělí křivky, které se na úsečky mění natrvalo.
const JEMNOST: f64 = 4.0;

type Plochy = Vec<Vec<Vec<[f64; 2]>>>;

/// Totéž pro cesty s křivkami. Křivky se tu mění na úsečky natrvalo, proto
/// jemněji než pro řez.
pub fn spoj_cesty(cesty: &[Cesta], odstup: f64) -> Cesta {
    const K: f64 = JEMNOST;
    let t = Transformace::nova((K, K), 0.0, bod(0.0, 0.0));
    let tvary = cesty.iter().flat_map(|c| c.tvary(&t));
    spoj(tvary.map(|t| t.body.iter().map(|b| bod(b.x / K, b.y / K)).collect()).collect(), odstup, true)
}

/// Uzavřené obrysy spojí do ploch bez překryvů. `odstup` je zvětší (v mm),
/// `otvory` říká, jestli zůstanou i vnitřní obrysy.
pub fn spoj(obrysy: Vec<Vec<Bod>>, odstup: f64, otvory: bool) -> Cesta {
    let body: Vec<Vec<[f64; 2]>> = obrysy.iter().map(|o| o.iter().map(|b| [b.x, b.y]).collect()).collect();
    let mut v: Plochy = body.simplify_shape_as::<i64>(FillRule::NonZero);
    if !otvory {
        v.iter_mut().for_each(|p| p.truncate(1)); // první je vnější
    }
    if odstup.abs() > 1e-3 {
        v = v.outline(&OutlineStyle::new(odstup).line_join(LineJoin::Round(0.1)));
        if !otvory {
            v.iter_mut().for_each(|p| p.truncate(1));
        }
    }
    do_cesty(&v)
}

fn do_cesty(v: &Plochy) -> Cesta {
    let mut c = Vec::new();
    for obrys in v.iter().flatten().filter(|o| o.len() > 2) {
        c.extend(obrys.iter().enumerate().map(|(i, b)| {
            let b = bod(b[0], b[1]);
            if i == 0 { Krok::M(b) } else { Krok::L(b) }
        }));
        c.push(Krok::Z);
    }
    Cesta(c)
}

/// Uzavřené obrysy cesty v mm, jemněji než pro řez.
pub fn obrysy(c: &Cesta) -> Vec<Vec<Bod>> {
    let t = Transformace::nova((JEMNOST, JEMNOST), 0.0, bod(0.0, 0.0));
    let tvary = c.tvary(&t).into_iter().filter(|t| t.uzavreny && t.plocha() > 1e-3);
    tvary.map(|t| t.body.iter().map(|b| bod(b.x / JEMNOST, b.y / JEMNOST)).collect()).collect()
}

/// Skutečná plocha obrysů v mm², bez otvorů.
pub fn plocha(obrysy: &[Vec<Bod>]) -> f64 {
    srovnane(obrysy.to_vec()).iter().map(|o| se_znamenkem(o)).sum()
}

fn se_znamenkem(o: &[Bod]) -> f64 {
    let dalsi = o.iter().cycle().skip(1);
    o.iter().zip(dalsi).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>() / 2.0
}

/// Obrys uvnitř jiného je otvor a dostane opačný směr. Obrysy, které se jen
/// částečně překrývají, mají směr stejný, takže se spojí.
fn srovnane(obrysy: Vec<Vec<Bod>>) -> Vec<Vec<Bod>> {
    let vse: Vec<(Tvar, Option<Mez>)> = obrysy
        .into_iter()
        .map(|body| {
            let mez = Mez::z(body.iter().copied());
            (Tvar { rovne: vec![], body, uzavreny: true }, mez)
        })
        .collect();
    let uvnitr = |i: usize, j: usize| {
        let ((a, Some(m)), (b, Some(n))) = (&vse[i], &vse[j]) else { return false };
        let vejde = n.od.x <= m.od.x && n.od.y <= m.od.y && n.kam.x >= m.kam.x && n.kam.y >= m.kam.y;
        i != j && vejde && a.body.iter().all(|&p| b.obsahuje(p))
    };
    let mut v = Vec::new();
    for (i, (t, _)) in vse.iter().enumerate() {
        let otvor = (0..vse.len()).filter(|&j| uvnitr(i, j)).count() % 2 == 1;
        let mut body = t.body.clone();
        if (se_znamenkem(&body) < 0.0) != otvor {
            body.reverse();
        }
        v.push(body);
    }
    v
}

/// Sloučí plochy jednotlivých objektů, první je základ.
pub fn slouci(plochy: Vec<Vec<Vec<Bod>>>, jak: Jak) -> Cesta {
    let pravidlo = match jak {
        Jak::Sjednotit => OverlayRule::Union,
        Jak::Odecist => OverlayRule::Difference,
        Jak::Prunik => OverlayRule::Intersect,
    };
    let cisla = |p: Vec<Vec<Bod>>| -> Plochy {
        let body: Vec<Vec<[f64; 2]>> = srovnane(p).iter().map(|o| o.iter().map(|b| [b.x, b.y]).collect()).collect();
        body.simplify_shape_as::<i64>(FillRule::NonZero)
    };
    let v = plochy.into_iter().map(cisla).reduce(|a, b| a.overlay_as::<i64>(&b, pravidlo, FillRule::NonZero));
    do_cesty(&v.unwrap_or_default())
}
