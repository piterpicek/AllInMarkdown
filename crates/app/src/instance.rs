//! Satu instans: peluncuran kedua meneruskan jalur berkas ke jendela yang sudah ada.
//! Komunikasi hanya lewat loopback (127.0.0.1) dengan token acak; tidak ada akses jaringan.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    net::UdpSocket,
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver},
};

pub struct Instance {
    _lock: File,
    sock: UdpSocket,
    token: String,
}

pub enum Start {
    First(Option<Instance>),
    Forwarded,
}

/// Kunci eksklusif; None bila instans lain memegangnya.
#[cfg(windows)]
fn lock(p: &Path) -> Option<File> {
    use std::os::windows::fs::OpenOptionsExt;
    // share_mode 1 = pihak lain hanya boleh membaca
    OpenOptions::new().write(true).create(true).truncate(true).share_mode(1).open(p).ok()
}
#[cfg(not(windows))]
fn lock(p: &Path) -> Option<File> {
    use std::os::unix::fs::OpenOptionsExt;
    // hanya pemilik yang boleh membaca token
    let f = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(p).ok()?;
    f.try_lock().ok()?;
    f.set_len(0).ok()?;
    Some(f)
}
fn read_shared(p: &Path) -> String {
    let mut o = OpenOptions::new();
    o.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(7);
    }
    let mut s = String::new();
    if let Ok(mut f) = o.open(p) {
        let _ = f.read_to_string(&mut s);
    }
    s
}

pub fn start(dir: &Path, args: &[PathBuf]) -> Start {
    let _ = fs::create_dir_all(dir);
    let p = dir.join("instance.lock");
    match lock(&p) {
        Some(mut f) => {
            let Ok(sock) = UdpSocket::bind("127.0.0.1:0") else { return Start::First(None) };
            let port = sock.local_addr().map(|a| a.port()).unwrap_or(0);
            let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
            use std::hash::{BuildHasher, Hasher};
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(t);
            let token = format!("{:016x}", h.finish());
            let _ = f.seek(SeekFrom::Start(0));
            let _ = write!(f, "{port}\n{token}");
            let _ = f.flush();
            Start::First(Some(Instance { _lock: f, sock, token }))
        }
        None => {
            let s = read_shared(&p);
            let mut l = s.lines();
            if let (Some(port), Some(tok)) = (l.next().and_then(|p| p.parse::<u16>().ok()), l.next()) {
                let mut m = tok.to_string();
                for a in args {
                    m += "\n";
                    m += &std::path::absolute(a).unwrap_or(a.clone()).to_string_lossy();
                }
                if UdpSocket::bind("127.0.0.1:0").and_then(|s| s.send_to(m.as_bytes(), ("127.0.0.1", port))).is_ok() {
                    return Start::Forwarded;
                }
            }
            Start::First(None)
        }
    }
}

impl Instance {
    /// Terima permintaan buka di thread yang tidur (tanpa polling).
    pub fn listen(&self, ctx: eframe::egui::Context) -> Option<Receiver<Vec<PathBuf>>> {
        let (tx, rx) = channel();
        let sock = self.sock.try_clone().ok()?;
        let token = self.token.clone();
        std::thread::spawn(move || {
            let mut b = vec![0u8; 60_000];
            while let Ok((n, _)) = sock.recv_from(&mut b) {
                let s = String::from_utf8_lossy(&b[..n]).into_owned();
                let mut l = s.lines();
                if l.next() == Some(token.as_str()) {
                    if tx.send(l.map(PathBuf::from).collect()).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            }
        });
        Some(rx)
    }
}
