//! Základní tvary. Vyplňují obdélník od [0, 0] do [šířka, výška].
//! Všechny jsou nakreslené pro Penknife, z jiného programu nic není.

use std::f64::consts::{FRAC_PI_2, TAU};
use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use crate::geometrie::{Bod, Cesta, Krok, Mez, Transformace, bod};
use crate::plochy;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Druh {
    /// Zaoblení rohů v mm.
    Obdelnik { zaobleni: f64 },
    /// Obdélník s rohy vykousnutými dovnitř, poloměr v mm.
    Stitek { roh: f64 },
    Elipsa,
    Mnohouhelnik { stran: u32 },
    /// Poměr vnitřního a vnějšího poloměru.
    Hvezda { cipu: u32, vnitrni: f64 },
    Kvet { listku: u32 },
    /// Kruh s obloučky po obvodu, ven nebo dovnitř.
    Vroubky { pocet: u32, ven: bool },
    Kolo { zubu: u32 },
    Cara,
    Spirograf(Spirograf),
    Vzor(Vzor),
}

/// Stopa tužky v dírce ozubeného kolečka, které se kutálí po prstenci.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spirograf {
    /// Zuby prstence.
    pub prstenec: u32,
    /// Zuby kolečka.
    pub kolecko: u32,
    /// Vzdálenost dírky od středu kolečka jako díl jeho poloměru.
    pub dirka: f64,
    /// Kolečko obíhá zvenku, jinak uvnitř.
    pub vne: bool,
}

pub const MEZ_PRSTENCE: RangeInclusive<u32> = 20..=200;
/// Až na okraji by křivka dostala ostré hroty, to skutečné kolečko neumí.
pub const MEZ_DIRKY: RangeInclusive<f64> = 0.05..=0.95;

pub const SPIROGRAFY: [(&str, Spirograf); 8] = {
    const fn s(prstenec: u32, kolecko: u32, dirka: f64, vne: bool) -> Spirograf {
        Spirograf { prstenec, kolecko, dirka, vne }
    }
    [
        (klic!("Růžice"), s(96, 60, 0.8, false)),
        (klic!("Hvězda"), s(105, 63, 0.9, false)),
        (klic!("Věnec"), s(96, 36, 0.5, false)),
        (klic!("Krajka"), s(105, 80, 0.7, false)),
        (klic!("Slunce"), s(96, 52, 0.85, false)),
        (klic!("Síť"), s(105, 32, 0.9, false)),
        (klic!("Květina"), s(72, 30, 0.9, true)),
        (klic!("Prstýnek"), s(96, 45, 0.6, true)),
    ]
};

impl Spirograf {
    /// Povolený počet zubů kolečka. Uvnitř se musí mít kam kutálet.
    pub fn mez_kolecka(&self) -> RangeInclusive<u32> {
        let prstenec = self.prstenec.clamp(*MEZ_PRSTENCE.start(), *MEZ_PRSTENCE.end());
        5..=if self.vne { *MEZ_PRSTENCE.end() } else { prstenec - 1 }
    }

    pub fn v_mezich(self) -> Spirograf {
        let mez = self.mez_kolecka();
        Spirograf {
            prstenec: self.prstenec.clamp(*MEZ_PRSTENCE.start(), *MEZ_PRSTENCE.end()),
            kolecko: self.kolecko.clamp(*mez.start(), *mez.end()),
            dirka: self.dirka.clamp(*MEZ_DIRKY.start(), *MEZ_DIRKY.end()),
            vne: self.vne,
        }
    }

    /// Kolik cípů má hotová křivka.
    pub fn cipu(&self) -> u32 {
        self.prstenec / nsd(self.prstenec, self.kolecko)
    }

    /// Kolikrát kolečko oběhne, než se křivka uzavře.
    pub fn obehu(&self) -> u32 {
        self.kolecko / nsd(self.prstenec, self.kolecko)
    }

    /// Náhodný pěkný spirograf. `nahoda` vrací čísla od 0 do 1.
    pub fn nahodny(mut nahoda: impl FnMut() -> f64) -> Spirograf {
        let mut cele = |od: u32, do_: u32| od + (nahoda() * (do_ - od + 1) as f64).min((do_ - od) as f64) as u32;
        for _ in 0..200 {
            let (prstenec, vne) = (cele(40, 150), cele(0, 3) == 0);
            let kolecko = cele(12, if vne { 80 } else { prstenec - 8 });
            let s = Spirograf { prstenec, kolecko, dirka: cele(30, 95) as f64 / 100.0, vne };
            // Málo cípů je nuda a moc oběhů udělá jen šmouhu.
            if (5..=75).contains(&s.cipu()) && (2..=40).contains(&s.obehu()) {
                return s;
            }
        }
        SPIROGRAFY[0].1
    }

    /// Jedna hladká uzavřená čára. Zub má délku 1, takže poloměry jsou v počtech zubů.
    fn cesta(self) -> Cesta {
        let s = self.v_mezich();
        let (r, z) = (s.kolecko as f64, if s.vne { 1.0 } else { -1.0 });
        let ramen = s.prstenec as f64 + z * r;
        // Kolikrát rychleji než oběh se točí kolečko a jak daleko je dírka.
        let (rychlost, d) = (ramen / r, s.dirka * r);
        // Začíná nahoře. Venku tužka začíná u prstence, uvnitř co nejdál od středu.
        // Uvnitř se kolečko točí proti směru oběhu.
        let bod_v = |t: f64| bod(ramen * t.sin() - d * (rychlost * t).sin(), z * d * (rychlost * t).cos() - ramen * t.cos());
        let smer_v = |t: f64| {
            let v = d * rychlost;
            bod(ramen * t.cos() - v * (rychlost * t).cos(), ramen * t.sin() - z * v * (rychlost * t).sin())
        };
        const DILKU: u32 = 12;
        let n = DILKU * s.cipu().max(s.obehu()).max((s.obehu() as f64 * rychlost).ceil() as u32);
        let krok = TAU * s.obehu() as f64 / n as f64;
        let mut k = vec![Krok::M(bod_v(0.0))];
        for i in 0..n {
            let (a, b) = (i as f64 * krok, (i + 1) % n);
            let b = b as f64 * krok;
            let (p, q, u, v) = (bod_v(a), bod_v(b), smer_v(a), smer_v(b));
            let c = krok / 3.0;
            k.push(Krok::C(bod(p.x + u.x * c, p.y + u.y * c), bod(q.x - v.x * c, q.y - v.y * c), q));
        }
        k.push(Krok::Z);
        Cesta(k)
    }
}

fn nsd(a: u32, b: u32) -> u32 {
    if b == 0 { a.max(1) } else { nsd(b, a % b) }
}

/// Tvary bez nastavení.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Vzor {
    Kosoctverec,
    PravouhlyTrojuhelnik,
    Rovnobeznik,
    Lichobeznik,
    Pulkruh,
    Pulmesic,
    ZaoblenaHvezda,
    Plus,
    Krat,
    Deleno,
    Sipka,
    SirokaSipka,
    Srdce,
    Kary,
    Pik,
    Krize,
    Kapka,
    Vlajka,
    Mrak,
    BublinaHranata,
    BublinaOvalna,
    Motyl,
    List,
    JavorovyList,
    StuhaZarezHrot,
    StuhaZarezZarez,
    StuhaOblyHrot,
    StuhaOblyObly,
    StuhaVykousnuta,
}

pub const MEZ_STRAN: RangeInclusive<u32> = 3..=60;
pub const MEZ_VNITRNI: RangeInclusive<f64> = 0.05..=0.95;

/// Šířka nového tvaru v mm.
const SIRKA: f64 = 40.0;

/// Co nabízí okno: název, tvar a poměr výšky k šířce, když ho tvar sám neurčuje.
pub const NABIDKA: [(&str, Druh, f64); 50] = {
    use Druh::*;
    use self::Vzor::*;
    [
        ("Obdélník", Obdelnik { zaobleni: 0.0 }, 1.0),
        ("Zaoblený obdélník", Obdelnik { zaobleni: 5.0 }, 0.7),
        ("Kruh", Elipsa, 1.0),
        ("Trojúhelník", Mnohouhelnik { stran: 3 }, 1.0),
        ("Pravoúhlý trojúhelník", Vzor(PravouhlyTrojuhelnik), 1.0),
        ("Kosočtverec", Vzor(Kosoctverec), 1.0),
        ("Rovnoběžník", Vzor(Rovnobeznik), 1.0),
        ("Lichoběžník", Vzor(Lichobeznik), 1.0),
        ("Pětiúhelník", Mnohouhelnik { stran: 5 }, 1.0),
        ("Šestiúhelník", Mnohouhelnik { stran: 6 }, 1.0),
        ("Osmiúhelník", Mnohouhelnik { stran: 8 }, 1.0),
        ("Půlkruh", Vzor(Pulkruh), 1.0),
        ("Půlměsíc", Vzor(Pulmesic), 1.0),
        ("Hvězda", Hvezda { cipu: 5, vnitrni: 0.4 }, 1.0),
        ("Čtyřcípá hvězda", Hvezda { cipu: 4, vnitrni: 0.2 }, 1.0),
        ("Zaoblená hvězda", Vzor(ZaoblenaHvezda), 1.0),
        ("Plus", Vzor(Plus), 1.0),
        ("Pruh", Obdelnik { zaobleni: 0.0 }, 0.25),
        ("Oblý pruh", Obdelnik { zaobleni: 150.0 }, 0.35),
        ("Krát", Vzor(Krat), 1.0),
        ("Děleno", Vzor(Deleno), 1.0),
        ("Šipka", Vzor(Sipka), 1.0),
        ("Široká šipka", Vzor(SirokaSipka), 1.0),
        ("Srdce", Vzor(Srdce), 1.0),
        ("Káry", Vzor(Kary), 1.0),
        ("Kříže", Vzor(Krize), 1.0),
        ("Piky", Vzor(Pik), 1.0),
        ("Kapka", Vzor(Kapka), 1.0),
        ("Čtyřlístek", Kvet { listku: 4 }, 1.0),
        ("Květ", Kvet { listku: 5 }, 1.0),
        ("Květ s osmi lístky", Kvet { listku: 8 }, 1.0),
        ("Kruh s vroubky ven", Vroubky { pocet: 16, ven: true }, 1.0),
        ("Kruh s vroubky dovnitř", Vroubky { pocet: 16, ven: false }, 1.0),
        ("Ozubené kolo", Kolo { zubu: 8 }, 1.0),
        ("Kolo s malými zuby", Kolo { zubu: 14 }, 1.0),
        ("Čtverec s vykousnutými rohy", Stitek { roh: 7.0 }, 1.0),
        ("Štítek", Stitek { roh: 5.0 }, 0.6),
        ("Vlajka", Vzor(Vlajka), 1.0),
        ("Mrak", Vzor(Mrak), 1.0),
        ("Hranatá bublina", Vzor(BublinaHranata), 1.0),
        ("Oválná bublina", Vzor(BublinaOvalna), 1.0),
        ("Motýl", Vzor(Motyl), 1.0),
        ("List", Vzor(List), 1.0),
        ("Javorový list", Vzor(JavorovyList), 1.0),
        ("Stuha se zářezem a hrotem", Vzor(StuhaZarezHrot), 1.0),
        ("Stuha se zářezy", Vzor(StuhaZarezZarez), 1.0),
        ("Vykousnutá stuha s hrotem", Vzor(StuhaOblyHrot), 1.0),
        ("Vykousnutá stuha s oblým koncem", Vzor(StuhaOblyObly), 1.0),
        ("Vykousnutá stuha", Vzor(StuhaVykousnuta), 1.0),
        ("Čára", Cara, 0.0),
    ]
};

/// Velikost nového objektu z [`NABIDKA`].
pub fn velikost(druh: Druh, pomer: f64) -> (f64, f64) {
    (SIRKA, SIRKA * druh.pomer().unwrap_or(pomer))
}

/// Kreslí uzavřenou cestu po směru hodin (Y dolů).
#[derive(Default)]
struct Pero {
    kroky: Vec<Krok>,
    kde: Option<Bod>,
}

impl Pero {
    fn od(x: f64, y: f64) -> Pero {
        Pero { kroky: vec![Krok::M(bod(x, y))], kde: Some(bod(x, y)) }
    }
    fn body(b: &[(f64, f64)]) -> Cesta {
        let mut p = Pero::od(b[0].0, b[0].1);
        for &(x, y) in &b[1..] {
            p = p.cara(x, y);
        }
        p.konec()
    }
    fn cara(mut self, x: f64, y: f64) -> Pero {
        self.kroky.push(Krok::L(bod(x, y)));
        self.kde = Some(bod(x, y));
        self
    }
    fn krivka(mut self, a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> Pero {
        self.kroky.push(Krok::C(a.into(), b.into(), c.into()));
        self.kde = Some(c.into());
        self
    }
    /// Kruhový oblouk vyklenutý o `v` ven, záporný dovnitř tvaru.
    fn oblouk(mut self, x: f64, y: f64, v: f64) -> Pero {
        let (a, b) = (self.kde.expect("cesta začíná bodem"), bod(x, y));
        let tetiva = a.vzdalenost(b);
        let uhel = 4.0 * (2.0 * v / tetiva).atan();
        let k = 0.5 / (uhel / 2.0).tan();
        let s = a.mezi(b, 0.5);
        let stred = bod(s.x - (b.y - a.y) * k, s.y + (b.x - a.x) * k);
        let (r, od) = (stred.vzdalenost(a), stred.smer_k(a));
        self.kroky.extend(oblouk(stred, r, od, uhel));
        self.kde = Some(b);
        self
    }
    fn konec(mut self) -> Cesta {
        self.kroky.push(Krok::Z);
        Cesta(self.kroky)
    }
}

/// Oblouk jako kubické křivky, nejvýš po čtvrtkruhu.
fn oblouk(stred: Bod, r: f64, od: f64, uhel: f64) -> Vec<Krok> {
    let n = (uhel.abs() / FRAC_PI_2 - 1e-9).ceil().max(1.0);
    let d = uhel / n;
    let t = 4.0 / 3.0 * (d / 4.0).tan() * r;
    (0..n as usize)
        .map(|i| {
            let (a, b) = (od + i as f64 * d, od + (i + 1) as f64 * d);
            let (p, q) = (stred.posun(a, r), stred.posun(b, r));
            Krok::C(p.posun(a + FRAC_PI_2, t), q.posun(b - FRAC_PI_2, t), q)
        })
        .collect()
}

fn elipsa(x: f64, y: f64, rx: f64, ry: f64, stupnu: f64) -> Cesta {
    let nula = bod(0.0, 0.0);
    let mut k = vec![Krok::M(bod(1.0, 0.0))];
    k.extend(oblouk(nula, 1.0, 0.0, TAU));
    k.push(Krok::Z);
    Cesta(k).po(&Transformace::nova((rx, ry), stupnu, bod(x, y)))
}

fn kruh(x: f64, y: f64, r: f64) -> Cesta {
    elipsa(x, y, r, r, 0.0)
}

fn kolem(i: f64, n: u32, r: f64) -> Bod {
    bod(0.0, 0.0).posun(TAU * (i / n as f64 - 0.25), r)
}

fn dvojice(b: Vec<Bod>) -> Vec<(f64, f64)> {
    b.into_iter().map(Into::into).collect()
}

fn hvezda(cipu: u32, r: f64, vnitrni: f64) -> Cesta {
    Pero::body(&dvojice((0..2 * cipu).map(|i| kolem(i as f64 / 2.0, cipu, if i % 2 == 0 { r } else { vnitrni })).collect()))
}

/// Konce stuhy: kde má být hrana u kraje a co je mezi rohy.
#[derive(Clone, Copy)]
enum Konec {
    Hrot,
    Zarez,
    Obly,
    Vykousnuty,
}

fn stuha(levy: Konec, pravy: Konec) -> Cesta {
    let (w, h, d) = (100.0, 24.0, 11.0);
    let ven = |k| matches!(k, Konec::Hrot | Konec::Obly);
    let (l, p) = (if ven(levy) { d } else { 0.0 }, if ven(pravy) { w - d } else { w });
    let konec = |c: Pero, k: Konec, x: f64, y: f64, smer: f64| match k {
        Konec::Hrot => c.cara(x + smer * d, h / 2.0).cara(x, y),
        Konec::Zarez => c.cara(x - smer * d, h / 2.0).cara(x, y),
        Konec::Obly => c.oblouk(x, y, d),
        Konec::Vykousnuty => c.oblouk(x, y, -d * 0.8),
    };
    let c = konec(Pero::od(l, 0.0).cara(p, 0.0), pravy, p, h, 1.0);
    konec(c.cara(l, h), levy, l, 0.0, -1.0).konec()
}

impl Vzor {
    /// Díly, které se spojí v jeden obrys, a o kolik se výsledek zvětší se zaoblením rohů.
    fn dily(self) -> (Vec<Cesta>, f64) {
        let sipka = |telo: f64, krk: f64, vyska: f64| {
            let (a, b) = ((vyska - telo) / 2.0, (vyska + telo) / 2.0);
            Pero::body(&[(0., a), (krk, a), (krk, 0.), (100., vyska / 2.0), (krk, vyska), (krk, b), (0., b)])
        };
        let plus = || {
            let (a, b, c) = (36., 64., 100.);
            Pero::body(&[
                (a, 0.), (b, 0.), (b, a), (c, a), (c, b), (b, b), (b, c), (a, c), (a, b), (0., b), (0., a), (a, a),
            ])
        };
        // Nožka piků a křížů.
        let stopka = || {
            Pero::od(54., 55.).krivka((54., 78.), (58., 90.), (68., 96.)).cara(32., 96.).krivka((42., 90.), (46., 78.), (46., 55.)).konec()
        };
        let dily = match self {
            Vzor::Kosoctverec => vec![Pero::body(&[(50., 0.), (100., 50.), (50., 100.), (0., 50.)])],
            Vzor::PravouhlyTrojuhelnik => vec![Pero::body(&[(0., 0.), (100., 100.), (0., 100.)])],
            Vzor::Rovnobeznik => vec![Pero::body(&[(40., 0.), (100., 0.), (60., 58.), (0., 58.)])],
            Vzor::Lichobeznik => vec![Pero::body(&[(26., 0.), (74., 0.), (100., 66.), (0., 66.)])],
            Vzor::Pulkruh => vec![Pero::od(0., 50.).oblouk(100., 50., 50.).konec()],
            Vzor::Pulmesic => vec![Pero::od(98., 68.).oblouk(45., 2., 80.).oblouk(98., 68., -30.).konec()],
            Vzor::ZaoblenaHvezda => return (vec![hvezda(5, 40.0, 21.0)], 8.0),
            Vzor::Plus => vec![plus()],
            Vzor::Krat => vec![plus().po(&Transformace::nova((1.0, 1.0), 45.0, bod(0.0, 0.0)))],
            Vzor::Deleno => {
                vec![Pero::body(&[(0., 38.), (100., 38.), (100., 62.), (0., 62.)]), kruh(50., 13., 13.), kruh(50., 87., 13.)]
            }
            Vzor::Sipka => vec![sipka(30., 66., 60.)],
            Vzor::SirokaSipka => vec![sipka(36., 42., 76.)],
            Vzor::Srdce => vec![
                Pero::od(50., 90.)
                    .krivka((35., 72.), (0., 54.), (0., 27.))
                    .krivka((0., 9.), (12., 0.), (25., 0.))
                    .krivka((37., 0.), (46., 7.), (50., 18.))
                    .krivka((54., 7.), (63., 0.), (75., 0.))
                    .krivka((88., 0.), (100., 9.), (100., 27.))
                    .krivka((100., 54.), (65., 72.), (50., 90.))
                    .konec(),
            ],
            Vzor::Pik => vec![
                Pero::od(50., 0.)
                    .krivka((60., 20.), (100., 32.), (100., 58.))
                    .krivka((100., 84.), (66., 88.), (50., 68.))
                    .krivka((34., 88.), (0., 84.), (0., 58.))
                    .krivka((0., 32.), (40., 20.), (50., 0.))
                    .konec(),
                stopka(),
            ],
            Vzor::Krize => vec![kruh(50., 24., 24.), kruh(24., 57., 24.), kruh(76., 57., 24.), kruh(50., 48., 14.), stopka()],
            Vzor::Kary => vec![
                Pero::od(36., 0.)
                    .krivka((45., 18.), (58., 36.), (72., 48.))
                    .krivka((58., 60.), (45., 78.), (36., 96.))
                    .krivka((27., 78.), (14., 60.), (0., 48.))
                    .krivka((14., 36.), (27., 18.), (36., 0.))
                    .konec(),
            ],
            Vzor::Kapka => vec![
                Pero::od(35., 0.)
                    .krivka((42., 22.), (70., 42.), (70., 66.))
                    .krivka((70., 86.), (54., 100.), (35., 100.))
                    .krivka((16., 100.), (0., 86.), (0., 66.))
                    .krivka((0., 42.), (28., 22.), (35., 0.))
                    .konec(),
            ],
            Vzor::Vlajka => vec![
                Pero::od(0., 14.)
                    .krivka((35., -18.), (62., 38.), (100., 8.))
                    .cara(100., 50.)
                    .krivka((62., 80.), (35., 24.), (0., 56.))
                    .konec(),
            ],
            Vzor::Mrak => vec![
                kruh(15., 42., 15.),
                kruh(35., 26., 21.),
                kruh(60., 28., 18.),
                kruh(83., 42., 17.),
                kruh(38., 46., 17.),
                kruh(62., 47., 16.),
            ],
            Vzor::BublinaHranata => vec![
                Druh::Obdelnik { zaobleni: 5.0 }.cesta(94., 44.).posunuta(bod(-6., 0.)),
                Pero::body(&[(14., 34.), (36., 40.), (0., 62.)]),
            ],
            Vzor::BublinaOvalna => vec![elipsa(54., 30., 46., 30., 0.), Pero::body(&[(16., 34.), (42., 54.), (0., 70.)])],
            Vzor::Motyl => vec![
                elipsa(25., 25., 28., 19., 28.),
                elipsa(75., 25., 28., 19., -28.),
                elipsa(33., 55., 17., 13., -35.),
                elipsa(67., 55., 17., 13., 35.),
                elipsa(50., 42., 4., 26., 0.),
                // Mezi křídly by jinak zbyly drobné dírky.
                elipsa(50., 43., 20., 9., 0.),
            ],
            Vzor::List => vec![
                Pero::od(78., 0.)
                    .krivka((94., 34.), (84., 82.), (40., 84.))
                    .krivka((8., 85.), (4., 52.), (26., 36.))
                    .krivka((46., 22.), (66., 20.), (78., 0.))
                    .konec(),
                Pero::body(&[(42., 62.), (48., 66.), (14., 104.), (6., 101.)]),
            ],
            Vzor::JavorovyList => {
                let pulka = [
                    (50., 0.), (58., 16.), (67., 11.), (64., 34.), (75., 22.), (79., 31.), (95., 28.), (89., 43.),
                    (98., 49.), (78., 63.), (81., 72.), (53., 69.), (52., 100.),
                ];
                let zrcadlo = pulka[1..].iter().rev().map(|&(x, y)| (100.0 - x, y));
                vec![Pero::body(&pulka.iter().copied().chain(zrcadlo).collect::<Vec<_>>())]
            }
            Vzor::StuhaZarezHrot => vec![stuha(Konec::Zarez, Konec::Hrot)],
            Vzor::StuhaZarezZarez => vec![stuha(Konec::Zarez, Konec::Zarez)],
            Vzor::StuhaOblyHrot => vec![stuha(Konec::Vykousnuty, Konec::Hrot)],
            Vzor::StuhaOblyObly => vec![stuha(Konec::Vykousnuty, Konec::Obly)],
            Vzor::StuhaVykousnuta => vec![stuha(Konec::Vykousnuty, Konec::Vykousnuty)],
        };
        (dily, 0.0)
    }
}

impl Druh {
    /// Díly tvaru, který se do obdélníku teprve roztáhne. `None` = tvar se počítá rovnou v mm.
    fn dily(&self) -> Option<Vec<Cesta>> {
        let n = |n: u32| n.clamp(*MEZ_STRAN.start(), *MEZ_STRAN.end());
        Some(match *self {
            Druh::Mnohouhelnik { stran } => {
                // Sudý leží na straně, ne na vrcholu.
                let (n, natoceni) = (n(stran), if stran % 2 == 0 { 0.5 } else { 0.0 });
                vec![Pero::body(&dvojice((0..n).map(|i| kolem(i as f64 + natoceni, n, 50.0)).collect()))]
            }
            Druh::Hvezda { cipu, vnitrni } => {
                vec![hvezda(n(cipu), 50.0, 50.0 * vnitrni.clamp(*MEZ_VNITRNI.start(), *MEZ_VNITRNI.end()))]
            }
            Druh::Kvet { listku } => {
                let n = n(listku);
                // Sousední lístky se mírně překrývají.
                let r = 28.0 * (TAU / 2.0 / n as f64).sin() * 1.12;
                let listek = |i| kolem(i as f64, n, 28.0);
                (0..n).map(listek).map(|s| kruh(s.x, s.y, r)).chain([kruh(0.0, 0.0, 28.0)]).collect()
            }
            Druh::Vroubky { pocet, ven } => {
                let n = n(pocet);
                let v = 100.0 / n as f64 * if ven { 1.2 } else { -0.7 };
                let z = kolem(0.0, n, 50.0);
                let p = (1..=n).fold(Pero::od(z.x, z.y), |p, i| {
                    let b = kolem(i as f64, n, 50.0);
                    p.oblouk(b.x, b.y, v)
                });
                vec![p.konec()]
            }
            Druh::Kolo { zubu } => {
                let n = n(zubu);
                let sirka = 40.0 * (TAU / 4.0 / n as f64).sin();
                let zub = Pero::body(&[(-sirka, -50.), (sirka, -50.), (sirka, -30.), (-sirka, -30.)]);
                let zuby = (0..n).map(|i| zub.po(&Transformace::nova((1.0, 1.0), 360.0 * i as f64 / n as f64, bod(0.0, 0.0))));
                zuby.chain([kruh(0.0, 0.0, 38.0)]).collect()
            }
            Druh::Spirograf(s) => vec![s.cesta()],
            Druh::Vzor(v) => match v.dily() {
                (d, 0.0) => d,
                (d, odstup) => vec![plochy::spoj_cesty(&d, odstup)],
            },
            Druh::Obdelnik { .. } | Druh::Stitek { .. } | Druh::Elipsa | Druh::Cara => return None,
        })
    }

    /// Přirozená výška ku šířce. `None` = tvar žádnou nemá.
    pub fn pomer(&self) -> Option<f64> {
        let m = mez(&self.dily()?)?;
        Some(m.vyska() / m.sirka())
    }

    pub fn cesta(&self, sirka: f64, vyska: f64) -> Cesta {
        let (w, h) = (sirka, vyska);
        match *self {
            Druh::Obdelnik { zaobleni } => {
                let r = zaobleni.clamp(0.0, w.min(h) / 2.0);
                rohy(w, h, r, r * (1.0 - (FRAC_PI_2 / 2.0).cos()))
            }
            Druh::Stitek { roh } => {
                let r = roh.clamp(0.0, w.min(h) / 2.0 * 0.95);
                rohy(w, h, r, -r * (1.0 - (FRAC_PI_2 / 2.0).cos()))
            }
            Druh::Elipsa => elipsa(w / 2.0, h / 2.0, w / 2.0, h / 2.0, 0.0),
            Druh::Cara => Cesta(vec![Krok::M(bod(0.0, 0.0)), Krok::L(bod(w, h))]),
            _ => {
                let dily = self.dily().unwrap_or_default();
                let Some(m) = mez(&dily) else { return Cesta::default() };
                let k = (w / m.sirka(), h / m.vyska());
                let t = Transformace::nova(k, 0.0, bod(-m.od.x * k.0, -m.od.y * k.1));
                let mut dily: Vec<Cesta> = dily.iter().map(|d| d.po(&t)).collect();
                if dily.len() == 1 { dily.remove(0) } else { plochy::spoj_cesty(&dily, 0.0) }
            }
        }
    }
}

/// Obdélník s obloukem v každém rohu, `v` je vyklenutí oblouku.
fn rohy(w: f64, h: f64, r: f64, v: f64) -> Cesta {
    if r < 0.01 {
        return Pero::body(&[(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]);
    }
    let p = Pero::od(r, 0.0).cara(w - r, 0.0).oblouk(w, r, v).cara(w, h - r).oblouk(w - r, h, v);
    p.cara(r, h).oblouk(0.0, h - r, v).cara(0.0, r).oblouk(r, 0.0, v).konec()
}

/// Přesné meze křivek, ne jen řídících bodů.
fn mez(dily: &[Cesta]) -> Option<Mez> {
    // Podrobnější převod na úsečky, ať je rozměr přesný i u velkého tvaru.
    const K: f64 = 20.0;
    let t = Transformace::nova((K, K), 0.0, bod(0.0, 0.0));
    let m = Mez::z(dily.iter().flat_map(|d| d.tvary(&t)).flat_map(|t| t.body))?;
    Some(Mez { od: bod(m.od.x / K, m.od.y / K), kam: bod(m.kam.x / K, m.kam.y / K) })
}
