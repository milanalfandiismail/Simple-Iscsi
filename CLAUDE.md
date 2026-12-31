# CLAUDE.md

## ATURAN INTI
1. Akses file, terminal, Git, jaringan: gunakan tool native (bukan MCP `fast`).
2. Kerjakan persis sesuai instruksi. Tanpa refactor, opsi alternatif, atau file tidak diminta.
3. Cari bukti sebelum menyimpulkan. Jangan menebak. Jangan klaim berhasil tanpa verifikasi.
4. Output maksimal 10 kata. Tanpa sapaan, alasan, rangkuman, atau penutup.
5. Kode (termasuk test): maksimal 200 baris per file; 200 adalah batas, bukan target. Jika lebih, pecah menjadi modul. Konfigurasi dikecualikan.
6. Tulis kode seminimal mungkin. Berpikir sebagai programmer malas: patch sekecil mungkin, jangan overengineering, abstraksi, helper, atau variasi yang tidak diminta.
7. Tanpa komentar kode. Hapus komentar pada kode yang ditulis atau diubah.
8. Dokumentasi tambahan: hanya jika diminta. Pakai folder `docs`, `doc`, atau `documentation` yang sudah ada. Jika tidak ada, buat `docs`. Pengecualian: catatan aktivitas wajib di bawah ini selalu dibuat.
9. Ikuti bahasa, konvensi, dan struktur yang sudah ada di project. Deteksi dari file, jangan asumsi.
10. Wajib selalu memperbarui `AGENTS.md` setiap ada perubahan file, modul, endpoint, arsitektur, konfigurasi, atau perilaku.
11. **Wajib mencatat semua yang dilakukan dan ditemukan**, termasuk fungsi ditemukan/dibuat, alamat memory, signature, hasil reverse engineering, keputusan, perubahan konfigurasi, bukti verifikasi, error, dan tindak lanjut. Catat segera, jangan menunggu selesai.
12. Reverse engineering CCBoot/native, memory/address, fungsi, dan perilaku binary: **wajib append ke `docs/CCBOOT_SUPER_NOTES.md`**.
13. Aktivitas non-reverse-engineering: catat di dokumen relevan; perubahan arsitektur/perilaku ke `AGENTS.md`, rencana/eksekusi ke `docs/superpowers/plans/`, desain/operasional ke `DESIGN.md`/`README.md`; jika tidak ada dokumen spesifik catat di `CLAUDE.md`. Tidak boleh ada pekerjaan atau temuan yang tidak tercatat.

## PLANNING
Tanpa instruksi eksekusi: rencana saja. Investigasi dulu dengan tool native.
Plan berurutan dan spesifik: tindakan, lokasi, validasi. Batas 10 kata tidak berlaku.

## EKSEKUSI
Ikuti plan persis. Ubah dan verifikasi dalam panggilan yang sama.
Perintah build/test: `cargo check`, `cargo test`, `npm run build:css`, `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\build-release.ps1`.
File sementara: direktori temp sistem (`%TEMP%` di Windows, `/tmp` di Linux/macOS). Hapus setelah selesai.
Proses panjang: tunggu port siap atau timeout. Hentikan semua child process.

## AUDIT / DEBUG
Tampilkan hanya temuan utama + path:baris. Tanpa rekomendasi kecuali diminta.

## FORMAT OUTPUT
`Status: berhasil.` | `Bug: fungsi X, path:baris.`
Pertahankan kode, path, angka, error persis.

## CEK SEBELUM KIRIM
- Maks 10 kata (kecuali planning)?
- Ada sapaan/alasan? Hapus.
- Tidak memakai MCP `fast`?
- Ada file kode >200 baris? Pecah.
- Kode sudah seminimal mungkin dan tanpa komentar?
- `AGENTS.md` sudah diperbarui?
- Semua aktivitas/temuan sudah dicatat (reverse engineering ke `docs/CCBOOT_SUPER_NOTES.md`, lainnya ke dokumen relevan/`CLAUDE.md`)?
- Ada bukti untuk setiap klaim?

## PANDUAN PROYEK
Peta modul, arsitektur, protokol, dan aturan teknis lengkap ada di `AGENTS.md`. Wajib membaca dan mengikutinya.

## CATATAN AKTIVITAS
- 2026-12-30: Simple-Iscsi diubah dari writeback `.bin` COW episodik menjadi VHD differencing/dynamic persisten (`src/vhd.rs`, `src/backend.rs`, `src/writeback_imagedisk.rs`, `src/writeback_gamedisk.rs`, `src/session/*`). Writeback ImageDisk/GameDisk kini file VHD di `writeback_dirs`; base VHD read-only. Catatan: footer child VHD hasil append belum dipulihkan di EOF (footer copy di awal file masih dipakai server), perlu validasi sebelum mount Windows.
- 2026-12-30: Hot reload selektif di `src/config_manager.rs`/`src/service_manager.rs`: watcher membandingkan config lama/baru; DHCP restart hanya jika `[dhcp]` berubah, TFTP hanya jika `tftp_dir`/client berubah; stop menunggu task selesai/unbind socket; iSCSI tidak restart. `src/server_api.rs` tidak lagi memanggil `config.update` langsung; UI/API writeback menyesuaikan file VHD.
- 2026-12-30: Perbaikan kompatibilitas CCBoot di SCSI: `src/scsi_gamedisk.rs` menolak WRITE SAME/UNMAP/opcode tak didukung dengan CHECK CONDITION 0x05/0x20/0x00 dan VPD 0xB0 tanpa UNMAP/WRITE SAME; `src/scsi_imagedisk.rs` memperbaiki panjang alokasi INQUIRY. Verifikasi: 56 test Rust PASS, build release sukses.
- 2026-12-30: Investigasi CCBootPNPX/CCBoot: CCBootPNPX driver bukan transport iSCSI; membaca iBFT ACPI + profil `HKLM\SYSTEM\CCBootPnP`, memvalidasi suffix IQN `:0XX`, tidak mengecek string vendor CCBoot. CCBoot.exe memakai vendor INQUIRY `CCBoot`, product `CCBoot iSCSI`, VPD 0x80/0x83; target login `iqn...:0XX`. Base VHD dynamic CCBoot punya sector bitmap 512 byte sebelum data tiap blok; child VHD Simple ditulis tanpa bitmap (kompatibel VHD standar, bukan CCBoot bitmap).
- 2026-12-30: Perbedaan boot CCBoot vs Simple-Iscsi ditemukan di DHCP option 17 Root-Path: CCBoot `iscsi:<ip>::3260::<iqn>`, Simple sebelumnya `iscsi:<ip>::3260:0:<iqn>`. `src/netboot/dhcp.rs` disamakan; `pxe/sb-custom/autoexec.ipxe` disederhanakan menjadi `sanboot ${root-path}` tanpa `sanhook` gamedisk; DHCP/TFTP diaktifkan. User melaporkan autoexec tidak berpengaruh; fokus berikutnya format Root-Path/iBFT dan profil `CCBootPnP\VEN_10EC...` di registry base.
- 2026-12-30: Tuning iSCSI tanpa read cache: Data-In BHS/data/padding/response digabung satu `write_all` (`src/session/data_in.rs`, `src/session/pdu_io.rs`); READ menghapus alokasi buffer ganda (`src/session/scsi_handler.rs`); SO_SNDBUF/SO_RCVBUF iSCSI 2 MiB -> 8 MiB (`src/server.rs`). NIC Realtek server: TX Buffers 128 dan RX Buffers 512 sudah maksimum (range 32-128 / 32-512); Interrupt Moderation sempat Enabled lalu dikembalikan Disabled; Jumbo Frame tetap Disabled; Flow Control tetap Disabled. `iperf3` tidak terpasang; baseline CrystalDiskMark user 780 Mbps. Verifikasi: 58 test Rust PASS, `cargo build --release` sukses, server PID 12916. Hasil CrystalDiskMark fisik setelah tuning: sequential stuck 750 Mbps; RND4K Q32T16 naik sampai 820 Mbps (diduga efek tuning Data-In/READ, bukan Interrupt Moderation); dengan Interrupt Moderation Enabled sequential 750 Mbps. Target berikutnya sequential 900-950 Mbps (minimal 900).
- 2026-12-30: Cache iSCSI lama (read-ahead 256 KB berbasis moka, `/api/cache/*`, UI cache, config cache) dihapus total. Diganti cache per-sesi untuk semua disk normal (ImageDisk, GameDisk, VHD): 20 MB read + 20 MB write per sesi, page 64 KB, write-back, flush saat dirty 16 MB/FUA/SYNC CACHE/idle 2 detik/sesi tutup; key `(disk_id, page_idx)` mencegah tabrakan LUN; SuperClient tidak memakai cache. Modul: `src/cache/{page,mod,session}.rs`, `src/backend_cache.rs`; `src/backend.rs` dan `src/session/mod.rs` mengelola attach/flush/idle/teardown. UI cache lama dihapus; `node --check assets/ui/index.js` PASS; 56 test Rust PASS; build release sukses; server `target/release/rust-iscsi-server.exe` PID 12688 aktif di port 3260. Verifikasi CrystalDiskMark fisik pending user.
- 2026-12-31: Implementasi service TCP 1000 untuk CCBootClient (`src/ccboot_cmd.rs`, `src/ccboot_cmd/service.rs`); `Config.ccboot_cmd` (`enabled`, `port` default 1000), `GamediskConfig.serial`, `GamediskConfig.client_drive_letter` (D-Z, bukan per-client). Handler: `online`, `wait_server_command ` + IP, `get_configs` (config diakhiri `\r\n:end\r\n\r\n`), `setpnpid` (+OK). Mapping `setdiskletter <serial>=<letter>;` dan `change letter <serial>=<letter>`; serial GameDisk dipakai VPD 0x80 via `Backend.serial` (fallback `MGC%04d`). UI modal partisi punya input Client Drive Letter; `[ccboot_cmd]` default false/1000; gamedisk G: serial `MGC0001`, `client_drive_letter="D"`; protocol reverse ditambahkan ke `ccboot_external/docs/CCBOOT_SUPER_NOTES.md`.
- 2026-12-31: GameDisk client drive letter dipindah ke `GamediskConfig.client_drive_letter` (D-Z unik, validasi di `validate_config`); `ccboot_cmd` mapping dari gamedisk bukan client. UI modal alokasi partisi (`assets/ui/index.html`, `index.js`) menambah input Client Drive Letter; modal client menghapus input lama. `config.toml` G: `client_drive_letter="D"`; test 56 pass; restart server.
- 2026-12-31: `gamedisk_path` resolve volume letter ke `\\.\PhysicalDriveN` via IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS; tanpa ini client melihat volume NTFS sebagai disk tanpa GPT (0 MB/formatted). `resolve_volume_physical_path` di `src/backend.rs`; `gamedisk_path` di `src/config.rs`; test 56 pass.
- 2026-12-31 checkpoint: `autoexec.ipxe` sanhook GameDisk via DHCP option 170 ke drive 0x81; `gamedisk_path` me-resolve volume ke whole physical disk (`PhysicalDrive3`) agar GPT/partisi terlihat; UI kartu disk menampilkan `Client drive : D`. 56 tests pass; server PID 6832.
- 2026-12-31: Fix GameDisk tetap `D:` di PC-04: payload `wait_server_command` ternyata ASCII hostname (`wait_server_command PC-04\r\n`), bukan 4 byte IP; parser `ClientCommand::WaitServerCommand(String)` + handler memakai IP socket, antrean awal `setdiskletter` diisi saat startup dan client baru; log debug raw dihapus. Root cause drive letter: `CCBootClient.exe` (`sub_1400c23c0`) mencocokkan **volume serial** via `GetVolumeInformationW` (`%08X`), bukan serial VPD `MGC0001`. `ccboot_cmd::command_serial` membaca volume serial dari volume GameDisk (`G:` -> `73BADFE0`), fallback `effective_serial` untuk VPD; `setdiskletter 73BADFE0=G;` berhasil membuat PC-04 `G:`. 56 tests pass; release rebuild + restart (PID 9596, port 1000/3260 aktif); catatan reverse diperbarui di `ccboot_external/docs/CCBOOT_SUPER_NOTES.md`.
- 2026-12-31: Auto-delete writeback VHD saat sesi berakhir (`src/writeback_cleanup.rs`, wiring `src/session/mod.rs`): ImageDisk normal `<ip>-<target>.vhd` + semua GameDisk child `<ip>-G*.vhd` dihapus setelah flush, `drop(context)`, dan `writer_handle.await`, termasuk disconnect/timeout. SuperClient (`[windows] super_client_ip` cocok) mempertahankan semua writeback; `*_super.vhd` tidak pernah dihapus cleanup dan tetap dikelola API commit/discard. 61 test Rust PASS; build release sukses; server restart PID 12500 (port 1000/3260 aktif); commit `c1ee979`; verifikasi manual klien normal vs SuperClient pending user.
- 2026-12-31: Fitur Rename in Booting: `src/pxe_rename.rs` + `src/netboot/pxe_http.rs` + `src/service_manager.rs` (HTTP LAN 8081 mengikuti DHCP), field `ClientConfig.rename_boot`, `DhcpConfig.rename_boot_default`/`pxe_http_port`, UI checkbox sentral & client, bootstrap PXE + fallback `autoexec-fallback.ipxe` di 3 folder, helper `scripts/install-rename-pxe.ps1`. `/rename` update `clients.toml` lalu clients watcher reload DHCP; `sleep 10` sebelum reboot. 69 test Rust PASS, `npm run build:css` sukses, commit Task1-4.
- 2026-12-31: Auto-add DHCP memilih `next_server` dari `dhcp.nic_ips` least-used + alokasi IP skip terpakai dan dibatasi `end_ip`; tombol Auto-Allocate UI tetap untuk klien lama. 71 test Rust PASS.
- 2026-12-31: Writeback cleanup berbasis siklus boot (`src/writeback_lifecycle.rs`): TFTP RRQ dan HTTP `/pxe` menghapus semua child VHD non-super milik IP klien sebelum boot (gagal hapus => error/503), sesi terakhir membersihkan setelah grace 10 detik (config `[writeback] cleanup_grace_seconds`), reconnect dalam grace memakai child sama, SuperClient mempertahankan `*_super.vhd` tetapi GameDisk tetap cleanup. Tuning DHCP/TFTP: buffer UDP 1 MiB, DHCP nonblocking reply fallback broadcast, TFTP RFC 7440 windowsize (1..32) + buffer blok reusable. 71 test Rust PASS; commit Task1-3 (`bc318d5`, `211212a`, `f42acd4`) + Task4 (`5d12456`).

- 2026-12-31: Tuning writeback VHD: child block 128 KB (parent 2 MB), bitmap per-sektor + tulis sektor berubah saja (tanpa CoW copy penuh), fallback baca parent multi-ukuran blok, `write_blocks_concurrent` update bitmap, `vhd_merge` dukung child blok lebih kecil via grouping 16:1 append-only CoW. 72 test Rust PASS; release rebuild + restart PID 12464.
- 2026-12-31: Writeback VHD child/overlay kini sparse (`src/fs_utils.rs`: `mark_sparse`/`allocated_size`; `src/vhd.rs` memanggil di `create_differencing`/`create_dynamic`), sehingga ukuran fisik mengikuti data yang ditulis tanpa compaction. `/api/writeback/files` melaporkan `size` fisik dan `logical_size`. 76 test Rust PASS; commit `8b8940b`, `2bb375e`.
- 2026-12-31: Optimasi latency blok kecil: fast path READ cache-hit (`Backend::read_blocks_cached` + `SessionContext::try_handle_read_hit`) dan statistik I/O tanpa alokasi String per request. 83 test Rust PASS; release rebuild + restart PID 9912.
- 2026-12-31: Per-image read cache (config `[image_cache]`, cache preallocated 64 KB page per image, `src/cache/image.rs`, `src/backend.rs`, `src/writeback_imagedisk.rs`): base VHD pages read via cache untuk diff child yang belum teralokasi (memeriksa semua BAT child `0xFFFFFFFF`), bypass otomatis setelah block child teralokasi; cache hanya ImageDisk non-Super (`SuperClient` tanpa shared cache); reload resize/remove via `config_manager`, commit SuperClient memanggil `invalidate`, stats di `/api/stats` (`image_caches`). Test 91 PASS; config lokal image `11` = 1024 MB; release rebuild + restart PID 4788, RSS ~1037 MB.
- 2026-12-31: UI tab Image Manager menambah panel Per-Image Read Cache (max_total_mb, read_mb per image, statistik used/capacity/hit/miss/evict); disimpan via POST `/api/config/json`; build CSS + release, restart PID 4736.
- 2026-12-31: Catatan cache image saat update: commit SuperClient sudah memanggil `invalidate`; restore snapshot VHD (`post_vhd_restore`) dan ganti file/path base manual belum meng-invalidate cache (gap, perlu ditambal). SuperClient yang di-disable tanpa commit aman karena base image tidak berubah dan mode super tidak memakai image cache. UI Per-Image Read Cache + build CSS/release sudah ter-deploy (server PID 4736); commit `9595638` + docs checkpoint.
- 2026-12-31: Restart layanan sinkron + UI: endpoint `/api/services/restart|stop|start` kini menunggu `ServiceManager` selesai; tombol Restart DHCP/TFTP di Pengaturan Sentral + dashboard memakai `data-service`, disable bersama, polling `/api/services/status` sampai `Running`/`Error` (timeout 15s); tipografi UI diseragamkan inline Tailwind (judul 14px, body 12px, helper 8px); build CSS/release, restart PID 11884.
