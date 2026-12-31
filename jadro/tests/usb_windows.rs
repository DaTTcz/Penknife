//! Odesílání ve Windows proti napodobenině plotru na pojmenované rouře.

#![cfg(windows)]

use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use std::ptr::null;
use std::thread;
use std::time::{Duration, Instant};

use jadro::pripojeni::Stroj;
use jadro::usb::{Plotr, bloky};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
use windows_sys::Win32::System::Pipes::{CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT};

fn dvojice(jmeno: &str) -> (Plotr, File) {
    let cesta = format!(r"\\.\pipe\penknife-{jmeno}-{}", std::process::id());
    let w: Vec<u16> = cesta.encode_utf16().chain([0]).collect();
    // SAFETY: jméno končí nulou, výsledek se kontroluje a vlastní ho jen vrácený File.
    let stroj = unsafe {
        let h = CreateNamedPipeW(w.as_ptr(), PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, 1, 1024, 1024, 0, null());
        assert_ne!(h, INVALID_HANDLE_VALUE);
        File::from_raw_handle(h)
    };
    let mut p = Plotr::otevri(&cesta).unwrap();
    p.cekani_na_odpoved = Duration::from_millis(500);
    p.cekani_na_zapis = Duration::from_millis(800);
    (p, stroj)
}

fn prikazy(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("PD{i},{i}")).collect()
}

#[test]
fn cela_uloha_projde_i_dvakrat_a_pomalu() {
    let (mut p, mut stroj) = dvojice("cela");
    let ukol = prikazy(3_000);
    let ceho = bloky(&ukol).concat();
    let n = ceho.len();
    let s = thread::spawn(move || {
        let mut vse = Vec::new();
        for _ in 0..2 {
            let mut b = [0; 23];
            stroj.read_exact(&mut b).unwrap();
            assert_eq!(&b, b"setmat:1;JS12192,12192;");
            stroj.write_all(b"TB42:LOADSUCCESS;").unwrap();
            let mut u = vec![0; n];
            for kus in u.chunks_mut(4_000) {
                stroj.read_exact(kus).unwrap();
                // Delší než jedno čekání na zápis, ať se pokračuje v rozběhnutém.
                thread::sleep(Duration::from_millis(150));
            }
            vse.push(u);
        }
        vse
    });
    for _ in 0..2 {
        p.priprav().unwrap();
        p.posli(&ukol, &mut |_, _| true).unwrap();
    }
    for u in s.join().unwrap() {
        assert!(u == ceho);
    }
}

#[test]
fn bez_odpovedi_se_nereze_a_stara_neplati() {
    let (mut p, _stroj) = dvojice("ticho");
    assert!(p.priprav().unwrap_err().contains("neodpověděl"));

    let (mut p, mut stroj) = dvojice("stara");
    stroj.write_all(b"TB42:LOADSUCCESS;").unwrap();
    assert!(p.priprav().is_err());
}

#[test]
fn zaseknuty_plotr_i_preruseni() {
    let (mut p, _stroj) = dvojice("plna");
    assert!(p.posli(&prikazy(200_000), &mut |_, _| true).unwrap_err().contains("přestal přijímat"));

    let (mut p, mut stroj) = dvojice("konec");
    let s = thread::spawn(move || {
        let mut vse = Vec::new();
        let _ = stroj.read_to_end(&mut vse);
        String::from_utf8(vse).unwrap()
    });
    assert!(p.posli(&prikazy(100), &mut |o, _| o < 200).unwrap_err().contains("Přerušeno"));
    drop(p);
    let vse = s.join().unwrap();
    assert!(vse.len() < 300 && vse.ends_with(";PU0,0;SP2;PU0,0;PG;"), "{vse}");

    let (mut p, _stroj) = dvojice("stop");
    p.cekani_na_zapis = Duration::from_secs(30);
    p.cekani_po_zastaveni = Duration::from_secs(1);
    let od = Instant::now();
    let e = p.posli(&prikazy(200_000), &mut |_, _| od.elapsed() < Duration::from_millis(1500)).unwrap_err();
    assert!(e.contains("Přerušeno") && od.elapsed() < Duration::from_secs(10), "{e}");

    let (mut p, stroj) = dvojice("odpojeny");
    drop(stroj);
    assert!(p.posli(&prikazy(100), &mut |_, _| true).is_err());
}

#[test]
fn bez_plotru_srozumitelna_chyba() {
    // Na počítači s připojeným plotrem se otevře, a to je taky v pořádku.
    if let Err(e) = Plotr::otevri("") {
        assert!(e.to_lowercase().contains("plotr"), "{e}");
    }
}
