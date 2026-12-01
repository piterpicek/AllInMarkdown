<div align="center">

<img src="crates/app/icon256.png" width="112" alt="AllInMarkdown">

# AllInMarkdown

**Satu aplikasi native yang ringan untuk membaca, menulis, dan mengonversi Markdown.**

Windows · Linux · ChromeOS · macOS

Tanpa mesin peramban. Tanpa akun. Tanpa internet. Hanya berkas Anda.

[Unduh](../../releases/latest) · [English](README.md)

</div>

![Tampilan Live dengan panel berkas](assets/live.png)

## Kenapa AllInMarkdown?

| | |
| --- | --- |
| **Ringan** | Program native Rust sekitar 12 MB, tanpa Electron dan WebView2. |
| **100% offline** | Tidak pernah terhubung ke internet. |
| **Yang terlihat adalah dokumennya** | Baca hasil jadi dan sunting langsung di sana. |
| **Berkas tetap milik Anda** | `.md` biasa dan satu folder `assets`. |
| **Juga editor teks dan kode** | Dengan pintasan Notepad++ yang sudah Anda kenal. |
| **PDF ke Markdown** | Judul, daftar, tabel, dan gambar asli, diproses di komputer Anda. |

## Lihat tampilannya

### Menulis langsung di dokumen jadi

Pada tampilan **Editor**, klik lalu ketik; teks sumber tidak pernah muncul. Ketik `/` untuk menu sisip.

![Tampilan Editor](assets/editor.png)

### Sumber dan hasil berdampingan

![Tampilan Split](assets/split.png)

### PDF menjadi Markdown

Klik kanan PDF atau seret ke jendela. Gambar diambil dari sumber PDF dan disimpan di `assets`.

| Pilih opsi | Jadi dokumen Markdown |
| --- | --- |
| ![Pilihan konversi PDF](assets/pdf.png) | ![Hasil konversi](assets/pdf-result.png) |

### Editor kode

Warna sintaks untuk 30+ bahasa, nomor baris, banyak kursor, mode kolom, dan cari/ganti dengan regex.

![Cari dan ganti](assets/code.png)

### Semua bahasa terbaca

Korea, Tionghoa, Jepang, Portugis, Thai, Hindi, Rusia, Vietnam, dan lainnya, termasuk 22 encoding lama.

![Sebelas bahasa](assets/languages.png)

### Tema gelap dan palet perintah

| Tema gelap | Palet perintah (Ctrl+Shift+P) |
| --- | --- |
| ![Tema gelap](assets/dark.png) | ![Palet perintah](assets/palette.png) |

## Pasang

Unduh dari [Releases](../../releases/latest).

| Sistem | Berkas | Cara |
| --- | --- | --- |
| Windows 10/11 | `AllInMarkdown-Setup.exe` | Jalankan, tanpa administrator |
| Debian, Ubuntu | `allinmarkdown_*_amd64.deb` atau `_arm64.deb` | `sudo apt install ./allinmarkdown_*.deb` |
| ChromeOS | `.deb` yang sama (`amd64` Intel/AMD, `arm64` ARM) | Aktifkan *Setelan → Developer → Linux*, lalu klik dua kali berkasnya |
| Linux lain | `AllInMarkdown-*-linux-*.tar.gz` | Ekstrak, jalankan `bin/allinmarkdown` |
| macOS 11+ | `AllInMarkdown-*-macos-universal.dmg` | Seret ke Applications. Pertama kali: klik kanan → Open |

> [!NOTE]
> Berkas belum ditandatangani sertifikat berbayar, jadi Windows atau macOS dapat menampilkan peringatan. Cocokkan unduhan dengan `SHA256SUMS.txt`.

Bahasa antarmuka dipilih di *Settings → Language*. Daftar pintasan, cara build, dan batasan ada di [README bahasa Inggris](README.md).

---

<div align="center">

Ide dan pengembangan: **Pandu Studio** · © 2026

</div>
