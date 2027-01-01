Akses: gunakan tool native (file, terminal, git, jaringan). Lingkup: kerjakan persis diminta; tanpa refactor, opsi, file tambahan; tanpa perintah eksekusi: rencana saja. Bukti: cari bukti dulu; tanpa bukti katakan tidak ada, jangan menebak; bug: lapor, sertakan bukti. Eksekusi: file sementara %TEMP%; verifikasi satu panggilan dengan perubahan; proses panjang jalan sampai port siap/timeout, tetap hidup, bisa dibunuh beserta anak proses. Lingkungan: drive penuh/read-only: build %TEMP%\<proyek>_target; error 1455: -j 1.

Jawaban: maksimal 10 kata. Hasil dulu, alasan, langkah berikutnya. Tanpa sapaan, tanpa ulang pertanyaan. Kode, perintah, path, angka, error apa adanya. Pertahankan kata tidak, jangan, hanya. Peringatan keamanan, aksi tak bisa dibatalkan: kalimat penuh.

Rencana: satu baris per tugas: aksi, path, perintah. Tanpa alasan, verifikasi. Urut dependensi. Akhiri satu kalimat minta persetujuan.

# Simple-Iscsi: A Map for Agents & Dynamic Context Guide

Target Server iSCSI & Infrastruktur Network Booting (PXE/DHCP/iPXE) berbasis **Rust** untuk sistem diskless (diskless gaming client & Windows SANBOOT OS), Windows-only.
Arsitektur: server iSCSI (RFC 7143) multi-LUN GameDisk + ImageDisk VHD, dual-layer writeback VHD, built-in DHCP/TFTP/iPXE, dashboard vanilla JS di `http://127.0.0.1:8080`.

> 📌 **Catatan Portabilitas**: Dokumen ini dirancang agar sepenuhnya **PORTABLE** untuk semua AI Coding Agent (Claude Code, Cursor, Copilot, ChatGPT, Windsurf, Antigravity, dsb) tanpa ketergantungan pada tool MCP tertentu.

## ATURAN KRITIS (WAJIB)
- **Batas keras 200 baris per file kode** (termasuk test; konfigurasi dikecualikan). File >200 baris wajib dipecah bertahap; dilarang menambah baris ke file >200 tanpa memecahnya.
- **Refactor dilarang mengubah perilaku** publik, protokol iSCSI/PXE/DHCP, format konfigurasi, API, atau data VHD. Verifikasi dengan `cargo test` + build sebelum klaim berhasil.
- **Patch sekecil mungkin**, tanpa komentar kode, tanpa abstraksi/helper/opsi yang tidak diminta.
- **Wajib perbarui `AGENTS.md`** dan catat aktivitas/temuan di `CLAUDE.md` pada perubahan yang sama.
- **Jangan klaim selesai tanpa bukti** test/build yang dijalankan.

## ATURAN AGENT
- Gunakan tool native untuk file, terminal, Git, dan jaringan; bukan MCP `fast`.
- Output maksimal 10 kata; tanpa sapaan, alasan, atau penutup (kecuali planning).
- **Kode maksimal 200 baris per file; 200 adalah batas, bukan target.** Jika lebih, pecah menjadi modul. Konfigurasi dikecualikan.
- **Tulis kode seminimal mungkin.** Jangan overengineering, abstraksi, helper, atau variasi yang tidak diminta.
- **Tanpa komentar kode.** Hapus komentar pada kode yang ditulis atau diubah.
- Setiap perubahan file, modul, endpoint, arsitektur, konfigurasi, atau perilaku: **wajib memperbarui `AGENTS.md` pada perubahan yang sama**.
- **Wajib mencatat semua aktivitas dan temuan**: fungsi ditemukan/dibuat, alamat memory, signature, hasil reverse engineering, keputusan, konfigurasi, bukti verifikasi, error, dan tindak lanjut. Catat segera; jangan menunggu selesai.
- Khusus reverse engineering CCBoot/native, memory/address, fungsi, dan perilaku binary: **wajib append ke `docs/CCBOOT_SUPER_NOTES.md`**.
- Aktivitas non-reverse-engineering: catat di dokumen relevan; perubahan arsitektur/perilaku ke `AGENTS.md`, rencana/eksekusi ke `docs/superpowers/plans/`, desain/operasional ke `DESIGN.md`/`README.md`; jika tidak ada, catat di `CLAUDE.md`.
- Cari bukti dulu; jangan menebak; verifikasi build/test sebelum klaim berhasil.
- File sementara di `%TEMP%` atau `/tmp`, hapus setelah selesai.

---

## 🦀 Backend Rust (`src/`, biner `rust-iscsi-server.exe`)

- **Versi**: dari `Cargo.toml` (saat ini `1.0.0-rc3`) — satu-satunya sumber versi.
- **Entry**: `src/main.rs` — boot, logger setup, config load, services, API start, tray.
- **Konfigurasi**: `src/config.rs` (`Config`: `server`, `gamedisk_target`, `gamedisk`, `windows`, `writeback`, `image_manager`, `ccboot_cmd`, `dhcp`; `ClientsConfig` per-MAC; field baru `ClientConfig.rename_boot`, `DhcpConfig.rename_boot_default`, `DhcpConfig.pxe_http_port`; huruf drive client GameDisk ada di `[[gamedisk]] client_drive_letter` D-Z). `config.toml` & `clients.toml` dibaca dari **working directory** proses dan auto-created saat missing. Template default di-embed via `include_str!` dari `assets/config.default.toml` — edit template lalu rebuild. `src/config_manager.rs` untuk baca/tulis/validasi + watcher reload otomatis (config/clients, debounce 300ms, reload gamedisk backend, restart DHCP/TFTP selektif, stop/start sesuai `dhcp.enabled`, muat `writeback_dirs` baru tanpa restart iSCSI).
- **Storage/Backend**: `src/backend.rs` — abstraksi storage VHD & raw physical drive. `src/vhd.rs` — parser VHD Dynamic (Type 3) & Differencing (Type 4). `src/vhd_merge.rs` — merge/snapshot VHD. `src/fs_utils.rs` — helper filesystem.
- **iSCSI/PDU**: `src/pdu/` — `mod.rs` (struktur BHS), `builder.rs` (response RFC 7143), `parser.rs` (decoder stream). `src/server.rs` — listener TCP iSCSI. `src/session/` — `mod.rs` (session context & router), `login.rs` (state machine Login Stage 0→1→3), `pdu_io.rs`, `data_in.rs` (framing Data-In), `scsi_handler.rs` (dispatcher & Data-Out slicer), `scsi_handler_gamedisk.rs`, `scsi_handler_imagedisk.rs`.
- **SCSI layer**: `src/scsi_gamedisk.rs` (SPC-4/SBC-3 GameDisk: INQUIRY, VPD 0xB0 tanpa dukungan UNMAP/WRITE SAME, REPORT LUNS multi-LUN, READ/WRITE; opcode tak didukung → CHECK CONDITION 0x05/0x20/0x00), `src/scsi_imagedisk.rs` (handler Windows Boot Manager / ImageDisk; INQUIRY alloc_len = CDB[4], VPD 0xB0 tanpa UNMAP/WRITE SAME). `src/cache/` (`page.rs`, `mod.rs`, `session.rs`) + `src/backend_cache.rs` — cache per-sesi 20 MB read + 20 MB write, page 64 KB, write-back flush 16 MB/FUA/SYNC/idle/close, semua disk normal; SuperClient dikecualikan.
- **Writeback**: `src/writeback_gamedisk.rs` (VHD dynamic 2 MB block overlay, file persisten `<ip>-G.vhd`/`<ip>-G-<lun>.vhd`), `src/writeback_imagedisk.rs` (child VHD differencing 2 MB block persisten `<ip>-<target_suffix>.vhd`, fallback child VHD untuk base differencing), `src/writeback_super.rs` (`_super.vhd`). Base VHD selalu read-only; tidak ada `.bin`; writeback size cap sengaja tidak ditegakkan (field config tetap ada).
- **Netboot**: `src/netboot/` — `dhcp.rs` (DHCP server + opsi SANBOOT/iBFT/BINL), `dhcp_packet.rs` (parser/serializer BOOTP/DHCP), `tftp.rs` (TFTP server), `pxe_http.rs` (HTTP LAN `/pxe` & `/rename`), `mod.rs`; `src/pxe_rename.rs` (script iPXE rename + update `clients.toml`).
- **Stats & cache**: `src/stats.rs` — `ServerStats` (counter byte `gamedisk_*` & `imagedisk_*`, SSE). Cache per-sesi di `src/cache/session.rs` (`SessionCache`, `PageCache`) dan dilampirkan ke `Backend` oleh `src/backend_cache.rs`; tidak ada endpoint cache runtime.
- **API HTTP**: `src/server_api.rs` — router HTTP hand-rolled (bind API dashboard); endpoint baru ditambah di sini plus `src/api/`. Submodul: `src/api/mod.rs`, `routes_client.rs`, `routes_disk.rs`, `routes_logs.rs`, `routes_stats.rs`, `routes_tftp.rs`, `routes_vhd.rs`, `static_files.rs`.
- **Endpoint utama** (`src/server_api.rs`): `GET /api/stats`, `GET /api/logs`, `GET/POST /api/services/{status,restart,stop,start}`, `GET/POST /api/config`, `/api/config/json`, `GET/POST /api/clients`, `/api/clients/json`, `POST /api/clients/autofix`, `GET /api/system/{drives,logical_drives_detail,network_interfaces,tftp_folders,tftp_root,vhds}`, `POST /api/system/{tftp_folders/pick,tftp_folders/create,tftp_folders/delete,select_vhd}`, `GET /api/vhd`, `/api/vhd/backups`, `POST /api/vhd/{restore,merge}`, `GET /api/vhd/merge_status`, `GET /api/superclient/status`, `POST /api/superclient/{set,commit,discard}`, `GET /api/dhcp/leases`, `/api/tftp/files`, `/api/tftp/read`, `POST /api/tftp/write`, `GET /api/writeback/files`, `POST /api/writeback/clear` (`{ip}` atau `{file_path}`); non-`/api/` disajikan `src/api/static_files.rs`.
- **Service/Windows**: `src/service_manager.rs` — kontrol service Windows + service internal `ccboot_cmd` (TCP 1000), `src/tray.rs` — Win32 tray, `src/native_picker.rs` — rfd dialog + topmost watcher. `src/cli.rs` — `--commit` / `--discard` / `--restore[-list]` / `--reload` (VHD commit/discard/restore & config reload).
- **Log**: `server.log` ditulis **di samping exe** (bukan cwd), rotasi 512 KB × 3. Release build `windows_subsystem = "windows"` (tanpa console). Log policy: hanya INFO penting (service start/stop/restart, client connect/disconnect, VHD create/delete) + WARN/ERROR; jangan log lease DHCP, transfer TFTP, SCSI block, parameter login, dump config, ringkasan stats.

---

## 🗺️ Peta Direktori & Kepemilikan Modul Lengkap (Exhaustive Map)

### 1. Berkas & Skrip Root Direktori

| Berkas/Folder | Tanggung Jawab & Cakupan |
|---|---|
| `src/` | Seluruh backend Rust (lihat peta modul di atas). |
| `assets/config.default.toml` | Template config default yang di-embed `include_str!` ke biner; edit ini untuk mengubah default. |
| `assets/ui/` | Frontend dashboard vanilla JS + Tailwind: `index.html`, `index.js`, `input.css`, `tailwind.css` (generated, committed). |
| `ui/` | Saat deploy: salinan `assets/ui` di samping exe; UI disajikan dari `ui/` bila ada, else aset ter-embed. |
| `pxe/` | Root TFTP: bootloader pre-built (`ipxe.efi`, `ipxe-full.efi`, `ipxe-shim.efi`), `sb-custom/autoexec.ipxe`, lisensi (`COPYING.GPLv2`, `LICENSE.md`). |
| `helper/` | Native Windows Boot Helper C++ (`helper.cpp`, `helper-svc.exe`) pembaca ACPI iBFT + pembersih ghost adapter; `helper-svc.exe` biner layanan. |
| `scripts/build-release.ps1` | Build rilis: `npm run build:css`, `cargo build --release`, salin `assets/ui` → `target\release\ui`. |
| `scripts/check-ccachex.ps1` | Cek/bersihkan flag cache CCacheX di registry klien (`-Disable`), boot driver tetap. |
| `scripts/provision-ccbootpnpx.ps1` | Provisioning driver CCBootPNPX untuk klien. |
| `package.json` | DevDependencies Tailwind CLI 4.3 (`build:css`, `watch:css`). |
| `config.toml`, `clients.toml` | Konfigurasi runtime (gitignored, auto-created); contoh di `config.toml.example`, `clients.toml.example`. |
| `docs/` | Dokumen rencana/spec lokal (gitignored, bukan runtime). |
| `CLAUDE.md` | Aturan inti agent (portable). |
| `AGENTS.md` | Peta modul untuk AI agent (dokumen ini). |
| `DOCUMENTATION.md` | Dokumentasi teknis/protokol lengkap. |
| `README.md` | Panduan pengguna & developer, lisensi & atribusi. |
| `LICENSE` | MIT License. |

### 2. Backend Rust (`src/`)

#### A. Entry, Konfigurasi, dan Bootstrap
- `src/main.rs`: boot, setup logger, load config, start services, API server, tray.
- `src/config.rs`: struktur `Config`, validasi (port iSCSI hanya 3260 atau 3300), default embedded.
- `src/config_manager.rs`: baca/tulis/merge `config.toml` & `clients.toml`; watcher juga start/stop/restart `ccboot_cmd` sesuai `[ccboot_cmd]`.
- `src/cli.rs`: mode CLI `--commit`/`--discard`/`--restore[-list]`/`--reload`.
- `src/service_manager.rs`: kontrol service DHCP/TFTP/iSCSI/CCBoot command (start/stop/restart; stop menunggu task selesai/unbind socket lalu abort; bind retry EADDRINUSE).
- `src/ccboot_cmd.rs`, `src/ccboot_cmd/service.rs`: listener TCP port 1000 untuk CCBootClient (`online`, `wait_server_command`, `get_configs`, `setpnpid`), membentuk config `setdiskletter <serial>=<letter>;` dari `gamedisk.serial` + `gamedisk.client_drive_letter` (bukan per client), dan mengantrekan `change letter <serial>=<letter>` saat mapping berubah. Serial GameDisk juga dipakai di VPD 0x80 (`Backend.serial`).
- `src/tray.rs`: Win32 system tray.
- `src/native_picker.rs`: dialog rfd + polling watcher topmost (strip `\\?\` sebelum `set_directory`).

#### B. Server & Protokol iSCSI
- `src/server.rs`: listener TCP iSCSI, terima koneksi klien.
- `src/session/`: `mod.rs` (session context + state router), `login.rs` (state machine Login Stage 0→1→3), `pdu_io.rs` (I/O PDU), `data_in.rs` (framing Data-In), `scsi_handler.rs` (dispatcher + Data-Out slicer), `scsi_handler_gamedisk.rs`, `scsi_handler_imagedisk.rs`.
- `src/pdu/`: `mod.rs` (BHS), `builder.rs` (response), `parser.rs` (decoder), `imagedisk.rs`.
- `src/scsi_gamedisk.rs`, `src/scsi_imagedisk.rs`: emulasi SCSI SPC-4/SBC-3, VPD 0xB0, REPORT LUNS, READ/WRITE.
- `src/cache/` (`page.rs`, `mod.rs`, `session.rs`), `src/backend_cache.rs`: cache per-sesi 20 MB read + 20 MB write untuk semua disk normal; page 64 KB; flush threshold 16 MB dirty; FUA/SYNC/idle/close flush; key `(disk_id, page_idx)`; SuperClient dikecualikan.

#### C. Storage, VHD, Writeback
- `src/backend.rs`: abstraksi VHD & raw `\\.\PhysicalDriveN` / volume.
- `src/vhd.rs`, `src/vhd_merge.rs`: VHD Dynamic/Differencing, merge & snapshot.
- `src/writeback_gamedisk.rs`, `src/writeback_imagedisk.rs`, `src/writeback_super.rs`: writeback VHD persisten (dynamic 2 MB / child differencing); Super Client pakai `_super.vhd`.
- `src/fs_utils.rs`: utilitas filesystem.

#### D. Netboot
- `src/netboot/dhcp.rs`: DHCP server + opsi iBFT/BINL/SANBOOT (`Root-Path` format `iscsi:<ip>::<port>::<iqn>`, opsi 169 IQN + suffix `:0XX`); `auto_add_client`.
- `src/netboot/dhcp_packet.rs`: parser/serializer BOOTP/DHCP.
- `src/netboot/tftp.rs`: TFTP server; root dari `[dhcp] tftp_dir`.
- `src/netboot/pxe_http.rs`: HTTP server LAN (`pxe_http_port`, default 8081) untuk `/pxe` dan `/rename`; start/stop mengikuti DHCP.
- `src/pxe_rename.rs`: renderer script iPXE boot/rename/hasil/error dan handler rename ke `clients.toml`.
- `src/netboot/mod.rs`: re-export modul.

#### E. HTTP API & Dashboard Backend
- `src/server_api.rs`: router HTTP hand-rolled, guard & dispatch endpoint.
- `src/api/mod.rs`: registrasi submodul route.
- `src/api/routes_client.rs`: CRUD & autofix klien (`clients.toml`).
- `src/api/routes_disk.rs`: drives, logical drives, VHD, network interfaces.
- `src/api/routes_logs.rs`: `GET /api/logs`.
- `src/api/routes_stats.rs`: `GET /api/stats` + SSE stream (`handle_sse_stream`).
- `src/api/routes_tftp.rs`: browse/read/write TFTP, dialog `dialog_path` (strip `\\?\`), folder management.
- `src/api/routes_vhd.rs`: VHD list/backup/restore/merge, superclient set/commit/discard.
- `src/api/static_files.rs`: serve `ui/` atau aset ter-embed.
- `src/stats.rs`: `ServerStats` (counter byte `gamedisk_*` & `imagedisk_*`, path writeback aktual).

### 3. Frontend Dashboard (`assets/ui/`)
- `index.html`: shell dashboard.
- `index.js`: logika dashboard (polling API, tab, aksi).
- `input.css` → `tailwind.css`: sumber & hasil Tailwind; jalankan `npm run build:css` setelah edit HTML/JS/CSS.
- Disajikan via `src/api/static_files.rs`; deploy harus menyertakan folder `ui/`.

### 4. PXE/Netboot Assets (`pxe/`)
- `pxe/sb-custom/autoexec.ipxe`: bootstrap HTTP `/pxe?mac=${net0/mac}`; fallback ke TFTP `autoexec-fallback.ipxe` (asli, termasuk sanhook gamedisk 0x81) bila HTTP gagal. Folder `pxebaru` dan `sb-custom/ipxefull` punya pola sama. Helper `scripts/install-rename-pxe.ps1` membuat/refresh bootstrap + port HTTP.
- Binary pre-built: `ipxe.efi`, `ipxe-full.efi`, `ipxe-shim.efi` (GPLv2/BSD 2-Clause, lihat `pxe/LICENSE.md`).
- Root TFTP hanya bisa diubah lewat `[dhcp] tftp_dir`.

### 5. Subsystem Navigator: Where Things Live

| Domain Fitur | Backend Rust | UI / Aset |
|---|---|---|
| Cache per-sesi | `src/cache/*`, `src/backend_cache.rs`, `src/backend.rs`, `src/session/mod.rs` | — |
| Stats & SSE | `src/api/routes_stats.rs`, `src/stats.rs` | `assets/ui/index.js` |
| Klien & DHCP | `src/api/routes_client.rs`, `src/netboot/dhcp.rs`, `src/config.rs` | `assets/ui/index.js` |
| TFTP & iPXE | `src/netboot/tftp.rs`, `src/api/routes_tftp.rs`, `src/netboot/dhcp.rs` | `pxe/` |
| VHD & Super Client | `src/vhd.rs`, `src/vhd_merge.rs`, `src/api/routes_vhd.rs`, `src/cli.rs` | `assets/ui/index.js` |
| GameDisk multi-LUN | `src/scsi_gamedisk.rs`, `src/session/scsi_handler_gamedisk.rs` | — |
| ImageDisk VHD | `src/scsi_imagedisk.rs`, `src/session/scsi_handler_imagedisk.rs` | — |
| Writeback VHD | `src/writeback_gamedisk.rs`, `src/writeback_imagedisk.rs`, `src/writeback_super.rs` | `assets/ui/index.js` |
| Disk & System | `src/api/routes_disk.rs`, `src/backend.rs` | `assets/ui/index.js` |
| Service & Tray | `src/service_manager.rs`, `src/tray.rs`, `src/server_api.rs` | `assets/ui/index.js` |
| Config & Clients | `src/config.rs`, `src/config_manager.rs` | `assets/ui/index.js` |
| Log | `src/api/routes_logs.rs`, logger di `src/main.rs` | `assets/ui/index.js` |

### 6. Perintah Cepat Pengujian & Build (Fast Commands)

```powershell
cargo check
cargo test                      # 56 tests, <1s
cargo test dialog_path          # test tunggal by filter
npm run build:css               # setelah edit assets/ui/*.html/*.js
npm run watch:css               # iterasi UI
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1
```

- `build-release.ps1` menjalankan `build:css`, `cargo build --release`, lalu salin `assets/ui` → `target\release\ui`. `cargo build --release` biasa TIDAK menyalin UI (dashboard 404).
- Deploy = `rust-iscsi-server.exe` + folder `ui/` di sampingnya.
- `cargo test` hanya mencakup logika Rust. Tray, dialog rfd, dan boot klien butuh desktop Windows interaktif/hardware nyata — nyatakan tidak terverifikasi.

### 7. Peta Suite Test
- Test Rust ada di dalam modul `#[cfg(test)]` di file `src/` (total 56 test). Jalankan `cargo test` atau filter nama.

---

## 🔄 Aturan Pemeliharaan Dinamis (Dynamic Maintenance Rule)

> [!IMPORTANT]
> **ATURAN WAJIB BAGI SETIAP AGENT AI**:
> 1. Setiap perubahan (folder, file, modul, endpoint, arsitektur, konfigurasi, atau perilaku): **WAJIB selalu memperbarui peta dan aturan pada `AGENTS.md` ini** dalam perubahan yang sama, agar selalu sinkron dengan *working tree*.
> 2. Peta ini adalah referensi langsung agar sesi baru agent memahami konteks proyek tanpa eksplorasi redundan.
> 3. Jaga deskripsi direktori dan tautan berkas tetap sinkron dengan *working tree*.

---

## 📜 Panduan Operasional & Praktik Terbaik Agent (Portable Best Practices)

### 1. Prinsip Utama
- Instruksi harus kontekstual terhadap repo aktif; jangan berasumsi arsitektur repo lain berlaku.
- Solusi minimalis, rapi, dan menjaga backward-compatibility.

### 2. Berpikir dalam Kode
- Untuk analisis/pencarian/transformasi besar: jalankan skrip pembantu dan cetak hanya kesimpulan, bukan ribuan baris mentah.
- Tangani error dengan `try/catch` atau `?`/`Result` yang kokoh.

### 3. Operasi Repositori & Berkas
- **Sebelum mengedit**: baca file terkait, telusuri pemanggil, pahami dependensi.
- **Saat mengedit**: ubah hanya komponen yang berkaitan; hindari refactoring massal tak diminta.
- **Setelah mengedit**: validasi sintaks dan jalankan test terkait.

### 4. Konteks Khusus Simple-Iscsi
- **Backend**: Rust (tokio, dashmap, parking_lot, tracing, serde, toml, rfd).
- **Frontend**: Vanilla JS + Tailwind CLI; tanpa bundler runtime.
- **Config**: `config.toml` (dibaca dari cwd, template embedded di `assets/config.default.toml`); `clients.toml` per-MAC; `clients.toml.example`.
- **Single Source of Version**: `Cargo.toml`.
- **Port iSCSI**: hanya 3260 atau 3300 (validasi di `src/config.rs`).
- **Writeback cap**: tidak ditegakkan secara sengaja; jangan tambahkan penegakan tanpa instruksi.

### 5. Aturan UI & Performa
- `npm run build:css` wajib setelah perubahan `assets/ui/*.html` atau `*.js`; `tailwind.css` di-commit.
- Ingat menyalin `assets/ui` ke `target\release\ui` (atau lewat `scripts\build-release.ps1`).

### 6. Komunikasi
- Bahasa Indonesia, lugas, teknis, langsung pada pokok masalah.
- Paparkan alasan teknis di balik keputusan arsitektural/perbaikan bug.

---

## CATATAN AKTIVITAS
- 2026-12-30: Writeback Simple-Iscsi diganti dari `.bin` COW episodik ke VHD differencing/dynamic persisten (`src/vhd.rs`, `src/backend.rs`, `src/writeback_imagedisk.rs`, `src/writeback_gamedisk.rs`, `src/session/*`). Base VHD read-only; child VHD `<ip>-<target>.vhd` di `writeback_dirs`. Diketahui: footer child hasil append belum dipulihkan di EOF; server memakai footer copy di awal file.
- 2026-12-30: Hot reload selektif (`src/config_manager.rs`, `src/service_manager.rs`): restart DHCP hanya jika `[dhcp]` berubah, TFTP hanya jika `tftp_dir`/client berubah, socket di-unbind/join sebelum rebind, iSCSI tidak restart. `src/server_api.rs` tidak memanggil `config.update` langsung.
- 2026-12-30: Kompatibilitas CCBoot SCSI: `src/scsi_gamedisk.rs` mengembalikan CHECK CONDITION 0x05/0x20/0x00 untuk WRITE SAME/UNMAP/opcode tak didukung; VPD 0xB0 tanpa UNMAP/WRITE SAME; `src/scsi_imagedisk.rs` memperbaiki panjang alokasi INQUIRY. Verifikasi: 56 test Rust PASS, build release sukses.
- 2026-12-30: Reverse CCBootPNPX/CCBoot: CCBootPNPX hanya driver profil hardware/NIC + pembaca iBFT, bukan transport iSCSI; syarat IQN suffix `:0XX`, tidak cek vendor string. CCBoot.exe memakai INQUIRY vendor `CCBoot`, product `CCBoot iSCSI`, VPD 0x80/0x83, login target `iqn...:0XX`. Base VHD CCBoot dynamic memakai bitmap 512 byte per blok; child VHD Simple standar tanpa bitmap.
- 2026-12-30: Root cause beda boot CCBoot vs Simple: DHCP option 17 Root-Path CCBoot `iscsi:<ip>::3260::<iqn>` vs Simple lama `iscsi:<ip>::3260:0:<iqn>`; `src/netboot/dhcp.rs` disamakan. `pxe/sb-custom/autoexec.ipxe` kini hanya `sanboot ${root-path}` tanpa `sanhook` gamedisk; DHCP/TFTP aktif. User: autoexec tidak berpengaruh; berikutnya cek iBFT dan profil `CCBootPnP\VEN_10EC...` di registry base.
- 2026-12-30: Tuning iSCSI tanpa read cache: Data-In BHS/data/padding/response digabung satu `write_all` (`src/session/data_in.rs`, `src/session/pdu_io.rs`); READ menghapus alokasi buffer ganda (`src/session/scsi_handler.rs`); SO_SNDBUF/SO_RCVBUF iSCSI 2 MiB -> 8 MiB (`src/server.rs`). NIC Realtek server: TX Buffers 128 dan RX Buffers 512 sudah maksimum; Interrupt Moderation sempat Enabled lalu dikembalikan Disabled (dengan Enabled sequential turun ke 750 Mbps); Jumbo Frame tetap Disabled. Verifikasi: 58 test Rust PASS, `cargo build --release` sukses, server PID 12916. Hasil CrystalDiskMark fisik: sequential stuck 750 Mbps, RND4K Q32T16 naik sampai 820 Mbps (diduga efek tuning Data-In/READ, bukan Interrupt Moderation). Target berikutnya sequential 900-950 Mbps.

- 2026-12-31: Service TCP 1000 CCBootClient (`src/ccboot_cmd.rs`, `src/ccboot_cmd/service.rs`) ditambahkan: `online`, `wait_server_command <4 byte IP>`, `get_configs`, `setpnpid`; mapping `setdiskletter <serial>=<letter>;` dari `[[gamedisk]] serial` + `[[gamedisk]] client_drive_letter` D-Z; `change letter serial=letter` dikirim saat mapping berubah. `src/backend.rs` + `src/scsi_gamedisk.rs` memakai `Backend.serial` untuk VPD 0x80 (fallback `MGC%04d`); config `[ccboot_cmd] enabled/port`, UI input Client Drive Letter di modal partisi gamedisk, gamedisk G: (`MGC0001`, `client_drive_letter="D"`) dikonfigurasi. Reverse protocol dicatat di `ccboot_external/docs/CCBOOT_SUPER_NOTES.md`.

- 2026-12-31: Refactor GameDisk client drive letter dari per-client `clients.toml` ke per-disk `[[gamedisk]] client_drive_letter` (D-Z, unik, validasi `validate_config`); `ccboot_cmd::drive_letter_for_gamedisk` + `mapping_for_client` memakai field gamedisk. UI disk management modal alokasi partisi punya input **Client Drive Letter** (`#partition-client-drive`) yang muncul saat role gamedisk; field lama di modal client dihapus. `config.toml` gamedisk G: `client_drive_letter="D"`, `clients.toml` tidak lagi menyimpan game_drive_letter. Server PID 1220, port 1000/3260 aktif, respons `setdiskletter MGC0001=D;`; 56 tests pass.

- 2026-12-31: Fix GameDisk RAW terlihat 0 MB/without partition table: `config::gamedisk_path` kini me-resolve volume `\\.\G:` ke whole physical disk via `backend::resolve_volume_physical_path` (IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS); GameDisk harus expose physical disk agar GPT/partition table terlihat client. `writeback_gamedisk` overlay 2MB dynamic di atas physical disk. Test 56 pass; server PID 6832; child G lama dihapus.

- 2026-12-31 checkpoint: GameDisk auto-attach via `pxe/sb-custom/autoexec.ipxe` (`sanhook --drive 0x81 ${170:string}`, boot image `0x80`); GameDisk volume `\\.\G:` resolve ke `\\.\PhysicalDrive3` agar GPT terlihat; UI kartu disk menampilkan `Client drive : D`. Commit `61fc13f`, `d42ac1e`, `134ab0b` ter-push; server PID 6832; 56 tests pass. Catatan lengkap reverse CCBoot/CCacheX/CCBootPNPX ada di `ccboot_external/docs/CCBOOT_SUPER_NOTES.md`.
- 2026-12-31: Fix GameDisk tetap `D:` di PC-04: payload `wait_server_command` ternyata ASCII hostname (`wait_server_command PC-04\r\n`), bukan 4 byte IP; parser `ClientCommand::WaitServerCommand(String)` + handler memakai IP socket, antrean awal `setdiskletter` diisi saat startup dan client baru; log debug raw dihapus. Root cause drive letter: `CCBootClient.exe` (`sub_1400c23c0`) mencocokkan **volume serial** via `GetVolumeInformationW` (`%08X`), bukan serial VPD `MGC0001`. `ccboot_cmd::command_serial` membaca volume serial dari volume GameDisk (`G:` -> `73BADFE0`), fallback `effective_serial` untuk VPD; `setdiskletter 73BADFE0=G;` berhasil membuat PC-04 `G:`. 56 tests pass; release rebuild + restart (PID 9596, port 1000/3260 aktif); catatan reverse diperbarui di `ccboot_external/docs/CCBOOT_SUPER_NOTES.md`.
- 2026-12-31: Auto-delete writeback VHD saat sesi berakhir (`src/writeback_cleanup.rs`, wiring `src/session/mod.rs`): ImageDisk normal `<ip>-<target>.vhd` + semua GameDisk child `<ip>-G*.vhd` dihapus setelah flush, `drop(context)`, dan `writer_handle.await`, termasuk disconnect/timeout. SuperClient (`[windows] super_client_ip` cocok) mempertahankan semua writeback; `*_super.vhd` tidak pernah dihapus cleanup dan tetap dikelola API commit/discard. 61 test Rust PASS; build release sukses; server restart PID 12500 (port 1000/3260 aktif); commit `c1ee979`; verifikasi manual klien normal vs SuperClient pending user.
- 2026-12-31: Fitur **Rename in Booting** (`src/pxe_rename.rs`, `src/netboot/pxe_http.rs`, `assets/ui/*`): field client `rename_boot`, default sentral `[dhcp] rename_boot_default` + `pxe_http_port=8081`; HTTP LAN `/pxe?mac=...` mengembalikan script boot normal atau form rename, `/rename` validasi hostname/IP unik lalu update `clients.toml` (`rename_boot=false`), script hasil `sleep 10` lalu reboot; fallback TFTP `autoexec-fallback.ipxe` untuk 3 folder PXE; helper `scripts/install-rename-pxe.ps1`; UI checkbox Rename in Booting di DHCP sentral dan modal client; 69 test Rust PASS, `npm run build:css` sukses; commit Task1-4 (terakhir `feat(pxe): bootstrap rename in booting dan pengaturan UI`).
- 2026-12-31: Auto-add DHCP kini memilih `next_server` iSCSI dari `[dhcp] nic_ips` berdasarkan IP paling sedikit dipakai (fallback `next_server` global), dan alokasi IP klien baru skip IP yang sudah dipakai di `clients.toml`/lease serta dibatasi `start_ip..end_ip` (`src/netboot/dhcp.rs`). Tombol UI Auto-Allocate tetap round-robin untuk klien lama. 71 test Rust PASS; release rebuild + restart.
- 2026-12-31: Writeback cleanup berbasis siklus boot (`src/writeback_lifecycle.rs`): TFTP RRQ dan HTTP `/pxe` menghapus semua child VHD non-super milik IP klien sebelum boot (gagal hapus => error/503), sesi terakhir membersihkan setelah grace 10 detik (config `[writeback] cleanup_grace_seconds`), reconnect dalam grace memakai child sama, SuperClient mempertahankan `*_super.vhd` tetapi GameDisk tetap cleanup. Tuning DHCP/TFTP: buffer UDP 1 MiB, DHCP nonblocking reply fallback broadcast, TFTP RFC 7440 windowsize (1..32) + buffer blok reusable. 71 test Rust PASS; commit Task1-3 (`bc318d5`, `211212a`, `f42acd4`) + Task4 (`5d12456`).

- 2026-12-31: Tuning writeback VHD: child differencing kini memakai blok 128 KB (parent tetap 2 MB), `diff_write_blocks` hanya menulis sektor yang berubah dengan bitmap per-sektor tanpa copy seluruh blok parent, `diff_read_blocks` fallback parent membaca rentang sesuai offset/blok, `write_blocks_concurrent` ikut update bitmap, dan `vhd_merge` mendukung child blok lebih kecil dari parent (grouping 16 child block per parent block) dengan append-only CoW. Test `test_small_block_child_sparse_and_merge` + total 72 test PASS; release rebuild + restart PID 12464; port 1000/3260/8081/8080 aktif.
- 2026-12-31: Writeback VHD child/overlay dibuat sebagai NTFS sparse file (`src/fs_utils.rs`: `mark_sparse` FSCTL_SET_SPARSE + `allocated_size` GetCompressedFileSizeW; dipanggil di `VhdBackend::create_differencing`/`create_dynamic`). Payload kecil tidak lagi mengalokasikan blok 128 KB penuh; ukuran fisik mengikuti data tertulis tanpa compaction. `/api/writeback/files` kini melaporkan `size` = ukuran fisik teralokasi dan `logical_size` = ukuran logis. Test sparse + API PASS (76 total).
- 2026-12-31: Optimasi latency blok kecil: fast path READ cache-hit tanpa `spawn_blocking`/task spawn (`Backend::read_blocks_cached`, `SessionContext::try_handle_read_hit`), statistik I/O memakai `client_handle` + `record_read_for`/`record_write_for` tanpa alokasi String per I/O. 83 test Rust PASS; release rebuild + restart PID 9912.
- 2026-12-31: Per-image read cache (config `[image_cache]`, cache preallocated 64 KB page per image, `src/cache/image.rs`, `src/backend.rs`, `src/writeback_imagedisk.rs`): base VHD pages read via cache untuk diff child yang belum teralokasi (memeriksa semua BAT child `0xFFFFFFFF`), bypass otomatis setelah block child teralokasi; cache hanya ImageDisk non-Super (`SuperClient` tanpa shared cache); reload resize/remove via `config_manager`, commit SuperClient memanggil `invalidate`, stats di `/api/stats` (`image_caches`). Test 91 PASS; config lokal image `11` = 1024 MB; release rebuild + restart PID 4788, RSS ~1037 MB.
- 2026-12-31: UI tab Image Manager menambah panel Per-Image Read Cache (max_total_mb, read_mb per image, statistik used/capacity/hit/miss/evict); disimpan via POST `/api/config/json`; build CSS + release, restart PID 4736.
- 2026-12-31: Catatan cache image saat update: commit SuperClient sudah memanggil `invalidate`; restore snapshot VHD (`post_vhd_restore`) dan ganti file/path base manual belum meng-invalidate cache (gap, perlu ditambal). SuperClient yang di-disable tanpa commit aman karena base image tidak berubah dan mode super tidak memakai image cache. UI Per-Image Read Cache + build CSS/release sudah ter-deploy (server PID 4736); commit `9595638` + docs checkpoint.
- 2026-12-31: Restart layanan sinkron + UI: endpoint `/api/services/restart|stop|start` kini menunggu `ServiceManager` selesai; tombol Restart DHCP/TFTP di Pengaturan Sentral dan button dashboard memakai `data-service`, disable bersama, polling `/api/services/status` sampai `Running`/`Error` (timeout 15s); tipografi UI diseragamkan inline Tailwind (judul 14px, body 12px, helper 8px); build CSS/release, restart PID 11884, verifikasi endpoint restart DHCP + UI OK.
- 2026-12-31: UI refinement + responsif: tombol `.btn-secondary`/`.btn-danger` konsisten, tipografi 14/12/10 (hapus `text-[8px]`), sort klien numerik per IP di Dashboard/Client Manager/modal; CSS responsif di `assets/ui/input.css` (≥1280 tetap 14/12/10; 768–1279 13/11/10; <768 12/10/9 + tombol/sel/input compact; ≤380 padding tombol lebih ramping); tombol Image Manager `white-space: nowrap` + `flex-nowrap`, tabel fixed hanya di xl + kolom Aksi lg 32% (commit `ee2c283`, `e758222`, `581fc59`).
- 2026-12-31 checkpoint: paket publik `release-public/` dibuat oleh `scripts/build-release.ps1` (exe, `install-server.bat`, `ui/`, `pxe/`, `scripts/`, `helper/`; tanpa `config.toml`/`clients.toml` karena auto-create saat start). `scripts/install-server.bat` sementara: UAC admin, firewall TCP 3260/3300/8080/8081/1000 + UDP 67/69, siapkan bootstrap PXE HTTP 8081, jalankan server bila belum berjalan; tanpa Windows service/Task Scheduler (autostart lewat shortcut Startup). Server produksi PID 8792 di port 1000/3260/8080/8081; commit `5f6f195`, `3e7c264`.
- 2026-12-31: Entry point dev untuk release: `scripts/prepare_installer.bat` menjalankan `build-release.ps1` dan menyiapkan `release-public/` (installer sementara `install-server.bat`; tahap ini nanti diganti build Inno Setup installer). `install-server.bat` diperbaiki: elevasi UAC `Start-Process -FilePath '%~f0' -Verb RunAs` dan kurung di dalam echo blok `if` dihapus (error `. was unexpected at this time.`), commit `a75a08f`.
- 2026-12-31: Fix log `TFTP Socket error: connection was forcibly closed by the remote host` (WSAECONNRESET 10054) di `src/netboot/tftp.rs`: error dari `recv_from` socket transfer ephemeral saat klien menutup port (ICMP Port Unreachable), bukan konflik port 69. Transfer kini berhenti dengan warning bila `ConnectionReset`/`ConnectionRefused`/`ConnectionAborted`; error socket lain juga abort transfer. Test Rust 91 PASS; release-public rebuild.
- 2026-12-31: TFTP fallback OACK (`src/netboot/tftp.rs`): jika client menutup port saat OACK (ConnectionReset/Refused/Aborted), mengirim TFTP ERROR, atau OACK timeout, IP client ditandai 5 menit agar request TFTP berikutnya dilayani tanpa negosiasi opsi (langsung DATA blksize 512/windowsize 1) sehingga firmware PXE lama tetap bisa boot. 91 test PASS; release-public rebuild.
- 2026-12-31: TFTP multi-LAN source mismatch fix (`src/netboot/tftp.rs`): listener kini bind per IP dari `[dhcp] nic_ips`, `next_server`, dan `server.address` (fallback wildcard), tiap RRQ diproses dengan local IP socket penerimanya, dan socket transfer/error di-bind ke IP lokal tersebut sehingga balasan TFTP berasal dari IP yang sama dengan tujuan RRQ/DHCP next_server. Penyebab klien PXE gagal: RRQ ke 10.10.10.12 dibalas dari 10.10.10.11. 91 test PASS; release-public rebuild.
- 2026-12-31: Toggle sementara **CCBoot Command (Port 1000)** ditambahkan di UI Pengaturan Sentral tepat di bawah CCacheX Client Cache (`global-ccboot-cmd-enabled` di `assets/ui/index.html`, load/save `ccboot_cmd.enabled` di `assets/ui/index.js`); port dipertahankan (default 1000). Save memicu hot-reload `config_manager` untuk restart/stop layanan CCBoot command. build release-public selesai.
- 2026-12-31: Hasil tuning iSCSI mencapai **850 Mbps** pada klien fisik diskless. Catatan benchmark: pengukuran sebelumnya memakai cluster size 4K; untuk workload diskless minimal cluster 32K dan 64K, sehingga angka 4K tidak memadai sebagai acuan performa. Dengan konfigurasi/ukuran cluster yang sesuai, throughput sudah menyentuh 850 Mbps dan dianggap memuaskan.
- 2026-12-31: Writeback allocation kini round-robin per jenis writeback (image & GameDisk) lintas `writeback_dirs`; file child VHD yang sudah ada di salah satu direktori tetap dipakai ulang. Fresh boot cleanup dibuat toleran: kegagalan baca/hapus file writeback (mis. masih terkunci sesi lama saat client reboot cepat) hanya di-log warning dan tidak lagi menggagalkan TFTP/PXE boot.
- 2026-12-31: Fallback OACK per-IP 5 menit di `src/netboot/tftp.rs` dihapus karena memicu `TFTP client mengirim Error: kode 4` saat client restart (client menolak DATA tanpa OACK). TFTP kini selalu negosiasi OACK bila opsi diminta; log error dipisah antara fase OACK dan transfer DATA. 91 test PASS.
- 2026-12-31 final checkpoint: TFTP Error kode 4 saat client restart teratasi dengan menghapus fallback OACK per-IP (`src/netboot/tftp.rs`; TFTP selalu OACK bila opsi diminta), sudah terverifikasi user tanpa error. Writeback GameDisk/ImageDisk memakai VHD sparse: ukuran virtual disk tetap (GameDisk = physical disk, ImageDisk = base image), kapasitas server dihitung dari **size on disk / allocated** (`size` di `/api/writeback/files`, `logical_size` terpisah); cleanup toleran warning untuk file terkunci, round-robin lintas `writeback_dirs`, SuperClient mempertahankan `_super.vhd` tetapi GameDisk tetap dibersihkan. 91 test PASS; `release-public/` sudah dibuild; server lokal PID 9960 (port 1000/3260/8080/8081). Commit terakhir `ae8d9a2`.
- 2026-12-31: Fixed client 26H2 stuck di logo Windows + server menerima ~1 Gbps terus-menerus. Root cause: `handle_data_out` membaca Buffer Offset Data-Out dari field DataSN (`custom_bhs[4..8]`) alih-alih Buffer Offset RFC (`custom_bhs[8..12]`), sehingga sequence Data-Out multi-PDU rusak (23H2 lolos karena tiap R2T hanya 1 PDU di offset 0). Diperbaiki di `src/session/scsi_handler.rs`; handler write ImageDisk/GameDisk kini memakai panjang dari CDB (`num_blocks * block_size`) sebagai `expected_len`; test parser disesuaikan. 91 test PASS.
- 2026-12-31 final checkpoint: Fix 26H2 stuck di logo Windows + server menerima ~994 Mbps terus-menerus selesai di commit `9c1e81b` (Data-Out Buffer Offset dibaca dari `custom_bhs[8..12]`, DataSN dari `custom_bhs[4..8]`; `expected_len` write dari CDB; test parser bisa untuk layout RFC). 91 test PASS; `release-public/` sudah dibuild 19:52; server produksi perlu restart dengan binary baru. Working tree bersih selain file untracked lama.

## RENCANA REFACTOR 200 BARIS
- Backend (25 file Rust >200 baris): `docs/superpowers/plans/2026-12-31-backend-200-line-refactor.md` (15 task, mechanical extraction per subsistem, tanpa ubah perilaku).
- Frontend (`assets/ui/index.js` 3049, `index.html` 1087, `input.css` 490): `docs/superpowers/plans/2026-12-31-frontend-200-line-refactor.md` (9 task; CSS dipecah via `@import`, HTML partial + `scripts/build-html.js`, JS classic script berurutan; artefak generated `index.html`/`tailwind.css` dikecualikan dari batas 200).
- Verifikasi kedua plan wajib memakai **Blood Browser** (`C:\Users\lannnn\AppData\Local\Programs\Blood Browser\blood-browser.exe`): screenshot semua tab/modal, desktop `1440x1000` + mobile `390x844`, light/dark, cek console/request error dan tampilan masuk akal.

## Peta Modul Backend (Refactor <=200 Baris)
- `src/main.rs` entry minimal; `src/app.rs` alur startup/shutdown; `src/logging.rs` rotasi log + `src/logging_tests.rs`.
- `src/session/` dipecah: `mod.rs`, `types.rs`, `context.rs`, `setup.rs`, `tasks.rs`, `reader.rs`, `pdu_io/`, `scsi_handler/`.
- `src/api/routes_{client,disk,tftp,vhd}.rs` + subfolder per fitur (`superclient_*`, `writeback`, `folders`, `backups`).
- `src/server_api/` = `parse`, `routes_services`, `routes_api`, `routes_assets`; `src/config_manager/`, `src/service_manager/`, `src/tray/` modular.
- `src/netboot/tftp/` (`helpers`, `request`, `transfer`), `src/netboot/pxe_http/tests.rs`, `src/pxe_rename/` (`query`, `render`, `handlers`, `tests`).
- `src/cache/image/` (`cache`, `tests`); `src/stats/` (`recording`, `logging`, `tests`); `src/fs_utils/tests.rs`.
- `src/scsi_gamedisk/` (`commands`, `tests`), `src/scsi_imagedisk/` (`inquiry` + dispatcher/test di root).
- Semua file Rust backend <=200 baris; 91 test PASS.

## Peta Modul Frontend (Refactor <=200 Baris)
- Sumber: `assets/ui/partials/*.html` (12 partial, dirender oleh `scripts/build-html.js` menjadi `assets/ui/index.html`), `assets/ui/js/*.js` (24 classic script berurutan), `assets/ui/input.css` + `assets/ui/css/{utilities,theme,dark,responsive}.css`.
- Build UI: `npm run build:html` (partial → `index.html`), `npm run build:css` (Tailwind → `tailwind.css`), `npm run build:ui` (keduanya); `scripts/build-release.ps1` memanggil `npm run build:ui`.
- Artefak generated `assets/ui/index.html` dan `assets/ui/tailwind.css` dikecualikan dari batas 200 baris. Semua sumber frontend <=200 baris.
- Verifikasi frontend: `node --check assets/ui/js/*.js`, `npm run build:ui`, Blood Browser eval tab/modal tanpa console error, dan screenshot desktop 1440x1000 + mobile 390x844 light/dark.
- 2026-12-31: Pengaturan sentral kini menerapkan perubahan layanan secara sinkron lewat `plan_config_reload` + `apply_config_file` + `ServiceManager::apply_reload_plan`: DHCP, TFTP, dan CCBoot port 1000 di-start/stop/restart selektif tanpa pernah me-restart iSCSI; watcher tetap idempotent fallback dan reload diserialisasi dengan `SharedConfig.reload_lock`. API `POST /api/config/json` mengembalikan status layanan nyata, endpoint `/api/services/*` mendukung `ccboot_cmd`, dan UI Pengaturan menampilkan status CCBoot langsung setelah simpan. File baru: `src/config_manager/{plan,reload,watch}.rs`, `src/service_manager/reconcile.rs`, `src/server_api/routes_config.rs`; semua file sumber Rust/frontend <=200 baris. 96 test PASS; smoke test API toggle CCBoot membuktikan `ccboot_cmd` Running/Stopped langsung berubah sementara iSCSI tetap Running; `release-public/` dibuild ulang; server lokal PID 10464.
- 2026-12-31: Audit ulang batas 200 baris: seluruh file kode Rust/frontend/scripts <=200 baris (tertinggi Rust 200: `src/vhd_merge/merge.rs`, `src/session/tasks.rs`; frontend 196: `assets/ui/js/merge.js`); hanya dokumentasi >200 (`DOCUMENTATION.md`, `AGENTS.md`). User konfirmasi boot biasa aman; lanjut pantau bug baru.
- 2027-01-01: Menjelaskan GameDisk writeback VHD 30GB logis vs ~5GB size on disk: VHD dynamic sparse blok 2MB (`src/writeback_gamedisk.rs:12`); tiap blok tersentuh memperpanjang panjang logis file via `set_len` (`src/vhd/write.rs`), tetapi hanya bitmap + data non-nol yang dialokasikan (`src/vhd.rs:60`), sehingga hole tetap sparse; ImageDisk memakai child differencing blok 64KB (`src/vhd/create_diff.rs:23`) sehingga selisih logis-fisik tidak sejauh GameDisk.
- 2027-01-01: Rekomendasi writeback GameDisk: biarkan dynamic overlay 2MB sparse; jangan diubah meniru ImageDisk differencing 64KB karena base GameDisk berupa raw physical disk (bukan VHD parent), dan 2MB menekan overhead BAT/bitmap serta fragmentasi untuk I/O game. Gap 30GB logis vs ~5GB fisik adalah by design; cukup pantau pemakaian dan cleanup.
- 2027-01-01: Brainstorming fitur ShaderCache (belum implementasi): rencana CRUD source path client (mis. `%LOCALAPPDATA%\AMD\DxCache`) ke destination GameDisk `ShaderCache\<hostname>\<game>`, copy saat PC mati, dan mklink sebelum boot. Temuan kritis: writeback ImageDisk dan GameDisk normal bersifat ephemeral (`fresh_boot`/`end_session` menghapus VHD), mklink ke G: tetap memakai writeback dan hilang saat shutdown; copy saat PC mati berisiko race dengan cleanup, butuh mount VHD, dan menulis base GameDisk saat session aktif berisiko. Rekomendasi: simpan cache persisten di luar overlay (SMB share atau LUN/VHD persisten per client) + startup script client untuk junction, atau sync worker dengan lifecycle lock jika tetap di GameDisk.
- 2027-01-01: Lanjutan brainstorming ShaderCache: startup/logon script terlambat untuk cache global `%LOCALAPPDATA%\AMD\DxCache` karena DWM sudah membuka path; solusi: link dibuat offline di base image atau boot-start service, atau redirect hanya path game-specific (mis. Apex) yang diakses setelah game jalan dan biarkan global DxCache lokal. Copy offline VHD via `diskpart`/`Mount-VHD` + robocopy teknis bisa, tetapi integrasi dengan cleanup lifecycle, raw GameDisk shared, dan sesi aktif berisiko; butuh maintenance lock, serialisasi, dan mount/dismount aman.
- 2027-01-01: Brainstorming lanjutan ShaderCache: jika link offline di base image bersama, target harus fixed; per-client LUN persisten (mis. `S:`) membuat link offline `%LOCALAPPDATA%\...\Cache` -> `S:\ShaderCache\<game>` konsisten di semua client dan cache ditulis langsung ke VHD persisten per-hostname tanpa copy shutdown. Jika tetap harus ke base GameDisk `ShaderCache\<hostname>`, link harus di-inject per-client/preboot dan harvest dilakukan dari overlay VHD sebelum cleanup via `diskpart`/`Mount-VHD` + robocopy, dengan lifecycle lock, maintenance lock base, serialisasi, dan tahan race fresh_boot; Windows mount/copy mudah, kompleksitas ada di lifecycle dan raw shared GameDisk.
- 2027-01-01: User setuju opsi storage persisten dan menamai fitur "Personal Disk": VHD persisten per-client (bukan writeback/ephemeral) di direktor Personal Disk, di-attach sebagai LUN tambahan sehingga client menulis shader cache langsung ke sana; link offline di golden image ke path fixed mis. `S:\ShaderCache\<game>`; tidak perlu copy saat shutdown dan tidak terkena cleanup. Brainstorm komponen: manager VHD personal, attach LUN sebelum DWM/Windows (extra LUN di target boot atau mekanisme GameDisk), drive letter stabil, format NTFS awal, CRUD Personal Disk + ShaderCache rules, folder `ShaderCache\<game>`; belum implementasi.
- 2027-01-01: Brainstorming Personal Disk + superclient sekali inisiasi: Personal Disk disimpan sebagai VHD per-hostname di folder khusus; template VHD diformat NTFS sekali lalu di-clone ke semua client agar identitas volume/disk signature sama sehingga drive letter `S:` dan junction offline di golden image berlaku untuk semua client. Inisialisasi drive letter + junction dilakukan sekali di superclient lalu disable dengan Commit (merge ke base image); isi Personal Disk tetap terpisah per client. Jika VHD diformat terpisah dengan signature unik, mapping `S:` tidak otomatis sama dan perlu assign per client/script. Aman selama hanya satu personal disk aktif per Windows dan tidak mount dua VHD ber-signature sama bersamaan; hindari menulis base saat commit. Personal disk manager perlu provisioning dari template + folder rule.
- 2027-01-01: Brainstorming struktur folder ShaderCache di Personal Disk: database/config menjadi sumber aturan tetap; tiap rule menyimpan folder relatif unik (mis. `ShaderCache\AMD\DxCache`, `ShaderCache\Apex`, `ShaderCache\Valorant`). Karena Personal Disk sudah per-client, tidak perlu segmen hostname di dalam disk. Menambah rule bersifat aditif: update template untuk client baru, lalu pastikan folder dibuat di semua VHD personal existing secara offline/idempoten tanpa menghapus folder lama; data cache lama tetap. Rule baru yang butuh junction global/DWM perlu update golden image sekali (bisa batch beberapa rule sekaligus via superclient commit); rule game-specific bisa lewat startup agent/script. Rename/delete rule tidak otomatis memindah/menghapus folder cache; folder lama dipertahankan atau dibersihkan manual. Folder duplikat ditolak database.
- 2027-01-01: Brainstorming UX sinkronisasi ShaderCache Personal Disk: tab ShaderCache punya tombol **Selaraskan**; backend memproses personal disk satu per satu (satu VHD di-mount pada satu waktu karena signature clone sama). Disk yang offline diselaraskan (buat folder rule baru secara idempoten), yang online dilewati dan ditandai flag/status belum selaras (`pending/online`) di UI; tidak perlu menunggu semua client offline. Status disimpan di state Personal Disk, lock mencegah sesi iSCSI dimulai saat VHD sedang di-mount, error ditandai dan bisa di-retry. Sync folder Personal Disk terpisah dari update junction golden image via superclient commit.
- 2027-01-01: Brainstorming source path ShaderCache: rule menyimpan path simbolik Windows dengan environment variable seperti `%LOCALAPPDATA%\AMD\DxCache`, `%USERPROFILE%`, `%APPDATA%`; folder tujuan Personal Disk tetap relatif (`ShaderCache\AMD\DxCache`) sehingga sync folder tidak perlu tahu username. Server tidak boleh mengekspansi variable dengan environment proses server (service SYSTEM); ekspansi harus di konteks user target/client atau profile root eksplisit. Junction offline di golden image butuh path konkret: aman jika semua client memakai akun/profil image yang sama dan dibuat sekali di superclient; jika user/profil berbeda atau multi-user perlu agent/service yang membuat junction per profil (Default profile tidak bisa diandalkan). Jika multi-user ingin cache terpisah, destination bisa memakai subfolder user; jika tidak, cache bisa dipakai bersama di S:.
- 2027-01-01: Klarifikasi scope tombol **Selaraskan** ShaderCache: hanya membuat/menyinkronkan folder rule di VHD Personal Disk (offline mount, idempoten); belum ada tools otomatis yang membuat junction/mklink di golden image Windows. Junction saat ini manual lewat superclient: `mklink /J "%LOCALAPPDATA%\AMD\DxCache" "S:\ShaderCache\AMD\DxCache"` (target folder harus sudah ada di S:, source lama dibersihkan/dipindah dulu), lalu disable superclient dengan Commit. Rencana tools lanjutan bisa berupa generator script/helper di superclient untuk membuat junction dari rule database, atau agent boot/logon untuk path game-specific; path global/DWM tetap perlu offline image commit.
- 2027-01-01: Brainstorming tools junction offline dan path Personal Disk: folder tujuan rule jangan hardcoded `ShaderCache`, jadikan field relatif di database (default `ShaderCache\...` boleh, bisa diubah, unik, tanpa `..`), sehingga target junction `S:\<folder>`. Mount VHD jangan bergantung drive letter: mount ke folder/mount point stabil (`\mnt\...`) atau volume GUID path; satu VHD dalam satu waktu. Saat membuat junction offline di image/VHD, source path di dalam mounted volume ditentukan dari profil user di volume itu (`<mount>\Users\<user>\AppData\Local\...`), bukan environment server; variable rule dipetakan offline: `%USERPROFILE%`=`<mount>\Users\<user>`, `%LOCALAPPDATA%`=`<user>\AppData\Local`, `%APPDATA%`=`<user>\AppData\Roaming`, `%ProgramData%`=`<mount>\ProgramData`, `%SystemRoot%`=`<mount>\Windows`. Target junction tetap string client `\??\S:\<folder>` dan tidak perlu S: ter-mount di server (gunakan API reparse point bila perlu). Tool masa depan bisa pilih image/VHD → mount offline → buat junction dari rule DB → unmount; tetap perlu lock tidak ada sesi aktif/backup.
- 2027-01-01: User verifies manual mount + `mklink` works: junction di dalam VHD yang di-mount bisa dibuat dengan target `S:\...` asalkan drive letter `S:` tersedia di client saat boot; `S:` tidak perlu ada di server. Aman dengan syarat VHD offline/tidak ada sesi aktif, mount satu personal VHD dalam satu waktu (signature clone sama), target folder di Personal Disk sudah dibuat via Selaraskan, source lama dipindah/dibersihkan sebelum junction, dan perubahan golden image lewat superclient/Commit atau offline mount yang bersih + backup.
- 2027-01-01: Koreksi keamanan sync/mount: JANGAN mount VHD Personal Disk saat sesi iSCSI client masih aktif dengan alasan client akan bluescreen. Mount bersamaan = dua writer (kernel client + host server) ke NTFS/VHD yang sama; bisa merusak MFT/bitmap/VHD, cache hilang, chkdsk, atau VHD gagal dipakai, dan BSOD bukan mekanisme proteksi. Sync harus skip client online dan menandai pending; jika perlu paksa offline, hentikan sesi iSCSI dengan flush/clean logout dulu, lalu mount. Untuk base image lebih fatal karena dipakai semua client.
- 2027-01-01: Klarifikasi risiko mount saat client aktif: VHD Personal Disk hanya milik satu client; mount saat client itu aktif berisiko merusak personal disk/cache client itu sendiri (bukan image/Personal Disk client lain). Base image Windows dipakai bersama: mount/edit saat ada client aktif berisiko merusak image untuk semua. Karena 1-2 client bisa hidup 24/7, sync harus per-client: yang offline diproses, yang online di-skip + flag pending dan diselaraskan saat offline/reboot; lock sesi mencegah mount bersamaan. Untuk client yang hampir tidak pernah reboot, folder rule game-specific bisa dibuat runtime oleh agent client, sedangkan perubahan path global/DWM butuh maintenance/superclient commit.
- 2027-01-01: Koreksi alur Super Client commit: semua client yang memakai base image yang sama harus OFFLINE sebelum commit/merge, bukan hanya PC yang menjadi superclient. PC1 yang masih aktif membaca base image saat PC2 commit dapat mengalami inkonsistensi/korupsi karena merge menulis ke base VHD yang sedang menjadi parent writeback PC1. Urutan benar: matikan semua client image tersebut (termasuk PC1) → commit/merge selesai → nyalakan/restart PC1. `src/api/routes_client/superclient_commit.rs` saat ini hanya memvalidasi IP superclient yang dikirim; perlu guard tambahan agar commit ditolak jika masih ada sesi aktif client lain yang memakai image key sama.
- 2027-01-01: Brainstorming live commit Super Client saat client lain aktif: merge in-place ke base VHD tidak aman, tetapi bisa dibuat aman dengan **atomic base swap / versioned base**: merge `_super.vhd` ke salinan base baru (`base.v2.vhd`), base lama tetap immutable untuk sesi aktif (PC1), setelah merge selesai update pointer image_manager secara atomik untuk sesi/reboot baru; PC1 yang masih memakai base lama boleh crash/bluescreen, image aman, restart akan memakai base baru. Perlu sparse-aware copy base, lock merge per image, blokir superclient baru saat merge, invalidasi cache image setelah publish, dan reference tracking agar base lama baru dihapus setelah tidak ada sesi/reader yang memakainya. Alternatif jangka panjang: immutable committed layer chain tanpa copy base.
- 2027-01-01: Catatan ukuran live commit: copy penuh base ke `Windows.v2.vhd` memang menduplikasi ukuran/logical dan blok teralokasi base (sparse copy hanya menghemat hole, tetap butuh ruang sebesar data teralokasi + base lama sementara). Alternatif hemat: **committed delta layer chain** — `_super.vhd` yang sudah berupa differencing kecil dipromosikan menjadi layer permanen; sesi baru membaca base lama + layer + writeback baru, sesi PC1 tetap base lama + writeback lama; atomic switch pointer layer; tidak copy base. Layer bisa di-flatten saat semua client offline jika perlu. Perlu dukungan backend membaca multi-layer/chain di server.
- 2027-01-01: Koreksi analisis merge Super Client setelah baca kode: `vhd_merge::merge_vhd_sync` sebenarnya **append-only copy-on-write** — blok parent lama tidak ditimpa; blok hasil merge ditulis di EOF (`append_parent_block`) dan BAT parent baru ditulis di akhir, footer ditulis ulang. Sesi aktif (PC1) memegang `VhdBackend` dengan BAT lama di memori, jadi tetap membaca blok lama dengan aman; ini menjelaskan kenapa commit ala CCBoot saat PC1 jalan terlihat aman, dan tidak perlu copy `Windows.v2.vhd` penuh. Namun masih ada race yang harus ditutup untuk live commit: (1) BAT table update di file tidak atomik dan sesi baru yang dibuka saat merge bisa membaca BAT parsial → gate/blokir sesi baru untuk image itu selama publish BAT; (2) image cache global dikunci `image_key` dan sesi lama bisa mengisi ulang cache dengan blok lama setelah invalidasi → butuh generation/version cache per sesi atau old session tidak boleh insert cache; (3) backup/restore BAT bila merge error; (4) lock merge per image dan pastikan superclient offline; (5) blok lama orphan bisa dikompaksi saat semua client offline. Kesimpulan: PC1 boleh tetap online saat PC2 commit jika race cache/BAT ditutup; restart PC1 akan memakai BAT baru.
- 2027-01-01: Klarifikasi lanjutan: client normal tidak pernah menulis base image (read-only); write hanya ke child writeback. Merge superclient adalah satu-satunya penulis base dan bersifat append-only; blok lama tidak ditimpa sehingga sesi aktif yang memegang BAT lama tetap aman. Jadi risiko live commit bukan dua penulis data, melainkan konsistensi server-side saat publish: BAT table update non-atomik untuk sesi baru, dan cache image global bisa dipenuhi blok lama oleh sesi lama. Jika gate sesi baru + cache generation/isolasi + backup BAT ditangani, PC1 aktif saat PC2 commit aman; tidak perlu semua client offline.
- 2027-01-01: Disepakati fitur compact/compress VHD image hanya boleh saat semua client pengguna image offline (exclusive lock, tidak ada sesi/reader/cache aktif), karena menulis ulang BAT/relokasi blok; dijalankan manual saat maintenance, bukan tiap commit. Workflow: cek zero active sessions untuk image -> blokir sesi baru -> invalidate/lepas cache -> buat VHD compact baru (copy blok hidup, rebuild BAT, footer) atau in-place dengan backup -> verifikasi -> switch pointer atomik -> hapus file lama setelah aman. Tombol compact di UI disabled/ditolak jika masih online; tampilkan ukuran sebelum/sesudah.
- 2027-01-01: **Personal Disk + ShaderCache selesai diimplementasikan (9 task plan).** Config `[personal_disk]` (`enabled`, `vhd_dir`, `drive_letter`, `lun`, `rules[].name/source_path/destination`) dengan validasi path/duplikat/karakter berbahaya; template VHD persisten `PersonalDisk-Template.vhd` + clone per client di `personal_disk/<client_id>.vhd` (client_id hostname sanitized, fallback MAC); mount/attach via diskpart script sementara; rule folder dibuat saat template/clone sync; session memasang personal disk sebagai LUN tambahan tanpa memutus iSCSI; manager memblokir sesi saat sync memakai client (`mark_mounted`/`begin_session`), sync offline skip client online; API `GET /api/personal-disks`, `POST /api/personal-disks/template`, `POST /api/personal-disks/sync`; UI tab Personal Disk (rule CRUD, template, sync, status client, polling 1 detik). Commit: `5679a71`, `8fffbae`, `de401fe`, `1b35e25`, `bf64bcc`, `07b7fa6`, `f41baea`, `04136a8`. Verifikasi: `cargo test` 106 passed, audit semua file kode/UI ≤200 baris, release-public dibangun ulang.
- 2027-01-01: UI/UX refresh + bind reporting selesai (plan `docs/superpowers/plans/2027-01-01-uiux-bind-logging.md`). Phase A: pure `src/netboot/bind_plan.rs` (TFTP explicit bind plan wildcard fallback, DHCP sender resolution, summary tests); DHCP logs now distinguish receiver wildcard `0.0.0.0:67 (broadcast semua NIC)` vs actual sender IP; TFTP logs actual bound IPs (bukan hardcoded 0.0.0.0); `ServiceBindReport` + `GET /api/services/bind`; dashboard service cards menampilkan bind DHCP/TFTP aktual. Phase B: design system `assets/ui/css/components.css` (typography floor 12/13/15, judul h1 22/h2 16/h3 15, tombol/input 36–38px, card radius 12, table, badge, focus ring) + `storage.css`; sidebar dikelompokkan dengan ikon + mobile drawer/backdrop/Escape/aria; dashboard, clients table, modal, form, VHD/Personal Disk/Disk Management/Settings/Logs memakai semantic classes. `responsive.css` kini layout-only tanpa mengecilkan font di bawah 12px. Commits Phase A: `269e626`, `f5e5b21`, `67912d9`, `b8ac1ce`; Phase B: `40bbb94`, `365d2e5`, `4a8ac6a`, `f255169`, `29ae0b2`. Verifikasi: `cargo test` 112 passed, `npm run build:ui` sukses, semua JS lolos `node --check`, audit file kode/UI ≤200 baris (hanya `assets/ui/index.html` generated yang >200). `release-public/` dibangun ulang; server lokal tetap perlu restart untuk memakai endpoint bind baru.
- 2027-01-01: Fix error `stopPersonalDiskPolling is not defined` / `loadPersonalDiskStatus is not defined`: `assets/ui/js/personal-disk-sync.js` mengandung byte CP1252 `0x97` (em dash) sehingga `fs::read_to_string` gagal dan static handler mengembalikan 404; byte diperbaiki ke UTF-8, urutan script di `assets/ui/partials/scripts.html` diubah menjadi `personal-disk-rules.js` → `personal-disk-sync.js` → `personal-disk-data.js`, `index.html` di-rebuild dan `release-public/ui` disalin ulang. Semua JS lokal valid UTF-8, `node --check` pass, endpoint script merespons 200.
- 2027-01-01: UI/UX Phase B di-revert seluruhnya ke kondisi awal sebelum refresh (tree `assets/ui` dikembalikan ke `b8ac1ce`); perubahan Phase A (bind planner, log DHCP/TFTP, `/api/services/bind`, kartu service dashboard) tetap dipertahankan. File `components.css` dan `storage.css` dihapus, `release-public/ui` disalin ulang dari UI lama; semua JS lolos `node --check` dan endpoint JS merespons 200. Alasan: tampilan refresh dinilai kurang bagus; kembali ke UI sebelumnya yang sudah dianggap mantap.
- 2027-01-01: Perbaikan UI/UX khusus tab Personal Disk agar selaras dengan tab lain (Image Manager/Disk Management) setelah revert Phase B. Akar masalah: partial lama memakai class `.card`, `.btn`, `.data-table`, `.input` yang tidak terdefinisi di CSS sehingga tampilan tampak polos/tidak bergambar. Design Read: dashboard utilitas diskless, bahasa visual zinc monochrome existing, dial ENERGY 1 / RHYTHM 1 / MOTION 1. Perubahan: `assets/ui/partials/personal-disk.html` memakai header, card, grid status, tabel, dan tombol utilitas Tailwind yang sama dengan tab lain; `personal-disk-rules.js` memakai input/button utility nyata; `personal-disk-sync.js` memakai status dot fungsional/aria-friendly tanpa em dash; empty/loading state ditambahkan; semua ID dan handler dipertahankan. `npm run build:ui` sukses, semua JS `node --check` pass, file UI valid UTF-8, endpoint JS 200, `release-public/ui` disalin ulang. File terkait tetap ≤200 baris.
- 2027-01-01: Personal Disk folder kini bisa dipilih lewat native folder dialog (`POST /api/personal-disks/pick-dir`, input readonly + tombol Pilih Folder; build Tailwind/HTML sinkron); placeholder contoh path di editor rule dihapus. Dashboard menampilkan kartu **CCBoot Command** dengan port dan status enabled/disabled dari `/api/stats` (`services.ccboot_cmd`). 116 unit test PASS.
- 2027-01-01: Menghapus client lewat `/api/clients/json` sekarang langsung menghapus file Personal Disk `{client_id}.vhd` (helper `personal_disk::delete_client_vhd`, guard aktif/mounted, hanya jika client benar-benar tidak tersisa). Test ditambah; 118 unit test PASS.
- 2027-01-01: Personal Disk: template VHD dibuat ulang secara eksplisit dengan `convert gpt`, partisi NTFS, dan `select volume 1` sebelum `assign mount` (fix diskpart assign gagal); endpoint `POST /api/personal-disks/template` menerima `recreate`, UI konfirmasi recreate tanpa menghapus VHD client; template lokal sudah diverifikasi GPT + NTFS, release-public dibuild ulang.
- 2027-01-01: Fix keamanan mount Personal Disk multi-disk: `select volume 1` di diskpart tidak aman karena volume numbering global (bisa memilih C:/disk lain); mount/access path sekarang memakai PowerShell `Get-DiskImage -> Get-Disk -> partisi terakhir -> Add-PartitionAccessPath` sehingga selalu menunjuk VHD yang tepat. Template lokal diverifikasi GPT, NTFS, folder rule ada.
