# Audit MultiMuseAI Windows 1.4.0 dan Ruang Muse 0.2.0

## Bukti pemeriksaan

- Windows x64 build 26300, Node 24.22.1. REA 7.2.0 dipasang di direktori alat terpisah dengan npm install --ignore-scripts --save-exact rea-agents@7.2.0. SHA-512 paket cocok dengan metadata npm. CLI lokal digunakan tanpa registrasi MCP global.
- Perintah REA dari folder alat. `node node_modules/rea-agents/scripts/rea.mjs analyze-javascript-application D:/MultiMuseAI/resources/app.asar --semantic-analysis structure-only --token-limit 350 --no-retain`. Status 0. REA memproses 110 sumber dan melaporkan 340/340 entri pada tampilan inventarisnya. Hash SHA-256 paket terpasang 544a8ad6da34d39ef1689e5227b8a1452fb512441f64be018edc806dacfd9db9 cocok dengan hash lokal. Tidak ada verifikasi identitas penerbit.
- Jendela aplikasi asli dibaca melalui aksesibilitas Windows. Terlihat panel Sesi & RAM, satu slot, menu Upgrade Pro, dan halaman login Muse. Pembacaan lanjutan gagal saat berpindah panel. Tidak ada pengujian berbayar, pengiriman pesan atau perubahan lisensi.
- Enam pemeriksaan lokal menggunakan Node.js pada modul hasil ekstraksi lib/promptQueue.js dan lib/telegramBridge.js dengan data sintetis. Pemisahan prompt, pemilihan kuota terendah, rotasi, pengecualian akun yang mencapai batas, perintah /stop dan pengenalan sebutan akun lulus. Pemeriksaan ini tidak menghubungi Telegram atau Muse.
- Daftar berikut mengikuti 17 bagian renderer/guide.js. Label paket berasal dari panduan Windows, bukan pengujian hak langganan.

## Perbandingan

| Bagian | MultiMuseAI Windows | Ruang Muse |
|---|---|---|
| Slot akun | Gratis 3, PRO lebih banyak dan platform lain | Lima profil Muse terpisah dan nama lokal |
| Monitor | Status, pemakaian dan kuota | Status jendela dan pemeriksaan kolom chat. Belum membaca kuota |
| Sesi dan RAM | Tidurkan tab, statistik RAM, Keep-Alive PRO | Profil persisten. Jendela harus terbuka |
| Produksi AI | Preset, Character Bible, rotasi dan riset tren | Preset teks dan antrean bergilir. Belum ada riset tren atau rotasi berbasis kuota |
| Spaces Hub | Tautan Space dan pembukaan bersama | Belum tersedia |
| Broadcast | Gratis menempel ke dua slot. PRO kirim otomatis | Satu tugas untuk 1–5 akun, berurutan, dengan jeda |
| HQ Muse | Ruang virtual, tugas, polling, sebutan dan estafet | Diskusi terstruktur, tanggapan silang dan ringkasan. Belum ada ruang 3D atau estafet proyek |
| Telegram | Grup dan bot per akun | Bot pribadi dengan pemeriksaan ID pengguna dan chat, perintah jadwal serta hasil |
| MCP Hub dan API | Server lokal, tunnel opsional, konektor API | Belum tersedia |
| Stok konten | Kanban media empat tahap | Belum tersedia |
| Publish sosial | Isi formulir dan lampiran media | Belum tersedia |
| Skill | Katalog dan transfer file | Preset lokal. Belum ada impor atau transfer skill |
| Approval | Persetujuan otomatis dengan filter | Konfirmasi manual di situs |
| Statistik | Aktivitas tim dan ringkasan per akun | Riwayat 12 pekerjaan, tanpa grafik |
| VPN dan IP | Deteksi VPN, proxy per slot dan SSH | Belum tersedia |
| Pengaturan dan backup | Bahasa, proxy, cadangan, lisensi | Pengaturan rencana dan bot, penyimpanan DPAPI. Belum ada ekspor |
| Panduan | Panduan interaktif dan FAQ | README lokal |

## Perilaku penting

Ruang Muse menyimpan jadwal harian WIB. Aplikasi asli memiliki jeda antar prompt dan monitor jadwal reset kuota. Keduanya memerlukan proses Windows aktif untuk kontrol Telegram. Di aplikasi asli, pemeriksaan ID grup tidak membatasi setiap pengirim. Ruang Muse memeriksa ID pengguna dan chat pribadi. Pengiriman di Ruang Muse memakai kolom chat dan tanda akhir jawaban. Keberhasilan pada situs nyata belum tervalidasi.

## Uji lokal Ruang Muse

Perintah dari root repositori:

    cargo test --manifest-path ruang-muse/Cargo.toml --offline --locked
    node --test ruang-muse/tests/page.test.mjs
    cargo build --manifest-path ruang-muse/Cargo.toml --features smoke --offline --locked
    cargo rustc --manifest-path ruang-muse/Cargo.toml --offline --locked -- -C strip=symbols -C opt-level=1 -C debug-assertions=no

Build smoke memakai profil terpisah. WebView2 menguji sembilan giliran, penyimpanan jadwal, penghentian, riwayat, preset, Broadcast lima akun dan antrean tiga tugas. Build pribadi menggunakan cargo rustc dengan optimasi pada crate utama dan simbol dihapus. Tidak ada tanda tangan digital.
