//! Text z písem nainstalovaných v počítači. Skládání znaků dělá `usvg`.

use serde::{Deserialize, Serialize};

use crate::geometrie::Cesta;
use crate::plochy;
use crate::svg::{self, MM_NA_BOD};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Zarovnani {
    #[default]
    Vlevo,
    Stred,
    Vpravo,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub text: String,
    pub pismo: String,
    pub tucne: bool,
    pub kurziva: bool,
    /// Velikost písma v mm.
    pub velikost: f64,
    /// Násobek velikosti písma.
    pub radkovani: f64,
    /// Přidaná mezera mezi znaky v mm.
    pub mezery: f64,
    pub zarovnani: Zarovnani,
    /// Překryté znaky spojit, aby se neřezalo skrz ně.
    pub spojit: bool,
}

impl Default for Text {
    fn default() -> Self {
        Text {
            text: "Text".into(),
            pismo: vychozi_pismo(),
            tucne: false,
            kurziva: false,
            velikost: 20.0,
            radkovani: 1.2,
            mezery: 0.0,
            zarovnani: Zarovnani::Vlevo,
            spojit: true,
        }
    }
}

/// Rodiny písem podle abecedy.
pub fn pisma() -> &'static [String] {
    &svg::PISMA.nazvy
}

fn vychozi_pismo() -> String {
    let p = pisma();
    let zname = ["Noto Sans", "DejaVu Sans", "Arial", "Segoe UI", "Liberation Sans"];
    let n = zname.into_iter().find(|n| p.iter().any(|p| p == n));
    n.map(String::from).or(p.first().cloned()).unwrap_or("sans-serif".into())
}

impl Text {
    /// Začátek prvního řádku je v počátku.
    pub fn cesta(&self) -> Cesta {
        const SVG: f64 = 1.0 / MM_NA_BOD;
        let xml = |s: &str| {
            let platne = |z: &char| !z.is_control();
            let s: String = s.replace('\t', "    ").chars().filter(platne).collect();
            s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
        };
        let velikost = self.velikost.clamp(0.1, 1000.0);
        let mut s = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="1000"><g fill="red" font-family="'{}'" font-size="{}" letter-spacing="{}" font-weight="{}" font-style="{}" text-anchor="{}">"#,
            xml(&self.pismo.replace('\\', "\\\\").replace('\'', "\\'")),
            velikost * SVG,
            self.mezery * SVG,
            if self.tucne { "bold" } else { "normal" },
            if self.kurziva { "italic" } else { "normal" },
            match self.zarovnani {
                Zarovnani::Vlevo => "start",
                Zarovnani::Stred => "middle",
                Zarovnani::Vpravo => "end",
            },
        );
        for (i, radek) in self.text.lines().enumerate() {
            let y = i as f64 * velikost * self.radkovani * SVG;
            s += &format!(r#"<text x="0" y="{y}" xml:space="preserve">{}</text>"#, xml(radek));
        }
        s += "</g></svg>";
        let cary = svg::nacti(s.as_bytes()).map(|k| k.cary).unwrap_or_default();
        if !self.spojit {
            return Cesta(cary.into_iter().flat_map(|c| c.cesta.0).collect());
        }
        plochy::spoj_cesty(&cary.into_iter().map(|c| c.cesta).collect::<Vec<_>>(), 0.0)
    }
}
