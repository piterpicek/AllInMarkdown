//! macOS: terima berkas dari Finder (klik ganda, seret ke Dock, "Open with").
//! Finder tidak mengirim argumen baris perintah, melainkan Apple Event "open documents".
use objc2::{define_class, msg_send, rc::Retained, sel, AllocAnyThread, DefinedClass};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSNotificationCenter, NSObject, NSString};
use std::{
    path::PathBuf,
    sync::{
        mpsc::{channel, Receiver, Sender},
        Mutex, OnceLock,
    },
};

const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

static CTX: OnceLock<eframe::egui::Context> = OnceLock::new();

struct Ivars {
    tx: Mutex<Sender<Vec<PathBuf>>>,
}

define_class!(
    // SAFETY: NSObject tidak punya syarat pewarisan; kelas ini tidak punya Drop.
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    struct Opener;

    impl Opener {
        #[unsafe(method(willFinish:))]
        fn will_finish(&self, _n: &NSNotification) {
            // didaftarkan sebelum NSApplication mengirim peristiwa pertamanya
            let m = NSAppleEventManager::sharedAppleEventManager();
            unsafe {
                let _: () = msg_send![&m, setEventHandler: self, andSelector: sel!(open:reply:), forEventClass: code(b"aevt"), andEventID: code(b"odoc")];
            }
        }

        #[unsafe(method(open:reply:))]
        fn open(&self, ev: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let mut v = Vec::new();
            unsafe {
                // keyDirectObject: daftar berkas
                let list: Option<Retained<NSAppleEventDescriptor>> = msg_send![ev, paramDescriptorForKeyword: code(b"----")];
                if let Some(l) = list {
                    let n: isize = msg_send![&l, numberOfItems];
                    for i in 1..=n {
                        let d: Option<Retained<NSAppleEventDescriptor>> = msg_send![&l, descriptorAtIndex: i];
                        let Some(d) = d else { continue };
                        // typeFileURL berisi teks UTF-8
                        let u: Option<Retained<NSAppleEventDescriptor>> = msg_send![&d, coerceToDescriptorType: code(b"furl")];
                        let Some(u) = u else { continue };
                        let data: Option<Retained<objc2_foundation::NSData>> = msg_send![&u, data];
                        if let Some(data) = data {
                            let s = String::from_utf8_lossy(&data.to_vec()).into_owned();
                            if let Some(p) = s.strip_prefix("file://") {
                                v.push(PathBuf::from(aim_core::assets::url_decode(p.strip_prefix("localhost").unwrap_or(p))));
                            }
                        }
                    }
                }
            }
            if !v.is_empty() {
                if let Ok(t) = self.ivars().tx.lock() {
                    let _ = t.send(v);
                }
                if let Some(c) = CTX.get() {
                    c.request_repaint();
                }
            }
        }
    }
);

/// Panggil sebelum jendela dibuat; hasilnya dibaca oleh aplikasi.
pub fn listen() -> Receiver<Vec<PathBuf>> {
    let (tx, rx) = channel();
    let o: Retained<Opener> = {
        let a = Opener::alloc().set_ivars(Ivars { tx: Mutex::new(tx) });
        unsafe { msg_send![super(a), init] }
    };
    let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
    let c = NSNotificationCenter::defaultCenter();
    unsafe {
        let _: () = msg_send![&c, addObserver: &*o, selector: sel!(willFinish:), name: &*name, object: std::ptr::null::<NSObject>()];
    }
    // hidup selama aplikasi berjalan
    std::mem::forget(o);
    rx
}

pub fn set_ctx(c: &eframe::egui::Context) {
    let _ = CTX.set(c.clone());
}
