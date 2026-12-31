//! Odesílání přes Bluetooth proti napodobenině plotru. Běží i ve Windows.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use jadro::bluetooth::{Plotr, bloky};
use jadro::pripojeni::Stroj;
use jadro::uloha::{self, Material};
use serde_json::Value;

/// Napodobenina: `odpoved(pořadí, zpráva)` vrací, co plotr odpoví. Výsledek jsou všechny přijaté zprávy.
fn stroj(mut odpoved: impl FnMut(usize, &Value) -> Option<String> + Send + 'static) -> (Plotr, JoinHandle<Vec<Value>>) {
    let p = TcpListener::bind("127.0.0.1:0").unwrap();
    let linka = TcpStream::connect(p.local_addr().unwrap()).unwrap();
    let (mut s, _) = p.accept().unwrap();
    let t = thread::spawn(move || {
        let mut vse = Vec::new();
        for (i, radek) in BufReader::new(s.try_clone().unwrap()).lines().enumerate() {
            let Ok(radek) = radek else { break };
            let v: Value = serde_json::Deserializer::from_str(&radek).into_iter().next().unwrap().unwrap();
            let o = odpoved(i, &v);
            vse.push(v);
            match o {
                Some(o) if o.is_empty() => break, // odpojí se
                Some(o) if write!(s, "{o}\r\n").is_err() => break,
                _ => {}
            }
        }
        vse
    });
    let mut plotr = Plotr::z_linky(linka).unwrap();
    plotr.cekani_na_odpoved = Duration::from_millis(500);
    plotr.cekani_na_potvrzeni = Duration::from_millis(800);
    plotr.cekani_po_zastaveni = Duration::from_millis(800);
    (plotr, t)
}

fn ano(v: &Value) -> Option<String> {
    Some(format!(r#"{{"type":{},"success":true,"cseq":{}}}"#, v["type"], v["cseq"]))
}

fn prikazy(n: usize) -> Vec<String> {
    let telo = (0..n).map(|i| format!("PD{i},{i}"));
    ["IN", "SP2", "FS300", "VS100"].map(String::from).into_iter().chain(telo).chain(uloha::KONEC.map(String::from)).collect()
}

fn data(vse: &[Value], typ: &str) -> Vec<String> {
    vse.iter().filter(|v| v["type"] == typ).map(|v| v["data"].as_str().unwrap().to_string()).collect()
}

#[test]
fn cela_uloha_ma_spravne_poradi() {
    let (mut p, t) = stroj(|_, v| ano(v));
    p.priprav().unwrap();
    p.posli(&prikazy(100), &mut |_, _| true).unwrap();
    p.priprav().unwrap();
    p.posli(&prikazy(1), &mut |_, _| true).unwrap();
    drop(p);
    let vse = t.join().unwrap();
    let typy: Vec<&str> = vse.iter().map(|v| v["type"].as_str().unwrap()).collect();
    let c = "pltCommand";
    let f = "pltFile";
    assert_eq!(typy, ["handshake", "query", c, c, f, f, f, f, c, "query", c, c, f, c, "bye"]);
    assert!(vse.iter().enumerate().all(|(i, v)| v["cseq"] == i));
    assert_eq!(data(&vse[..9], c), ["SP2;FS300;", "JS12192,12192;", "TB66;"]);
    let d = data(&vse[..9], f).concat();
    assert!(d.starts_with("SP2;FS300;VS100;PD0,0;PD1,1;") && d.ends_with(";PD99,99;PU0,0;SP2;PU0,0"), "{d}");
    assert!(!d.contains("IN") && !d.contains("PG") && !d.contains(";;"));
    assert!(vse[4..8].iter().enumerate().all(|(i, v)| v["index"] == i && v["total"] == 4));
}

#[test]
fn spatny_soucet_se_opakuje_mlceni_ne() {
    let mut odmitnuto = false;
    let (mut p, t) = stroj(move |_, v| {
        if v["type"] == "pltFile" && !odmitnuto {
            odmitnuto = true;
            return Some(r#"{"type":"crc"}"#.into());
        }
        // Před každou odpovědí jedna opožděná, ta nic nepotvrzuje.
        Some(format!("{{\"type\":\"x\",\"success\":false,\"cseq\":9999}}\r\nsmeti\r\n{}", ano(v)?))
    });
    p.priprav().unwrap();
    p.posli(&prikazy(1), &mut |_, _| true).unwrap();
    drop(p);
    assert_eq!(data(&t.join().unwrap(), "pltFile").len(), 2);

    let (mut p, t) = stroj(|_, v| if v["index"] == 1 { None } else { ano(v) });
    p.priprav().unwrap();
    let e = p.posli(&prikazy(100), &mut |_, _| true).unwrap_err();
    assert!(e.contains("neodpověděl") && e.contains("vypni ho"), "{e}");
    drop(p);
    assert_eq!(data(&t.join().unwrap(), "pltFile").len(), 2);
}

#[test]
fn bez_odpovedi_nebo_po_odmitnuti_se_nereze() {
    let (mut p, t) = stroj(|_, _| None);
    assert!(p.priprav().unwrap_err().contains("Nic se neřeže"));
    drop(p);
    assert_eq!(t.join().unwrap().len(), 1);

    let ne = r#"{"type":"pltCommand","success":false}"#;
    let (mut p, t) = stroj(move |_, v| if v["data"] == "JS12192,12192;" { Some(ne.into()) } else { ano(v) });
    p.priprav().unwrap();
    assert!(p.posli(&prikazy(1), &mut |_, _| true).unwrap_err().contains("odmítl"));
    drop(p);
    assert!(data(&t.join().unwrap(), "pltFile").is_empty());

    let (mut p, _t) = stroj(|_, v| if v["type"] == "pltFile" { Some(String::new()) } else { ano(v) });
    p.priprav().unwrap();
    assert!(p.posli(&prikazy(100), &mut |_, _| true).unwrap_err().contains("přerušilo"));
}

#[test]
fn zastaveni_dokonci_kus_a_zvedne_nuz() {
    // Plotr má plnou paměť a každý kus potvrdí až za 300 ms.
    let (mut p, t) = stroj(|_, v| {
        if v["type"] == "pltFile" {
            thread::sleep(Duration::from_millis(300));
        }
        ano(v)
    });
    p.priprav().unwrap();
    // Zastaví se uprostřed druhého kusu.
    let mut od = None;
    let e = p
        .posli(&prikazy(1000), &mut |odeslano, _| {
            odeslano == 0 || od.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(100)
        })
        .unwrap_err();
    assert_eq!(e, jadro::usb::preruseno());
    drop(p);
    let vse = t.join().unwrap();
    let f = data(&vse, "pltFile");
    assert_eq!(f.len(), 3, "{f:?}");
    assert_eq!(f[2], ";PU0,0;SP2;PU0,0");
    assert_eq!(data(&vse, "pltCommand").last().unwrap(), "TB66;");
}

#[test]
fn zkouska_bt_se_vejde_na_papirek() {
    let [a, b] = uloha::zkouska_bt(&Material::default()).unwrap();
    for d in [&a, &b] {
        assert!(d.tahy.iter().flat_map(|t| &t.osa).all(|p| p.x <= 95.0 && p.y <= 95.0));
    }
    let h = a.hpgl();
    let poradi: Vec<&str> = h.lines().filter(|r| ["SP", "FS", "VS"].iter().any(|z| r.starts_with(z))).collect();
    assert_eq!(poradi, ["SP2;", "FS300;", "VS100;", "SP1;", "FS180;", "VS20;", "VS200;", "SP2;"]);
    assert!(!b.hpgl().contains("SP1") && bloky(&b.prikazy).len() > 100);
}
