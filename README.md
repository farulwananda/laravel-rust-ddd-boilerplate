# laravel-rust-ddd-boilerplate

Boilerplate API backend (tanpa frontend) di [Laravel for Rust](https://laravel.com/rust/docs) v0.4.0 dan Rust 1.99+, dengan struktur DDD modular. Versi lain dengan fitur dan struktur yang sama: [laravel-ddd-boilerplate](https://github.com/farulwananda/laravel-ddd-boilerplate) (PHP) dan [laravel-go-ddd-boilerplate](https://github.com/farulwananda/laravel-go-ddd-boilerplate) (Go).

Aturan kerja lengkap (untuk manusia dan agent AI) ada di [AGENTS.md](AGENTS.md).

## Fitur

| Modul | Isi |
| --- | --- |
| `auth` | daftar, login, login Google, lupa/reset password, access token + refresh token, peran dan izin |
| `catalog` | kategori dan produk, stok, log aktivitas perubahan staf |
| `order` | pesanan dengan reservasi stok, kedaluwarsa otomatis, email kuitansi |
| `payment` | Virtual Account dan QRIS lewat gateway pembayaran (implementasi bawaan: DOKU), webhook, cek status berkala |

Bersama untuk semua modul: envelope respons yang seragam, `X-Api-Key`, idempotency key, CORS dan trusted host, public id ULID, pesan bahasa Indonesia, mail lewat SMTP2GO, dan file lewat S3.

## Struktur folder

```text
src/modules/<modul>/          satu modul bisnis (auth, catalog, order, payment)
  mod.rs                      permukaan publik: izin, pesan JSON berversi (order.paid.v1), fungsi yang boleh
                              dipanggil modul lain
  domain/                     model + factory, status, aturan dan error domain (tanpa HTTP)
  application/                use case (place_order, expire_orders), settings, handler pesan (messages.rs), mail
  client                      channel pelanggan  (/api/v1): route, form + validasi, resource, handler
  backoffice                  channel staf       (/api/backoffice/v1): idem
  webhooks.rs                 channel webhook    (/api/webhooks): idem
  console.rs                  perintah modul dan jadwalnya
  google.rs, doku/            adapter layanan eksternal
src/shared/                   kernel bersama, tidak menyebut modul mana pun
  api/                        envelope, error, paginasi, terjemahan pesan validasi, middleware (app key, CORS, idempotency)
  activity.rs                 log aktivitas
  messaging.rs                outbox: Message, Subscriptions, relay dan pengiriman pesan antarmodul
  actor.rs                    id pengguna yang sedang login (diisi guard auth)
  public_id.rs                ULID public id untuk model baru
  smtp2go.rs                  transport mail SMTP2GO
src/routes/api.rs             memasang channel tiap modul di bawah prefix-nya
src/console/mod.rs            jadwal semua modul dan perintah lintas modul (messages:relay, messages:prune)
src/app.rs                    middleware, mailer, error renderer, langganan pesan tiap modul, dan opsi aplikasi
src/config/                   koneksi database
database/                     migrations/, seeders/
resources/views/mail/         template email
tests/                        tes HTTP per modul dan architecture.rs (batas antarmodul)
```

Channel yang kecil cukup satu file (`client.rs`); bila membesar jadi folder dengan `forms.rs`, `handlers.rs`, `resources.rs`.

### Taruh di mana?

| Yang mau ditambah | Tempatnya | Contoh |
| --- | --- | --- |
| Validasi request | struct `#[laravel::input]` dengan `#[validate(...)]` dan `label` bahasa Indonesia di channel | `src/modules/catalog/backoffice/forms.rs` |
| Bentuk respons (resource) | struct `XxxResource` + `From<&Model>` di channel | `src/modules/catalog/backoffice/resources.rs` |
| Endpoint baru | handler + `routes()` di channel; channel baru dipasang di `src/routes/api.rs` | `src/modules/order/client.rs` |
| Filter daftar (`?search=`) | struct query yang dibaca lewat `Query<T>` | `src/modules/payment/backoffice.rs` |
| Use case | fungsi di `application/` | `src/modules/order/application/place.rs` |
| Model dan aturan bisnis | `domain/` | `src/modules/order/domain/order.rs` |
| API untuk modul lain | root modul | `src/modules/catalog/stock.rs` |
| Pesan dan handler | pesan (`impl Message`) di root modul, dicatat dengan `messaging::record` di transaksi yang mengubah data; handler di `application/messages.rs`, didaftarkan di `subscribe` modul (dipanggil dari `src/app.rs`) | `order::OrderPaid` |
| Perintah dan jadwal | `console.rs` modul, jadwalnya dipanggil dari `src/console/mod.rs` | `src/modules/order/console.rs` |
| Izin | konstanta di root modul, peran di `src/modules/auth/domain/role.rs` | `catalog::PERMISSION_MANAGE` |
| Setting dari `.env` | struct `#[derive(Section)]` di modul + `.env.example` | `src/modules/order/application/settings.rs` |
| Integrasi layanan luar | adapter di modul yang memakai tipe domain | `src/modules/payment/doku/` |
| Tabel, seeder | `database/` | `database/migrations` |
| Factory | di samping model | `src/modules/order/domain/order.rs` |
| Tes | `tests/` | `tests/orders.rs` |

Modul lain hanya dipakai lewat root-nya (`crate::modules::<modul>::Item`), tidak lewat submodulnya. `tests/architecture.rs` memeriksa aturan ini.

### Siap dipindah ke bahasa lain

Batas modul dibuat cukup ketat supaya satu modul bisa ditulis ulang di bahasa lain (misalnya [versi PHP](https://github.com/farulwananda/laravel-ddd-boilerplate) atau [Go](https://github.com/farulwananda/laravel-go-ddd-boilerplate)) dan dijalankan sebagai layanan sendiri tanpa mengubah modul lain:

- **Satu arah, tanpa siklus.** Modul memanggil root modul yang menjadi dependensinya (payment → order → catalog, auth) dan hanya mendengar balik lewat pesan. Pengecualian: konstanta `PERMISSION*` yang dibaca auth.
- **Yang melintasi batas modul berisi data sederhana**: string, angka, bool, public id, waktu; bukan model.
- **Tidak ada transaksi yang melintasi dua modul.** Pesan dicatat ke tabel `outbox_messages` di transaksi yang sama dengan perubahannya, lalu diteruskan ke handler lewat queue setelah commit (`messages:relay` tiap menit mengulang yang terlewat). Setiap handler dijalankan paling tidak sekali dan dicatat di `processed_messages`, jadi pengulangan dilewati. Contoh: order tidak lagi memotong stok di dalam transaksinya; catalog memesan stok di transaksinya sendiri, dan stok dikembalikan bila order gagal dibuat atau lewat `order.expired.v1`.
- **Layanan di bahasa lain** membaca `outbox_messages` berurutan per `id` dan mencatat yang sudah ditangani di `processed_messages` dengan nama konsumennya sendiri; ia memakai database yang sama sampai datanya perlu dipisah. Nama tabel, kolom, dan isi pesan sama persis dengan versi PHP.

`tests/architecture.rs` menolak siklus antarmodul, pemakaian submodul modul lain, dan model di permukaan publik modul.

## Menjalankan

```bash
cp .env.example .env
cargo run -- key:generate
# isi API_KEY (dikirim klien lewat header X-Api-Key) dan FRONTEND_URL
cargo run -- migrate
cargo run -- auth:sync-roles
cargo run -- db:seed        # opsional: akun staf dan katalog contoh, password "password"
cargo run                   # server API
```

Lokal memakai SQLite (`storage/app/database.sqlite`); untuk produksi isi `DB_CONNECTION=mysql` dan `DATABASE_URL=mysql://...`. Queue dan scheduler juga harus jalan:

```bash
cargo run -- queue:work
cargo run -- schedule:work
```

## Endpoint

Semua respons memakai envelope `{code, success, message, data?, meta?, server_time}`.

| Prefix | Isi | Syarat |
| --- | --- | --- |
| `/api/v1` | auth, katalog, pesanan, pembayaran untuk pelanggan | header `X-Api-Key`; rute pengguna butuh `Authorization: Bearer <access token>` |
| `/api/backoffice/v1` | pengguna dan peran, katalog, pesanan, pembayaran untuk staf | `X-Api-Key`, access token, izin `backoffice.access` |
| `/api/webhooks` | notifikasi gateway pembayaran | tanda tangan gateway |
| `/up` | health check | — |

Daftar lengkap: `cargo run -- route:list`. `POST` pesanan dan pembayaran menerima header `Idempotency-Key`.

## Perintah

| Perintah | Kapan |
| --- | --- |
| `auth:sync-roles` | setiap deploy, sesudah `migrate` |
| `auth:prune-tokens` | harian |
| `activity:prune` | harian |
| `messages:relay` | tiap menit (pesan antarmodul yang tidak sempat diteruskan saat commit) |
| `messages:prune` | harian (outbox dan pesan terproses yang lebih tua dari 30 hari) |
| `orders:expire` | tiap menit |
| `payments:check-pending` | tiap 5 menit |

## Docker

Satu image menjalankan tiga peran lewat `docker/entrypoint.sh`: `web` (menjalankan `migrate --force` dan `auth:sync-roles` bila `RUN_MIGRATIONS=true`), `worker` (queue), dan `scheduler`.

```bash
docker compose up -d --build
```

`docker-compose.yml` memakai network eksternal `dokploy-network`; buat dulu (`docker network create dokploy-network`) atau hapus bagian itu bila tidak memakai Dokploy.

## Beda dengan versi PHP dan Go

- Tidak ada middleware normalisasi input: parameter route bertipe (`Params<Ulid>`, model binding lewat `public_id`) dan struct query/body membaca boolean teks (`?is_active=1`) sendiri.
- Pesan aturan validasi dari framework berbahasa Inggris, jadi `src/shared/api/lang.rs` menerjemahkannya ke bahasa Indonesia saat error dirender.
- Kunci privat DOKU boleh PEM PKCS#1, PKCS#8, atau PKCS#8 terenkripsi. PEM terenkripsi model lama (`Proc-Type: 4,ENCRYPTED`) tidak didukung; ubah dulu dengan `openssl pkcs8 -topk8`.
- Gateway pembayaran adalah tipe konkret `Doku`, bukan trait, karena baru ada satu implementasi.
- Handler pesan didaftarkan secara eksplisit lewat `application::subscribe` tiap modul (dipanggil dari `src/app.rs`), bukan lewat service provider; nama konsumen di `processed_messages` adalah nama tetap seperti `order.send-order-paid-email`, bukan nama kelas.

## Tes

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Tes tidak butuh `.env`: setiap tes memakai database SQLite in-memory sendiri, dan layanan luar (Google, gateway pembayaran, SMTP2GO) dipalsukan; request HTTP yang tidak dipalsukan ditolak.

## Lisensi

MIT, lihat [LICENSE.md](LICENSE.md).
