//! Tvary, text a obrázky vložené v programu.

use jadro::moje_tvary;
use jadro::geometrie::{Bod, Mez, Transformace, Tvar, bod};
use jadro::obrazek::{Obrazek, Podle};
use jadro::operace::{Barva, Operace};
use jadro::projekt::{Lomena, Objekt, Projekt, Zdroj};
use jadro::skupina::Jak;
use jadro::svg;
use jadro::text::{self, Text};
use jadro::tvary::{self, Druh, NABIDKA, Vzor};
use jadro::uloha;

fn tvary(o: &Objekt) -> Vec<Tvar> {
    o.tvary().into_iter().map(|t| t.1).collect()
}

fn blizko(a: f64, b: f64, o: f64) -> bool {
    (a - b).abs() <= o
}

fn pocatek(o: &Objekt) -> Bod {
    o.transformace().na(bod(-o.stred_zdroje.x, -o.stred_zdroje.y))
}

#[test]
fn tvary_maji_presne_rozmery() {
    for (nazev, druh, pomer) in NABIDKA {
        let (w, h) = tvary::velikost(druh, pomer);
        let o = Objekt::ze_zdroje(nazev, Zdroj::Tvar { druh, sirka: w, vyska: h }, Operace::Rez);
        let m = o.mez();
        assert!(blizko(m.sirka(), w, 0.03) && blizko(m.vyska(), h, 0.03), "{nazev}: {m:?}");
        assert_eq!(o.velikost(), (w, h));
        let t = tvary(&o);
        let obrysu = if nazev == "Děleno" { 3 } else { 1 };
        assert_eq!((t.len(), t[0].uzavreny), (obrysu, druh != Druh::Cara), "{nazev}");
        assert!(o.nezapomene(), "{nazev}");
    }
    let hvezda = Druh::Hvezda { cipu: 5, vnitrni: 0.4 }.cesta(10.0, 10.0);
    assert_eq!(hvezda.0.len(), 11);
}

trait Ulozeni {
    fn nezapomene(&self) -> bool;
}

impl Ulozeni for Objekt {
    /// Po uložení a otevření je objekt stejný.
    fn nezapomene(&self) -> bool {
        let mut p = Projekt::default();
        p.pridej(self.clone());
        Projekt::z_json(&p.do_json()).unwrap() == p
    }
}

#[test]
fn zaobleni_zustane_v_mm() {
    let druh = Druh::Obdelnik { zaobleni: 5.0 };
    let mut o = Objekt::ze_zdroje("", Zdroj::Tvar { druh, sirka: 60.0, vyska: 40.0 }, Operace::Rez);
    (o.stred, o.uhel) = (bod(100.0, 100.0), 30.0);
    o.nastav_velikost(0, 120.0, false);
    let (pred, stred) = (o.velikost(), o.stred);
    o.srovnej();
    assert_eq!(o.meritko, (1.0, 1.0));
    assert!(o.velikost() == pred && o.stred.vzdalenost(stred) < 1e-9);
    assert_eq!(o.zdroj, Some(Zdroj::Tvar { druh, sirka: 120.0, vyska: 40.0 }));
    // Rovná část horní hrany je kratší přesně o dvě zaoblení.
    let t = &tvary(&o)[0];
    assert!(blizko(t.body[0].vzdalenost(t.body[1]), 110.0, 1e-6));
}

#[test]
fn text_se_sklada_a_spojuje() {
    let mut t = Text { text: "I".into(), ..Default::default() };
    let mut o = Objekt::ze_zdroje("", Zdroj::Text(t.clone()), Operace::Rez);
    assert_eq!(tvary(&o).len(), 1);
    (o.stred, o.uhel) = (bod(150.0, 150.0), 20.0);
    let p = pocatek(&o);
    let vyska = o.velikost().1;

    // Příšery: diakritika, znaky XML, víc řádků.
    t.text = "Řád <&> \"x\"\nIÍ".into();
    o.uprav(Zdroj::Text(t.clone()));
    assert!(pocatek(&o).vzdalenost(p) < 1e-9, "text při psaní neuskočí");
    assert!(o.velikost().1 > vyska + t.velikost && o.nezapomene());

    // Zvětšení se převede do velikosti písma, výsledek je stejný.
    o.meritko = (2.0, 2.0);
    let m = o.mez();
    o.srovnej();
    let n = o.mez();
    assert!(matches!(&o.zdroj, Some(Zdroj::Text(t)) if blizko(t.velikost, 40.0, 1e-9)));
    assert!(o.meritko == (1.0, 1.0) && m.od.vzdalenost(n.od) < 0.05 && m.kam.vzdalenost(n.kam) < 0.05, "{m:?} {n:?}");

    // Překryté znaky: bez spojení dva obrysy, po spojení jeden.
    let mut p = Text { text: "HH".into(), mezery: -6.0, spojit: false, ..Default::default() };
    let obrysu = |t: &Text| tvary(&Objekt::ze_zdroje("", Zdroj::Text(t.clone()), Operace::Rez)).iter().filter(|t| t.plocha() > 1.0).count();
    assert_eq!(obrysu(&p), 2);
    p.spojit = true;
    let spojeny = Objekt::ze_zdroje("", Zdroj::Text(p.clone()), Operace::Rez);
    let vnejsi = |t: &&Tvar| !tvary(&spojeny).iter().any(|v| v != *t && v.obsahuje(t.body[0]));
    assert_eq!(tvary(&spojeny).iter().filter(vnejsi).count(), 1);

    p.text = "   ".into();
    let mut prazdny = Objekt::ze_zdroje("", Zdroj::Text(p.clone()), Operace::Rez);
    assert!(prazdny.cary.is_empty() && prazdny.nezapomene());
    p.text = "A".into();
    prazdny.uprav(Zdroj::Text(p));
    assert!(!prazdny.cary.is_empty());
}

#[test]
fn seznam_pisem_je_serazeny() {
    let p = text::pisma();
    assert!(!p.is_empty() && p.windows(2).all(|d| d[0].to_lowercase() <= d[1].to_lowercase()));
}

/// Bílý obrázek 400 × 300 s tmavým objektem podle `kde`.
fn obrazek(format: image::ImageFormat, kde: impl Fn(f64, f64) -> bool) -> Vec<u8> {
    let i = image::RgbImage::from_fn(400, 300, |x, y| {
        image::Rgb(if kde(x as f64 + 0.5, y as f64 + 0.5) { [20; 3] } else { [250; 3] })
    });
    let mut v = std::io::Cursor::new(Vec::new());
    i.write_to(&mut v, format).unwrap();
    v.into_inner()
}

#[test]
fn cerny_ctverec_z_obrazku() {
    for f in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
        let mut z = Obrazek::nacti(&obrazek(f, |x, y| (100.0..300.0).contains(&x) && (50.0..250.0).contains(&y))).unwrap();
        z.mm_na_bod = 0.25;
        let mut o = Objekt::ze_zdroje("", Zdroj::Obrazek(z.clone()), Operace::Rez);
        let t = tvary(&o);
        assert_eq!((t.len(), t[0].uzavreny), (1, true));
        let m = o.mez();
        assert!(blizko(m.sirka(), 50.0, 0.1) && blizko(m.vyska(), 50.0, 0.1), "{m:?}");
        assert!(blizko(m.od.x, 25.0, 0.1) && blizko(m.od.y, 12.5, 0.1), "{m:?}");
        assert!(blizko(t[0].plocha(), 2500.0, 10.0) && t[0].body.len() < 30, "{} {:?}", t[0].plocha(), t[0].body);
        assert!(o.nezapomene());

        // Odstup 3 mm na všechny strany, obrázek zůstane na místě.
        z.odstup = 3.0;
        o.uprav(Zdroj::Obrazek(z.clone()));
        let n = o.mez();
        assert!(blizko(n.sirka(), 56.0, 0.15) && blizko(n.od.x, m.od.x - 3.0, 0.1), "{n:?}");
        assert!(pocatek(&o).vzdalenost(bod(0.0, 0.0)) < 1e-9);
        // Zvětšení na dvojnásobek nechá odstup 3 mm.
        o.meritko = (2.0, 2.0);
        o.srovnej();
        assert!(blizko(o.mez().sirka(), 106.0, 0.2), "{:?}", o.mez());
        let mut p = Projekt::default();
        o.stred = bod(150.0, 150.0);
        p.pridej(o);
        uloha::sestav(&p.cary(), &p.material).unwrap();
    }
}

#[test]
fn kruh_prstenec_a_drobky_z_obrazku() {
    let r = |x: f64, y: f64| (x - 200.0).hypot(y - 150.0);
    let prstenec = move |x: f64, y: f64| (60.0..120.0).contains(&r(x, y)) || (x < 3.0 && y < 3.0);
    let mut z = Obrazek::nacti(&obrazek(image::ImageFormat::Png, prstenec)).unwrap();
    z.mm_na_bod = 0.25;
    let o = |z: &Obrazek| tvary(&Objekt::ze_zdroje("", Zdroj::Obrazek(z.clone()), Operace::Rez));
    let t = o(&z);
    assert_eq!(t.len(), 2, "prstenec bez drobku v rohu");
    for (t, polomer) in t.iter().zip([30.0, 15.0]) {
        let s = Mez::z(t.body.iter().copied()).unwrap().stred();
        assert!(t.body.iter().all(|b| blizko(b.vzdalenost(s), polomer, 0.12)), "{polomer}");
    }
    z.otvory = false;
    assert_eq!(o(&z).len(), 1);
    (z.nejmensi, z.vyhlazeni) = (0.0, 0);
    assert_eq!(o(&z).len(), 2);
    // Světlá část je pozadí s kruhem uprostřed.
    (z.podle, z.otvory, z.nejmensi) = (Podle::Svetle, true, 1.0);
    assert_eq!(o(&z).len(), 3);
}

#[test]
fn pruhledny_obrazek_a_nesmysl() {
    let i = image::RgbaImage::from_fn(50, 50, |x, _| image::Rgba([255, 255, 255, if x < 25 { 255 } else { 0 }]));
    let mut v = std::io::Cursor::new(Vec::new());
    i.write_to(&mut v, image::ImageFormat::Png).unwrap();
    let z = Obrazek::nacti(v.get_ref()).unwrap();
    assert_eq!(z.podle, Podle::Pruhlednost);
    let o = Objekt::ze_zdroje("", Zdroj::Obrazek(z), Operace::Rez);
    assert!(blizko(o.velikost().0, 25.0 * 25.4 / 96.0, 0.1));
    assert!(Obrazek::nacti(b"nic").is_err());
}

#[test]
fn starsi_projekt_jde_otevrit() {
    let p = Projekt::z_json(include_str!("data/verze1.penknife")).unwrap();
    assert_eq!((p.objekty.len(), &p.objekty[0].zdroj), (1, &None));
    assert!(!p.cary().is_empty());
}

#[test]
fn vlastni_tvary() {
    let slozka = std::env::temp_dir().join(format!("penknife-tvary-{}", std::process::id()));
    let cesta = slozka.join("tvary.json");
    assert!(moje_tvary::nacti(&cesta).unwrap().is_empty());

    let mut p = Projekt::default();
    let cary = svg::nacti(br##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><path d="M10 10h20" stroke="#ff00ff"/></svg>"##).unwrap().cary;
    let kresba = p.pridej(Objekt::z_kresby("a.svg", cary).unwrap());
    p.barvy.insert(Barva(255, 0, 255), Operace::Ryha);
    let mut kruh = Objekt::ze_zdroje("Kruh", Zdroj::Tvar { druh: Druh::Elipsa, sirka: 30.0, vyska: 20.0 }, Operace::Rez);
    (kruh.stred, kruh.uhel) = (bod(60.0, 60.0), 90.0);
    p.pridej(kruh);

    let vse: Vec<&Objekt> = p.objekty.iter().collect();
    let jeden = moje_tvary::z_vyberu(&p, &vse[1..]).unwrap();
    assert_eq!((&jeden.zdroj, jeden.uhel), (&p.objekty[1].zdroj, 90.0));
    let oba = moje_tvary::z_vyberu(&p, &vse).unwrap();
    // Přiřazení barvy z projektu se neztratí, otočení se započítá.
    let jiny = Projekt::default();
    let operace: Vec<_> = oba.cary.iter().map(|c| jiny.operace(&oba, c.barva)).collect();
    assert_eq!(operace, [Some(Operace::Ryha), Some(Operace::Rez)]);
    assert!(blizko(oba.velikost().0, 60.0, 0.05) && blizko(oba.velikost().1, 65.0, 0.05), "{:?}", oba.velikost());
    let sama = moje_tvary::z_vyberu(&p, &vse[..1]).unwrap();
    assert!(kresba == 1 && jiny.operace(&sama, sama.cary[0].barva) == Some(Operace::Ryha));

    moje_tvary::uloz(&cesta, &[jeden.clone(), oba.clone()]).unwrap();
    assert_eq!(moje_tvary::nacti(&cesta).unwrap(), [jeden, oba]);
    std::fs::write(&cesta, "rozbité").unwrap();
    assert!(moje_tvary::nacti(&cesta).is_err());
    assert!(!cesta.exists() && slozka.join("tvary.poskozene.json").exists());
    std::fs::remove_dir_all(slozka).unwrap();
}

#[test]
fn zrcadleni() {
    let mut p = Projekt::default();
    let mut t = Text { text: "Rým".into(), ..Default::default() };
    let mut text = Objekt::ze_zdroje("", Zdroj::Text(t.clone()), Operace::Rez);
    (text.stred, text.uhel, text.meritko) = (bod(80.0, 90.0), 25.0, (1.5, 0.8));
    let mut sipka = Objekt::ze_zdroje("", Zdroj::Tvar { druh: Druh::Vzor(Vzor::Sipka), sirka: 40.0, vyska: 20.0 }, Operace::Rez);
    (sipka.stred, sipka.uhel) = (bod(200.0, 60.0), -70.0);
    let mimo = sipka.clone();
    p.pridej(text);
    p.pridej(sipka);
    p.pridej(mimo.clone());
    let body = |p: &Projekt| -> Vec<Bod> { p.objekty[..2].iter().flat_map(tvary).flat_map(|t| t.body).collect() };
    let mez = |p: &Projekt| p.objekty[0].mez().spoj(p.objekty[1].mez());
    let pred = p.clone();
    let (b, m) = (body(&p), mez(&p));

    for vodorovne in [true, false] {
        p.zrcadli(|id| id < 3, vodorovne);
        let n = body(&p);
        assert_eq!(b.len(), n.len());
        for (a, n) in b.iter().zip(&n) {
            let cil = if vodorovne { bod(m.od.x + m.kam.x - a.x, a.y) } else { bod(a.x, m.od.y + m.kam.y - a.y) };
            assert!(cil.vzdalenost(*n) < 1e-6);
        }
        assert_eq!(p.objekty[2].stred, mimo.stred);
        assert_eq!(Projekt::z_json(&p.do_json()).unwrap(), p);

        // Úprava textu ani srovnání měřítka převrácení nezruší a nic neposune.
        let mut o = p.objekty[0].clone();
        let (z, mez) = (o.zrcadlo, o.mez());
        o.srovnej();
        assert!(o.zrcadlo == z && o.mez().od.vzdalenost(mez.od) < 0.05 && o.mez().kam.vzdalenost(mez.kam) < 0.05);
        let zacatek = pocatek(&o);
        t.text += "a";
        o.uprav(Zdroj::Text(t.clone()));
        assert!(o.zrcadlo == z && pocatek(&o).vzdalenost(zacatek) < 1e-9);

        p.zrcadli(|id| id < 3, vodorovne);
        assert!(body(&p).iter().zip(&b).all(|(a, b)| a.vzdalenost(*b) < 1e-6));
        p = pred.clone();
    }
}

fn plocha(o: &Objekt) -> f64 {
    // Otvory jsou tu vždy uvnitř jediného vnějšího obrysu.
    let mut p: Vec<f64> = tvary(o).iter().map(Tvar::plocha).collect();
    p.sort_by(f64::total_cmp);
    p.pop().unwrap() - p.iter().sum::<f64>()
}

fn vlozeny(druh: Druh, sirka: f64, stred: Bod) -> Objekt {
    let mut o = Objekt::ze_zdroje("", Zdroj::Tvar { druh, sirka, vyska: sirka }, Operace::Rez);
    o.stred = stred;
    o
}

#[test]
fn spolecny_obrys() {
    let ctverec = vlozeny(Druh::Obdelnik { zaobleni: 0.0 }, 40.0, bod(100.0, 100.0));
    let kruh = vlozeny(Druh::Elipsa, 40.0, bod(120.0, 100.0));
    let pul = std::f64::consts::PI * 200.0;
    let projekt = |o: &[&Objekt]| {
        let mut p = Projekt::default();
        o.iter().for_each(|o| {
            p.pridej((*o).clone());
        });
        p
    };
    for (jak, cil) in [(Jak::Sjednotit, 1600.0 + pul), (Jak::Odecist, 1600.0 - pul), (Jak::Prunik, pul)] {
        let mut p = projekt(&[&kruh, &ctverec]);
        let id = p.spoj(|_| true, jak).unwrap();
        let o = p.objekty[0].clone();
        assert_eq!((p.objekty.len(), tvary(&o).len(), o.operace), (1, 1, Some(Operace::Rez)));
        assert!(blizko(plocha(&o), cil, 1.0), "{jak:?} {} {cil}", plocha(&o));
        if jak == Jak::Sjednotit {
            let m = o.mez();
            assert!(m.od.vzdalenost(bod(80.0, 80.0)) < 0.01 && m.kam.vzdalenost(bod(140.0, 120.0)) < 0.01);
        }
        p = Projekt::z_json(&p.do_json()).unwrap();
        assert_eq!(p.objekty[0], o);
        // Zpět přesně to, co bylo.
        assert_eq!(p.rozdel(id).len(), 2);
        for c in &p.objekty {
            let puvodni = if c.zdroj == kruh.zdroj { &kruh } else { &ctverec };
            assert_eq!((&c.zdroj, c.uhel, c.operace), (&puvodni.zdroj, 0.0, Some(Operace::Rez)));
            assert!(c.stred.vzdalenost(puvodni.stred) < 1e-9);
        }
    }

    // Uvnitř ležící kruh: sjednocení ho pohltí, odečtení z něj udělá díru.
    let maly = vlozeny(Druh::Elipsa, 10.0, bod(100.0, 100.0));
    for (jak, n) in [(Jak::Sjednotit, 1), (Jak::Odecist, 2)] {
        let mut p = projekt(&[&maly, &ctverec]);
        p.spoj(|_| true, jak).unwrap();
        assert_eq!(tvary(&p.objekty[0]).len(), n);
    }
    let vedle = vlozeny(Druh::Elipsa, 10.0, bod(200.0, 200.0));
    let mut p = projekt(&[&vedle, &ctverec]);
    let pred = p.clone();
    assert!(p.spoj(|_| true, Jak::Prunik).is_err() && p.spoj(|id| id == 1, Jak::Sjednotit).is_err());
    assert_eq!(p, pred, "neúspěch nic nezmění");
}

/// Části po rozdělení leží tam, kde byly v celku, i když se s ním mezitím hýbalo.
#[test]
fn rozdeleni_po_uprave() {
    for (meritko, zrcadlo) in [((2.0, 2.0), (true, false)), ((0.5, 1.5), (false, true)), ((1.3, 1.3), (true, true))] {
        let mut a = vlozeny(Druh::Vzor(Vzor::Sipka), 40.0, bod(100.0, 100.0));
        a.uhel = 30.0;
        let b = vlozeny(Druh::Vzor(Vzor::PravouhlyTrojuhelnik), 30.0, bod(120.0, 110.0));
        let mut p = Projekt::default();
        p.pridej(a);
        p.pridej(b);
        let id = p.spoj(|_| true, Jak::Sjednotit).unwrap();
        let o = &mut p.objekty[0];
        (o.meritko, o.zrcadlo, o.uhel, o.stred) = (meritko, zrcadlo, 40.0, bod(150.0, 160.0));
        let pred = o.mez();
        o.srovnej();
        let (celek, m) = (plocha(o), o.mez());
        assert!(m.od.vzdalenost(pred.od) < 0.05 && m.kam.vzdalenost(pred.kam) < 0.05);
        assert_eq!(p.rozdel(id).len(), 2);
        let n = p.objekty[0].mez().spoj(p.objekty[1].mez());
        assert!(m.od.vzdalenost(n.od) < 0.05 && m.kam.vzdalenost(n.kam) < 0.05, "{m:?} {n:?}");
        p.spoj(|_| true, Jak::Sjednotit).unwrap();
        assert!(blizko(plocha(&p.objekty[0]), celek, 0.5));
    }
}

#[test]
fn spolecny_obrys_necha_ryhy_a_otvory() {
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="100mm" viewBox="0 0 100 100"><g fill="none"><path d="M0 0h50v50h-50z" stroke="#f00"/><path d="M10 10h10v10h-10z" stroke="#f00"/><path d="M0 25h50" stroke="#ff00ff"/></g></svg>"##;
    let mut p = Projekt::default();
    p.barvy.insert(Barva(255, 0, 255), Operace::Ryha);
    p.pridej(Objekt::z_kresby("krabice.svg", svg::nacti(svg).unwrap().cary).unwrap());
    p.pridej(vlozeny(Druh::Obdelnik { zaobleni: 0.0 }, 20.0, bod(50.0, 40.0)));
    p.spoj(|_| true, Jak::Sjednotit).unwrap();
    p.barvy.clear();
    let o = &p.objekty[0];
    let operace: Vec<_> = o.cary.iter().map(|c| p.operace(o, c.barva)).collect();
    assert_eq!(operace, [Some(Operace::Rez), Some(Operace::Ryha)]);
    assert_eq!(tvary(o).len(), 3, "obrys, otvor a rýha");
}

#[test]
fn cara_z_pera() {
    let b = |v: &[(f64, f64)]| Lomena { body: v.iter().map(|&(x, y)| bod(x, y)).collect(), uzavrena: false };
    let mut p = Projekt::default();
    let id = p.pridej_caru(b(&[(10.0, 10.0), (50.0, 10.0)]), &[Operace::Rez]).0;
    let o = &p.objekty[0];
    assert!(id == 1 && o.nazev == "Čára" && !tvary(o)[0].uzavreny);
    assert_eq!(tvary(o)[0].body, [bod(10.0, 10.0), bod(50.0, 10.0)]);

    // Stejný konec naváže a poslední spojení čáru uzavře.
    p.pridej_caru(b(&[(150.0, 10.0), (90.0, 90.0)]), &[Operace::Ryha]);
    p.pridej_caru(b(&[(50.0, 40.0), (50.0, 10.0)]), &[Operace::Rez]);
    assert_eq!(p.objekty.len(), 2);
    p.pridej_caru(b(&[(50.0, 40.0), (10.0, 10.0)]), &[Operace::Rez]);
    assert_eq!(p.objekty.len(), 2);
    let o = p.objekty.last_mut().unwrap();
    assert!(o.nazev == "Kresba" && tvary(o)[0].uzavreny && blizko(plocha(o), 600.0, 1e-6));

    // Posun bodu i u otočené, zrcadlené a roztažené čáry nechá ostatní body na místě.
    (o.uhel, o.zrcadlo, o.meritko, o.stred) = (33.0, (true, false), (2.0, 0.5), bod(120.0, 130.0));
    let pred = o.body_cary();
    o.srovnej();
    assert_eq!(o.meritko, (1.0, 1.0));
    let stejne = |a: &[Bod], b: &[Bod]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.vzdalenost(*b) < 1e-9);
    assert!(stejne(&pred, &o.body_cary()));
    o.presun_bod(1, bod(200.0, 210.0));
    let mut cil = pred.clone();
    cil[1] = bod(200.0, 210.0);
    assert!(stejne(&cil, &o.body_cary()) && stejne(&cil, &tvary(o)[0].body));

    let stred = cil[2].mezi(cil[0], 0.5);
    o.pridej_bod(stred, 1.0);
    assert!(o.body_cary().len() == 4 && o.body_cary()[3].vzdalenost(stred) < 1e-9);
    o.pridej_bod(bod(0.0, 0.0), 1.0);
    o.smaz_bod(3);
    o.smaz_bod(0);
    assert!(stejne(&cil, &o.body_cary()), "trojúhelník se už nezmenší");
    assert_eq!(Projekt::z_json(&p.do_json()).unwrap().objekty[1].zdroj, p.objekty[1].zdroj);
}

#[test]
fn cara_pretazena_na_zacatek_se_uzavre() {
    let mut p = Projekt::default();
    let body = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (5.0, 15.0)].map(|(x, y)| bod(x, y)).to_vec();
    p.pridej_caru(Lomena { body, uzavrena: false }, &[Operace::Tuzka; 3]);
    let o = &mut p.objekty[0];
    o.uzavri_caru();
    assert!(!tvary(o)[0].uzavreny);
    o.presun_bod(3, bod(0.0, 0.0));
    o.uzavri_caru();
    assert!(tvary(o)[0].uzavreny && o.body_cary().len() == 3);
}

/// Řez přes čtverec se řeže před obrysem, dokud papír ještě drží.
#[test]
fn rozriznuti_je_pred_obrysem() {
    let mut p = Projekt::default();
    p.pridej(vlozeny(Druh::Obdelnik { zaobleni: 0.0 }, 40.0, bod(50.0, 50.0)));
    p.pridej_caru(Lomena { body: vec![bod(30.0, 50.0), bod(70.0, 50.0)], uzavrena: false }, &[Operace::Rez]);
    let davky = uloha::sestav(&p.cary(), &Default::default()).unwrap();
    // První tah jen srovná nůž v rohu podložky.
    assert_eq!(davky[0].tahy.len(), 3);
    assert!(davky[0].tahy[1].osa.iter().all(|b| blizko(b.y, 50.0, 0.5)));
}

/// Kolik čar které operace vyjde na podložku a jestli jsou uzavřené.
fn vysledek(p: &Projekt) -> Vec<(Operace, usize, bool)> {
    p.cary().iter().map(|(o, t)| (*o, t.body.len(), t.uzavreny)).collect()
}

#[test]
fn cary_uvnitr_objektu() {
    use Operace::{Nic, Rez, Ryha};
    let sada = |v: &[usize]| v.iter().copied().collect::<std::collections::BTreeSet<_>>();
    let mut p = Projekt::default();
    let id = p.pridej(vlozeny(Druh::Obdelnik { zaobleni: 0.0 }, 40.0, bod(50.0, 50.0)));
    let o = &mut p.objekty[0];
    assert_eq!(o.jednotlive_cary().len(), 4);
    // Tři strany řez zůstanou v jednom tahu, čtvrtá je rýha.
    o.nastav_cary(&sada(&[1]), Ryha);
    assert!(o.ma_ruzne_cary() && o.nezapomene());
    assert_eq!(vysledek(&p), [(Ryha, 2, false), (Rez, 4, false)]);
    let ryha = &p.cary()[0].1;
    assert!(ryha.body.iter().all(|b| blizko(b.x, 70.0, 1e-9)), "pravá strana");

    // Zvětšení, zrcadlení ani vlastní tvar výjimku neztratí, změna celého objektu ji zruší.
    p.zrcadli(|_| true, true);
    p.objekty[0].meritko = (2.0, 1.0);
    p.objekty[0].srovnej();
    assert!(p.cary()[0].1.body.iter().all(|b| blizko(b.x, 10.0, 1e-9)));
    let muj = moje_tvary::z_vyberu(&p, &[&p.objekty[0]]).unwrap();
    assert!(muj.ma_ruzne_cary());
    let mut q = p.clone();
    q.objekty[0].nastav_operaci(Some(Ryha));
    assert_eq!(vysledek(&q), [(Ryha, 4, true)]);
    q = p.clone();
    q.objekty[0].nastav_cary(&sada(&[0, 2, 3]), Ryha);
    assert_eq!((vysledek(&q), q.objekty[0].operace), (vec![(Ryha, 4, true)], Some(Ryha)));
    q = p.clone();
    q.objekty[0].nastav_cary(&sada(&[1]), Nic);
    assert_eq!(vysledek(&q), [(Rez, 4, false)]);

    // Rýha na okraji přežije sjednocení a jde i zase rozdělit.
    let kruh = vlozeny(Druh::Elipsa, 10.0, bod(90.0, 50.0));
    p.pridej(kruh);
    let spojeny = p.spoj(|_| true, Jak::Sjednotit).unwrap();
    let v = vysledek(&p);
    assert_eq!((v.len(), v.iter().filter(|v| v.0 == Ryha).count()), (2, 1), "{v:?}");
    p.rozdel(spojeny);
    assert!(p.objekty.iter().any(Objekt::ma_ruzne_cary) && id == 1);

    // Kruh je jedna čára, zaoblený obdélník čtyři strany a čtyři rohy.
    let pocet = |d, s| vlozeny(d, s, bod(50.0, 50.0)).jednotlive_cary().len();
    assert_eq!([pocet(Druh::Elipsa, 40.0), pocet(Druh::Obdelnik { zaobleni: 5.0 }, 40.0)], [1, 8]);
    assert_eq!([pocet(Druh::Vzor(Vzor::Srdce), 40.0), pocet(Druh::Vzor(Vzor::Sipka), 40.0)], [2, 7]);
    let text = Objekt::ze_zdroje("", Zdroj::Text(Text { text: "o".into(), ..Default::default() }), Rez);
    assert_eq!(text.jednotlive_cary().len(), 2, "vnější a vnitřní obrys");
}

#[test]
fn useky_pera_maji_vlastni_typ() {
    use Operace::{Rez, Ryha, Tuzka};
    let mut p = Projekt::default();
    let b = |v: &[(f64, f64)]| Lomena { body: v.iter().map(|&(x, y)| bod(x, y)).collect(), uzavrena: false };
    p.pridej_caru(b(&[(0.0, 0.0), (40.0, 0.0), (40.0, 40.0), (0.0, 40.0)]), &[Rez, Rez, Tuzka]);
    // Čtvrtá strana jako rýha objekt uzavře.
    let (_, nove) = p.pridej_caru(b(&[(0.0, 0.0), (0.0, 40.0)]), &[Ryha]);
    assert_eq!((p.objekty.len(), nove.len()), (1, 1));
    let o = &mut p.objekty[0];
    assert!(tvary(o)[0].uzavreny && o.nezapomene());
    let ryha = |o: &Objekt| o.tvary_casti().into_iter().find(|c| c.0.or(o.operace) == Some(Ryha)).unwrap().2.body;
    assert!(ryha(o).iter().all(|b| blizko(b.x, 0.0, 1e-9)));
    // Přidání a smazání bodu jinde rýhou nehne.
    o.pridej_bod(bod(20.0, 0.0), 1.0);
    assert!(o.body_cary().len() == 5 && ryha(o).iter().all(|b| blizko(b.x, 0.0, 1e-9)));
    let i = o.body_cary().iter().position(|b| b.vzdalenost(bod(20.0, 0.0)) < 1e-9).unwrap();
    o.smaz_bod(i);
    assert!(o.body_cary().len() == 4 && ryha(o).iter().all(|b| blizko(b.x, 0.0, 1e-9)));
    o.nastav_cary(&nove, Rez);
    assert_eq!(o.tvary_casti().len(), 2);
}

#[test]
fn rozlozeni_na_cary_a_spojeni() {
    let delka = |p: &Projekt| -> f64 {
        p.cary().iter().map(|(_, t)| t.obrys().windows(2).map(|u| u[0].vzdalenost(u[1])).sum::<f64>()).sum()
    };
    let mut p = Projekt::default();
    let mut o = vlozeny(Druh::Obdelnik { zaobleni: 0.0 }, 40.0, bod(60.0, 60.0));
    o.uhel = 30.0;
    o.nastav_cary(&[1].into(), Operace::Ryha);
    p.pridej(o);
    let (pred, mez) = (delka(&p), p.objekty[0].mez());
    let ids = p.rozloz(|_| true);
    assert_eq!((ids.len(), p.objekty.len()), (4, 4));
    assert!(blizko(delka(&p), pred, 1e-6));
    assert_eq!(p.cary().iter().filter(|c| c.0 == Operace::Ryha).count(), 1);
    assert!(p.rozloz(|_| true).is_empty() && p.objekty.len() == 4, "jedna čára se dál nerozkládá");
    // Pořadí ani směr čar nerozhoduje.
    p.objekty.swap(1, 2);
    assert_eq!(p.spoj_cary(|_| true).len(), 1);
    let o = &p.objekty[0];
    assert!(matches!(&o.zdroj, Some(Zdroj::Lomena(l)) if l.uzavrena && l.body.len() == 4));
    let m = o.mez();
    assert!(m.od.vzdalenost(mez.od) < 1e-6 && m.kam.vzdalenost(mez.kam) < 1e-6);
    assert!(blizko(delka(&p), pred, 1e-6));
    assert_eq!(p.cary().iter().map(|c| c.0).filter(|&c| c == Operace::Ryha).count(), 1);

    // Odsunutá čára se nepřipojí a zůstane, jak byla.
    let ids = p.rozloz(|_| true);
    p.objekty.iter_mut().find(|o| o.id == ids[0]).unwrap().stred.x += 20.0;
    assert_eq!((p.spoj_cary(|_| true).len(), p.objekty.len()), (1, 2));
    assert!(p.spoj_cary(|_| true).is_empty());

    // Zaoblené rohy zůstanou oblouky, i když mají jiný typ.
    let mut p = Projekt::default();
    p.pridej(vlozeny(Druh::Obdelnik { zaobleni: 8.0 }, 40.0, bod(60.0, 60.0)));
    let (pred, mez) = (delka(&p), p.objekty[0].mez());
    let n = p.rozloz(|_| true).len();
    assert!(n >= 4 && blizko(delka(&p), pred, 0.05), "{n}");
    assert_eq!(p.spoj_cary(|_| true).len(), 1);
    assert_eq!(vysledek(&p), [(Operace::Rez, tvary(&p.objekty[0])[0].body.len(), true)]);
    assert!(p.objekty[0].mez().od.vzdalenost(mez.od) < 0.05 && blizko(delka(&p), pred, 0.05));
    p.rozloz(|_| true);
    p.objekty[1].nastav_operaci(Some(Operace::Ryha));
    assert_eq!(p.spoj_cary(|_| true).len(), 1);
    assert!(blizko(delka(&p), pred, 0.05));
    assert!(p.cary().iter().any(|c| c.0 == Operace::Ryha) && p.cary().iter().any(|c| c.0 == Operace::Rez));

    // Kruh je jediná čára, text se rozloží celý.
    let mut p = Projekt::default();
    p.pridej(vlozeny(Druh::Elipsa, 30.0, bod(50.0, 50.0)));
    assert!(p.rozloz(|_| true).is_empty());
    let mut p = Projekt::default();
    p.pridej(Objekt::ze_zdroje("Text", Zdroj::Text(Text { text: "Text".into(), ..Text::default() }), Operace::Rez));
    let pred = delka(&p);
    assert!(p.rozloz(|_| true).len() > 20 && blizko(delka(&p), pred, 0.2));
}

#[test]
fn smazani_jedne_cary() {
    let ctverec = vec![bod(10.0, 10.0), bod(50.0, 10.0), bod(50.0, 50.0), bod(10.0, 50.0)];
    // Zbytek čtverce z pera je pořád jedna čára s body, ať zmizí kterákoli strana.
    for i in 0..4 {
        let mut p = Projekt::default();
        let mut o = Objekt::ze_zdroje("Čára", Zdroj::Lomena(Lomena { body: ctverec.clone(), uzavrena: true }), Operace::Rez);
        o.nastav_cary(&[(i + 1) % 4].into(), Operace::Ryha);
        let id = p.pridej(o);
        assert_eq!((p.smaz_cary(id, &[i].into()).len(), p.objekty.len()), (1, 1), "{i}");
        let Some(Zdroj::Lomena(l)) = &p.objekty[0].zdroj else { panic!("{i}") };
        assert!(!l.uzavrena && l.body.len() == 4);
        assert_eq!(p.objekty[0].body_cary()[0], ctverec[(i + 1) % 4]);
        assert_eq!(vysledek(&p), [(Operace::Ryha, 2, false), (Operace::Rez, 3, false)]);
        // Prostřední úsek otevřené čáry ji rozdělí na dvě, zbylé čáry jdou smazat všechny.
        let nove = p.smaz_cary(p.objekty[0].id, &[1].into());
        assert_eq!((nove.len(), p.objekty.len()), (2, 2));
        assert!(p.smaz_cary(nove[0], &[0].into()).is_empty() && p.objekty.len() == 1);
    }
    // Dvě protilehlé strany obdélníku zůstanou v jednom objektu.
    let mut p = Projekt::default();
    let id = p.pridej(vlozeny(Druh::Obdelnik { zaobleni: 0.0 }, 40.0, bod(60.0, 60.0)));
    assert_eq!((p.smaz_cary(id, &[0, 2].into()).len(), p.cary().len()), (1, 2));
    // V textu zmizí jen jedna strana písmene, ostatní obrysy zůstanou uzavřené.
    let mut p = Projekt::default();
    let id = p.pridej(Objekt::ze_zdroje("Text", Zdroj::Text(Text { text: "HHo".into(), ..Text::default() }), Operace::Rez));
    let pred = tvary(&p.objekty[0]);
    let mez = p.objekty[0].mez();
    assert_eq!(p.smaz_cary(id, &[0].into()).len(), 1);
    let po = tvary(&p.objekty[0]);
    assert_eq!(po.len(), pred.len());
    assert_eq!(po.iter().filter(|t| t.uzavreny).count(), pred.len() - 1);
    assert!(p.objekty[0].mez().od.vzdalenost(mez.od) < 1e-6);
}

#[test]
fn spirograf_se_uzavre_a_drzi_pocet_cipu() {
    use jadro::tvary::{SPIROGRAFY, Spirograf};
    let kontrola = |s: Spirograf| {
        let druh = Druh::Spirograf(s);
        let pomer = druh.pomer().unwrap();
        let t = druh.cesta(100.0, 100.0 * pomer).tvary(&Transformace::posun(bod(0.0, 0.0)));
        assert!(t.len() == 1 && t[0].uzavreny, "{s:?}");
        // Přesný bod křivky v polovině oběhu musí ležet na nakreslené čáře.
        let (r, z) = (s.kolecko as f64, if s.vne { 1.0 } else { -1.0 });
        let a = s.prstenec as f64 + z * r;
        let presne = |u: f64| (a * u.sin() - s.dirka * r * (a / r * u).sin(), z * s.dirka * r * (a / r * u).cos() - a * u.cos());
        let krivka: Vec<(f64, f64)> = (0..20000).map(|i| presne(i as f64 / 20000.0 * std::f64::consts::TAU * s.obehu() as f64)).collect();
        let (x0, x1) = krivka.iter().fold((f64::MAX, f64::MIN), |m, b| (m.0.min(b.0), m.1.max(b.0)));
        let y0 = krivka.iter().fold(f64::MAX, |m, b| m.min(b.1));
        let k = 100.0 / (x1 - x0);
        let obrys = t[0].obrys();
        for b in krivka.iter().step_by(1777) {
            let b = bod((b.0 - x0) * k, (b.1 - y0) * k);
            let d = obrys.windows(2).map(|u| b.na_usecce(u[0], u[1]).vzdalenost(b)).fold(f64::MAX, f64::min);
            assert!(d < 0.05, "{s:?} {d}");
        }
        // Cípy = nejvzdálenější místa od středu.
        let vzd: Vec<f64> = krivka.iter().map(|b| b.0.hypot(b.1)).collect();
        let n = vzd.len();
        let cipu = (0..n).filter(|&i| vzd[i] > vzd[(i + n - 1) % n] && vzd[i] >= vzd[(i + 1) % n]).count();
        assert_eq!(cipu as u32, s.cipu(), "{s:?}");
    };
    SPIROGRAFY.iter().for_each(|s| kontrola(s.1));
    assert_eq!((SPIROGRAFY[0].1.cipu(), SPIROGRAFY[0].1.obehu()), (8, 5));
    // Krajní hodnoty a nesmysly ze souboru.
    kontrola(Spirograf { prstenec: 200, kolecko: 199, dirka: 0.95, vne: false });
    kontrola(Spirograf { prstenec: 100, kolecko: 50, dirka: 0.95, vne: false });
    let v = Spirograf { prstenec: 0, kolecko: 900, dirka: 7.0, vne: false }.v_mezich();
    assert_eq!((v.prstenec, v.kolecko, v.dirka), (20, 19, 0.95));
    let mut x = 0.37f64;
    for _ in 0..50 {
        let s = Spirograf::nahodny(|| {
            x = (x * 997.13).fract();
            x
        });
        assert!(s == s.v_mezich() && s.cipu() >= 5, "{s:?}");
    }
    assert!(Spirograf::nahodny(|| 1.0) == Spirograf::nahodny(|| 1.0).v_mezich());
}

#[test]
fn spirograf_tuzkou_a_v_projektu() {
    use jadro::projekt::Projekt;
    use jadro::tvary::SPIROGRAFY;
    let druh = Druh::Spirograf(SPIROGRAFY[4].1);
    let mut o = Objekt::ze_zdroje("\"Spirograf\":{", Zdroj::Tvar { druh: Druh::Elipsa, sirka: 9.0, vyska: 9.0 }, Operace::Tuzka);
    o.stred = bod(100.0, 100.0);
    let mut p = Projekt::default();
    p.pridej(o.clone());
    assert!(p.do_json().contains("\"verze\":1"));
    o.uprav(Zdroj::Tvar { druh, sirka: 80.0, vyska: 80.0 });
    p.pridej(o);
    let text = p.do_json();
    assert!(text.contains("\"verze\":4"));
    assert!(Projekt::z_json(&text).unwrap() == p);
    // Tužka jede přesně po křivce, bez posunu ostří a jedním tahem.
    p.objekty.remove(0);
    p.material.tuzka = p.material.ryha;
    let cary = p.cary();
    let d = jadro::uloha::sestav(&cary, &p.material).unwrap();
    assert_eq!((d.len(), d[0].tahy.len()), (1, 1));
    let obrys = cary[0].1.obrys();
    assert!(d[0].tahy[0].osa.iter().all(|b| obrys.iter().any(|o| o.vzdalenost(*b) < 1e-9)));
}
