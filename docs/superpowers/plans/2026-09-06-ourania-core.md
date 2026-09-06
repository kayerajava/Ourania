# Ourania Çekirdek (Plan A) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ourania'nın Electron'dan bağımsız saf TypeScript çekirdeğini kurmak: yorum koruyan YAML belgesi, Minecraft metin ayrıştırıcısı, DeluxeMenus algılayıcısı ve YAML yoluna bağlı menü modeli.

**Architecture:** Tek doğru kaynak bir `YamlDoc` nesnesidir. `menu-detect` bu belgeyi skorlayıp DeluxeMenus menüsü olup olmadığını söyler; `menu-model` belgeden normalize bir menü temsili çıkarır ve her alanın YAML yolunu saklar, böylece arayüzden yapılan düzenleme `setIn` ile cerrahi biçimde geri yazılabilir. `mc-text` renk/biçim sözdizimini stil ağacına çevirir. Dördü de saf fonksiyon/sınıf, DOM ve Node API'si kullanmaz.

**Tech Stack:** TypeScript 5, Vitest 3, `yaml` 2.x, electron-vite (yalnızca iskelet için), React 19, Tailwind CSS 4.

## Global Constraints

- Node 22+ (bu makinede 25.6.1 kurulu). Paket yöneticisi: npm.
- `src/core/**` altındaki **üretim kodu** (yani `*.test.ts` dışındaki her dosya) Node veya DOM API'si kullanamaz; saf TypeScript olmalı. Test dosyaları fixture okumak için `node:fs` ve `node:path` kullanabilir — Vitest `environment: 'node'` ile çalışır.
- Testler kaynak dosyanın yanında `*.test.ts` olarak durur.
- Tüm YAML işlemleri `yaml` paketinin `parseDocument` API'si üzerinden yapılır; `yaml.parse` (düz JS nesnesi döndüren) çekirdekte kullanılmaz — yorumları yok eder.
- Menü formatı yalnızca DeluxeMenus. Başka format tanınmaz.
- Renk çıktısı her zaman `#rrggbb` biçiminde normalize edilir (küçük harf).
- Her task kendi testleriyle biter ve commit edilir. Test geçmeden commit yok.
- Commit mesajları Conventional Commits. Gövde İngilizce.

---

### Task 1: Proje iskeleti

Electron + Vite + React + TypeScript + Tailwind + Vitest kurulumu. Bu task'ın çıktısı: `npm test` çalışır (sıfır test ile), `npm run dev` bir Electron penceresi açar.

**Files:**
- Create: `package.json`
- Create: `tsconfig.json`
- Create: `tsconfig.node.json`
- Create: `electron.vite.config.ts`
- Create: `vitest.config.ts`
- Create: `.gitignore`
- Create: `src/main/index.ts`
- Create: `src/preload/index.ts`
- Create: `src/renderer/index.html`
- Create: `src/renderer/src/main.tsx`
- Create: `src/renderer/src/App.tsx`
- Create: `src/renderer/src/index.css`
- Create: `src/core/index.ts`

**Interfaces:**
- Consumes: yok (ilk task).
- Produces: `src/core/` dizini ve `npm test` / `npm run dev` komutları. Sonraki tüm task'lar `src/core/` altına yazar.

- [ ] **Step 1: package.json oluştur**

```json
{
  "name": "ourania",
  "version": "0.1.0",
  "description": "YML ve Minecraft DeluxeMenus editoru",
  "main": "./out/main/index.js",
  "type": "module",
  "scripts": {
    "dev": "electron-vite dev",
    "build": "electron-vite build",
    "typecheck": "tsc --noEmit -p tsconfig.json",
    "test": "vitest run --passWithNoTests",
    "test:watch": "vitest"
  },
  "dependencies": {
    "yaml": "^2.6.1"
  },
  "devDependencies": {
    "@tailwindcss/vite": "^4.0.0",
    "@types/node": "^22.10.0",
    "@types/react": "^19.0.0",
    "@types/react-dom": "^19.0.0",
    "@vitejs/plugin-react": "^4.3.4",
    "electron": "^44.2.0",
    "electron-vite": "^3.0.0",
    "react": "^19.0.0",
    "react-dom": "^19.0.0",
    "tailwindcss": "^4.0.0",
    "typescript": "^5.7.0",
    "vite": "^6.0.0",
    "vitest": "^3.0.0"
  }
}
```

- [ ] **Step 2: tsconfig dosyalarını oluştur**

`tsconfig.json`:

```json
{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ESNext",
    "moduleResolution": "bundler",
    "baseUrl": ".",
    "paths": { "@core/*": ["src/core/*"] },
    "lib": ["ES2022", "DOM", "DOM.Iterable"],
    "jsx": "react-jsx",
    "strict": true,
    "noUncheckedIndexedAccess": true,
    "noEmit": true,
    "skipLibCheck": true,
    "esModuleInterop": true,
    "resolveJsonModule": true,
    "types": ["node", "vitest/globals"]
  },
  "include": ["src/**/*.ts", "src/**/*.tsx", "electron.vite.config.ts", "vitest.config.ts"]
}
```

`tsconfig.node.json`:

```json
{
  "extends": "./tsconfig.json",
  "compilerOptions": {
    "lib": ["ES2022"]
  },
  "include": ["src/main/**/*.ts", "src/preload/**/*.ts", "src/core/**/*.ts"]
}
```

- [ ] **Step 3: electron.vite.config.ts oluştur**

```ts
import { defineConfig } from 'electron-vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import { resolve } from 'node:path'

export default defineConfig({
  main: {
    build: {
      rollupOptions: { input: { index: resolve('src/main/index.ts') } }
    }
  },
  preload: {
    build: {
      rollupOptions: {
        input: { index: resolve('src/preload/index.ts') },
        // Sandbox'li renderer ESM preload yukleyemez; preload CJS olmali.
        // package.json "type": "module" oldugu icin uzanti .cjs olmak zorunda.
        output: { format: 'cjs', entryFileNames: '[name].cjs' }
      }
    }
  },
  renderer: {
    root: resolve('src/renderer'),
    build: {
      rollupOptions: { input: { index: resolve('src/renderer/index.html') } }
    },
    resolve: {
      alias: { '@core': resolve('src/core') }
    },
    plugins: [react(), tailwindcss()]
  }
})
```

- [ ] **Step 4: vitest.config.ts oluştur**

Çekirdek testleri Electron'dan bağımsız çalışır, bu yüzden ayrı config.

```ts
import { defineConfig } from 'vitest/config'
import { resolve } from 'node:path'

export default defineConfig({
  test: {
    globals: true,
    environment: 'node',
    include: ['src/core/**/*.test.ts']
  },
  resolve: {
    alias: { '@core': resolve('src/core') }
  }
})
```

- [ ] **Step 5: .gitignore oluştur**

```
node_modules/
out/
dist/
.vite/
*.log
.DS_Store
```

- [ ] **Step 6: Electron main process iskeletini yaz**

`src/main/index.ts`:

```ts
import { app, BrowserWindow } from 'electron'
import { join } from 'node:path'

function createWindow(): void {
  const win = new BrowserWindow({
    width: 1400,
    height: 900,
    show: false,
    webPreferences: {
      preload: join(import.meta.dirname, '../preload/index.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true
    }
  })

  win.on('ready-to-show', () => win.show())

  if (process.env.ELECTRON_RENDERER_URL) {
    void win.loadURL(process.env.ELECTRON_RENDERER_URL)
  } else {
    void win.loadFile(join(import.meta.dirname, '../renderer/index.html'))
  }
}

void app.whenReady().then(() => {
  createWindow()
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow()
  })
})

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})
```

- [ ] **Step 7: Preload iskeletini yaz**

`src/preload/index.ts`. Şimdilik boş bir köprü; Plan C'de doldurulacak.

```ts
import { contextBridge } from 'electron'

const api = {
  version: '0.1.0'
}

contextBridge.exposeInMainWorld('ourania', api)

export type OuraniaApi = typeof api
```

- [ ] **Step 8: Renderer iskeletini yaz**

`src/renderer/index.html`:

```html
<!doctype html>
<html lang="tr">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Ourania</title>
  </head>
  <body>
    <div id="root"></div>
    <script type="module" src="/src/main.tsx"></script>
  </body>
</html>
```

`src/renderer/src/index.css`:

```css
@import "tailwindcss";
```

`src/renderer/src/main.tsx`:

```tsx
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'
import './index.css'

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>
)
```

`src/renderer/src/App.tsx`:

```tsx
export default function App() {
  return (
    <div className="h-screen bg-neutral-900 text-neutral-100 flex items-center justify-center">
      <h1 className="text-2xl font-semibold">Ourania</h1>
    </div>
  )
}
```

- [ ] **Step 9: Çekirdek barrel dosyasını oluştur**

`src/core/index.ts`:

```ts
export {}
```

- [ ] **Step 10: Bağımlılıkları kur ve doğrula**

Run: `npm install`
Expected: hatasız tamamlanır, `node_modules/` oluşur.

Run: `npm test`
Expected: Vitest çalışır, "No test files found" benzeri bir çıktı ile 0 test, exit kodu 0 değilse `--passWithNoTests` bayrağını `test` script'ine ekle: `"test": "vitest run --passWithNoTests"`.

Run: `npm run typecheck`
Expected: hatasız.

- [ ] **Step 11: Electron penceresini doğrula**

Run: `npm run dev`
Expected: 1400x900 bir pencere açılır, ortada "Ourania" yazar. Pencereyi kapat.

- [ ] **Step 12: Commit**

```bash
git add -A
git commit -m "feat: scaffold Electron + React + TS + Tailwind + Vitest"
```

---

### Task 2: `yaml-doc` — yorum koruyan YAML belgesi

Projenin en kritik modülü. `setIn` cerrahi olmalı: yalnızca hedef değer değişir, yorumlar ve dokunulmamış satırlar byte düzeyinde korunur.

**Files:**
- Create: `src/core/yaml-doc/yaml-doc.ts`
- Create: `src/core/yaml-doc/yaml-doc.test.ts`
- Create: `src/core/fixtures/advanced_menu.yml`
- Modify: `src/core/index.ts`

**Interfaces:**
- Consumes: Task 1'in `src/core/` dizini.
- Produces:
  - `type YamlPath = (string | number)[]`
  - `class YamlDoc` — `static parse(text: string): YamlDoc`, `getIn(path: YamlPath): unknown`, `getJs(path: YamlPath): unknown`, `setIn(path: YamlPath, value: unknown): void`, `deleteIn(path: YamlPath): boolean`, `has(path: YamlPath): boolean`, `keysAt(path: YamlPath): string[]`, `toString(): string`, `get valid(): boolean`, `get errors(): string[]`
  - **Önemli:** `getIn` skalarları JS değeri olarak verir ama koleksiyonları `yaml` düğümü olarak döndürür. Dizi/map okumak için `getJs` kullanılmalı.
  - Task 4, 5 ve 6 bu sınıfı tüketir.

- [ ] **Step 1: Gerçek fixture dosyasını kopyala**

Kayra'nın diskindeki gerçek DeluxeMenus menüsünü test korpusu olarak al.

```bash
mkdir -p src/core/fixtures
cp "/c/Users/kayer/Desktop/Minecraft/Plugin Dosyaları/Masaüstünden/bnwskyblock/DeluxeMenus/gui_menus/advanced_menu.yml" src/core/fixtures/advanced_menu.yml
```

Doğrula: dosya `menu_title:`, `size: 27`, `items:` ve `#` ile başlayan yorum satırları içermeli.

Run: `head -5 src/core/fixtures/advanced_menu.yml`
Expected: ilk iki satır `#` ile başlayan yorum, üçüncü satır `menu_title:` ile başlar.

- [ ] **Step 2: Başarısız testi yaz**

`src/core/yaml-doc/yaml-doc.test.ts`:

```ts
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { YamlDoc } from './yaml-doc'

const FIXTURE = readFileSync(
  resolve(import.meta.dirname, '../fixtures/advanced_menu.yml'),
  'utf8'
)

describe('YamlDoc', () => {
  it('dokunulmamis belgeyi byte-ayni geri verir', () => {
    const doc = YamlDoc.parse(FIXTURE)
    expect(doc.toString()).toBe(FIXTURE)
  })

  it('ic ice deger okur', () => {
    const doc = YamlDoc.parse(FIXTURE)
    expect(doc.getIn(['size'])).toBe(27)
    expect(doc.getIn(['items', 'example', 'material'])).toBe('LIME_DYE')
  })

  it('olmayan yol icin undefined doner', () => {
    const doc = YamlDoc.parse(FIXTURE)
    expect(doc.getIn(['yok', 'boyle', 'bir', 'sey'])).toBeUndefined()
    expect(doc.has(['yok'])).toBe(false)
    expect(doc.has(['size'])).toBe(true)
  })

  it('setIn sadece hedef satiri degistirir, yorumlari korur', () => {
    const doc = YamlDoc.parse(FIXTURE)
    doc.setIn(['items', 'example', 'material'], 'DIAMOND')

    const before = FIXTURE.split('\n')
    const after = doc.toString().split('\n')

    expect(after.length).toBe(before.length)

    const changed = before
      .map((line, i) => (line === after[i] ? null : i))
      .filter((i): i is number => i !== null)

    expect(changed.length).toBe(1)
    expect(after[changed[0]!]).toContain('DIAMOND')

    // her yorum satiri aynen duruyor
    const commentsBefore = before.filter((l) => l.trimStart().startsWith('#'))
    const commentsAfter = after.filter((l) => l.trimStart().startsWith('#'))
    expect(commentsAfter).toEqual(commentsBefore)
  })

  it('setIn liste elemanini yerinde degistirir', () => {
    const doc = YamlDoc.parse(FIXTURE)
    doc.setIn(['items', 'example', 'lore', 1], '&7Yeni satir')
    expect(doc.getIn(['items', 'example', 'lore', 1])).toBe('&7Yeni satir')
    expect(doc.toString()).toContain('&7Yeni satir')
  })

  it('getJs koleksiyonu duz JS olarak verir', () => {
    const doc = YamlDoc.parse(FIXTURE)
    const lore = doc.getJs(['items', 'example', 'lore'])
    expect(Array.isArray(lore)).toBe(true)
    expect((lore as string[])[1]).toBe('&7Cooldown : &f3 Days')
  })

  it('getJs olmayan yol icin undefined doner', () => {
    expect(YamlDoc.parse(FIXTURE).getJs(['yok', 'bu'])).toBeUndefined()
  })

  it('keysAt map anahtarlarini listeler', () => {
    const doc = YamlDoc.parse(FIXTURE)
    expect(doc.keysAt(['items'])).toContain('example')
  })

  it('keysAt map olmayan yol icin bos dizi doner', () => {
    expect(YamlDoc.parse(FIXTURE).keysAt(['size'])).toEqual([])
  })

  it('deleteIn var olan yolu siler, olmayan icin false doner', () => {
    const doc = YamlDoc.parse(FIXTURE)
    expect(doc.deleteIn(['items', 'example', 'priority'])).toBe(true)
    expect(doc.has(['items', 'example', 'priority'])).toBe(false)
    expect(doc.deleteIn(['yok'])).toBe(false)
  })

  it('gecersiz YAML icin valid=false ve hata listesi verir', () => {
    const doc = YamlDoc.parse('a: [1, 2\nb: {')
    expect(doc.valid).toBe(false)
    expect(doc.errors.length).toBeGreaterThan(0)
  })

  it('gecerli YAML icin valid=true', () => {
    expect(YamlDoc.parse(FIXTURE).valid).toBe(true)
  })
})
```

- [ ] **Step 3: Testin başarısız olduğunu doğrula**

Run: `npx vitest run src/core/yaml-doc/yaml-doc.test.ts`
Expected: FAIL — `Failed to resolve import "./yaml-doc"` veya benzeri "modül bulunamadı" hatası.

- [ ] **Step 4: Minimal implementasyonu yaz**

`src/core/yaml-doc/yaml-doc.ts`:

```ts
import { parseDocument, isCollection, isNode, type Document } from 'yaml'

export type YamlPath = (string | number)[]

/**
 * Yorum ve bicimlendirmeyi koruyan YAML belgesi.
 *
 * `yaml` paketinin Document API'si uzerine ince bir sarmalayici. Duz JS
 * nesnesine cevirip geri yazmak yorumlari yok ettigi icin belge her zaman
 * AST olarak tutulur; setIn yalnizca hedef dugumun degerini degistirir.
 */
export class YamlDoc {
  private constructor(
    private readonly doc: Document.Parsed,
    /** Kaynak CRLF miydi? `yaml` LF'e normalize ettigi icin geri uygulanmali. */
    private readonly crlf: boolean
  ) {}

  static parse(text: string): YamlDoc {
    return new YamlDoc(
      parseDocument(text, { keepSourceTokens: true }),
      text.includes('\r\n')
    )
  }

  get valid(): boolean {
    return this.doc.errors.length === 0
  }

  get errors(): string[] {
    return this.doc.errors.map((e) => e.message)
  }

  /**
   * Yoldaki degeri dondurur. Skalarlar JS degeri olarak gelir, koleksiyonlar
   * `yaml` dugumu olarak. Dizi veya map okuyacaksan `getJs` kullan.
   */
  getIn(path: YamlPath): unknown {
    if (path.length === 0) return this.doc.toJS()
    return this.doc.getIn(path, false)
  }

  /** Yoldaki degeri duz JS'e cevirerek dondurur; koleksiyonlar dahil. */
  getJs(path: YamlPath): unknown {
    if (path.length === 0) return this.doc.toJS()
    const node = this.doc.getIn(path, true)
    if (node === undefined) return undefined
    return isNode(node) ? node.toJSON() : node
  }

  has(path: YamlPath): boolean {
    if (path.length === 0) return true
    return this.doc.hasIn(path)
  }

  setIn(path: YamlPath, value: unknown): void {
    if (path.length === 0) throw new Error('setIn: bos yol')
    this.doc.setIn(path, value)
  }

  deleteIn(path: YamlPath): boolean {
    if (path.length === 0) return false
    if (!this.doc.hasIn(path)) return false
    return this.doc.deleteIn(path)
  }

  /** Bir yolun altindaki anahtar isimlerini dondurur (map ise). */
  keysAt(path: YamlPath): string[] {
    const node = path.length === 0 ? this.doc.contents : this.doc.getIn(path, true)
    if (!isCollection(node)) return []
    return node.items
      .map((item) => {
        const key = (item as { key?: unknown }).key
        if (key && typeof key === 'object' && 'value' in key) {
          return String((key as { value: unknown }).value)
        }
        return null
      })
      .filter((k): k is string => k !== null)
  }

  /**
   * Belgeyi metne cevirir.
   *
   * `lineWidth: 0` satir kirmayi tamamen kapatir. Varsayilan 80 karakterde
   * kirar ve uzun lore satirlarini yeniden bicimlendirerek round-trip'i bozar.
   *
   * `yaml` paketi CRLF'i geri donusu olmayan sekilde LF'e normalize eder.
   * Kaynak stili `parse` sirasinda yakalanip burada geri uygulanir; aksi
   * halde bir Windows dosyasini acip kaydetmek tum satirlari degistirir ve
   * kullanicinin config repolarinda sahte diff uretir. Karisik satir sonu
   * iceren girdi baskin stile normalize edilir, birebir round-trip edilmez.
   */
  toString(): string {
    const out = this.doc.toString({ lineWidth: 0 })
    return this.crlf ? out.replace(/\n/g, '\r\n') : out
  }
}
```

- [ ] **Step 5: Testleri çalıştır**

Run: `npx vitest run src/core/yaml-doc/yaml-doc.test.ts`
Expected: PASS, 12 test.

- [ ] **Step 6: Barrel dosyasını güncelle**

`src/core/index.ts`:

```ts
export { YamlDoc, type YamlPath } from './yaml-doc/yaml-doc'
```

- [ ] **Step 7: Tam test paketini ve tip kontrolünü çalıştır**

Run: `npm test`
Expected: PASS, 12 test (hepsi `yaml-doc`'tan).

Run: `npm run typecheck`
Expected: hatasız.

- [ ] **Step 8: Commit**

```bash
git add -A
git commit -m "feat(core): add comment-preserving YamlDoc"
```

---

### Task 3: `mc-text` — legacy ve hex renk ayrıştırma

Minecraft metin biçimlendirmesinin ilk yarısı: `&a` / `§a` legacy kodları, `&#rrggbb` ve `{#rrggbb}` hex biçimleri.

**Files:**
- Create: `src/core/mc-text/colors.ts`
- Create: `src/core/mc-text/mc-text.ts`
- Create: `src/core/mc-text/mc-text.test.ts`
- Modify: `src/core/index.ts`

**Interfaces:**
- Consumes: yok.
- Produces:
  - `interface McStyle { color?: string; bold?: boolean; italic?: boolean; underlined?: boolean; strikethrough?: boolean; obfuscated?: boolean }`
  - `interface McSpan { text: string; style: McStyle }`
  - `function parseMcText(input: string): McSpan[]`
  - `const LEGACY_COLORS: Readonly<Record<string, string>>`
  - `const NAMED_COLORS: Readonly<Record<string, string>>`
  - Task 4 `parseMcText`'i genişletir; Plan B `mc-render` bunu tüketir.

- [ ] **Step 1: Renk tablolarını yaz**

`src/core/mc-text/colors.ts`:

```ts
/** Minecraft legacy renk kodu -> hex. */
export const LEGACY_COLORS: Readonly<Record<string, string>> = {
  '0': '#000000',
  '1': '#0000aa',
  '2': '#00aa00',
  '3': '#00aaaa',
  '4': '#aa0000',
  '5': '#aa00aa',
  '6': '#ffaa00',
  '7': '#aaaaaa',
  '8': '#555555',
  '9': '#5555ff',
  a: '#55ff55',
  b: '#55ffff',
  c: '#ff5555',
  d: '#ff55ff',
  e: '#ffff55',
  f: '#ffffff'
}

/** MiniMessage / vanilla renk adi -> hex. */
export const NAMED_COLORS: Readonly<Record<string, string>> = {
  black: '#000000',
  dark_blue: '#0000aa',
  dark_green: '#00aa00',
  dark_aqua: '#00aaaa',
  dark_red: '#aa0000',
  dark_purple: '#aa00aa',
  gold: '#ffaa00',
  gray: '#aaaaaa',
  grey: '#aaaaaa',
  dark_gray: '#555555',
  dark_grey: '#555555',
  blue: '#5555ff',
  green: '#55ff55',
  aqua: '#55ffff',
  red: '#ff5555',
  light_purple: '#ff55ff',
  yellow: '#ffff55',
  white: '#ffffff'
}

/** Legacy bicim kodu -> stil alani. */
export const LEGACY_FORMATS: Readonly<Record<string, 'obfuscated' | 'bold' | 'strikethrough' | 'underlined' | 'italic'>> = {
  k: 'obfuscated',
  l: 'bold',
  m: 'strikethrough',
  n: 'underlined',
  o: 'italic'
}
```

- [ ] **Step 2: Başarısız testi yaz**

`src/core/mc-text/mc-text.test.ts`:

```ts
import { describe, it, expect } from 'vitest'
import { parseMcText } from './mc-text'

describe('parseMcText — legacy', () => {
  it('duz metni tek span olarak dondurur', () => {
    expect(parseMcText('Merhaba')).toEqual([{ text: 'Merhaba', style: {} }])
  })

  it('legacy renk kodunu uygular', () => {
    expect(parseMcText('&aYesil')).toEqual([
      { text: 'Yesil', style: { color: '#55ff55' } }
    ])
  })

  it('section isaretini de kabul eder', () => {
    expect(parseMcText('§cKirmizi')).toEqual([
      { text: 'Kirmizi', style: { color: '#ff5555' } }
    ])
  })

  it('renk kodu buyuk harfle de calisir', () => {
    expect(parseMcText('&AYesil')).toEqual([
      { text: 'Yesil', style: { color: '#55ff55' } }
    ])
  })

  it('bicim kodlarini biriktirir', () => {
    expect(parseMcText('&a&lKalin')).toEqual([
      { text: 'Kalin', style: { color: '#55ff55', bold: true } }
    ])
  })

  it('renk kodu bicimleri sifirlar', () => {
    const spans = parseMcText('&lKalin&aNormal')
    expect(spans).toEqual([
      { text: 'Kalin', style: { bold: true } },
      { text: 'Normal', style: { color: '#55ff55' } }
    ])
  })

  it('&r her seyi sifirlar', () => {
    const spans = parseMcText('&a&lAB&rCD')
    expect(spans).toEqual([
      { text: 'AB', style: { color: '#55ff55', bold: true } },
      { text: 'CD', style: {} }
    ])
  })

  it('bos span uretmez', () => {
    expect(parseMcText('&a&cKirmizi')).toEqual([
      { text: 'Kirmizi', style: { color: '#ff5555' } }
    ])
  })

  it('bos girdi icin bos dizi doner', () => {
    expect(parseMcText('')).toEqual([])
  })

  it('gecersiz kodu duz metin olarak birakir', () => {
    expect(parseMcText('&zTest')).toEqual([{ text: '&zTest', style: {} }])
  })
})

describe('parseMcText — hex', () => {
  it('&#rrggbb bicimini isler', () => {
    expect(parseMcText('&#d6d6d6Gri')).toEqual([
      { text: 'Gri', style: { color: '#d6d6d6' } }
    ])
  })

  it('{#rrggbb} bicimini isler', () => {
    expect(parseMcText('{#7EC8E3}Mavi')).toEqual([
      { text: 'Mavi', style: { color: '#7ec8e3' } }
    ])
  })

  it('hex rengi kucuk harfe normalize eder', () => {
    expect(parseMcText('&#ABCDEFTest')).toEqual([
      { text: 'Test', style: { color: '#abcdef' } }
    ])
  })

  it('hex ve legacy karisik kullanilabilir', () => {
    expect(parseMcText('&#f58931Turuncu&fBeyaz')).toEqual([
      { text: 'Turuncu', style: { color: '#f58931' } },
      { text: 'Beyaz', style: { color: '#ffffff' } }
    ])
  })

  it('gercek lore satirini dogru ayristirir', () => {
    const spans = parseMcText('&f<#f58931>⭐ <#c4c1b7>Fiyat')
    // MiniMessage tag'leri Task 4'te eklenecek; simdilik duz metin kalir
    expect(spans[0]!.style.color).toBe('#ffffff')
  })
})
```

- [ ] **Step 3: Testin başarısız olduğunu doğrula**

Run: `npx vitest run src/core/mc-text/mc-text.test.ts`
Expected: FAIL — `./mc-text` modülü bulunamadı.

- [ ] **Step 4: Ayrıştırıcıyı yaz**

`src/core/mc-text/mc-text.ts`:

```ts
import { LEGACY_COLORS, LEGACY_FORMATS } from './colors'

export interface McStyle {
  color?: string
  bold?: boolean
  italic?: boolean
  underlined?: boolean
  strikethrough?: boolean
  obfuscated?: boolean
}

export interface McSpan {
  text: string
  style: McStyle
}

const HEX_AMP = /^[&§]#([0-9a-fA-F]{6})/
const HEX_BRACE = /^\{#([0-9a-fA-F]{6})\}/

/** Stil nesnesini kopyalar; undefined alanlar hic yazilmaz. */
function cloneStyle(s: McStyle): McStyle {
  const out: McStyle = {}
  if (s.color !== undefined) out.color = s.color
  if (s.bold) out.bold = true
  if (s.italic) out.italic = true
  if (s.underlined) out.underlined = true
  if (s.strikethrough) out.strikethrough = true
  if (s.obfuscated) out.obfuscated = true
  return out
}

/**
 * Minecraft bicimlendirilmis metni stil span'larina ayirir.
 *
 * Desteklenen sozdizimi: legacy `&a` / `§a`, bicim kodlari `&l&o&n&m&k`,
 * sifirlama `&r`, hex `&#rrggbb` ve `{#rrggbb}`.
 */
export function parseMcText(input: string): McSpan[] {
  const spans: McSpan[] = []
  let style: McStyle = {}
  let buffer = ''
  let i = 0

  const flush = (): void => {
    if (buffer.length > 0) {
      spans.push({ text: buffer, style: cloneStyle(style) })
      buffer = ''
    }
  }

  while (i < input.length) {
    const rest = input.slice(i)

    const braceHex = HEX_BRACE.exec(rest)
    if (braceHex) {
      flush()
      style = { color: `#${braceHex[1]!.toLowerCase()}` }
      i += braceHex[0].length
      continue
    }

    const ampHex = HEX_AMP.exec(rest)
    if (ampHex) {
      flush()
      style = { color: `#${ampHex[1]!.toLowerCase()}` }
      i += ampHex[0].length
      continue
    }

    const ch = input[i]!
    if ((ch === '&' || ch === '§') && i + 1 < input.length) {
      const code = input[i + 1]!.toLowerCase()

      if (code in LEGACY_COLORS) {
        flush()
        style = { color: LEGACY_COLORS[code]! }
        i += 2
        continue
      }

      if (code in LEGACY_FORMATS) {
        flush()
        style = cloneStyle(style)
        style[LEGACY_FORMATS[code]!] = true
        i += 2
        continue
      }

      if (code === 'r') {
        flush()
        style = {}
        i += 2
        continue
      }
    }

    buffer += ch
    i += 1
  }

  flush()
  return spans
}
```

- [ ] **Step 5: Testleri çalıştır**

Run: `npx vitest run src/core/mc-text/mc-text.test.ts`
Expected: PASS, 15 test.

- [ ] **Step 6: Barrel dosyasını güncelle**

`src/core/index.ts`:

```ts
export { YamlDoc, type YamlPath } from './yaml-doc/yaml-doc'
export { parseMcText, type McSpan, type McStyle } from './mc-text/mc-text'
export { LEGACY_COLORS, NAMED_COLORS, LEGACY_FORMATS } from './mc-text/colors'
```

- [ ] **Step 7: Tam test paketi**

Run: `npm test && npm run typecheck`
Expected: PASS, 27 test (12 `yaml-doc` + 15 `mc-text`), tip hatası yok.

- [ ] **Step 8: Commit**

```bash
git add -A
git commit -m "feat(core): parse legacy and hex Minecraft color codes"
```

---

### Task 4: `mc-text` — MiniMessage tag'leri ve gradient

Ayrıştırıcıyı MiniMessage sözdizimiyle genişlet: `<red>`, `<#rrggbb>`, `<bold>`, kapanış tag'leri ve `<gradient:a:b>...</gradient>`.

Gradient tek geçişli stil yığınıyla çözülemez çünkü kapsadığı metnin tamamını bilmek gerekir. Bu yüzden ayrıştırıcı iki aşamalı olur: önce token akışı, sonra stil yığını ile yürüme.

**Files:**
- Modify: `src/core/mc-text/mc-text.ts`
- Modify: `src/core/mc-text/mc-text.test.ts`

**Interfaces:**
- Consumes: Task 3'ün `parseMcText`, `McSpan`, `McStyle`, `LEGACY_COLORS`, `NAMED_COLORS`.
- Produces: aynı `parseMcText(input: string): McSpan[]` imzası, genişletilmiş davranış. Ek olarak `function interpolateHex(from: string, to: string, t: number): string` dışa açılır — Plan C gradient editörü bunu tüketir.

- [ ] **Step 1: Başarısız testleri ekle**

`src/core/mc-text/mc-text.test.ts` dosyasının sonuna ekle:

```ts
import { interpolateHex } from './mc-text'

describe('interpolateHex', () => {
  it('t=0 baslangic rengini verir', () => {
    expect(interpolateHex('#ff0000', '#0000ff', 0)).toBe('#ff0000')
  })

  it('t=1 bitis rengini verir', () => {
    expect(interpolateHex('#ff0000', '#0000ff', 1)).toBe('#0000ff')
  })

  it('t=0.5 ortayi verir', () => {
    expect(interpolateHex('#000000', '#ffffff', 0.5)).toBe('#808080')
  })
})

describe('parseMcText — MiniMessage', () => {
  it('adli renk tagini isler', () => {
    expect(parseMcText('<red>Kirmizi')).toEqual([
      { text: 'Kirmizi', style: { color: '#ff5555' } }
    ])
  })

  it('hex tagini isler', () => {
    expect(parseMcText('<#f58931>Turuncu')).toEqual([
      { text: 'Turuncu', style: { color: '#f58931' } }
    ])
  })

  it('bicim tagini isler', () => {
    expect(parseMcText('<bold>Kalin')).toEqual([
      { text: 'Kalin', style: { bold: true } }
    ])
  })

  it('kapanis tagi stili geri alir', () => {
    expect(parseMcText('<bold>AB</bold>CD')).toEqual([
      { text: 'AB', style: { bold: true } },
      { text: 'CD', style: {} }
    ])
  })

  it('ic ice taglari dogru yigar', () => {
    expect(parseMcText('<red><bold>AB</bold>CD')).toEqual([
      { text: 'AB', style: { color: '#ff5555', bold: true } },
      { text: 'CD', style: { color: '#ff5555' } }
    ])
  })

  it('<reset> her seyi temizler', () => {
    expect(parseMcText('<red><bold>AB<reset>CD')).toEqual([
      { text: 'AB', style: { color: '#ff5555', bold: true } },
      { text: 'CD', style: {} }
    ])
  })

  it('bilinmeyen tagi duz metin olarak birakir', () => {
    expect(parseMcText('<shift:-48>X')).toEqual([
      { text: '<shift:-48>X', style: {} }
    ])
  })

  it('gradient her karaktere ara renk verir', () => {
    const spans = parseMcText('<gradient:#000000:#ffffff>ABC</gradient>')
    expect(spans.length).toBe(3)
    expect(spans.map((s) => s.text)).toEqual(['A', 'B', 'C'])
    expect(spans[0]!.style.color).toBe('#000000')
    expect(spans[2]!.style.color).toBe('#ffffff')
    expect(spans[1]!.style.color).toBe('#808080')
  })

  it('gradient adli renklerle de calisir', () => {
    const spans = parseMcText('<gradient:red:blue>AB</gradient>')
    expect(spans[0]!.style.color).toBe('#ff5555')
    expect(spans[1]!.style.color).toBe('#5555ff')
  })

  it('gradient icindeki bicim korunur', () => {
    const spans = parseMcText('<bold><gradient:#000000:#ffffff>AB</gradient>')
    expect(spans.every((s) => s.style.bold === true)).toBe(true)
  })

  it('tek karakterli gradient baslangic rengini kullanir', () => {
    const spans = parseMcText('<gradient:#112233:#445566>A</gradient>')
    expect(spans).toEqual([{ text: 'A', style: { color: '#112233' } }])
  })

  it('legacy ve MiniMessage ayni metinde calisir', () => {
    const spans = parseMcText('&f<#f58931>Fiyat')
    expect(spans).toEqual([{ text: 'Fiyat', style: { color: '#f58931' } }])
  })
})
```

Ayrıca Task 3'te yazdığın son testi ("gercek lore satirini dogru ayristirir") sil — artık MiniMessage tag'leri işlendiği için o beklenti geçersiz.

- [ ] **Step 2: Testlerin başarısız olduğunu doğrula**

Run: `npx vitest run src/core/mc-text/mc-text.test.ts`
Expected: FAIL — `interpolateHex` dışa aktarılmamış, MiniMessage testleri başarısız.

- [ ] **Step 3: Ayrıştırıcıyı token tabanlı hale getir**

`src/core/mc-text/mc-text.ts` dosyasını tamamen değiştir:

```ts
import { LEGACY_COLORS, LEGACY_FORMATS, NAMED_COLORS } from './colors'

export interface McStyle {
  color?: string
  bold?: boolean
  italic?: boolean
  underlined?: boolean
  strikethrough?: boolean
  obfuscated?: boolean
}

export interface McSpan {
  text: string
  style: McStyle
}

type FormatKey = 'bold' | 'italic' | 'underlined' | 'strikethrough' | 'obfuscated'

const HEX_AMP = /^[&§]#([0-9a-fA-F]{6})/
const HEX_BRACE = /^\{#([0-9a-fA-F]{6})\}/
const TAG = /^<\/?([a-zA-Z0-9_#:-]+)>/

const TAG_FORMATS: Readonly<Record<string, FormatKey>> = {
  bold: 'bold',
  b: 'bold',
  italic: 'italic',
  i: 'italic',
  em: 'italic',
  underlined: 'underlined',
  u: 'underlined',
  strikethrough: 'strikethrough',
  st: 'strikethrough',
  obfuscated: 'obfuscated',
  obf: 'obfuscated'
}

/** Iki hex rengi arasinda dogrusal ara deger. t 0..1 arasina kirpilir. */
export function interpolateHex(from: string, to: string, t: number): string {
  const clamped = Math.min(1, Math.max(0, t))
  const parse = (hex: string): [number, number, number] => [
    parseInt(hex.slice(1, 3), 16),
    parseInt(hex.slice(3, 5), 16),
    parseInt(hex.slice(5, 7), 16)
  ]
  const [r1, g1, b1] = parse(from)
  const [r2, g2, b2] = parse(to)
  const mix = (a: number, b: number): string =>
    Math.round(a + (b - a) * clamped)
      .toString(16)
      .padStart(2, '0')
  return `#${mix(r1, r2)}${mix(g1, g2)}${mix(b1, b2)}`
}

/** Bir renk belirtecini (`red`, `#ff0000`) hex'e cevirir; taninmazsa null. */
function resolveColor(token: string): string | null {
  const lower = token.toLowerCase()
  if (/^#[0-9a-f]{6}$/.test(lower)) return lower
  return NAMED_COLORS[lower] ?? null
}

function cloneStyle(s: McStyle): McStyle {
  const out: McStyle = {}
  if (s.color !== undefined) out.color = s.color
  if (s.bold) out.bold = true
  if (s.italic) out.italic = true
  if (s.underlined) out.underlined = true
  if (s.strikethrough) out.strikethrough = true
  if (s.obfuscated) out.obfuscated = true
  return out
}

interface GradientFrame {
  from: string
  to: string
  spans: McSpan[]
}

/**
 * Minecraft bicimlendirilmis metni stil span'larina ayirir.
 *
 * Desteklenen sozdizimi:
 * - legacy: `&a`, `§a`, bicim `&l&o&n&m&k`, sifirlama `&r`
 * - hex: `&#rrggbb`, `{#rrggbb}`
 * - MiniMessage: `<red>`, `<#rrggbb>`, `<bold>`, kapanislar, `<reset>`,
 *   `<gradient:a:b>...</gradient>`
 *
 * Taninmayan tag'ler (ornegin `<shift:-48>`) duz metin olarak birakilir.
 */
export function parseMcText(input: string): McSpan[] {
  const spans: McSpan[] = []
  const styleStack: McStyle[] = []
  let style: McStyle = {}
  let buffer = ''
  let gradient: GradientFrame | null = null
  let i = 0

  const target = (): McSpan[] => (gradient ? gradient.spans : spans)

  const flush = (): void => {
    if (buffer.length > 0) {
      target().push({ text: buffer, style: cloneStyle(style) })
      buffer = ''
    }
  }

  const closeGradient = (): void => {
    if (!gradient) return
    flush()
    const chars: McSpan[] = []
    for (const span of gradient.spans) {
      for (const ch of span.text) chars.push({ text: ch, style: span.style })
    }
    const n = chars.length
    chars.forEach((ch, idx) => {
      const t = n <= 1 ? 0 : idx / (n - 1)
      spans.push({
        text: ch.text,
        style: { ...ch.style, color: interpolateHex(gradient!.from, gradient!.to, t) }
      })
    })
    gradient = null
  }

  while (i < input.length) {
    const rest = input.slice(i)

    const braceHex = HEX_BRACE.exec(rest)
    if (braceHex) {
      flush()
      style = { color: `#${braceHex[1]!.toLowerCase()}` }
      i += braceHex[0].length
      continue
    }

    const ampHex = HEX_AMP.exec(rest)
    if (ampHex) {
      flush()
      style = { color: `#${ampHex[1]!.toLowerCase()}` }
      i += ampHex[0].length
      continue
    }

    if (rest.startsWith('<gradient:')) {
      const end = rest.indexOf('>')
      if (end !== -1) {
        const parts = rest.slice('<gradient:'.length, end).split(':')
        const from = parts[0] ? resolveColor(parts[0]) : null
        const to = parts[1] ? resolveColor(parts[1]) : null
        if (from && to && !gradient) {
          flush()
          gradient = { from, to, spans: [] }
          i += end + 1
          continue
        }
      }
    }

    if (rest.startsWith('</gradient>')) {
      closeGradient()
      i += '</gradient>'.length
      continue
    }

    const tag = TAG.exec(rest)
    if (tag) {
      const name = tag[1]!.toLowerCase()
      const closing = rest.startsWith('</')

      if (name === 'reset' && !closing) {
        flush()
        style = {}
        styleStack.length = 0
        i += tag[0].length
        continue
      }

      const color = resolveColor(name)
      const format = TAG_FORMATS[name]

      if (color || format) {
        flush()
        if (closing) {
          style = styleStack.pop() ?? {}
        } else {
          styleStack.push(cloneStyle(style))
          style = cloneStyle(style)
          if (color) style.color = color
          if (format) style[format] = true
        }
        i += tag[0].length
        continue
      }
    }

    const ch = input[i]!
    if ((ch === '&' || ch === '§') && i + 1 < input.length) {
      const code = input[i + 1]!.toLowerCase()

      if (code in LEGACY_COLORS) {
        flush()
        style = { color: LEGACY_COLORS[code]! }
        i += 2
        continue
      }

      if (code in LEGACY_FORMATS) {
        flush()
        style = cloneStyle(style)
        style[LEGACY_FORMATS[code]!] = true
        i += 2
        continue
      }

      if (code === 'r') {
        flush()
        style = {}
        styleStack.length = 0
        i += 2
        continue
      }
    }

    buffer += ch
    i += 1
  }

  closeGradient()
  flush()
  return spans
}
```

- [ ] **Step 4: Testleri çalıştır**

Run: `npx vitest run src/core/mc-text/mc-text.test.ts`
Expected: PASS. Task 3'ten kalan testler de dahil hepsi geçmeli.

- [ ] **Step 5: Barrel dosyasını güncelle**

`src/core/index.ts` içindeki mc-text satırını değiştir:

```ts
export { parseMcText, interpolateHex, type McSpan, type McStyle } from './mc-text/mc-text'
```

- [ ] **Step 6: Tam test paketi**

Run: `npm test && npm run typecheck`
Expected: PASS, tip hatası yok.

- [ ] **Step 7: Commit**

```bash
git add -A
git commit -m "feat(core): support MiniMessage tags and gradients"
```

---

### Task 5: `menu-detect` — DeluxeMenus algılama

Bir YAML belgesinin DeluxeMenus menüsü, DeluxeMenus indeksi (`config.yml`) veya sıradan bir YAML olduğunu skorla belirle.

**Files:**
- Create: `src/core/menu-detect/menu-detect.ts`
- Create: `src/core/menu-detect/menu-detect.test.ts`
- Create: `src/core/fixtures/deluxemenus_config.yml`
- Create: `src/core/fixtures/not_a_menu.yml`
- Modify: `src/core/index.ts`

**Interfaces:**
- Consumes: Task 2'nin `YamlDoc`.
- Produces:
  - `type DetectKind = 'menu' | 'index' | 'plain'`
  - `interface DetectResult { kind: DetectKind; score: number; signals: string[] }`
  - `const MENU_THRESHOLD = 7`
  - `function detectMenu(doc: YamlDoc): DetectResult`
  - Task 6 ve Plan C bunu tüketir.

- [ ] **Step 1: Negatif ve indeks fixture'larını oluştur**

Gerçek DeluxeMenus `config.yml`'ini indeks fixture'ı olarak kopyala:

```bash
head -30 "/c/Users/kayer/Desktop/Minecraft/Plugin Dosyaları/Masaüstünden/bnwskyblock/DeluxeMenus/config.yml" > src/core/fixtures/deluxemenus_config.yml
```

Doğrula: dosya `gui_menus:` anahtarını içermeli.

Run: `grep -c "gui_menus:" src/core/fixtures/deluxemenus_config.yml`
Expected: `1`

Menü olmayan bir YAML fixture'ı yaz. `src/core/fixtures/not_a_menu.yml`:

```yaml
# Sunucu mesajlari
prefix: '&8[&bSunucu&8]&r '
messages:
  no_permission: '&cYetkin yok.'
  player_not_found: '&cOyuncu bulunamadi.'
  reload_success: '&aKonfigurasyon yeniden yuklendi.'
settings:
  debug: false
  language: tr
  size: 100
```

Not: bu dosyada bilerek `size` anahtarı var ama 9'un katı değil ve `items`/`menu_title` yok — algılayıcının yanlış pozitif vermediğini kanıtlar.

- [ ] **Step 2: Başarısız testi yaz**

`src/core/menu-detect/menu-detect.test.ts`:

```ts
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { YamlDoc } from '../yaml-doc/yaml-doc'
import { detectMenu, MENU_THRESHOLD } from './menu-detect'

const fixture = (name: string): YamlDoc =>
  YamlDoc.parse(
    readFileSync(resolve(import.meta.dirname, '../fixtures', name), 'utf8')
  )

describe('detectMenu', () => {
  it('gercek DeluxeMenus menusunu menu olarak taniyor', () => {
    const result = detectMenu(fixture('advanced_menu.yml'))
    expect(result.kind).toBe('menu')
    expect(result.score).toBeGreaterThanOrEqual(MENU_THRESHOLD)
  })

  it('DeluxeMenus config.yml dosyasini indeks olarak taniyor', () => {
    const result = detectMenu(fixture('deluxemenus_config.yml'))
    expect(result.kind).toBe('index')
  })

  it('menu olmayan YAML icin plain doner', () => {
    const result = detectMenu(fixture('not_a_menu.yml'))
    expect(result.kind).toBe('plain')
    expect(result.score).toBeLessThan(MENU_THRESHOLD)
  })

  it('gecersiz YAML icin plain doner ve cokmez', () => {
    const result = detectMenu(YamlDoc.parse('a: [1, 2\nb: {'))
    expect(result.kind).toBe('plain')
  })

  it('bos belge icin plain doner', () => {
    expect(detectMenu(YamlDoc.parse('')).kind).toBe('plain')
  })

  it('sinyalleri raporluyor', () => {
    const result = detectMenu(fixture('advanced_menu.yml'))
    expect(result.signals).toContain('menu_title')
    expect(result.signals).toContain('items.material')
    expect(result.signals).toContain('items.slot')
    expect(result.signals).toContain('size')
  })

  it('slots (cogul) alanini da sayiyor', () => {
    const doc = YamlDoc.parse(`
menu_title: '&aTest'
size: 27
items:
  a:
    material: STONE
    slots:
      - 10
      - 11
`)
    const result = detectMenu(doc)
    expect(result.kind).toBe('menu')
    expect(result.signals).toContain('items.slot')
  })

  it('rows alanini size yerine kabul ediyor', () => {
    const doc = YamlDoc.parse(`
menu_title: '&aTest'
rows: 3
items:
  a:
    material: STONE
    slot: 0
`)
    expect(detectMenu(doc).kind).toBe('menu')
  })

  it('gecersiz size degerini saymiyor', () => {
    const doc = YamlDoc.parse(`
menu_title: '&aTest'
size: 100
items:
  a:
    material: STONE
`)
    const result = detectMenu(doc)
    expect(result.signals).not.toContain('size')
  })

  it('items olmadan menu_title tek basina yetmiyor', () => {
    const doc = YamlDoc.parse(`menu_title: '&aSadece baslik'`)
    expect(detectMenu(doc).kind).toBe('plain')
  })
})
```

- [ ] **Step 3: Testin başarısız olduğunu doğrula**

Run: `npx vitest run src/core/menu-detect/menu-detect.test.ts`
Expected: FAIL — `./menu-detect` bulunamadı.

- [ ] **Step 4: Algılayıcıyı yaz**

`src/core/menu-detect/menu-detect.ts`:

```ts
import type { YamlDoc } from '../yaml-doc/yaml-doc'

export type DetectKind = 'menu' | 'index' | 'plain'

export interface DetectResult {
  kind: DetectKind
  score: number
  signals: string[]
}

/** Bu puani ve ustunu alan belge DeluxeMenus menusu sayilir. */
export const MENU_THRESHOLD = 7

const OPTIONAL_KEYS = [
  'open_command',
  'register_command',
  'update_interval',
  'menu_type'
] as const

/**
 * Bir YAML belgesinin DeluxeMenus menusu olup olmadigini skorlar.
 *
 * `gui_menus` anahtari varsa belge DeluxeMenus'un ana `config.yml` indeksidir;
 * menu degil, menu listesidir.
 */
export function detectMenu(doc: YamlDoc): DetectResult {
  if (!doc.valid) return { kind: 'plain', score: 0, signals: [] }

  if (doc.has(['gui_menus'])) {
    return { kind: 'index', score: 0, signals: ['gui_menus'] }
  }

  const signals: string[] = []
  let score = 0

  if (typeof doc.getIn(['menu_title']) === 'string') {
    score += 3
    signals.push('menu_title')
  }

  const itemKeys = doc.keysAt(['items'])
  const withMaterial = itemKeys.filter(
    (k) => typeof doc.getIn(['items', k, 'material']) === 'string'
  )

  if (withMaterial.length > 0) {
    score += 3
    signals.push('items.material')

    const hasSlot = withMaterial.some(
      (k) => doc.has(['items', k, 'slot']) || doc.has(['items', k, 'slots'])
    )
    if (hasSlot) {
      score += 2
      signals.push('items.slot')
    }
  }

  const size = doc.getIn(['size'])
  const rows = doc.getIn(['rows'])
  const sizeOk = typeof size === 'number' && size > 0 && size <= 54 && size % 9 === 0
  const rowsOk = typeof rows === 'number' && rows >= 1 && rows <= 6

  if (sizeOk || rowsOk) {
    score += 2
    signals.push('size')
  }

  let optional = 0
  for (const key of OPTIONAL_KEYS) {
    if (optional >= 2) break
    if (doc.has([key])) {
      score += 1
      optional += 1
      signals.push(key)
    }
  }

  return {
    kind: score >= MENU_THRESHOLD ? 'menu' : 'plain',
    score,
    signals
  }
}
```

- [ ] **Step 5: Testleri çalıştır**

Run: `npx vitest run src/core/menu-detect/menu-detect.test.ts`
Expected: PASS, 10 test.

- [ ] **Step 6: Barrel dosyasını güncelle**

`src/core/index.ts` sonuna ekle:

```ts
export {
  detectMenu,
  MENU_THRESHOLD,
  type DetectKind,
  type DetectResult
} from './menu-detect/menu-detect'
```

- [ ] **Step 7: Tam test paketi**

Run: `npm test && npm run typecheck`
Expected: PASS, tip hatası yok.

- [ ] **Step 8: Commit**

```bash
git add -A
git commit -m "feat(core): detect DeluxeMenus menu and index files"
```

---

### Task 6: `menu-model` — YAML yoluna bağlı menü modeli

Belgeden normalize bir menü temsili çıkar. Her alan kendi YAML yolunu taşır; düzenleme bu yol üzerinden `YamlDoc.setIn` ile geri yazılır. Çift yönlü düzenlemenin temeli budur.

**Files:**
- Create: `src/core/menu-model/menu-model.ts`
- Create: `src/core/menu-model/menu-model.test.ts`
- Modify: `src/core/index.ts`

**Interfaces:**
- Consumes: Task 2'nin `YamlDoc` ve `YamlPath`, Task 5'in `detectMenu`.
- Produces:
  - `interface MenuItemModel { key: string; slots: number[]; material: string; displayName: string | null; lore: string[]; paths: { material: YamlPath; displayName: YamlPath; lore: YamlPath; slot: YamlPath } }`
  - `interface MenuModel { title: string; size: number; items: MenuItemModel[]; paths: { title: YamlPath; size: YamlPath } }`
  - `function buildMenuModel(doc: YamlDoc): MenuModel | null`
  - `function setTitle(doc: YamlDoc, model: MenuModel, value: string): void`
  - `function setItemMaterial(doc: YamlDoc, item: MenuItemModel, value: string): void`
  - `function setItemDisplayName(doc: YamlDoc, item: MenuItemModel, value: string): void`
  - `function setItemLoreLine(doc: YamlDoc, item: MenuItemModel, index: number, value: string): void`
  - Plan B ve Plan C bunları tüketir.

- [ ] **Step 1: Başarısız testi yaz**

`src/core/menu-model/menu-model.test.ts`:

```ts
import { describe, it, expect } from 'vitest'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { YamlDoc } from '../yaml-doc/yaml-doc'
import {
  buildMenuModel,
  setTitle,
  setItemMaterial,
  setItemDisplayName,
  setItemLoreLine
} from './menu-model'

const FIXTURE = readFileSync(
  resolve(import.meta.dirname, '../fixtures/advanced_menu.yml'),
  'utf8'
)

const SIMPLE = `
menu_title: '&aBaslik'
size: 27
items:
  tek:
    material: STONE
    slot: 4
    display_name: '&fTas'
    lore:
      - '&7Birinci'
      - '&7Ikinci'
  cok:
    material: DIRT
    slots:
      - 10
      - 11
`

describe('buildMenuModel', () => {
  it('gercek menuden model cikariyor', () => {
    const model = buildMenuModel(YamlDoc.parse(FIXTURE))
    expect(model).not.toBeNull()
    expect(model!.size).toBe(27)
    expect(model!.items.length).toBeGreaterThan(0)
  })

  it('menu olmayan belge icin null doner', () => {
    expect(buildMenuModel(YamlDoc.parse('a: 1'))).toBeNull()
  })

  it('baslik ve boyutu okuyor', () => {
    const model = buildMenuModel(YamlDoc.parse(SIMPLE))!
    expect(model.title).toBe('&aBaslik')
    expect(model.size).toBe(27)
  })

  it('tekil slot degerini diziye normalize ediyor', () => {
    const model = buildMenuModel(YamlDoc.parse(SIMPLE))!
    const tek = model.items.find((i) => i.key === 'tek')!
    expect(tek.slots).toEqual([4])
  })

  it('cogul slots degerini okuyor', () => {
    const model = buildMenuModel(YamlDoc.parse(SIMPLE))!
    const cok = model.items.find((i) => i.key === 'cok')!
    expect(cok.slots).toEqual([10, 11])
  })

  it('display_name ve lore okuyor', () => {
    const model = buildMenuModel(YamlDoc.parse(SIMPLE))!
    const tek = model.items.find((i) => i.key === 'tek')!
    expect(tek.displayName).toBe('&fTas')
    expect(tek.lore).toEqual(['&7Birinci', '&7Ikinci'])
  })

  it('display_name yoksa null, lore yoksa bos dizi', () => {
    const model = buildMenuModel(YamlDoc.parse(SIMPLE))!
    const cok = model.items.find((i) => i.key === 'cok')!
    expect(cok.displayName).toBeNull()
    expect(cok.lore).toEqual([])
  })

  it('her alan icin dogru YAML yolunu tasiyor', () => {
    const model = buildMenuModel(YamlDoc.parse(SIMPLE))!
    const tek = model.items.find((i) => i.key === 'tek')!
    expect(tek.paths.material).toEqual(['items', 'tek', 'material'])
    expect(tek.paths.displayName).toEqual(['items', 'tek', 'display_name'])
    expect(tek.paths.lore).toEqual(['items', 'tek', 'lore'])
    expect(tek.paths.slot).toEqual(['items', 'tek', 'slot'])
    expect(model.paths.title).toEqual(['menu_title'])
    expect(model.paths.size).toEqual(['size'])
  })

  it('cogul slot kullanan item slots yolunu tasiyor', () => {
    const model = buildMenuModel(YamlDoc.parse(SIMPLE))!
    const cok = model.items.find((i) => i.key === 'cok')!
    expect(cok.paths.slot).toEqual(['items', 'cok', 'slots'])
  })

  it('rows degerini size degerine ceviriyor', () => {
    const doc = YamlDoc.parse(`
menu_title: '&aT'
rows: 3
items:
  a:
    material: STONE
    slot: 0
`)
    expect(buildMenuModel(doc)!.size).toBe(27)
  })
})

describe('menu-model yazma islemleri', () => {
  it('setTitle basligi degistirir ve yorumlari korur', () => {
    const doc = YamlDoc.parse(FIXTURE)
    const model = buildMenuModel(doc)!
    setTitle(doc, model, '&cYeni Baslik')

    expect(doc.getIn(['menu_title'])).toBe('&cYeni Baslik')

    const commentsBefore = FIXTURE.split('\n').filter((l) => l.trimStart().startsWith('#'))
    const commentsAfter = doc.toString().split('\n').filter((l) => l.trimStart().startsWith('#'))
    expect(commentsAfter).toEqual(commentsBefore)
  })

  it('setItemMaterial materyali degistirir', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    const tek = model.items.find((i) => i.key === 'tek')!
    setItemMaterial(doc, tek, 'DIAMOND_BLOCK')
    expect(doc.getIn(['items', 'tek', 'material'])).toBe('DIAMOND_BLOCK')
  })

  it('setItemDisplayName ismi degistirir', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    const tek = model.items.find((i) => i.key === 'tek')!
    setItemDisplayName(doc, tek, '&bElmas')
    expect(doc.getIn(['items', 'tek', 'display_name'])).toBe('&bElmas')
  })

  it('setItemLoreLine tek satiri degistirir, digerine dokunmaz', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    const tek = model.items.find((i) => i.key === 'tek')!
    setItemLoreLine(doc, tek, 0, '&7Degisti')
    expect(doc.getIn(['items', 'tek', 'lore', 0])).toBe('&7Degisti')
    expect(doc.getIn(['items', 'tek', 'lore', 1])).toBe('&7Ikinci')
  })

  it('yazma sonrasi model yeniden kurulabiliyor', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    setItemMaterial(doc, model.items[0]!, 'GOLD_BLOCK')

    const rebuilt = buildMenuModel(YamlDoc.parse(doc.toString()))!
    expect(rebuilt.items[0]!.material).toBe('GOLD_BLOCK')
  })

  it('gecersiz lore indeksi icin hata firlatir', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    const tek = model.items.find((i) => i.key === 'tek')!
    expect(() => setItemLoreLine(doc, tek, 99, 'x')).toThrow()
  })
})
```

- [ ] **Step 2: Testin başarısız olduğunu doğrula**

Run: `npx vitest run src/core/menu-model/menu-model.test.ts`
Expected: FAIL — `./menu-model` bulunamadı.

- [ ] **Step 3: Modeli yaz**

`src/core/menu-model/menu-model.ts`:

```ts
import type { YamlDoc, YamlPath } from '../yaml-doc/yaml-doc'
import { detectMenu } from '../menu-detect/menu-detect'

export interface MenuItemModel {
  key: string
  slots: number[]
  material: string
  displayName: string | null
  lore: string[]
  paths: {
    material: YamlPath
    displayName: YamlPath
    lore: YamlPath
    /** Belgede hangisi kullaniliyorsa onun yolu: `slot` veya `slots`. */
    slot: YamlPath
  }
}

export interface MenuModel {
  title: string
  size: number
  items: MenuItemModel[]
  paths: {
    title: YamlPath
    size: YamlPath
  }
}

function readSlots(doc: YamlDoc, key: string): { slots: number[]; path: YamlPath } {
  const single = doc.getIn(['items', key, 'slot'])
  if (typeof single === 'number') {
    return { slots: [single], path: ['items', key, 'slot'] }
  }

  // Koleksiyon oldugu icin getJs sart; getIn burada yaml dugumu dondururdu.
  const many = doc.getJs(['items', key, 'slots'])
  if (Array.isArray(many)) {
    return {
      slots: many.filter((s): s is number => typeof s === 'number'),
      path: ['items', key, 'slots']
    }
  }

  return { slots: [], path: ['items', key, 'slot'] }
}

function readLore(doc: YamlDoc, key: string): string[] {
  const lore = doc.getJs(['items', key, 'lore'])
  if (!Array.isArray(lore)) return []
  return lore.map((line) => (typeof line === 'string' ? line : String(line ?? '')))
}

/**
 * Belgeden normalize menu modeli cikarir. Belge DeluxeMenus menusu degilse null.
 *
 * Her alan kendi YAML yolunu tasir; duzenleme bu yol uzerinden geri yazilir.
 */
export function buildMenuModel(doc: YamlDoc): MenuModel | null {
  if (detectMenu(doc).kind !== 'menu') return null

  const rawSize = doc.getIn(['size'])
  const rawRows = doc.getIn(['rows'])
  const size =
    typeof rawSize === 'number'
      ? rawSize
      : typeof rawRows === 'number'
        ? rawRows * 9
        : 27

  const title = doc.getIn(['menu_title'])

  const items: MenuItemModel[] = []
  for (const key of doc.keysAt(['items'])) {
    const material = doc.getIn(['items', key, 'material'])
    if (typeof material !== 'string') continue

    const { slots, path: slotPath } = readSlots(doc, key)
    const displayName = doc.getIn(['items', key, 'display_name'])

    items.push({
      key,
      slots,
      material,
      displayName: typeof displayName === 'string' ? displayName : null,
      lore: readLore(doc, key),
      paths: {
        material: ['items', key, 'material'],
        displayName: ['items', key, 'display_name'],
        lore: ['items', key, 'lore'],
        slot: slotPath
      }
    })
  }

  return {
    title: typeof title === 'string' ? title : '',
    size,
    items,
    paths: {
      title: ['menu_title'],
      size: typeof rawSize === 'number' ? ['size'] : ['rows']
    }
  }
}

export function setTitle(doc: YamlDoc, model: MenuModel, value: string): void {
  doc.setIn(model.paths.title, value)
}

export function setItemMaterial(doc: YamlDoc, item: MenuItemModel, value: string): void {
  doc.setIn(item.paths.material, value)
}

export function setItemDisplayName(
  doc: YamlDoc,
  item: MenuItemModel,
  value: string
): void {
  doc.setIn(item.paths.displayName, value)
}

export function setItemLoreLine(
  doc: YamlDoc,
  item: MenuItemModel,
  index: number,
  value: string
): void {
  if (index < 0 || index >= item.lore.length) {
    throw new Error(
      `setItemLoreLine: gecersiz indeks ${index}, lore uzunlugu ${item.lore.length}`
    )
  }
  doc.setIn([...item.paths.lore, index], value)
}
```

- [ ] **Step 4: Testleri çalıştır**

Run: `npx vitest run src/core/menu-model/menu-model.test.ts`
Expected: PASS, 16 test.

- [ ] **Step 5: Barrel dosyasını güncelle**

`src/core/index.ts` sonuna ekle:

```ts
export {
  buildMenuModel,
  setTitle,
  setItemMaterial,
  setItemDisplayName,
  setItemLoreLine,
  type MenuModel,
  type MenuItemModel
} from './menu-model/menu-model'
```

- [ ] **Step 6: Tam test paketi ve tip kontrolü**

Run: `npm test`
Expected: PASS, dört modülün tüm testleri geçer, başarısız test yok.

Run: `npm run typecheck`
Expected: hatasız.

- [ ] **Step 7: Commit**

```bash
git add -A
git commit -m "feat(core): build path-aware menu model with write-back helpers"
```

---

## Plan A tamamlandığında elde edilen

- Çalışan Electron iskeleti (`npm run dev` pencere açar).
- `YamlDoc`: yorum koruyan, yol tabanlı okuma/yazma. Round-trip testi gerçek DeluxeMenus dosyasıyla doğrulanmış.
- `parseMcText`: legacy, hex ve MiniMessage sözdizimini stil span'larına çeviriyor, gradient dahil.
- `detectMenu`: gerçek korpusla doğrulanmış, yanlış pozitif vermiyor.
- `buildMenuModel` + yazma yardımcıları: çift yönlü düzenlemenin temeli hazır.

Sonraki: **Plan B — Asset & Render** (`asset-provider` Node main process, `mc-render` canvas: chest GUI, item sprite, birebir tooltip, Minecraft font metrikleri).
