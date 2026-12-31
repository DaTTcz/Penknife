//! Hledání plotru a spojení přes Bluetooth ve Windows.

use std::io;
use std::net::TcpStream;
use std::os::windows::io::{FromRawSocket, OwnedSocket};

use windows_sys::Win32::Devices::Bluetooth::{
    AF_BTH, BLUETOOTH_DEVICE_INFO, BLUETOOTH_DEVICE_SEARCH_PARAMS, BLUETOOTH_FIND_RADIO_PARAMS, BTHPROTO_RFCOMM,
    BluetoothFindDeviceClose, BluetoothFindFirstDevice, BluetoothFindFirstRadio, BluetoothFindNextDevice,
    BluetoothFindRadioClose, SOCKADDR_BTH,
};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Networking::WinSock::{
    INVALID_SOCKET, SOCK_STREAM, WSADATA, WSAEACCES, WSAEADDRINUSE, WSAECONNREFUSED, WSAEHOSTDOWN, WSAEHOSTUNREACH,
    WSAENETUNREACH, WSAETIMEDOUT, WSAStartup, connect, socket,
};

use crate::bluetooth::{Adresa, KANAL, Nespojeno, Zarizeni};

/// Po 1,28 s, dohromady asi 10 s.
const DELKA_HLEDANI: u8 = 8;

fn ma_bluetooth() -> bool {
    let p = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
    let mut radio = std::ptr::null_mut();
    // SAFETY: parametry jsou platné, oba získané úchyty se hned zavřou.
    unsafe {
        let h = BluetoothFindFirstRadio(&p, &mut radio);
        if h.is_null() {
            return false;
        }
        BluetoothFindRadioClose(h);
        CloseHandle(radio);
    }
    true
}

pub fn zarizeni(hledat: bool) -> Result<Vec<Zarizeni>, String> {
    if !ma_bluetooth() {
        return Err(t!("Bluetooth je vypnutý, nebo ho počítač nemá.").into());
    }
    let p = BLUETOOTH_DEVICE_SEARCH_PARAMS {
        dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
        fReturnAuthenticated: 1,
        fReturnRemembered: 1,
        fReturnUnknown: hledat as _,
        fReturnConnected: 1,
        fIssueInquiry: hledat as _,
        cTimeoutMultiplier: if hledat { DELKA_HLEDANI } else { 0 },
        hRadio: std::ptr::null_mut(),
    };
    let mut nalezene = Vec::new();
    let mut i = BLUETOOTH_DEVICE_INFO { dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32, ..Default::default() };
    // SAFETY: velikosti struktur jsou vyplněné a hledání se na konci zavře.
    unsafe {
        let h = BluetoothFindFirstDevice(&p, &mut i);
        if h.is_null() {
            return Ok(nalezene);
        }
        loop {
            nalezene.push(zarizeni_z(&i));
            if BluetoothFindNextDevice(h, &mut i) == 0 {
                break;
            }
        }
        BluetoothFindDeviceClose(h);
    }
    Ok(nalezene)
}

fn zarizeni_z(i: &BLUETOOTH_DEVICE_INFO) -> Zarizeni {
    let n = i.szName.iter().position(|&z| z == 0).unwrap_or(i.szName.len());
    // SAFETY: adresa je v unii uložená jako číslo i jako bajty, oba pohledy jsou platné.
    let b = unsafe { i.Address.Anonymous.ullLong }.to_be_bytes();
    Zarizeni {
        nazev: String::from_utf16_lossy(&i.szName[..n]),
        adresa: Adresa([b[2], b[3], b[4], b[5], b[6], b[7]]),
        sparovane: i.fAuthenticated != 0,
    }
}

/// Čekání na spojení omezuje Windows samo a přerušit nejde.
pub fn pripoj(adresa: Adresa, _dal: &mut dyn FnMut() -> bool) -> Result<TcpStream, Nespojeno> {
    spoj(adresa).map_err(|e| Nespojeno {
        znovu: e.raw_os_error() != Some(WSAEACCES),
        popis: popis(e),
    })
}

fn popis(e: io::Error) -> String {
    match e.raw_os_error().unwrap_or(0) {
        WSAETIMEDOUT | WSAEHOSTDOWN | WSAEHOSTUNREACH => {
            t!("Plotr přes Bluetooth neodpovídá. Zkontroluj, že je zapnutý a není k němu připojený telefon. Když to nepomůže, vypni ho, zapni a zkus to znovu.").into()
        }
        WSAENETUNREACH => t!("Bluetooth je vypnutý, nebo ho počítač nemá.").into(),
        WSAECONNREFUSED | WSAEADDRINUSE => t!("Plotr spojení odmítl. Odpoj od něj jiný program nebo telefon. Když to nepomůže, vypni ho, zapni a zkus to znovu.").into(),
        WSAEACCES => t!("Plotr není spárovaný. Spáruj ho v Nastavení Windows, Bluetooth a zařízení.").into(),
        _ => t!("Spojení přes Bluetooth selhalo: {0}", e),
    }
}

fn spoj(adresa: Adresa) -> io::Result<TcpStream> {
    let a = adresa.0;
    let cil = SOCKADDR_BTH {
        addressFamily: AF_BTH,
        btAddr: u64::from_be_bytes([0, 0, a[0], a[1], a[2], a[3], a[4], a[5]]),
        port: KANAL as u32,
        ..Default::default()
    };
    // SAFETY: nový soket hned přebírá OwnedSocket, `cil` žije po celou dobu volání.
    unsafe {
        let mut w = WSADATA::default();
        let n = WSAStartup(0x0202, &mut w);
        if n != 0 {
            return Err(io::Error::from_raw_os_error(n));
        }
        let s = socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32);
        if s == INVALID_SOCKET {
            return Err(io::Error::last_os_error());
        }
        let s = OwnedSocket::from_raw_socket(s as _);
        use std::os::windows::io::AsRawSocket;
        if connect(s.as_raw_socket() as _, (&raw const cil).cast(), size_of::<SOCKADDR_BTH>() as i32) != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(TcpStream::from(s))
    }
}
