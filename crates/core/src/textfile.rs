//! Baca/tulis berkas teks dengan deteksi encoding dan akhir baris.
use crate::i18n::tr;
use std::{fs, io, path::Path};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Enc {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    /// encoding lama (Korea, Jepang, Tionghoa, Eropa, Kiril, Arab, Thai, ...)
    Legacy(&'static encoding_rs::Encoding),
}
impl Enc {
    pub const UNICODE: [Enc; 4] = [Enc::Utf8, Enc::Utf8Bom, Enc::Utf16Le, Enc::Utf16Be];
    pub fn name(self) -> String {
        match self {
            Enc::Utf8 => "UTF-8".into(),
            Enc::Utf8Bom => "UTF-8 BOM".into(),
            Enc::Utf16Le => "UTF-16 LE".into(),
            Enc::Utf16Be => "UTF-16 BE".into(),
            Enc::Legacy(e) => LEGACY.iter().find(|x| x.1 == e).map(|x| x.0.to_string()).unwrap_or_else(|| e.name().into()),
        }
    }
}

/// Encoding lama yang dapat dipilih.
pub static LEGACY: [(&str, &encoding_rs::Encoding); 22] = [
    ("Western (Windows-1252)", encoding_rs::WINDOWS_1252),
    ("Western (ISO-8859-15)", encoding_rs::ISO_8859_15),
    ("Central European (Windows-1250)", encoding_rs::WINDOWS_1250),
    ("Central European (ISO-8859-2)", encoding_rs::ISO_8859_2),
    ("Cyrillic (Windows-1251)", encoding_rs::WINDOWS_1251),
    ("Cyrillic (KOI8-R)", encoding_rs::KOI8_R),
    ("Cyrillic (KOI8-U)", encoding_rs::KOI8_U),
    ("Cyrillic (IBM866)", encoding_rs::IBM866),
    ("Greek (Windows-1253)", encoding_rs::WINDOWS_1253),
    ("Turkish (Windows-1254)", encoding_rs::WINDOWS_1254),
    ("Hebrew (Windows-1255)", encoding_rs::WINDOWS_1255),
    ("Arabic (Windows-1256)", encoding_rs::WINDOWS_1256),
    ("Baltic (Windows-1257)", encoding_rs::WINDOWS_1257),
    ("Vietnamese (Windows-1258)", encoding_rs::WINDOWS_1258),
    ("Thai (Windows-874)", encoding_rs::WINDOWS_874),
    ("Japanese (Shift-JIS)", encoding_rs::SHIFT_JIS),
    ("Japanese (EUC-JP)", encoding_rs::EUC_JP),
    ("Japanese (ISO-2022-JP)", encoding_rs::ISO_2022_JP),
    ("Korean (EUC-KR / CP949)", encoding_rs::EUC_KR),
    ("Chinese Simplified (GBK)", encoding_rs::GBK),
    ("Chinese Simplified (GB18030)", encoding_rs::GB18030),
    ("Chinese Traditional (Big5)", encoding_rs::BIG5),
];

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

fn u16s(r: &[u8], be: bool) -> String {
    let v: Vec<u16> = r.chunks_exact(2).map(|c| if be { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
    String::from_utf16_lossy(&v)
}

/// UTF-16 tanpa BOM: satu sisi pasangan byte hampir selalu nol.
fn utf16_guess(b: &[u8]) -> Option<bool> {
    let n = b.len().min(4096) & !1;
    if n < 8 || b.len() % 2 != 0 {
        return None;
    }
    let z = |o: usize| b[o..n].iter().step_by(2).filter(|x| **x == 0).count() * 2;
    let (even, odd) = (z(0), z(1));
    if odd * 10 > n * 4 && even * 20 < n {
        return Some(false);
    }
    (even * 10 > n * 4 && odd * 20 < n).then_some(true)
}

/// Isi biner (bukan teks dalam encoding apa pun).
pub fn is_binary(b: &[u8]) -> bool {
    !b.starts_with(&[0xFF, 0xFE]) && !b.starts_with(&[0xFE, 0xFF]) && b.iter().take(8000).any(|c| *c == 0) && utf16_guess(b).is_none()
}

pub fn decode(b: &[u8]) -> (String, Enc) {
    if let Some(r) = b.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return (String::from_utf8_lossy(r).into_owned(), Enc::Utf8Bom);
    }
    if let Some(r) = b.strip_prefix(&[0xFF, 0xFE]) {
        return (u16s(r, false), Enc::Utf16Le);
    }
    if let Some(r) = b.strip_prefix(&[0xFE, 0xFF]) {
        return (u16s(r, true), Enc::Utf16Be);
    }
    if let Some(be) = utf16_guess(b) {
        return (u16s(b, be), if be { Enc::Utf16Be } else { Enc::Utf16Le });
    }
    if let Ok(s) = std::str::from_utf8(b) {
        // ISO-2022-JP memakai ASCII dengan urutan escape
        if b.contains(&0x1B) && (s.contains("\x1b$B") || s.contains("\x1b$@")) {
            let (t, bad) = encoding_rs::ISO_2022_JP.decode_without_bom_handling(b);
            if !bad {
                return (t.into_owned(), Enc::Legacy(encoding_rs::ISO_2022_JP));
            }
        }
        return (s.to_string(), Enc::Utf8);
    }
    let mut d = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    d.feed(b, true);
    let mut e = d.guess(None, chardetng::Utf8Detection::Deny);
    let (mut t, mut bad) = e.decode_without_bom_handling(b);
    if bad {
        // tebakan menghasilkan karakter rusak: cari yang bersih
        for k in [encoding_rs::EUC_KR, encoding_rs::GB18030, encoding_rs::BIG5, encoding_rs::SHIFT_JIS, encoding_rs::EUC_JP, encoding_rs::WINDOWS_1252] {
            let (u, b2) = k.decode_without_bom_handling(b);
            if !b2 {
                (e, t, bad) = (k, u, false);
                break;
            }
        }
    }
    let _ = bad;
    (t.into_owned(), Enc::Legacy(e))
}

/// Dekode dengan encoding pilihan pengguna.
pub fn decode_as(b: &[u8], e: Enc) -> String {
    match e {
        Enc::Utf8 | Enc::Utf8Bom => String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b)).into_owned(),
        Enc::Utf16Le => u16s(b.strip_prefix(&[0xFF, 0xFE]).unwrap_or(b), false),
        Enc::Utf16Be => u16s(b.strip_prefix(&[0xFE, 0xFF]).unwrap_or(b), true),
        Enc::Legacy(x) => x.decode_without_bom_handling(b).0.into_owned(),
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
        Enc::Legacy(x) => {
            let (b, _, bad) = x.encode(&t);
            if bad {
                return Err(io::Error::new(io::ErrorKind::InvalidData, tr("some characters are not supported by this encoding; choose UTF-8")));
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
        for e in Enc::UNICODE.into_iter().chain([Enc::Legacy(encoding_rs::WINDOWS_1252)]) {
            for eol in [Eol::Lf, Eol::CrLf] {
                let t = "olá, não há informação — é é é\nbaris 2\n";
                let b = encode(t, e, eol).unwrap();
                let (s, e2) = decode(&b);
                let (s, eol2) = normalize_eol(s);
                assert_eq!((s.as_str(), e2, eol2), (t, e, eol));
            }
        }
        assert!(encode("→", Enc::Legacy(encoding_rs::WINDOWS_1252), Eol::Lf).is_err());
    }
    #[test]
    fn languages() {
        let cases: [(&str, &'static encoding_rs::Encoding); 9] = [
            ("안녕하세요. 이 문서는 한국어로 작성되었습니다. 그랜드체이스 스테이지 데이터 설명입니다.", encoding_rs::EUC_KR),
            ("这是一个简体中文文档，用来测试编码检测是否正确。游戏数据和图片资源说明。", encoding_rs::GBK),
            ("這是一份繁體中文文件，用來測試編碼偵測是否正確。遊戲資料與圖片資源說明。", encoding_rs::BIG5),
            ("これは日本語の文書です。文字化けせずに正しく表示できるかどうかを確認します。", encoding_rs::SHIFT_JIS),
            ("これは日本語の文書です。文字化けせずに正しく表示できるかどうかを確認します。", encoding_rs::EUC_JP),
            ("Não há informação disponível sobre a configuração do serviço. Ação e coração.", encoding_rs::WINDOWS_1252),
            ("Это документ на русском языке для проверки определения кодировки.", encoding_rs::WINDOWS_1251),
            ("Это документ на русском языке для проверки определения кодировки.", encoding_rs::KOI8_R),
            ("นี่คือเอกสารภาษาไทยสำหรับทดสอบการตรวจจับการเข้ารหัส", encoding_rs::WINDOWS_874),
        ];
        for (t, e) in cases {
            let (b, _, bad) = e.encode(t);
            assert!(!bad);
            let (s, got) = decode(&b);
            assert_eq!(s, t, "{} terbaca {got:?}", e.name());
            // simpan kembali tanpa kehilangan
            assert_eq!(encode(&s, got, Eol::Lf).unwrap(), b.into_owned(), "{}", e.name());
        }
        // UTF-16 tanpa BOM
        for be in [false, true] {
            let b: Vec<u8> = "Hello teks biasa\n".encode_utf16().flat_map(|u| if be { u.to_be_bytes() } else { u.to_le_bytes() }).collect();
            assert_eq!(decode(&b).0, "Hello teks biasa\n");
            assert!(!is_binary(&b));
        }
        assert!(is_binary(b"PK\x03\x04\0\0\x08\0abc\0\0\0\0xyz"));
        assert_eq!(decode("한국어 中文 日本語 ไทย عربى".as_bytes()).1, Enc::Utf8);
    }
}
