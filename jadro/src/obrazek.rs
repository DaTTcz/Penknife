//! Řez podle obrázku: obrys tmavé, světlé nebo neprůhledné části.

use std::io::Cursor;
use std::sync::{Arc, OnceLock};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use image::ImageFormat;
use image::imageops::FilterType;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::geometrie::{Bod, Cesta, bod};
use crate::plochy;

/// Delší strana se zmenší, podrobnější obrázek řez nezpřesní.
const NEJVIC_BODU: u32 = 2000;
/// Největší strana nového obrázku na podložce v mm.
const NEJVIC_MM: f64 = 150.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Podle {
    Tmave,
    Svetle,
    /// Všechno, co není průhledné.
    Pruhlednost,
}

/// Obrázek v PNG, v souboru projektu jako base64.
#[derive(Debug, Default)]
pub struct Data {
    png: Vec<u8>,
    rozbaleno: OnceLock<image::RgbaImage>,
}

impl PartialEq for Data {
    fn eq(&self, o: &Data) -> bool {
        self.png == o.png
    }
}

impl Serialize for Data {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&BASE64_STANDARD.encode(&self.png))
    }
}

impl<'de> Deserialize<'de> for Data {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let png = BASE64_STANDARD.decode(String::deserialize(d)?).map_err(serde::de::Error::custom)?;
        Ok(Data { png, rozbaleno: OnceLock::new() })
    }
}

impl Data {
    /// Zmenšenina pro obrazovku, delší strana má nejvýš `strana` bodů.
    pub fn zmenseny(&self, strana: u32) -> image::RgbaImage {
        let b = self.body();
        let k = strana as f64 / b.width().max(b.height()).max(1) as f64;
        if k >= 1.0 {
            return b.clone();
        }
        let na = |v: u32| ((v as f64 * k) as u32).max(1);
        image::imageops::resize(b, na(b.width()), na(b.height()), FilterType::Triangle)
    }

    /// Poškozený obrázek je prázdný, tvar uložený v projektu tím nezmizí.
    pub fn body(&self) -> &image::RgbaImage {
        self.rozbaleno.get_or_init(|| {
            image::load_from_memory_with_format(&self.png, ImageFormat::Png).map(|i| i.into_rgba8()).unwrap_or_default()
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Obrazek {
    pub data: Arc<Data>,
    pub mm_na_bod: f64,
    pub podle: Podle,
    /// 1 až 254, víc znamená větší plochu.
    pub citlivost: u8,
    /// Rozmazání před hledáním obrysu v bodech obrázku.
    pub vyhlazeni: u32,
    /// Odstup řezu od okraje v mm.
    pub odstup: f64,
    /// Řezat i vnitřní obrysy.
    pub otvory: bool,
    /// Menší plochy se vynechají, strana v mm.
    pub nejmensi: f64,
}

impl Obrazek {
    pub fn nacti(soubor: &[u8]) -> Result<Obrazek, String> {
        let chyba = |e: &dyn std::fmt::Display| t!("Obrázek se nepodařilo načíst: {0}", e);
        let mut ctecka = image::ImageReader::new(Cursor::new(soubor)).with_guessed_format().map_err(|e| chyba(&e))?;
        ctecka.limits(image::Limits::default());
        let mut d = ctecka.into_decoder().map_err(|e| chyba(&e))?;
        // Fotka z telefonu má natočení zapsané zvlášť.
        let natoceni = image::ImageDecoder::orientation(&mut d).ok();
        let mut i = image::DynamicImage::from_decoder(d).map_err(|e| chyba(&e))?;
        if let Some(n) = natoceni {
            i.apply_orientation(n);
        }
        if i.width().max(i.height()) > NEJVIC_BODU {
            i = i.resize(NEJVIC_BODU, NEJVIC_BODU, FilterType::Triangle);
        }
        let i = i.into_rgba8();
        let mut png = Cursor::new(Vec::new());
        i.write_to(&mut png, ImageFormat::Png).map_err(|e| chyba(&e))?;
        let pruhledny = i.pixels().filter(|p| p[3] < 128).count() * 100 > i.pixels().len();
        let strana = i.width().max(i.height()) as f64;
        let data = Data { png: png.into_inner(), rozbaleno: OnceLock::from(i) };
        Ok(Obrazek {
            data: Arc::new(data),
            mm_na_bod: (25.4 / 96.0f64).min(NEJVIC_MM / strana),
            podle: if pruhledny { Podle::Pruhlednost } else { Podle::Tmave },
            citlivost: 128,
            vyhlazeni: 1,
            odstup: 0.0,
            otvory: true,
            nejmensi: 1.0,
        })
    }

    /// Šířka a výška celého obrázku v mm. Levý horní roh je v počátku.
    pub fn rozmer(&self) -> (f64, f64) {
        let b = self.data.body();
        (b.width() as f64 * self.mm_na_bod, b.height() as f64 * self.mm_na_bod)
    }

    pub fn cesta(&self) -> Cesta {
        let b = self.data.body();
        let (w, h) = (b.width() as usize, b.height() as usize);
        if w == 0 || h == 0 {
            return Cesta::default();
        }
        // Jak moc bod patří k objektu, 0 až 255. Kolem dokola je prázdný okraj.
        let okraj = 2 + 2 * self.vyhlazeni as usize;
        let (sw, sh) = (w + 2 * okraj, h + 2 * okraj);
        let mut mapa = vec![0f32; sw * sh];
        for (x, y, p) in b.enumerate_pixels() {
            let jas = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            let a = p[3] as f32 / 255.0;
            mapa[(y as usize + okraj) * sw + x as usize + okraj] = match self.podle {
                Podle::Tmave => (255.0 - jas) * a,
                Podle::Svetle => jas * a,
                Podle::Pruhlednost => p[3] as f32,
            };
        }
        for _ in 0..2 {
            rozmaz(&mut mapa, sw, sh, self.vyhlazeni as usize);
        }
        let hranice = 255.0 - self.citlivost.clamp(1, 254) as f32 + 0.5;
        let mm = self.mm_na_bod;
        // Hodnota bodu platí v jeho středu.
        let na_mm = |p: &Bod| bod((p.x - okraj as f64 + 0.5) * mm, (p.y - okraj as f64 + 0.5) * mm);
        let obrysy = vrstevnice(&mapa, sw, sh, hranice)
            .into_iter()
            .filter(|o| plocha(o) * mm * mm >= self.nejmensi * self.nejmensi)
            .map(|o| zjednodus(&o, 0.35).iter().map(na_mm).collect::<Vec<_>>())
            .filter(|o| o.len() > 2)
            .collect();
        plochy::spoj(obrysy, self.odstup, self.otvory)
    }
}

/// Průměr v okně 2r + 1, nejdřív po řádcích, potom po sloupcích.
fn rozmaz(m: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 {
        return;
    }
    let mut prumer = |zacatek: usize, krok: usize, n: usize| {
        let radek: Vec<f32> = (0..n).map(|i| m[zacatek + i * krok]).collect();
        let mut soucet: f32 = radek[..r.min(n)].iter().sum();
        for i in 0..n {
            soucet += radek.get(i + r).unwrap_or(&0.0);
            if i > r {
                soucet -= radek[i - r - 1];
            }
            m[zacatek + i * krok] = soucet / (2 * r + 1) as f32;
        }
    };
    (0..h).for_each(|y| prumer(y * w, 1, w));
    (0..w).for_each(|x| prumer(x, w, h));
}

/// Uzavřené čáry mezi body nad a pod hranicí (marching squares). Kraj mapy
/// musí být pod hranicí.
fn vrstevnice(m: &[f32], w: usize, h: usize, hranice: f32) -> Vec<Vec<Bod>> {
    const NIC: u32 = u32::MAX;
    // Hrana 2i vede z bodu i doprava, 2i + 1 dolů. Každou protnutou hranou
    // projde právě jedna čára, `dal` říká, na kterou hranu pokračuje.
    let mut dal = vec![NIC; 2 * w * h];
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let i = y * w + x;
            let rohy = [m[i], m[i + 1], m[i + w + 1], m[i + w]];
            let uvnitr = rohy.map(|v| v > hranice);
            if uvnitr == [uvnitr[0]; 4] {
                continue;
            }
            let hrany = [2 * i, 2 * (i + 1) + 1, 2 * (i + w), 2 * i + 1];
            // Dva protilehlé rohy uvnitř: spojit je, když je uvnitř i střed.
            let spojit = rohy.iter().sum::<f32>() / 4.0 > hranice;
            for k in 0..4 {
                if uvnitr[k] && !uvnitr[(k + 1) % 4] {
                    let krok = if spojit { 1 } else { 3 };
                    let mut c = (k + krok) % 4;
                    while uvnitr[c] || !uvnitr[(c + 1) % 4] {
                        c = (c + krok) % 4;
                    }
                    dal[hrany[k]] = hrany[c] as u32;
                }
            }
        }
    }
    let bod_hrany = |e: usize| {
        let i = e / 2;
        let j = if e.is_multiple_of(2) { i + 1 } else { i + w };
        let t = ((hranice - m[i]) / (m[j] - m[i])) as f64;
        let (x, y) = ((i % w) as f64, (i / w) as f64);
        if e.is_multiple_of(2) { bod(x + t, y) } else { bod(x, y + t) }
    };
    let mut cary = Vec::new();
    for z in 0..dal.len() {
        let (mut e, mut body) = (z, Vec::new());
        while dal[e] != NIC {
            body.push(bod_hrany(e));
            e = std::mem::replace(&mut dal[e], NIC) as usize;
        }
        if body.len() > 2 {
            cary.push(body);
        }
    }
    cary
}

fn plocha(o: &[Bod]) -> f64 {
    let dalsi = o.iter().cycle().skip(1);
    o.iter().zip(dalsi).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f64>().abs() / 2.0
}

/// Vynechá body, bez kterých se uzavřený obrys odchýlí nejvýš o `odchylka` (Douglas-Peucker).
fn zjednodus(o: &[Bod], odchylka: f64) -> Vec<Bod> {
    let nejdal = |od: Bod| (0..o.len()).max_by(|&a, &b| od.vzdalenost(o[a]).total_cmp(&od.vzdalenost(o[b]))).unwrap_or(0);
    // Dva nejvzdálenější body zůstanou určitě, bývají to rohy.
    let a = nejdal(o[0]);
    let mut b = o.to_vec();
    b.rotate_left(a);
    b.push(b[0]);
    let c = (0..b.len()).max_by(|&i, &j| b[0].vzdalenost(b[i]).total_cmp(&b[0].vzdalenost(b[j]))).unwrap_or(0);
    let mut nechat = vec![false; b.len()];
    (nechat[0], nechat[c]) = (true, true);
    let mut useky = vec![(0, c), (c, b.len() - 1)];
    while let Some((i, j)) = useky.pop() {
        let (p, q) = (b[i], b[j]);
        let d = p.vzdalenost(q);
        let vzdalenost = |k: usize| {
            let r = b[k];
            if d < 1e-9 { p.vzdalenost(r) } else { ((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)).abs() / d }
        };
        if let Some(k) = (i + 1..j).max_by(|&k, &l| vzdalenost(k).total_cmp(&vzdalenost(l)))
            && vzdalenost(k) > odchylka
        {
            nechat[k] = true;
            useky.extend([(i, k), (k, j)]);
        }
    }
    b.pop();
    b.into_iter().zip(nechat).filter_map(|(b, n)| n.then_some(b)).collect()
}
