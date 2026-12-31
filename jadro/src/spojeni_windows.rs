//! Spojení přes ovladač USB tiskáren ve Windows (`usbprint.sys`).
//!
//! Plotr se hlásí jako tiskárna, takže stačí ovladač, který má Windows v sobě.
//! Rozhraní zařízení se otevře jako soubor. Čtení i zápis běží na pozadí
//! (overlapped), protože plotr brzdí příjem dat a okno se nesmí zaseknout.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_IO_PENDING, ERROR_SHARING_VIOLATION, HANDLE,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OVERLAPPED, ReadFile, WriteFile};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows_sys::core::GUID;

use crate::usb::Nalezeny;

/// GUID_DEVINTERFACE_USBPRINT
const USB_TISKARNY: GUID = GUID::from_u128(0x28d78fad_5a12_11d1_ae5b_0000f803a8c2);
const PLOTR: &str = "vid_045b&pid_5310";

/// Jedno čtení nebo zápis, který Windows dělají na pozadí.
struct Prenos {
    udalost: HANDLE,
    /// Obojí musí zůstat na stejném místě v paměti, dokud přenos běží.
    popis: Box<OVERLAPPED>,
    data: Vec<u8>,
    bezi: bool,
}

// SAFETY: události i OVERLAPPED jde používat z kteréhokoli vlákna, jen ne souběžně,
// a to hlídá `&mut self`.
unsafe impl Send for Prenos {}

impl Prenos {
    fn novy() -> io::Result<Prenos> {
        // SAFETY: všechny parametry jsou nepovinné, výsledek se kontroluje.
        let udalost = unsafe { CreateEventW(null(), 1, 0, null()) };
        if udalost.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Prenos { udalost, popis: Box::default(), data: Vec::new(), bezi: false })
    }

    /// Spustí přenos `data`, pokud už neběží, a počká na něj nejvýš `doba`.
    /// `None` = ještě neskončil a příští volání na něj čeká dál.
    fn krok(&mut self, soubor: &File, cteni: bool, data: impl FnOnce() -> Vec<u8>, doba: Duration) -> io::Result<Option<usize>> {
        let h = soubor.as_raw_handle();
        if !self.bezi {
            self.data = data();
            *self.popis = OVERLAPPED { hEvent: self.udalost, ..Default::default() };
            let n = self.data.len() as u32;
            // SAFETY: `data` i `popis` jsou na haldě a do konce přenosu se nemění,
            // o to se stará `bezi` a `ukonci`.
            let hotovo = unsafe {
                if cteni {
                    ReadFile(h, self.data.as_mut_ptr(), n, null_mut(), &mut *self.popis)
                } else {
                    WriteFile(h, self.data.as_ptr(), n, null_mut(), &mut *self.popis)
                }
            };
            if hotovo == 0 {
                let e = io::Error::last_os_error();
                if e.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                    return Err(e);
                }
            }
            self.bezi = true;
        }
        // SAFETY: událost je platná, dokud žije `self`.
        match unsafe { WaitForSingleObject(self.udalost, doba.as_millis().min(60_000) as u32) } {
            WAIT_OBJECT_0 => {}
            WAIT_TIMEOUT => return Ok(None),
            _ => return Err(io::Error::last_os_error()),
        }
        self.bezi = false;
        let mut n = 0;
        // SAFETY: přenos skončil, `popis` patří k tomuto souboru.
        if unsafe { GetOverlappedResult(h, &*self.popis, &mut n, 0) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Some(n as usize))
    }

    /// Zruší běžící přenos a počká, až Windows přestanou sahat do paměti.
    fn ukonci(&mut self, soubor: &File) {
        if self.bezi {
            let (h, mut n) = (soubor.as_raw_handle(), 0);
            // SAFETY: `popis` patří k běžícímu přenosu na tomto souboru.
            unsafe {
                CancelIoEx(h, &*self.popis);
                GetOverlappedResult(h, &*self.popis, &mut n, 1);
            }
            self.bezi = false;
        }
    }
}

impl Drop for Prenos {
    fn drop(&mut self) {
        // SAFETY: událost vytvořil `novy` a nikdo jiný ji nezavírá.
        unsafe { CloseHandle(self.udalost) };
    }
}

pub struct Spojeni {
    cesta: String,
    soubor: File,
    cteni: Prenos,
    zapis: Prenos,
}

impl Spojeni {
    pub fn otevri(cesta: &str) -> Result<Spojeni, String> {
        let soubor = OpenOptions::new().read(true).write(true).custom_flags(FILE_FLAG_OVERLAPPED).open(cesta).map_err(
            |e| match e.raw_os_error().map(|k| k as u32) {
                Some(ERROR_FILE_NOT_FOUND) => t!("Plotr se odpojil. Zapoj ho a zkus to znovu.").to_string(),
                Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION) => {
                    t!("Plotr používá jiný program. Zavři ExactCut a zkus to znovu.").to_string()
                }
                _ => t!("Plotr nejde otevřít: {0}", e),
            },
        )?;
        let prenos = || Prenos::novy().map_err(|e| e.to_string());
        Ok(Spojeni { cesta: cesta.into(), soubor, cteni: prenos()?, zapis: prenos()? })
    }

    /// Jestli je plotr pořád zapojený.
    pub fn zije(&mut self) -> bool {
        najdi().iter().any(|n| n.port == self.cesta)
    }

    /// Kolik bajtů plotr přijal, 0 = do `doba` nic. Pak se volá znovu se stejnými daty.
    pub fn zapis(&mut self, data: &[u8], doba: Duration) -> io::Result<usize> {
        Ok(self.zapis.krok(&self.soubor, false, || data.to_vec(), doba)?.unwrap_or(0))
    }

    /// Kolik bajtů přišlo, 0 = do `doba` nic.
    pub fn cti(&mut self, kam: &mut [u8], doba: Duration) -> io::Result<usize> {
        let n = self.cteni.krok(&self.soubor, true, || vec![0; kam.len()], doba)?.unwrap_or(0).min(kam.len());
        kam[..n].copy_from_slice(&self.cteni.data[..n]);
        Ok(n)
    }

    /// Zápis ve Windows skončí, až když si plotr data vezme, takže není na co čekat.
    pub fn dokonci(&mut self, _doba: Duration) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for Spojeni {
    fn drop(&mut self) {
        self.cteni.ukonci(&self.soubor);
        self.zapis.ukonci(&self.soubor);
    }
}

/// Ve Windows se žádná práva nastavovat nemusí.
pub fn povol() -> Result<(), String> {
    Ok(())
}

/// Plotry mezi připojenými USB tiskárnami.
pub fn najdi() -> Vec<Nalezeny> {
    let mut n = 0;
    // SAFETY: `n` je platný výstup, seznam má přesně tolik znaků, kolik se předává.
    let seznam = unsafe {
        let priznak = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
        let mut ok = CM_Get_Device_Interface_List_SizeW(&mut n, &USB_TISKARNY, null(), priznak) == CR_SUCCESS;
        let mut b = vec![0u16; n as usize];
        ok = ok && n > 0 && CM_Get_Device_Interface_ListW(&USB_TISKARNY, null(), b.as_mut_ptr(), n, priznak) == CR_SUCCESS;
        if ok { b } else { Vec::new() }
    };
    seznam
        .split(|&z| z == 0)
        .map(String::from_utf16_lossy)
        .filter(|c| c.to_lowercase().contains(PLOTR))
        .map(|port| Nalezeny { port, potiz: None })
        .collect()
}
