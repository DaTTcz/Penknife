//! Uspořádání na podložku a vyplnění kopiemi.

use std::time::{Duration, Instant};

use jadro::PODLOZKA_MM;
use jadro::geometrie::{Bod, Mez, Tvar, bod};
use jadro::operace::Operace;
use jadro::projekt::{Objekt, Zdroj};
use jadro::skladani::{Otaceni, Prubeh, Volby, usporadej, usporadej_na_vic, vypln};
use jadro::text::Text;
use jadro::tvary::Druh;

fn tvar(druh: Druh, sirka: f64, vyska: f64, stred: Bod) -> Objekt {
    let mut o = Objekt::ze_zdroje("Tvar", Zdroj::Tvar { druh, sirka, vyska }, Operace::Rez);
    o.stred = stred;
    o
}

fn obdelnik(w: f64, h: f64, s: Bod) -> Objekt {
    tvar(Druh::Obdelnik { zaobleni: 0.0 }, w, h, s)
}

/// Nejmenší vzdálenost obrysů, 0 i při překrytí.
fn vzdalenost(a: &[Tvar], b: &[Tvar]) -> f64 {
    let uvnitr = |a: &[Tvar], b: &[Tvar]| a.iter().any(|t| b.iter().any(|v| v.uzavreny && v.obsahuje(t.body[0])));
    if uvnitr(a, b) || uvnitr(b, a) {
        return 0.0;
    }
    let useky = |t: &[Tvar]| t.iter().flat_map(|t| t.obrys().windows(2).map(|u| (u[0], u[1])).collect::<Vec<_>>()).collect::<Vec<_>>();
    let (a, b) = (useky(a), useky(b));
    let bod_usek = |p: Bod, u: (Bod, Bod)| p.na_usecce(u.0, u.1).vzdalenost(p);
    let mut d = f64::MAX;
    for &u in &a {
        for &v in &b {
            d = d.min(bod_usek(u.0, v)).min(bod_usek(u.1, v)).min(bod_usek(v.0, u)).min(bod_usek(v.1, u));
        }
    }
    d
}

fn zkontroluj(skupiny: &[Vec<Objekt>], v: Volby) {
    let t: Vec<Vec<Tvar>> = skupiny.iter().map(|s| s.iter().flat_map(|o| o.tvary()).map(|t| t.1).collect()).collect();
    for (i, a) in t.iter().enumerate() {
        let m = Mez::z(a.iter().flat_map(|t| t.body.iter().copied())).unwrap();
        let k = v.okraj - 0.03;
        assert!(m.od.x >= k && m.od.y >= k && m.kam.x <= PODLOZKA_MM - k && m.kam.y <= PODLOZKA_MM - k, "{i}: {m:?}");
        for (j, b) in t[..i].iter().enumerate() {
            let d = vzdalenost(a, b);
            assert!(d >= v.mezera - 0.06 && d > 0.0, "{i} a {j}: {d}");
        }
    }
}

const LIMIT: Duration = Duration::from_secs(3);

#[test]
fn ctverce_vyplni_mrizku() {
    let v = Volby { mezera: 2.0, okraj: 5.0, otaceni: Otaceni::Ctvrt };
    let k = vypln(&[obdelnik(40.0, 40.0, bod(100.0, 100.0))], &[], v, LIMIT, &Prubeh::default()).unwrap();
    // 7 × 40 + 6 × 2 = 292 z 294,8 mm.
    assert_eq!(k.len(), 49);
    zkontroluj(&k, v);
    // Těsně na doraz: 294,8 = 24 × 10,4 + 23 × 1,965.
    let v = Volby { mezera: 1.96, otaceni: Otaceni::Ne, ..v };
    assert_eq!(vypln(&[obdelnik(10.4, 60.0, bod(50.0, 50.0))], &[], v, LIMIT, &Prubeh::default()).unwrap().len(), 24 * 4);
    // Kombinací obou natočení se jich vejde víc.
    let v = Volby { otaceni: Otaceni::Ctvrt, ..v };
    let k = vypln(&[obdelnik(10.4, 60.0, bod(50.0, 50.0))], &[], v, LIMIT, &Prubeh::default()).unwrap();
    assert!(k.len() >= 100, "{}", k.len());
    zkontroluj(&k, v);
    let nic = vypln(&[obdelnik(300.0, 60.0, bod(150.0, 50.0))], &[], v, LIMIT, &Prubeh::default()).unwrap();
    assert!(nic.is_empty());
}

#[test]
fn trojuhelniky_do_sebe_zapadnou() {
    let vzor = [tvar(Druh::Mnohouhelnik { stran: 3 }, 40.0, 35.0, bod(100.0, 100.0))];
    let v = Volby::default();
    let rovne = vypln(&vzor, &[], Volby { otaceni: Otaceni::Ne, ..v }, LIMIT, &Prubeh::default()).unwrap();
    let otocene = vypln(&vzor, &[], v, LIMIT, &Prubeh::default()).unwrap();
    zkontroluj(&rovne, v);
    zkontroluj(&otocene, v);
    assert!(rovne.len() >= 49 && otocene.len() >= 84, "{} a {}", rovne.len(), otocene.len());
}

#[test]
fn kolem_pevnych_objektu() {
    let v = Volby::default();
    let pevne = vec![obdelnik(150.0, 150.0, bod(152.0, 152.0))];
    let k = vypln(&[tvar(Druh::Elipsa, 30.0, 30.0, bod(20.0, 20.0))], &pevne, v, LIMIT, &Prubeh::default()).unwrap();
    assert!(k.len() > 50, "{}", k.len());
    let mut vse = k;
    vse.push(pevne);
    zkontroluj(&vse, v);
}

#[test]
fn usporadani_drzi_celky_pohromade() {
    let v = Volby { otaceni: Otaceni::Libovolne, ..Volby::default() };
    // Kartička s ohybem a výřezem, k tomu přes sebe naházené tvary.
    let mut ohyb = tvar(Druh::Cara, 80.0, 0.0, bod(200.0, 200.0));
    ohyb.nastav_operaci(Some(Operace::Ryha));
    let mut o = vec![obdelnik(80.0, 50.0, bod(200.0, 200.0)), ohyb, tvar(Druh::Elipsa, 10.0, 10.0, bod(190.0, 190.0))];
    for i in 0..12 {
        o.push(tvar(Druh::Hvezda { cipu: 5, vnitrni: 0.4 }, 40.0, 40.0, bod(60.0 + i as f64, 60.0)));
    }
    o.push(Objekt::ze_zdroje("Text", Zdroj::Text(Text { text: "Ahoj".into(), ..Text::default() }), Operace::Rez));
    let pr = Prubeh::default();
    let od = Instant::now();
    let (vejde, nevejde) = usporadej(&o, &[], v, Duration::from_secs(2), &pr).unwrap();
    assert!(od.elapsed() < Duration::from_secs(20));
    assert!(nevejde.is_empty() && vejde.len() == o.len());
    // Kartička, ohyb a kruh mají vůči sobě stejnou polohu.
    let najdi = |i: usize| vejde.iter().find(|n| n.cary == o[i].cary).unwrap();
    let (k, r, e) = (najdi(0), najdi(1), najdi(2));
    assert!(k.stred.vzdalenost(r.stred) < 1e-6);
    assert!((k.stred.vzdalenost(e.stred) - 200f64.sqrt()).abs() < 1e-6);
    let mut skupiny = vec![vec![k.clone(), r.clone(), e.clone()]];
    skupiny.extend(vejde.iter().filter(|n| ![k, r, e].iter().any(|m| m.cary == n.cary && m.stred == n.stred)).map(|n| vec![n.clone()]));
    assert_eq!(skupiny.len(), 14);
    zkontroluj(&skupiny, v);
}

#[test]
fn co_se_nevejde_a_zruseni() {
    let v = Volby::default();
    let o: Vec<Objekt> = (0..6).map(|i| obdelnik(140.0, 140.0, bod(80.0 + i as f64 * 30.0, 80.0))).collect();
    let (vejde, nevejde) = usporadej(&o, &[], v, LIMIT, &Prubeh::default()).unwrap();
    assert_eq!((vejde.len(), nevejde.len()), (4, 2));
    zkontroluj(&vejde.into_iter().map(|o| vec![o]).collect::<Vec<_>>(), v);
    let pr = Prubeh::default();
    pr.zrusit.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(usporadej(&o, &[], v, LIMIT, &pr).is_none() && vypln(&o[..1], &[], v, LIMIT, &pr).is_none());
}

#[test]
fn zbytek_jde_na_dalsi_podlozky() {
    // Na podložku se vejdou čtyři, deset jich potřebuje tři.
    let mut o: Vec<Objekt> = (0..10).map(|i| obdelnik(140.0, 140.0, bod(80.0 + 200.0 * i as f64, 80.0))).collect();
    o.iter_mut().enumerate().for_each(|(i, o)| o.id = i as u64 + 1);
    let v = Volby { otaceni: Otaceni::Ne, ..Default::default() };
    let limit = Duration::from_millis(300);
    let (p, zbytek) = usporadej_na_vic(&o, &[], v, limit, 20, &Prubeh::default()).unwrap();
    assert_eq!((p.iter().map(Vec::len).collect::<Vec<_>>(), zbytek.len()), (vec![4, 4, 2], 0));
    let mut ids: Vec<u64> = p.iter().flatten().map(|o| o.id).collect();
    ids.sort();
    assert_eq!(ids, (1..=10).collect::<Vec<_>>());
    let (p, zbytek) = usporadej_na_vic(&o, &[], v, limit, 2, &Prubeh::default()).unwrap();
    assert_eq!((p.len(), zbytek.len()), (2, 2));
    // Plná první podložka nevadí, moc velký kus nikam nejde a "stačí" platí i pro další podložky.
    let pr = Prubeh::default();
    pr.dost.store(true, std::sync::atomic::Ordering::Relaxed);
    let plna = [obdelnik(300.0, 300.0, bod(152.0, 152.0))];
    o.push(obdelnik(400.0, 400.0, bod(3000.0, 0.0)));
    let (p, zbytek) = usporadej_na_vic(&o, &plna, v, limit, 20, &pr).unwrap();
    assert_eq!((p.iter().map(Vec::len).collect::<Vec<_>>(), zbytek.len()), (vec![0, 4, 4, 2], 1));
}

#[test]
fn spirograf_se_sklada_jako_plny() {
    use jadro::tvary::SPIROGRAFY;
    let mut o = vec![tvar(Druh::Spirograf(SPIROGRAFY[5].1), 120.0, 120.0, bod(100.0, 100.0))];
    o.extend((0..30).map(|i| tvar(Druh::Elipsa, 8.0, 8.0, bod(400.0 + 10.0 * i as f64, 100.0))));
    let od = Instant::now();
    let (vejde, zbytek) = usporadej(&o, &[], Volby::default(), Duration::from_secs(1), &Prubeh::default()).unwrap();
    assert!(od.elapsed() < Duration::from_secs(15), "{:?}", od.elapsed());
    assert_eq!((vejde.len(), zbytek.len()), (31, 0));
    // Kolečka nesmí skončit v oku uprostřed, tužka by přes ně nejela, ale nůž kolem spirografu ano.
    let (velky, mala): (Vec<_>, Vec<_>) = vejde.iter().partition(|o| o.velikost().0 > 100.0);
    assert!(mala.iter().all(|m| m.stred.vzdalenost(velky[0].stred) > 50.0));
}
