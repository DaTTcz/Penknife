use jadro::geometrie::{Mez, bod};
use jadro::operace::{Barva, Operace};
use jadro::projekt::{Objekt, Projekt};
use jadro::{materialy, svg};

fn objekt(jmeno: &str) -> Objekt {
    let cesta = format!("{}/tests/data/{jmeno}", env!("CARGO_MANIFEST_DIR"));
    Objekt::z_kresby(jmeno, svg::nacti(&std::fs::read(cesta).unwrap()).unwrap().cary).unwrap()
}

fn blizko(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.03
}

#[test]
fn objekt_zustane_kde_byl_v_souboru() {
    let m = objekt("f.svg").mez();
    assert!(blizko(m.od.x, 10.) && blizko(m.od.y, 10.) && blizko(m.kam.x, 30.) && blizko(m.kam.y, 42.));
}

#[test]
fn velikost_a_otoceni() {
    let mut o = objekt("f.svg");
    o.nastav_velikost(0, 40.0, true);
    assert!(blizko(o.velikost().0, 40.) && blizko(o.velikost().1, 64.));
    o.nastav_velikost(1, 10.0, false);
    assert!(blizko(o.velikost().0, 40.) && blizko(o.velikost().1, 10.));
    o.uhel = 90.0;
    let m = o.mez();
    assert!(blizko(m.sirka(), 10.) && blizko(m.vyska(), 40.), "{m:?}");
    // Otočení po směru hodin: horní levý roh F přejde doprava nahoru.
    let mut f = objekt("f.svg");
    f.uhel = 90.0;
    let (m, tvar) = (f.mez(), &f.tvary()[0].1);
    assert!(tvar.obsahuje(bod(m.kam.x - 1.0, m.od.y + 1.0)) && !tvar.obsahuje(bod(m.od.x + 1.0, m.kam.y - 1.0)));
}

#[test]
fn zvetseny_kruh_je_porad_hladky() {
    let mut o = objekt("inkscape.svg");
    o.meritko = (6.0, 6.0);
    let kruh = &o.tvary()[1].1;
    let s = Mez::z(kruh.body.iter().copied()).unwrap().stred();
    for u in kruh.obrys().windows(2) {
        let r = u[0].mezi(u[1], 0.5).vzdalenost(s);
        assert!((r - 30.0).abs() < 0.05, "{r}");
    }
}

#[test]
fn rozmisteni_se_neprekryva() {
    let mut p = Projekt::default();
    for _ in 0..12 {
        let mut o = objekt("inkscape.svg");
        p.na_volne_misto(&mut o);
        p.pridej(o);
    }
    let m: Vec<Mez> = p.objekty.iter().map(Objekt::mez).collect();
    for (i, a) in m.iter().enumerate() {
        assert!(a.od.x >= 4.9 && a.od.y >= 4.9 && a.kam.x < 300. && a.kam.y < 300.);
        assert!(m[..i].iter().all(|b| !a.protina(b)));
    }
    let mut p = Projekt::default();
    let id = p.pridej(objekt("f.svg"));
    assert_eq!(p.rozmnoz(&[id], 3, 2, 5.0).len(), 5);
    let c = Mez::z(p.objekty.iter().flat_map(|o| [o.mez().od, o.mez().kam])).unwrap();
    assert!(blizko(c.sirka(), 3. * 20. + 10.) && blizko(c.vyska(), 2. * 32. + 5.));
}

#[test]
fn operace_barvy_a_objektu() {
    let mut p = Projekt::default();
    let mut o = objekt("f.svg");
    o.cary = std::sync::Arc::new(o.cary.iter().cloned().map(|mut c| {
        c.barva = Some(Barva(0, 0, 0));
        c
    }).collect());
    p.pridej(o);
    assert_eq!(p.nezname_barvy().len(), 1);
    assert!(p.cary().is_empty());
    p.barvy.insert(Barva(0, 0, 0), Operace::Ryha);
    assert!(p.nezname_barvy().is_empty() && p.cary().iter().all(|c| c.0 == Operace::Ryha));
    p.objekty[0].operace = Some(Operace::Rez);
    assert!(p.cary().iter().all(|c| c.0 == Operace::Rez));
    p.objekty[0].operace = Some(Operace::Nic);
    assert!(p.cary().is_empty());
}

#[test]
fn projekt_i_materialy_se_ulozi_stejne() {
    let mut p = Projekt::default();
    let mut o = objekt("inkscape.svg");
    (o.uhel, o.meritko) = (33.3, (1.1, 0.7));
    p.pridej(o);
    p.barvy.insert(Barva(1, 2, 3), Operace::Nic);
    p.material.nazev = "Žlutá čtvrtka".into();
    assert_eq!(Projekt::z_json(&p.do_json()).unwrap(), p);
    assert!(Projekt::z_json("{}").is_err());
    assert!(Projekt::z_json(r#"{"verze":99}"#).unwrap_err().contains("novější"));

    let d = std::env::temp_dir().join(format!("jadro-test-{}", std::process::id()));
    let c = d.join("a/materialy.json");
    assert_eq!(materialy::nacti(&c).unwrap(), materialy::vychozi());
    materialy::uloz(&c, &[p.material.clone(), Default::default()]).unwrap();
    assert_eq!(materialy::nacti(&c).unwrap()[0], p.material);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn vychozi_materialy_jdou_pouzit() {
    let v = materialy::vychozi();
    assert_eq!(v.len(), 31);
    // Hodnoty pro tužku má jen náš Papír, v tabulce nejsou.
    assert!(v[0].tuzka.is_some() && v[1..].iter().all(|m| m.tuzka.is_none()));
    let nazvy: std::collections::BTreeSet<&str> = v.iter().map(|m| m.nazev.as_str()).collect();
    assert_eq!(nazvy.len(), v.len());
    let cary = |o| objekt("f.svg").tvary().into_iter().map(|t| (o, t.1)).collect::<Vec<_>>();
    for m in &v {
        jadro::uloha::sestav(&cary(Operace::Rez), m).unwrap();
        if m.ryha.is_some() {
            jadro::uloha::sestav(&cary(Operace::Ryha), m).unwrap();
        }
    }
    // Vyšší strop platí jen pro rýhu.
    let mut m = v[0].clone();
    m.rez.sila = 301;
    assert!(jadro::uloha::sestav(&cary(Operace::Rez), &m).unwrap_err().contains("10 až 300"));
}

#[test]
fn vic_podlozek() {
    let mut p = Projekt::default();
    let a = p.pridej(objekt("f.svg"));
    let jedna = p.do_json();
    assert!(jedna.contains("\"verze\":1") && !jedna.contains("odlozene"));
    let i = p.pridej_podlozku();
    assert_eq!((i, p.pocet_podlozek(), p.aktivni()), (1, 2, 0));
    p.prepni(1);
    assert!(p.objekty.is_empty() && p.na_podlozce(0).len() == 1);
    let b = p.pridej(objekt("inkscape.svg"));
    assert_ne!(a, b);
    // Přepnutí není změna, přesun ano.
    let mut q = p.clone();
    q.prepni(0);
    assert_eq!(p, q);
    let mut r = Projekt::z_json(&p.do_json()).unwrap();
    assert_eq!((&r, r.aktivni()), (&p, 1));
    assert!(p.do_json().contains("\"verze\":2"));
    r.presun_na_podlozku(|id| id == b, 0);
    assert!(r != p && r.objekty.is_empty() && r.na_podlozce(0).len() == 2);
    // Co leželo vedle, dostane místo na podložce.
    let mut ven = objekt("f.svg");
    ven.stred.x += 400.0;
    let c = r.pridej(ven);
    r.presun_na_podlozku(|id| id == c, 0);
    assert!(r.na_podlozce(0)[2].mez().kam.x < 305.0);
    r.smaz_podlozku(0);
    assert_eq!((r.pocet_podlozek(), r.aktivni(), r.objekty.len()), (1, 0, 0));
    r.smaz_podlozku(0);
    assert_eq!(r.pocet_podlozek(), 1);
    // Smazání aktivní prostřední ukáže předchozí.
    p.pridej_podlozku();
    p.smaz_podlozku(1);
    assert_eq!((p.pocet_podlozek(), p.aktivni(), p.objekty.len()), (2, 0, 1));
    assert!(Projekt::z_json(&p.do_json().replace("\"odlozene\":[[],", "\"aktivni\":7,\"odlozene\":[[],")).is_err());
}

#[test]
fn material_pro_kazdou_podlozku() {
    let m = materialy::vychozi();
    let mut p = Projekt::default();
    p.material = m[1].clone();
    p.pridej_podlozku();
    p.pridej_podlozku();
    p.pridej(objekt("f.svg"));
    // Projekt se společným materiálem ho má na všech podložkách.
    let spolecny = p.do_json();
    assert!(spolecny.contains("\"verze\":2") && !spolecny.contains("materialy"));
    let q = Projekt::z_json(&spolecny).unwrap();
    assert!(q == p && (0..3).all(|i| *q.material_podlozky(i) == m[1]));

    p.prepni(1);
    p.material = m[2].clone();
    assert!(p != q);
    let r = Projekt::z_json(&p.do_json()).unwrap();
    assert!(p.do_json().contains("\"verze\":3") && r == p);
    let nazvy = |p: &Projekt| (0..p.pocet_podlozek()).map(|i| p.material_podlozky(i).nazev.clone()).collect::<Vec<_>>();
    let ma = |c: &[usize]| c.iter().map(|&i| m[i].nazev.clone()).collect::<Vec<_>>();
    assert_eq!(nazvy(&r), ma(&[1, 2, 1]));
    p.prepni(0);
    assert_eq!((&p.material, nazvy(&p)), (&m[1], ma(&[1, 2, 1])));
    assert!(p == r);
    // Úprava v knihovně platí všude, prohození dvou materiálů se neřetězí.
    p.vymen_materialy([(&m[1], &m[2]), (&m[2], &m[1])].into_iter());
    assert_eq!(nazvy(&p), ma(&[2, 1, 2]));
    p.smaz_podlozku(0);
    assert_eq!((nazvy(&p), &p.material), (ma(&[1, 2]), &m[1]));
    p.smaz_podlozku(1);
    assert!(p.do_json().contains("\"verze\":1") && !p.do_json().contains("materialy"));
}
