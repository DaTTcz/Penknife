//! Načtení SVG: tvary v mm a jejich barvy.

use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex};

use usvg::tiny_skia_path::{PathSegment, Point};
use usvg::{Font, FontData, FontKey, FontResolver, FontdbResolver, Group, Node, Paint, fontdb};

use crate::geometrie::{Bod, Cesta, Krok, bod};
use serde::{Deserialize, Serialize};
use crate::operace::Barva;

/// SVG počítá 96 bodů na palec, stejně jako Inkscape.
pub(crate) const MM_NA_BOD: f64 = 25.4 / 96.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cara {
    pub cesta: Cesta,
    /// `None`: přechod nebo vzorek místo jedné barvy.
    pub barva: Option<Barva>,
}

#[derive(Debug, Default)]
pub struct Kresba {
    pub sirka: f64,
    pub vyska: f64,
    pub cary: Vec<Cara>,
    pub upozorneni: Vec<String>,
}

pub fn nacti(data: &[u8]) -> Result<Kresba, String> {
    let pisma = Pisma { chybi: Mutex::default() };
    let nastaveni = usvg::Options::default();
    let zdroje = usvg::Resolvers { font: &pisma, ..Default::default() };
    let strom = usvg::Tree::from_data(data, &nastaveni, &zdroje)
        .map_err(|e| t!("SVG se nepodařilo načíst: {0}", e))?;

    let mut k = Kresba {
        sirka: strom.size().width() as f64 * MM_NA_BOD,
        vyska: strom.size().height() as f64 * MM_NA_BOD,
        ..Default::default()
    };
    let mut upozorneni = BTreeSet::new();
    projdi(strom.root(), &mut k.cary, &mut upozorneni);
    for p in pisma.chybi.lock().unwrap().iter() {
        upozorneni.insert(t!("Písmo {0} v systému není, text má náhradní tvar nebo chybí.", p));
    }
    k.upozorneni = upozorneni.into_iter().collect();
    Ok(k)
}

fn projdi(skupina: &Group, cary: &mut Vec<Cara>, upozorneni: &mut BTreeSet<String>) {
    if skupina.clip_path().is_some() || skupina.mask().is_some() {
        upozorneni.insert(t!("Ořez a maska se neberou v úvahu, čáry vedou celé.").into());
    }
    for uzel in skupina.children() {
        match uzel {
            Node::Group(g) => projdi(g, cary, upozorneni),
            Node::Text(t) => projdi(t.flattened(), cary, upozorneni),
            Node::Image(_) => {
                upozorneni.insert(t!("Obrázek (bitmapa) se přeskočil, řezat jde jen křivky.").into());
            }
            Node::Path(p) => {
                if !p.is_visible() {
                    continue;
                }
                let barva = match p.stroke().map(|s| s.paint()).or(p.fill().map(|f| f.paint())) {
                    Some(Paint::Color(c)) => Some(Barva(c.red, c.green, c.blue)),
                    _ => None,
                };
                let m = p.abs_transform();
                let na_mm = |q: Point| -> Bod {
                    let (x, y) = (q.x as f64, q.y as f64);
                    bod(
                        (m.sx as f64 * x + m.kx as f64 * y + m.tx as f64) * MM_NA_BOD,
                        (m.ky as f64 * x + m.sy as f64 * y + m.ty as f64) * MM_NA_BOD,
                    )
                };
                let kroky = p.data().segments().map(|d| match d {
                    PathSegment::MoveTo(a) => Krok::M(na_mm(a)),
                    PathSegment::LineTo(a) => Krok::L(na_mm(a)),
                    PathSegment::QuadTo(c, a) => Krok::Q(na_mm(c), na_mm(a)),
                    PathSegment::CubicTo(c, d, a) => Krok::C(na_mm(c), na_mm(d), na_mm(a)),
                    PathSegment::Close => Krok::Z,
                });
                cary.push(Cara { cesta: Cesta(kroky.collect()), barva });
            }
        }
    }
}

/// Systémová písma. Načtou se jednou, až když jsou potřeba.
pub(crate) struct Systemova {
    db: Arc<fontdb::Database>,
    vyber: FontdbResolver,
    /// Rodiny podle abecedy.
    pub nazvy: Vec<String>,
}

pub(crate) static PISMA: LazyLock<Systemova> = LazyLock::new(|| {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let db = Arc::new(db);
    let kopie = db.clone();
    // Jména s tečkou jsou skrytá písma systému.
    let nazvy: BTreeSet<(String, String)> = db
        .faces()
        .filter_map(|f| f.families.first())
        .filter(|(n, _)| !n.starts_with('.'))
        .map(|(n, _)| (n.to_lowercase(), n.clone()))
        .collect();
    let nazvy = nazvy.into_iter().map(|n| n.1).collect();
    Systemova { vyber: FontdbResolver::new(move || kopie), db, nazvy }
});

/// Zapamatuje si, které písmo chybělo.
struct Pisma {
    chybi: Mutex<BTreeSet<String>>,
}

impl FontResolver for Pisma {
    fn select_font(&self, font: &Font) -> Option<FontKey> {
        const OBECNA: [&str; 5] = ["serif", "sans-serif", "monospace", "cursive", "fantasy"];
        if let Some(prvni) = font.families().first() {
            let jmeno = prvni.to_string().trim_matches(['"', '\'']).to_string();
            let je = OBECNA.contains(&jmeno.as_str())
                || PISMA.db.faces().any(|f| {
                    f.families.iter().any(|(n, _)| n.to_lowercase() == jmeno.to_lowercase())
                });
            if !je {
                self.chybi.lock().unwrap().insert(jmeno);
            }
        }
        PISMA.vyber.select_font(font)
    }
    fn select_fallback(&self, c: char, font: &Font, used: &[FontKey]) -> Option<FontKey> {
        PISMA.vyber.select_fallback(c, font, used)
    }
    fn load(&self, key: FontKey) -> Option<FontData> {
        PISMA.vyber.load(key)
    }
}
