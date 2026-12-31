//! Odesílání proti napodobenině plotru.

#![cfg(unix)]

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

use jadro::pripojeni::Stroj;
use jadro::usb::{Plotr, bloky};

fn dvojice() -> (Plotr, UnixStream) {
    let (a, b) = UnixStream::pair().unwrap();
    a.set_nonblocking(true).unwrap();
    let mut p = Plotr::ze_souboru(File::from(OwnedFd::from(a)));
    p.cekani_na_odpoved = Duration::from_millis(300);
    p.cekani_na_zapis = Duration::from_millis(500);
    (p, b)
}

fn prikazy(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("PD{i},{i}")).collect()
}

#[test]
fn bloky_po_64_a_cele_prikazy() {
    let p = prikazy(500);
    let b = bloky(&p);
    assert!(b.iter().all(|b| b.len() <= 64 && b.ends_with(b";")));
    let ceho: String = p.iter().map(|p| format!("{p};")).collect();
    assert_eq!(b.concat(), ceho.as_bytes());
}

#[test]
fn cela_uloha_projde_i_dvakrat_a_pomalu() {
    let (mut p, mut stroj) = dvojice();
    // Dost dat na to, aby se zaplnila vyrovnávací paměť a plotr brzdil.
    let ukol = prikazy(60_000);
    let ceho: Vec<u8> = bloky(&ukol).concat();
    let n = ceho.len();
    let s = thread::spawn(move || {
        let mut vse = Vec::new();
        for _ in 0..2 {
            let mut b = [0; 23];
            stroj.read_exact(&mut b).unwrap();
            assert_eq!(&b, b"setmat:1;JS12192,12192;");
            stroj.write_all(b"TB42:LOADSUCCESS;").unwrap();
            let mut u = vec![0; n];
            for kus in u.chunks_mut(20_000) {
                stroj.read_exact(kus).unwrap();
                thread::sleep(Duration::from_millis(5));
            }
            vse.push(u);
        }
        vse
    });
    for _ in 0..2 {
        p.priprav().unwrap();
        let mut posledni = 0;
        p.posli(&ukol, &mut |o, _| {
            posledni = o;
            true
        })
        .unwrap();
        assert_eq!(posledni, n);
    }
    for u in s.join().unwrap() {
        assert!(u == ceho);
    }
}

#[test]
fn bez_pripravenosti_se_nereze() {
    let (mut p, _stroj) = dvojice();
    assert!(p.priprav().unwrap_err().contains("neodpověděl"));

    let (mut p, mut stroj) = dvojice();
    // Stará odpověď ve frontě se nesmí počítat.
    stroj.write_all(b"TB42:LOADSUCCESS;").unwrap();
    assert!(p.priprav().is_err());

    let (mut p, mut stroj) = dvojice();
    let s = thread::spawn(move || {
        stroj.read_exact(&mut [0; 23]).unwrap();
        stroj.write_all(b"TB42:BUSY;").unwrap();
        stroj
    });
    assert!(p.priprav().unwrap_err().contains("BUSY"));
    s.join().unwrap();
}

#[test]
fn zaseknuty_plotr_i_preruseni() {
    let (mut p, _stroj) = dvojice();
    assert!(p.posli(&prikazy(200_000), &mut |_, _| true).unwrap_err().contains("přestal přijímat"));

    // Po přerušení zvedne nůž a odjede na počátek.
    let (mut p, mut stroj) = dvojice();
    assert!(p.posli(&prikazy(100), &mut |o, _| o < 200).unwrap_err().contains("Přerušeno"));
    drop(p);
    let mut vse = String::new();
    stroj.read_to_string(&mut vse).unwrap();
    assert!(vse.len() < 300 && vse.ends_with(";PU0,0;SP2;PU0,0;PG;"), "{vse}");

    // Přerušit jde i plotr, který nic nepřijímá.
    let (mut p, _stroj) = dvojice();
    p.cekani_na_zapis = Duration::from_secs(30);
    p.cekani_po_zastaveni = Duration::from_secs(1);
    let od = std::time::Instant::now();
    let e = p.posli(&prikazy(200_000), &mut |_, _| od.elapsed() < Duration::from_millis(1500)).unwrap_err();
    assert!(e.contains("Přerušeno") && od.elapsed() < Duration::from_secs(10), "{e}");

    let (mut p, stroj) = dvojice();
    drop(stroj);
    assert!(p.posli(&prikazy(100), &mut |_, _| true).is_err());
}

#[test]
fn odesilani_na_pozadi_ceka_na_potvrzeni_i_vymenu() {
    use jadro::odesilani::{Odesilani, Stav};
    use jadro::operace::Operace;
    use jadro::uloha::Davka;

    let (p, mut stroj) = dvojice();
    let davka = |op| Davka { operace: vec![op], tahy: vec![], prikazy: prikazy(20) };
    let s = thread::spawn(move || {
        let (mut vse, mut b) = (Vec::new(), [0; 4096]);
        while let Ok(n @ 1..) = stroj.read(&mut b) {
            vse.extend_from_slice(&b[..n]);
            if vse.ends_with(b"JS12192,12192;") {
                stroj.write_all(b"TB42:LOADSUCCESS;").unwrap();
            }
        }
        String::from_utf8(vse).unwrap()
    });
    let mut o = Odesilani::spust(move |_| Ok(Box::new(p) as _), vec![davka(Operace::Tuzka), davka(Operace::Ryha)], 1, || {});
    let cekej = |o: &mut Odesilani, co: &dyn Fn(&Stav) -> bool| {
        for _ in 0..500 {
            o.aktualizuj();
            if co(&o.stav) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("stav {:?}", o.stav);
    };
    cekej(&mut o, &|s| matches!(s, Stav::Potvrzeni { .. }));
    o.pokracuj();
    cekej(&mut o, &|s| *s == Stav::Vymena { nastroj: Operace::Ryha });
    assert_eq!((o.cast, o.casti), (2, 2));
    o.pokracuj();
    cekej(&mut o, &|s| matches!(s, Stav::Potvrzeni { .. }));
    assert!(!o.zacalo);
    // Zrušení před potvrzením druhé části: do plotru se z ní nedostane nic.
    o.zastav();
    cekej(&mut o, &|s| matches!(s, Stav::Chyba(_)));
    let vse = s.join().unwrap();
    assert_eq!(vse.matches("PD0,0;").count(), 1, "{vse}");
    assert_eq!(vse.matches("setmat").count(), 2);
}

#[test]
fn druha_cast_jde_zkusit_znovu_bez_prvni() {
    use jadro::odesilani::{Odesilani, Stav};
    use jadro::operace::Operace;
    use jadro::uloha::Davka;

    let davka = |op| Davka { operace: vec![op], tahy: vec![], prikazy: prikazy(20) };
    let davky = vec![davka(Operace::Tuzka), davka(Operace::Ryha)];
    let (p, stroj) = dvojice();
    let mut o = Odesilani::spust(move |_| Ok(Box::new(p) as _), davky.clone(), 2, || {});
    // Plotr se vypnul dřív, než odpověděl.
    drop(stroj);
    while !o.skoncilo() {
        thread::sleep(Duration::from_millis(10));
        o.aktualizuj();
    }
    assert!(matches!(o.stav, Stav::Chyba(_)) && !o.zacalo, "{:?}", o.stav);
    assert_eq!((o.cast, o.casti), (2, 2));

    // Zrušení přeruší i připojování.
    let otevri = |dal: &mut dyn FnMut() -> bool| {
        while dal() {
            thread::sleep(Duration::from_millis(5));
        }
        Err("konec".into())
    };
    let mut o = Odesilani::spust(otevri, davky, 1, || {});
    o.zastav();
    while !o.skoncilo() {
        thread::sleep(Duration::from_millis(10));
        o.aktualizuj();
    }
    assert_eq!(o.stav, Stav::Chyba("konec".into()));
}

#[test]
fn zastaveni_pri_plne_pameti_zvedne_nuz() {
    let (mut p, mut stroj) = dvojice();
    p.cekani_na_zapis = Duration::from_secs(30);
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let s = stop.clone();
    let t = thread::spawn(move || p.posli(&prikazy(200_000), &mut |_, _| !s.load(std::sync::atomic::Ordering::Relaxed)));
    // Plotr nic nebere, paměť se zaplní a teprve pak přijde zastavení.
    thread::sleep(Duration::from_millis(500));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    thread::sleep(Duration::from_millis(500));
    let mut vse = String::new();
    stroj.read_to_string(&mut vse).unwrap();
    assert!(t.join().unwrap().unwrap_err().contains("vrátí se na počátek"));
    assert!(vse.ends_with(";PU0,0;SP2;PU0,0;PG;"), "{}", &vse[vse.len() - 60..]);
    assert!(vse.len() < 1_000_000);
}

#[test]
fn pujcene_spojeni_se_po_uloze_vrati_a_po_chybe_ne() {
    use jadro::pripojeni::Pujceny;
    use std::sync::mpsc::channel;

    let (p, mut stroj) = dvojice();
    let s = thread::spawn(move || {
        let (mut vse, mut b) = (Vec::new(), [0; 4096]);
        // Na druhý dotaz už neodpoví.
        while !vse.ends_with(b"JS12192,12192;") {
            let n = stroj.read(&mut b).unwrap();
            vse.extend_from_slice(&b[..n]);
        }
        stroj.write_all(b"TB42:LOADSUCCESS;").unwrap();
        stroj
    });
    let (zpet, prijem) = channel();
    let mut u = Pujceny::novy(Box::new(p), zpet.clone());
    u.priprav().unwrap();
    assert!(prijem.try_recv().is_err());
    drop(u);
    let mut p = prijem.try_recv().expect("spojení se má vrátit");
    let stroj = s.join().unwrap();
    assert!(p.zije());
    let mut u = Pujceny::novy(p, zpet.clone());
    assert!(u.priprav().is_err());
    drop(u);
    assert!(prijem.try_recv().is_err());
    drop(stroj);

    let (mut p, stroj) = dvojice();
    assert!(p.zije());
    drop(stroj);
    assert!(!p.zije());
}
