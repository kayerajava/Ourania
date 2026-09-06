# Ourania — YML & Minecraft Menü Editörü

**Tarih:** 2026-09-06
**Durum:** Tasarım onaylandı

## Amaç

Masaüstü YAML editörü. Genel YAML dosyalarını VSCode benzeri standart bir editörle düzenler.
Açılan dosya bir DeluxeMenus menü tanımı olarak algılandığında ek bir mod devreye girer:
birebir Minecraft görünümlü menü önizlemesi, MiniMessage/gradient editörü ve çift yönlü düzenleme.

Kullanıcı: Kayra. Birincil kullanım: Baso Network (BNW) DeluxeMenus konfigürasyonlarını düzenlemek.

## Kapsam kararları

| Karar | Seçim | Gerekçe |
| --- | --- | --- |
| Menü formatı | Yalnızca DeluxeMenus | Kesin şema → birebir önizleme mümkün. Diğer formatlar v2. |
| Önizleme sadakati | Vanilla asset'ler | Resource pack / custom glyph / `<shift:>` v2'ye bırakıldı. |
| Düzenleme yönü | Çift yönlü | Hem YAML metninden hem menü arayüzünden düzenlenebilir. |
| Asset kaynağı | Mojang CDN (varsayılan) + kullanıcı jar'ı (override) | Telif temiz, sürüm uyumlu, resource pack desteğine hazır boru hattı. |
| Yığın | Electron + React + TS + CodeMirror 6 + Tailwind + Vite | Sabit Chromium → piksel hassasiyetli canvas render'ı her makinede aynı. Asset boru hattı Node'da olgun. Rust/MSVC toolchain gerekmez. |
| Workspace | Klasör aç | DeluxeMenus `config.yml` onlarca menüye `file:` ile referans verir; tek dosya modeli bu grafiği göremez. |

## Mimari

**Tek doğru kaynak = YAML Document.** Metin editörü ve menü önizlemesi bu belgenin iki
projeksiyonudur. Ayrı state tutulmaz, drift olmaz.

```
                 ┌──────────────────┐
   metin edit →  │  YamlDocument    │  ← menü edit
                 │  (comment-safe)  │
                 └────────┬─────────┘
                          │ project
              ┌───────────┴───────────┐
              ▼                       ▼
        CodeMirror metni        MenuModel → Canvas preview
```

**Main process (Node):** dosya sistemi, Mojang CDN indirme, jar/zip okuma, PNG çıkarma, asset cache.
Asset'ler renderer'a custom protocol (`protocol.handle`) ile servis edilir; yüzlerce MB texture
renderer belleğine girmez.

**Renderer:** React + TypeScript + CodeMirror 6 + Tailwind, Vite ile derlenir.

**Güvenlik:** `contextIsolation: true`, `nodeIntegration: false`, `sandbox: true`. Renderer'ın
Node erişimi yok; main process yetenekleri preload'daki `contextBridge` üzerinden dar bir API
olarak açılır (dosya oku/yaz, klasör aç, asset sorgula). Dosya yolları main tarafında
workspace kökü içinde olacak şekilde doğrulanır.

## Modüller

Her modül tek sorumluluk taşır, arayüzü üzerinden tüketilir, bağımsız test edilir.

### `asset-provider` (Node, main process)
Minecraft asset'lerini çözer.
- Kaynak önceliği: kullanıcı override'ı (seçilen `.minecraft` sürümü / jar) → indirilmiş cache → Mojang CDN'den indir.
- İndirme akışı: `piston-meta.mojang.com` version manifest → version json → client jar + asset index → `resources.download.minecraft.net`.
- Arayüz: `getItemTexture(id)`, `getGuiSprite(name)`, `getFontMetrics()`, `getBlockModel(id)`.
- Renderer'a `ourania-asset://` custom protocol'ü ile servis edilir; renderer sadece URL kullanır.
- Bağımlılık: `undici` (indirme), `yauzl` (jar/zip), `pngjs` (decode), fs.

### `yaml-doc` (TS)
Yorum koruyan YAML belgesi. `yaml` paketinin Document/CST API'si üzerine ince sarmalayıcı.
- Arayüz: `parse(text)`, `getIn(path)`, `setIn(path, value)`, `deleteIn(path)`, `toString()`.
- `setIn` **cerrahi** olmalı: yalnızca hedef skaların token'ı değişir; yorumlar, boş satırlar,
  girinti stili, tırnak tipi ve dokunulmamış satırlar byte düzeyinde korunur.
- Projenin en kritik modülü. DeluxeMenus dosyaları yorum yoğundur; kayıp kabul edilemez.

### `menu-detect` (TS)
Dosyanın DeluxeMenus menüsü olup olmadığını skorlar.

| Sinyal | Puan |
| --- | --- |
| `menu_title` var ve string | +3 |
| `items` bir map ve ≥1 çocukta `material` var | +3 |
| çocukta `slot` veya `slots` var | +2 |
| `size` (9'un katı, ≤54) veya `rows` (1–6) | +2 |
| `open_command` / `register_command` / `update_interval` / `menu_type` | her biri +1, toplam max 2 |

Eşik **≥7** → menü modu.
`gui_menus:` içeren dosya DeluxeMenus `config.yml` indeksidir → ayrı "menü indeksi" görünümü
(menüleri listeler, tıklayınca ilgili dosyayı açar).
Her dosya için kullanıcı **manuel override** yapabilir (zorla menü / zorla düz); tercih kalıcıdır.

### `menu-model` (TS)
Normalize edilmiş menü temsili: `{ title, size, items: [{ slot, material, displayName, lore, commands, ... }] }`.
**Her alan kendi YAML path'ini taşır.** Menü arayüzünden yapılan düzenleme bu path üzerinden
`yaml-doc.setIn` ile geri yazılır.

### `mc-text` (TS)
Minecraft metin biçimlendirmesini ayrıştırır ve serialize eder.
- Desteklenen sözdizimi: legacy `&a` / `§a`, hex `&#rrggbb`, `{#rrggbb}`, MiniMessage tag'leri
  (`<red>`, `<#f58931>`, `<gradient:a:b>`, `<bold>`, `<italic>`, kapanış tag'leri).
- Çıktı: stil ağacı (renk, bold, italic, underline, strikethrough, obfuscated).
- Önizleme ve gradient editörü bu modülü paylaşır.

### `mc-render` (TS, canvas)
Minecraft görünümünü çizer.
- Chest GUI konteyneri, slot grid'i (size'a göre 9×N), item sprite'ları.
- **Tooltip:** asset kaynağında `gui/sprites/tooltip/background.png` + `frame.png` varsa nine-slice
  (border 4). Yoksa legacy sabit renklere düşer. Yerleşim: imleçten +12/−12, 3px iç boşluk,
  satır aralığı 10px, başlık ile lore arasında 2px boşluk.
- **Font:** `font/default.json` sağlayıcıları + `textures/font/ascii.png`. Glyph advance = ölçülen
  genişlik + 1. Gölge (1,1) ofset %25 parlaklık. Bold: iki kez çizim, ikincisi x+1. İtalik: 1px shear.
- **Item:** düz `textures/item/<id>.png` varsa o; blok ise `models/item` → `models/block` zincirinden
  izometrik küp; hiçbiri yoksa eksik-texture deseni.
- Tam sayı ölçekte render, `image-rendering: pixelated`.

### `editor` (TS)
CodeMirror 6 kurulumu: YAML modu, standart kısayol haritası, katlama, arama.
Dekorasyonlar: satır içi renk swatch'ları, gradient altlıkları, MiniMessage tag vurgulama.

### `app` (TS)
Layout, dosya ağacı, sekmeler, ayarlar, global state.

## Veri akışı

**Metinden menüye:** CodeMirror değişimi → (debounce ~150ms) `yaml-doc` reparse → `menu-detect`
→ `menu-model` → canvas render.

**Menüden metne:** slot seç → alan düzenle → `menu-model` mutasyonu → `yaml-doc.setIn(path, value)`
→ yeni metin → CodeMirror'a uygula (imleç ve scroll konumu korunur) → yeniden render.

Geri besleme döngüsü tek bir `applying` bayrağı ile kırılır.

## Hata yönetimi

- **Geçersiz YAML:** editör hata işaretini gösterir, önizleme son geçerli durumu donuk (dimmed)
  gösterir ve "YAML geçersiz" rozeti çıkar. Çökme yok.
- **Eksik asset:** item bulunamazsa eksik-texture deseni + item id'si tooltip'te gösterilir.
- **Asset indirme başarısız:** uygulama çalışmaya devam eder, önizleme "asset yok" durumunda
  düz kutularla çizer, ayarlarda yeniden dene butonu.
- **`setIn` hedefi bulunamazsa:** düzenleme reddedilir ve kullanıcıya bildirilir; sessizce
  yanlış yere yazmaktansa hata vermek tercih edilir.
- **Kaydedilmemiş değişiklik:** sekme kapatma / uygulama kapanışında uyarı.

## Test stratejisi

TDD: her modül testi önce yazılır.

- **`yaml-doc` (en kritik):** round-trip property testi. Kullanıcının diskindeki gerçek DeluxeMenus
  dosyaları korpus olarak kullanılır. `parse → setIn → toString` sonrası dokunulmamış her satır ve
  **her yorum byte-aynı** kalmalı.
- **`menu-detect`:** aynı korpus. Gerçek menü dosyaları eşiği geçmeli; `messages.yml`, plugin
  `config.yml`'leri ve menü olmayan YAML'lar geçmemeli. Yanlış pozitif/negatif sayısı raporlanır.
- **`mc-text`:** her renk sözdizimi, iç içe geçme, kapanmamış tag, karışık legacy+MiniMessage.
- **`menu-model`:** path eşlemesi — model alanı değişince doğru YAML yoluna yazıldığı doğrulanır.
- **`mc-render`:** yerleşim matematiği (satır genişliği, tooltip kutu boyutu, slot koordinatları).
  Piksel golden testi v1'de yok.
- **Entegrasyon:** klasör aç → algıla → render et → model üzerinden düzenle → metin doğru değişti.

## v1 kapsamı

**İçinde:** klasör açma, dosya ağacı, sekmeler, CodeMirror YAML editörü ve standart kısayollar,
DeluxeMenus algılama + manuel override, menü önizleme (grid, item, birebir tooltip),
çift yönlü düzenleme, MiniMessage/gradient editörü paneli, asset provider (CDN varsayılan + jar override).

**Dışında (v2):** resource pack yükleme, custom font/glyph/`<shift:>` negatif boşluk,
DeluxeMenus dışı formatlar, slot sürükle-bırak, çoklu menü grafiği gezinme.

## Bilinen kısıtlar

- **Bundle boyutu:** Electron ~150–250 MB paket, boşta ~300 MB RAM. Kişisel geliştirici aracı
  olduğu için kabul edildi; karşılığında sabit Chromium ve toolchain'siz kurulum alındı.
- **Çift yönlü düzenleme riski:** `setIn` cerrahiliği `yaml` paketinin CST davranışına bağlıdır.
  Round-trip testi bu riski erken yakalamak için ilk yazılacak testtir.
- **Blok render'ı:** izometrik küp yaklaşımı tüm blok modellerini (özel şekilli bloklar, örn. çit,
  merdiven) doğru çizmez. v1'de kabul edilen sadakat kaybı.
