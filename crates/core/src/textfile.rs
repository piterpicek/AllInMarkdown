//! Baca/tulis berkas teks dengan deteksi encoding dan akhir baris.
use crate::i18n::tr;
use std::{fs, io, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Enc {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Ansi,
}
impl Enc {
    pub const ALL: [Enc; 5] = [Enc::Utf8, Enc::Utf8Bom, Enc::Utf16Le, Enc::Utf16Be, Enc::Ansi];
    pub fn name(self) -> &'static str {
        match self {
            Enc::Utf8 => "UTF-8",
            Enc::Utf8Bom => "UTF-8 BOM",
            Enc::Utf16Le => "UTF-16 LE",
            Enc::Utf16Be => "UTF-16 BE",
            Enc::Ansi => "ANSI (1252)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Eol {
    Lf,
    CrLf,
    Cr,
}
impl Eol {
    pub fn name(self) -> &'static str {
        match self {
            Eol::Lf => "Unix (LF)",
            Eol::CrLf => "Windows (CRLF)",
            Eol::Cr => "Mac (CR)",
        }
    }
    fn bytes(self) -> &'static str {
        match self {
            Eol::Lf => "\n",
            Eol::CrLf => "\r\n",
            Eol::Cr => "\r",
        }
    }
}

pub fn decode(b: &[u8]) -> (String, Enc) {
    if let Some(r) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return (String::from_utf8_lossy(r).into_owned(), Enc::Utf8Bom);
    }
    let u16s = |r: &[u8], be: bool| -> String {
        let v: Vec<u16> = r.chunks_exact(2).map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&v)
    };
    if let Some(r) = b.strip_prefix(&[0xFF, 0xFE]) {
        return (u16s(r, false), Enc::Utf16Le);
    }
    if let Some(r) = b.strip_prefix(&[0xFE, 0xFF]) {
        return (u16s(r, true), Enc::Utf16Be);
    }
    match std::str::from_utf8(b) {
        Ok(s) => (s.to_string(), Enc::Utf8),
        Err(_) => (encoding_rs::WINDOWS_1252.decode_without_bom_handling(b).0.into_owned(), Enc::Ansi),
    }
}

/// Teks dinormalkan ke LF; EOL asli dikembalikan.
pub fn load(p: &Path) -> io::Result<(String, Enc, Eol)> {
    let b = fs::read(p)?;
    let (s, e) = decode(&b);
    let (s, eol) = normalize_eol(s);
    Ok((s, e, eol))
}

pub fn normalize_eol(s: String) -> (String, Eol) {
    let crlf = s.matches("\r\n").count();
    let lf = s.matches('\n').count() - crlf;
    let cr = s.matches('\r').count() - crlf;
    let eol = if crlf > 0 && crlf >= lf {
        Eol::CrLf
    } else if lf == 0 && cr > 0 {
        Eol::Cr
    } else if lf == 0 && cfg!(windows) {
        Eol::CrLf
    } else {
        Eol::Lf
    };
    if crlf + cr == 0 {
        return (s, eol);
    }
    (s.replace("\r\n", "\n").replace('\r', "\n"), eol)
}

/// Galat bila teks memuat karakter yang tak dapat ditulis dalam ANSI.
pub fn encode(text: &str, e: Enc, eol: Eol) -> io::Result<Vec<u8>> {
    let t = if eol == Eol::Lf { text.to_string() } else { text.replace('\n', eol.bytes()) };
    let wide = |be: bool| -> Vec<u8> {
        let mut o = if be { vec![0xFE, 0xFF] } else { vec![0xFF, 0xFE] };
        for u in t.encode_utf16() {
            o.extend(if be { u.to_be_bytes() } else { u.to_le_bytes() });
        }
        o
    };
    Ok(match e {
        Enc::Utf8 => t.into_bytes(),
        Enc::Utf8Bom => [&[0xEF, 0xBB, 0xBF][..], t.as_bytes()].concat(),
        Enc::Utf16Le => wide(false),
        Enc::Utf16Be => wide(true),
        Enc::Ansi => {
            let (b, _, bad) = encoding_rs::WINDOWS_1252.encode(&t);
            if bad {
                return Err(io::Error::new(io::ErrorKind::InvalidData, tr("some characters are not supported by ANSI; choose UTF-8")));
            }
            b.into_owned()
        }
    })
}

/// Tulis lewat berkas sementara agar berkas asli tidak rusak bila gagal di tengah.
pub fn save(p: &Path, text: &str, e: Enc, eol: Eol) -> io::Result<()> {
    let b = encode(text, e, eol)?;
    write_atomic(p, &b)
}

pub fn write_atomic(p: &Path, b: &[u8]) -> io::Result<()> {
    let mut n = p.file_name().unwrap_or_default().to_os_string();
    n.push(".aim-tmp");
    let tmp = p.with_file_name(n);
    fs::write(&tmp, b)?;
    // rename gagal bila target sedang dikunci: kembalikan ke tulis langsung
    if fs::rename(&tmp, p).is_err() {
        let r = fs::write(p, b);
        let _ = fs::remove_file(&tmp);
        return r;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        for e in Enc::ALL {
            for eol in [Eol::Lf, Eol::CrLf] {
                let t = "halo é\nbaris 2\n";
                let b = encode(t, e, eol).unwrap();
                let (s, e2) = decode(&b);
                let (s, eol2) = normalize_eol(s);
                assert_eq!((s.as_str(), e2, eol2), (t, e, eol));
            }
        }
        assert!(encode("→", Enc::Ansi, Eol::Lf).is_err());
    }
}
