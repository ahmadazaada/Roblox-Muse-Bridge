# Ruang Muse 0.7.0

Di HQ Muse, buka akun dan pilih Periksa chat. Kembali ke panel setelah dua akun siap. Pilih peserta, isi Topik diskusi langsung, lalu klik Mulai diskusi Muse. Setiap akun menerima jawaban sebelumnya. Akun terakhir atau wakil yang dipilih merangkum. Hasil tersimpan di ruang HQ aktif. Tombol ini mengirim pesan nyata.

Saat diskusi berjalan, akun yang mendapat giliran tampil di jendela utama. Ruang Muse menunggu prompt terlihat dan tiga pembacaan balasan yang sama. Uji dua akun di Windows WebView2 memverifikasi estafet dan tampilan HQ setelah pemulihan balasan dari percakapan yang sudah terkirim. Periksa chat sebelum mengirim ulang jika waktu tunggu habis. Lihat [inventaris](INVENTARIS.md) untuk perbedaan fitur.

## Perubahan 0.7.0

Moderator mengikuti peserta terpilih. HQ mendukung pencarian, penggantian nama dan penghapusan ruang kosong selain general. Pesan, tugas dan skill bisa disiapkan untuk satu akun dalam mode simulasi. MCP menampilkan 30 aktivitas terakhir tanpa isi pesan atau token. Rotasi token membatalkan token sebelumnya. Tool hq_list_rooms dan hq_update_task melengkapi 10 tool awal. Gunakan taskId dan status todo, doing atau done dengan izin tulis.

Uji Windows WebView2 dengan dua akun memverifikasi moderator kedua, estafet dan dua entri HQ general. Simulasi memeriksa pemilihan moderator pertama. Tes Rust mencakup rotasi token dan izin perubahan tugas.

## Catatan versi sebelumnya

## Akun dalam satu jendela

Buka akun dari panel Diskusi. WebView2 akun tampil di bawah navigasi akun pada jendela utama. Pilih nomor akun lain untuk berpindah. Panel mengembalikan tampilan pengaturan tanpa menghapus sesi. Tutup sesi menutup WebView akun sambil mempertahankan profil lokal. Setelah login, pastikan identitas akun benar dan buka chat kosong sebelum memilih Periksa chat.

## Jaringan

Koneksi bawaan mengikuti Windows, termasuk rute VPN sistem. Tab Jaringan menampilkan adaptor aktif yang dikenali sebagai VPN. Deteksi adaptor tidak membuktikan rute internet atau IP keluar. Proxy opsional tiap slot menerima HTTP atau SOCKS5 dengan hostname dan port, tanpa autentikasi. Tutup sesi sebelum mengganti proxy. Proxy berlaku pada WebView2 akun, bukan bot Telegram atau server MCP. Koneksi nyata melalui proxy belum diuji. Tidak ada VPN client bawaan atau SSH tunnel.

## Studio konten

Google Trends memuat RSS tren Indonesia dan menyiapkan topik diskusi. Draf sosial dapat disusun dari jawaban Muse dan disimpan ke stok HQ. Publikasi tetap dilakukan secara manual. Pengolahan video lokal memakai browser MediaRecorder untuk menggabungkan, memangkas dan mengubah rasio video, dengan hasil WebM. Maksimal 10 klip dan lima menit total. Codec dan pemutaran bergantung pada WebView2. Ekspor video nyata belum tervalidasi.

## Verifikasi versi 0.5.0

Windows x64 build 26300, Rust 1.101.0, WebView2. Uji Rust sebelumnya 11 lulus. Uji WebView2 berhasil memuat halaman publik Muse, membuka dua profil di satu jendela, berpindah dan kembali ke panel, menjalankan simulasi pekerjaan serta membuka/menutup MCP. Permintaan RSS Google Trends sukses dan menghasilkan 10 topik saat pengujian.

Pemeriksaan profil lokal slot 1, 2, 3 dan 5 menemukan halaman login Muse pada keempatnya. Slot 4 belum tersedia. Tidak ada pengiriman prompt atau pembacaan jawaban dari akun asli yang berhasil. Uji tersebut memerlukan login pengguna.

## HQ Muse dan MCP Hub

Pilih HQ Muse untuk membuat ruang kerja, memilih wakil, mencatat pesan, tugas, stok, dan jajak pendapat. Suara dicatat manual per slot, bukan hasil pemungutan suara dari akun. Skill berupa teks atau berkas MD/TXT hingga 4.000 karakter. Saat dipakai sebagai preset, hanya 1.200 karakter pertama yang digunakan. Peta kantor adalah visual isometrik berbasis Canvas. Pilih Siapkan diskusi untuk memuat konteks chat dan memakai wakil sebagai moderator. Periksa konteks sebelum mengirim. Hasil akan muncul di ruang tersebut.

MCP Hub memakai Streamable HTTP di 127.0.0.1 dengan port yang dipilih Windows. Klik Aktifkan MCP untuk melihat endpoint, lalu Tampilkan 30 detik untuk menyalin token ke konfigurasi klien tepercaya. Gunakan header Authorization dengan nilai Bearer diikuti token. Jangan menaruh token di URL. Token baru dibuat setiap kali server dinyalakan. Akses hanya dari komputer yang menjalankan aplikasi. Aplikasi menolak Origin dari browser, alamat host lain dan permintaan tanpa token yang sesuai.

Pada awalnya klien hanya bisa membaca. Centang izin menulis untuk mengizinkan penambahan pesan, tugas dan stok. Izin kirim mengaktifkan permintaan ask_account dan relay_between_accounts, yang membutuhkan persetujuan terpisah di panel dalam 60 detik. Gunakan ID slot 1–5. Hentikan MCP untuk menutup listener dan membatalkan pekerjaan MCP aktif. Server tidak membuka tunnel publik. URL lokal tidak bisa dipakai langsung oleh konektor cloud Muse.

Tool yang tersedia: hq_list_rooms, hq_update_task, list_accounts, ask_account, relay_between_accounts, hq_read_chat, hq_post_chat, hq_list_tasks, hq_add_task, stock_list, stock_add dan skills_list. Ruang awal bernama general. Stok konten hanya memuat catatan teks, bukan file media. Status Terbit adalah penanda manual. Belum ada konektor sosial, editor video, proxy VPS, otomasi izin atau eksekusi skill.

Pengujian Windows x64 build 26300, Rust 1.101.0 dan WebView2. Sembilan tes Rust dan tiga tes JS lulus. Pengujian HTTP lokal memeriksa token kosong/salah, origin, initialize, discovery 10 tool, delapan operasi data, penolakan kirim tanpa izin, serta penutupan listener. Pengujian WebView2 memeriksa chat dan tugas HQ, start/stop MCP dan halaman publik Muse di profil sementara. Tidak ada pengujian pengiriman nyata di rangkaian otomatis.

Estafet meneruskan riwayat ke setiap peserta berikutnya. Pada Monitor, simpan persentase kuota manual atau baca panel Usage yang sedang terlihat. Antrean berbasis kuota mengurutkan akun berdasarkan data terakhir dan melewati akun tanpa data atau yang mencapai batas. Nilai tidak otomatis diperbarui selama pekerjaan. Pustaka menyimpan tautan Space dan satu cadangan lokal terenkripsi. Cadangan tidak memuat token, sesi, riwayat atau jadwal aktif.

Aplikasi pribadi Windows berbasis Rust, Tauri dan WebView2. Gunakan akun yang Anda berhak operasikan. Tidak ada integrasi dengan proses Roblox atau MultiMuseAI. Aplikasi ini tidak memerlukan lisensi MultiMuseAI. Kuota dan aturan Meta Muse tetap berlaku.

## Penggunaan

Pilih jenis pekerjaan di panel Rencana. Diskusi membagikan jawaban antar akun. Broadcast mengirim satu tugas ke semua akun terpilih. Antrean bergilir membagi satu prompt per baris ke akun terpilih secara berurutan, maksimal 30 prompt. Jeda 0–60 detik berlaku di antara giliran. Simpan hingga 30 preset untuk menambahkan konteks ke tiap prompt. Nama akun adalah label lokal.

1. Jalankan ruang-muse.exe. Mode awal adalah Simulasi lokal. Pilih 2–5 akun untuk diskusi atau 1–5 untuk Broadcast dan Antrean. Klik Mulai simulasi. Hasil simulasi berupa contoh prompt, bukan jawaban model.
2. Untuk memakai Muse, buka akun satu per satu, login sendiri, buka chat kosong dan pastikan identitas akun. Kembali ke panel dan klik Periksa untuk tiap akun. Pemeriksaan mendeteksi kolom pesan, tidak memvalidasi identitas. Jendela akun harus tetap terbuka.
3. Pilih Kirim ke Muse. Uji dua akun sebelum menggunakan lima. Pilih moderator dari akun terpilih. Empat peserta memberi pendapat dan menanggapi peserta lain sebelum moderator membuat ringkasan. Jawaban dibagikan antar akun. Gunakan topik yang boleh dibagikan.
4. Centang Setiap hari, pilih jam WIB lalu Simpan rencana. Jadwal hanya berjalan pada menit yang dipilih dan tidak mengejar jadwal yang terlewat. Hentikan membatalkan pekerjaan dan menjeda jadwal. Pesan yang sudah dikirim tidak bisa ditarik kembali.
5. Pastikan Windows tetap menyala, terhubung dan tidak tidur. Menutup panel menghentikan aplikasi. Setelah restart, periksa lagi semua akun. Sesi yang terputus ditandai di riwayat dan tidak dikirim ulang otomatis.

## Telegram

Gunakan bot baru khusus aplikasi ini dari @BotFather. Masukkan token dan ID numerik akun Telegram pribadi di tab Telegram. Gunakan bot hanya di chat privat. Setelah Bot aktif, kirim /start. Aplikasi mengabaikan pesan lama saat mulai. Hanya ID pengguna dan chat yang cocok yang diterima.

- /status menampilkan mode dan jadwal.
- /jalan memakai rencana tersimpan. /jalan topik menjalankan topik sementara.
- /jadwal 08:00 mengaktifkan jadwal harian WIB.
- /hasil mengirim jawaban terbaru melalui Telegram.
- /stop menghentikan tugas dan menjeda jadwal.

Token disimpan dengan Windows DPAPI. Jangan bagikan token atau folder profil WebView2. Riwayat maksimal 12 diskusi tersimpan dalam state.dat di direktori data lokal aplikasinya. Chat bot Telegram tidak menggunakan enkripsi ujung ke ujung. Jangan kirim data rahasia melalui bot.

## Batasan dan audit

Pengiriman memakai antarmuka situs, tidak memakai API internal. Pengiriman bisa berhenti jika situs berubah, ada lebih dari satu kolom, ada draf, tombol kirim tidak dikenali, atau jawaban tidak memiliki penanda akhir yang diharapkan. Batas waktu tiap giliran 150 detik. Periksa chat setelah kegagalan sebelum mencoba lagi. Aplikasi tidak menyetujui permintaan izin tindakan secara otomatis. Pastikan penggunaan Anda diizinkan oleh layanan.

Audit statis MultiMuseAI Windows 1.4.0 menunjukkan penerimaan pesan Telegram di proses desktop, bukan di server jarak jauh. Android 1.5.0 memiliki layanan penjaga sesi dan debat PRO. Tidak ditemukan jadwal harian pada jalur yang diperiksa. Ruang Muse dibuat terpisah dengan kode baru. Login asli, Telegram nyata, dan pengiriman prompt ke akun Muse belum diuji.

## Build dan uji

Windows x64 build 26300, Rust 1.101.0, MSVC, WebView2 159.0.4402.78 dan Node 24.22.1 untuk pengujian skrip. Gunakan PowerShell dari direktori ini. Proyek memiliki Cargo workspace sendiri.

    cargo build --release --locked
    cargo test --locked
    node --test tests/page.test.mjs
    cargo run --features smoke --locked

Opsi --test-account memakai profil dan data asli, mengirim prompt ke dua akun dan menulis riwayat serta HQ. Fitur smoke tanpa opsi membuka jendela tersembunyi dengan profil sementara, menjalankan simulasi, memeriksa riwayat dan jadwal, lalu keluar. Jangan gunakan build smoke sebagai aplikasi normal. Build biasa menghasilkan ruang-muse.exe di target/release atau CARGO_TARGET_DIR/release. Build lokal tidak ditandatangani.
