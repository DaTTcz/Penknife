//! Kontrola na simulovaném noži: špička se vleče `posun` za osou.

use jadro::geometrie::{Bod, Transformace, Tvar, bod};
use jadro::operace::Operace;
use jadro::uloha::{Material, Nastroj, ZKOUSKA_POSUNY, ZKOUSKA_RYHY, sestav, zkouska, zkouska_ryhy};
use jadro::{JEDNOTEK_NA_MM, svg};

const LIMIT: f64 = 0.05;

fn kresba(jmeno: &str) -> svg::Kresba {
    let cesta = format!("{}/tests/data/{jmeno}", env!("CARGO_MANIFEST_DIR"));
    svg::nacti(&std::fs::read(cesta).unwrap()).unwrap()
}

fn tvary(c: &svg::Cara) -> Vec<Tvar> {
    c.cesta.tvary(&Transformace::posun(bod(0.0, 0.0)))
}

fn cary(k: &svg::Kresba) -> Vec<(Operace, Tvar)> {
    k.cary
        .iter()
        .flat_map(|c| tvary(c).into_iter().map(|t| (c.barva.unwrap().operace().unwrap(), t)))
        .collect()
}

fn material() -> Material {
    let n = Nastroj { sila: 80, rychlost: 100, pruchodu: 1 };
    Material { ryha: Some(n), tuzka: Some(n), ..Default::default() }
}

/// Tahy z příkazů: body v mm, první je přejezd.
fn tahy(prikazy: &[String]) -> Vec<Vec<Bod>> {
    let mut t: Vec<Vec<Bod>> = Vec::new();
    for p in prikazy {
        let (typ, zbytek) = p.split_at(2);
        if typ != "PU" && typ != "PD" {
            continue;
        }
        let (x, y) = zbytek.split_once(',').unwrap();
        let b = bod(x.parse::<f64>().unwrap() / JEDNOTEK_NA_MM, y.parse::<f64>().unwrap() / JEDNOTEK_NA_MM);
        if typ == "PU" {
            t.push(vec![]);
        }
        t.last_mut().unwrap().push(b);
    }
    t.retain(|t| t.len() > 1);
    t
}

/// Dráha špičky vlečené za osou, po zařezávacím tahu i s přejezdy.
fn spicka(tahy: &[Vec<Bod>], d: f64) -> Vec<Vec<Bod>> {
    let mut smer = std::f64::consts::FRAC_PI_2;
    tahy.iter()
        .map(|t| {
            let mut s = t[0].posun(smer, -d);
            let mut stopa = vec![s];
            for u in t.windows(2) {
                let n = (u[0].vzdalenost(u[1]) / 0.002).ceil() as usize;
                for i in 1..=n {
                    let osa = u[0].mezi(u[1], i as f64 / n as f64);
                    smer = s.smer_k(osa);
                    s = osa.posun(smer, -d);
                    stopa.push(s);
                }
            }
            stopa
        })
        .collect()
}

fn od_cary(p: Bod, cara: &[Bod]) -> f64 {
    cara.windows(2)
        .map(|u| {
            let (dx, dy) = (u[1].x - u[0].x, u[1].y - u[0].y);
            let t = (((p.x - u[0].x) * dx + (p.y - u[0].y) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            p.vzdalenost(u[0].mezi(u[1], t))
        })
        .fold(f64::INFINITY, f64::min)
}

/// Největší odchylka oběma směry: řez mimo kresbu i nedořezaná kresba.
fn odchylka(stopa: &[Bod], kresba: &[Bod]) -> f64 {
    let ven = stopa.iter().map(|&p| od_cary(p, kresba)).fold(0.0, f64::max);
    let chybi = kresba
        .windows(2)
        .flat_map(|u| (0..=20).map(move |i| u[0].mezi(u[1], i as f64 / 20.0)))
        .map(|p| od_cary(p, stopa))
        .fold(0.0, f64::max);
    ven.max(chybi)
}

#[test]
fn rozmery_sedi_s_inkscapem() {
    let k = kresba("inkscape.svg");
    assert!((k.sirka - 210.0).abs() < 0.01 && (k.vyska - 297.0).abs() < 0.01);
    let c = &tvary(&k.cary[0])[0];
    assert!(c.uzavreny && c.body.len() == 4);
    for (p, q) in c.body.iter().zip([bod(15., 15.), bod(55., 15.), bod(55., 55.), bod(15., 55.)]) {
        assert!(p.vzdalenost(q) < 0.001, "{p:?} {q:?}");
    }
    // Kruh: všechny body i středy tětiv leží na poloměru 5 mm.
    let o = tvary(&k.cary[1])[0].obrys();
    for u in o.windows(2) {
        for p in [u[0], u[0].mezi(u[1], 0.5)] {
            assert!((p.vzdalenost(bod(35., 35.)) - 5.0).abs() < 0.025, "{p:?}");
        }
    }
}

#[test]
fn spicka_jede_po_kresbe() {
    for jmeno in ["inkscape.svg", "f.svg"] {
        let k = kresba(jmeno);
        let rezy: Vec<_> = cary(&k).into_iter().filter(|c| c.0 == Operace::Rez).collect();
        let m = material();
        let d = &sestav(&rezy, &m).unwrap()[0];
        let t = tahy(&d.prikazy);
        assert_eq!(t.len(), rezy.len() + 1, "zářez a každý tvar jednou");
        for stopa in &spicka(&t, m.posun)[1..] {
            let nej = rezy.iter().map(|r| odchylka(stopa, &r.1.obrys())).fold(f64::INFINITY, f64::min);
            println!("{jmeno}: {nej:.4} mm");
            assert!(nej <= LIMIT, "{jmeno}: odchylka {nej}");
        }
    }
}

#[test]
fn drobne_krouzky_i_ostre_rohy() {
    use jadro::geometrie::Stavitel;
    let mut s = Stavitel::default();
    let (r, k) = (0.75, 0.75 * 0.5522847);
    let (x, y) = (50.0, 50.0);
    s.presun(bod(x + r, y));
    s.kubicka(bod(x + r, y + k), bod(x + k, y + r), bod(x, y + r));
    s.kubicka(bod(x - k, y + r), bod(x - r, y + k), bod(x - r, y));
    s.kubicka(bod(x - r, y - k), bod(x - k, y - r), bod(x, y - r));
    s.kubicka(bod(x + k, y - r), bod(x + r, y - k), bod(x + r, y));
    s.uzavri();
    s.presun(bod(70., 50.));
    s.cara(bod(90., 52.));
    s.cara(bod(70., 54.));
    s.uzavri();
    let rezy: Vec<_> = s.hotovo().into_iter().map(|t| (Operace::Rez, t)).collect();
    let m = material();
    let t = tahy(&sestav(&rezy, &m).unwrap()[0].prikazy);
    for stopa in &spicka(&t, m.posun)[1..] {
        let nej = rezy.iter().map(|r| odchylka(stopa, &r.1.obrys())).fold(f64::INFINITY, f64::min);
        println!("{nej:.4} mm");
        assert!(nej <= LIMIT, "odchylka {nej}");
    }
}

#[test]
fn vnitrni_tvar_driv_a_f_neni_zrcadlove() {
    let k = kresba("inkscape.svg");
    let rezy: Vec<_> = cary(&k).into_iter().filter(|c| c.0 == Operace::Rez).collect();
    let d = &sestav(&rezy, &material()).unwrap()[0];
    let sirka = |t: &[Bod]| {
        t.iter().map(|b| b.x).fold(f64::MIN, f64::max) - t.iter().map(|b| b.x).fold(f64::MAX, f64::min)
    };
    assert!(sirka(&d.tahy[1].osa) < 11.0 && sirka(&d.tahy[2].osa) > 39.0);

    let f = &tvary(&kresba("f.svg").cary[0])[0];
    assert!(f.obsahuje(bod(28., 13.)) && !f.obsahuje(bod(28., 39.)) && f.obsahuje(bod(12., 39.)));
}

#[test]
fn tuzka_a_ryha_jsou_dve_davky() {
    let k = kresba("inkscape.svg");
    let d = sestav(&cary(&k), &material()).unwrap();
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].operace, [Operace::Tuzka]);
    assert_eq!(d[1].operace, [Operace::Ryha, Operace::Rez]);
    assert_eq!(&d[1].prikazy[..6], ["IN", "SP2", "FS80", "VS100", "PU600,1400", "PD1000,1400"]);
    assert!(d[1].prikazy.contains(&"SP1".to_string()));
    // Bez zadané síly se rýha ani tužka nepošle.
    let m = Material::default();
    assert!(sestav(&cary(&k), &m).is_ok());
    assert!(sestav(&cary(&k), &Material { ryha: None, ..m.clone() }).is_err());
    assert!(sestav(&cary(&k), &Material { tuzka: None, ..m }).is_err());
}

#[test]
fn mimo_podlozku_se_odmitne() {
    let mut c = cary(&kresba("f.svg"));
    for b in &mut c[0].1.body {
        b.x += 280.0;
    }
    assert!(sestav(&c, &material()).unwrap_err().contains("přes okraj podložky"));
    // Přesah o desetinu milimetru už tvar mění, zaokrouhlení ne.
    let o = |x: f64| vec![(Operace::Rez, obdelnik(x, 0.0, 30.0, 20.0))];
    assert!(sestav(&o(-0.1), &material()).is_err());
    assert!(sestav(&o(-1e-9), &material()).is_ok());
}

fn mnohouhelnik(body: &[(f64, f64)]) -> Tvar {
    let body: Vec<Bod> = body.iter().map(|b| bod(b.0, b.1)).collect();
    Tvar { rovne: vec![true; body.len()], body, uzavreny: true }
}

fn obdelnik(x: f64, y: f64, w: f64, h: f64) -> Tvar {
    mnohouhelnik(&[(x, y), (x + w, y), (x + w, y + h), (x, y + h)])
}

fn kruh(x: f64, y: f64, r: f64) -> Tvar {
    let n = 60;
    let mut t = mnohouhelnik(&(0..n).map(|i| {
        let u = std::f64::consts::TAU * i as f64 / n as f64;
        (x + r * u.cos(), y + r * u.sin())
    }).collect::<Vec<_>>());
    t.rovne = vec![false; n];
    t
}

fn usecka(a: (f64, f64), b: (f64, f64)) -> Tvar {
    Tvar { body: vec![bod(a.0, a.1), bod(b.0, b.1)], rovne: vec![true], uzavreny: false }
}

#[test]
fn na_okraji_podlozky_je_rez_cely_a_osa_uvnitr() {
    const P: f64 = jadro::PODLOZKA_MM;
    let mut zkousky: Vec<(String, Vec<Tvar>)> = Vec::new();
    for (i, x) in [0.0, 100.0, P - 30.0].into_iter().enumerate() {
        for (j, y) in [0.0, 100.0, P - 20.0].into_iter().enumerate() {
            zkousky.push((format!("obdélník {i} {j}"), vec![obdelnik(x, y, 30.0, 20.0)]));
            let (a, b) = (x + 10.0, y + 10.0);
            zkousky.push((format!("kosočtverec {i} {j}"), vec![mnohouhelnik(&[(a, y), (x + 30.0, b), (a, y + 20.0), (x, b)])]));
            for r in [0.75, 2.0, 10.0] {
                let na = |v: f64, k: usize| [r, v, P - r][k];
                zkousky.push((format!("kruh {r} {i} {j}"), vec![kruh(na(150.0, i), na(150.0, j), r)]));
            }
        }
    }
    zkousky.push(("celá podložka".into(), vec![obdelnik(0.0, 0.0, P, P)]));
    zkousky.push(("pruh".into(), vec![obdelnik(0.0, 50.0, P, 40.0)]));
    zkousky.push(("sloupec".into(), vec![obdelnik(50.0, 0.0, 40.0, P)]));
    zkousky.push(("kousek od okraje".into(), vec![obdelnik(0.2, 0.3, 30.0, 20.0)]));
    zkousky.push(("napříč".into(), vec![usecka((0.0, 50.0), (P, 50.0)), usecka((50.0, P), (50.0, 0.0))]));
    zkousky.push(("úhlopříčka".into(), vec![usecka((0.0, 0.0), (P, P))]));
    zkousky.push(("úhlopříčka uvnitř".into(), vec![usecka((50.0, 50.0), (150.0, 150.0))]));
    zkousky.push(("po okraji".into(), vec![usecka((0.0, 90.0), (0.0, 10.0)), usecka((90.0, P), (10.0, P))]));
    zkousky.push(("dva rohy".into(), vec![obdelnik(0.0, 0.0, 30.0, 20.0), obdelnik(P - 30.0, P - 20.0, 30.0, 20.0)]));

    for d in [0.25, 0.4, 0.8] {
        let mut m = Material { posun: d, ..material() };
        for pruchodu in [1, 2] {
            m.rez.pruchodu = pruchodu;
            for (jmeno, tvary) in &zkousky {
                // Kroužek menší než posun ostří se do rohu podložky přesně vyříznout nedá.
                if d > 0.75 && jmeno.starts_with("kruh 0.75") {
                    continue;
                }
                let c: Vec<_> = tvary.iter().map(|t| (Operace::Rez, t.clone())).collect();
                let u = &sestav(&c, &m).unwrap()[0];
                let t = tahy(&u.prikazy);
                assert!(t.iter().flatten().all(|b| (0.0..=P).contains(&b.x) && (0.0..=P).contains(&b.y)), "{jmeno}");
                let stopy = &spicka(&t, d)[1..];
                let obrysy: Vec<_> = tvary.iter().map(Tvar::obrys).collect();
                let k = |p: Bod, cary: &[Vec<Bod>]| cary.iter().map(|c| od_cary(p, c)).fold(f64::INFINITY, f64::min);
                let ven = stopy.iter().flatten().step_by(20).map(|&p| k(p, &obrysy)).fold(0.0, f64::max);
                // Rohy a hustě i mezi nimi.
                let zredene: Vec<Vec<Bod>> = stopy
                    .iter()
                    .map(|s| s.iter().step_by(20).chain(s.last()).copied().collect())
                    .collect();
                let chybi = obrysy
                    .iter()
                    .flat_map(|o| o.windows(2))
                    .flat_map(|u| (0..=20).map(move |i| u[0].mezi(u[1], i as f64 / 20.0)))
                    .map(|p| k(p, &zredene))
                    .fold(0.0, f64::max);
                println!("{jmeno}, posun {d}: tahů {}, ven {ven:.3}, chybí {chybi:.3}", t.len() - 1);
                assert!(ven.max(chybi) < 0.04 + 0.1 * d, "{jmeno}, posun {d}: ven {ven}, chybí {chybi}");
            }
        }
    }
}

#[test]
fn zarez_neni_v_dilu() {
    let o = obdelnik(0.0, 0.0, 60.0, 40.0);
    let t = tahy(&sestav(&[(Operace::Rez, o.clone())], &material()).unwrap()[0].prikazy);
    assert!(t[0].iter().all(|&b| !o.obsahuje(b) && od_cary(b, &o.obrys()) > 0.5), "{:?}", t[0]);
}

#[test]
fn upozorni_na_pismo_a_obrazek() {
    let k = kresba("text.svg");
    assert!(k.upozorneni.iter().any(|u| u.contains("Písmo Které Není")), "{:?}", k.upozorneni);
    assert!(k.upozorneni.iter().any(|u| u.contains("Obrázek")), "{:?}", k.upozorneni);
}

#[test]
fn nuz_se_na_zacatku_neotaci_na_miste() {
    // Zářez u počátku nechá nůž mířit dolů, první strana F se má řezat také dolů.
    let d = &sestav(&cary(&kresba("f.svg")), &material()).unwrap()[0];
    let t = tahy(&d.prikazy);
    assert_eq!(t[1][0].x, 10.0);
    assert!(t[1][1].x == 10.0 && t[1][1].y > t[1][0].y + 5.0, "{:?}", &t[1][..3]);
}

#[test]
fn zkouska_ma_kazdy_ctverec_presny_pro_svuj_posun() {
    let d = zkouska(100).unwrap();
    let t = tahy(&d.prikazy);
    assert_eq!(t.len(), 17);
    assert!(t[1..].iter().flatten().all(|b| b.x > 14.0 && b.x < 71.0 && b.y > 14.0 && b.y < 71.0));
    for (i, tah) in t[1..].iter().enumerate() {
        let (x, y) = (15.0 + 15.0 * (i % 4) as f64, 15.0 + 15.0 * (i / 4) as f64);
        let ctverec = [bod(x, y), bod(x + 10.0, y), bod(x + 10.0, y + 10.0), bod(x, y + 10.0), bod(x, y)];
        // Nůž před každým čtvercem míří dolů, stejně jako po zářezu.
        let stopa = spicka(std::slice::from_ref(tah), ZKOUSKA_POSUNY[i % 8]);
        let o = odchylka(&stopa[0], &ctverec);
        assert!(o < LIMIT, "čtverec {i}: {o}");
    }
}

#[test]
fn zkouska_ryhy_ma_rysky_uprostred_karticek_a_vejde_se_na_papir() {
    let m = Material::default();
    let d = zkouska_ryhy(&m, ZKOUSKA_RYHY).unwrap();
    let t = tahy(&d.prikazy);
    assert_eq!(t.len(), 12 + 1 + 8); // vlevo 4 rysky, vpravo 4 dvakrát, zářez, kartičky
    assert!(t.iter().flatten().all(|b| b.x >= 1.0 && b.x < 90.0 && b.y >= 1.0 && b.y < 90.0));
    let sp: Vec<&String> = d.prikazy.iter().filter(|p| p.starts_with("SP")).collect();
    assert_eq!(sp, ["SP2", "SP1", "SP2"]);
    for (i, s) in t[13..].iter().enumerate() {
        let (x, y) = (12.0 + 40.0 * (i % 2) as f64, 12.0 + 20.0 * (i / 2) as f64);
        let obrys = [bod(x, y), bod(x + 34.0, y), bod(x + 34.0, y + 16.0), bod(x, y + 16.0), bod(x, y)];
        assert!(odchylka(&spicka(std::slice::from_ref(s), m.posun)[0], &obrys) < LIMIT);
        assert_eq!(t[..12].iter().filter(|r| r[0] == bod(x + 1.0, y + 8.0)).count(), 1 + i % 2);
    }
}
