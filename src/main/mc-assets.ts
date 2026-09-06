import AdmZip from 'adm-zip'
import { app } from 'electron'
import { existsSync, mkdirSync, readdirSync, writeFileSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { homedir } from 'node:os'

/**
 * Minecraft asset saglayici.
 *
 * Mojang'in dosyalarini repoya gommuyoruz; kullanicinin kendi kurulumundaki
 * client jar'indan cikarip uygulamanin cache'ine aciyoruz. Boylece telif
 * temiz kalir, texture'lar surumle uyumlu olur ve ayni boru hatti ileride
 * resource pack destegini de tasir.
 */

export interface AssetStatus {
  ready: boolean
  version: string | null
  cacheDir: string | null
  itemCount: number
  error: string | null
}

/** Cikarilacak sabit dosyalar: font atlaslari, tooltip ve konteyner sprite'lari. */
const FIXED_ENTRIES = [
  'assets/minecraft/textures/font/ascii.png',
  'assets/minecraft/textures/font/accented.png',
  'assets/minecraft/textures/font/nonlatin_european.png',
  'assets/minecraft/textures/gui/sprites/tooltip/background.png',
  'assets/minecraft/textures/gui/sprites/tooltip/frame.png',
  'assets/minecraft/textures/gui/container/generic_54.png'
]

const VERSION_RE = /^(\d+)\.(\d+)(?:\.(\d+))?$/

/** `.minecraft/versions` altindaki en yeni kararli surumun client jar'ini bulur. */
function findClientJar(): { version: string; jar: string } | null {
  const roots = [
    join(process.env.APPDATA ?? join(homedir(), 'AppData', 'Roaming'), '.minecraft'),
    join(homedir(), '.minecraft'),
    join(homedir(), 'Library', 'Application Support', 'minecraft')
  ]

  for (const root of roots) {
    const versionsDir = join(root, 'versions')
    if (!existsSync(versionsDir)) continue

    const candidates = readdirSync(versionsDir, { withFileTypes: true })
      .filter((e) => e.isDirectory() && VERSION_RE.test(e.name))
      .map((e) => {
        const m = VERSION_RE.exec(e.name)!
        return {
          version: e.name,
          jar: join(versionsDir, e.name, `${e.name}.jar`),
          sort: [Number(m[1]), Number(m[2]), Number(m[3] ?? 0)] as const
        }
      })
      .filter((c) => existsSync(c.jar))
      .sort((a, b) => b.sort[0] - a.sort[0] || b.sort[1] - a.sort[1] || b.sort[2] - a.sort[2])

    if (candidates[0]) return { version: candidates[0].version, jar: candidates[0].jar }
  }
  return null
}

interface FontData {
  /** Atlas basina duzen: sutun sayisi her zaman 16, satir sayisi degisir. */
  providers: Record<string, { rows: number; height: number; ascent: number }>
  /** Kod noktasi -> [atlas, satir, sutun]. */
  glyphs: Record<string, [string, number, number]>
}

/**
 * `font/include/default.json`'daki bitmap saglayicilarini okuyup glyph verisi kurar.
 *
 * Atlas hucreleri kare DEGIL: sutun sayisi 16 sabittir ama satir sayisi
 * saglayicinin `chars` dizisi kadardir. Ornegin ascii.png 128x128 / 16 satir
 * (8x8 hucre) iken accented.png 144x900 / 75 satir (9x12 hucre) olur. Duzeni
 * bu yuzden jar'dan turetiyoruz; koda gomulu bir tablo yanlis harf cizerdi.
 */
function buildFontData(zip: AdmZip): FontData {
  const raw = zip.getEntry('assets/minecraft/font/include/default.json')
  if (!raw) return { providers: {}, glyphs: {} }

  const parsed = JSON.parse(raw.getData().toString('utf8')) as {
    providers: {
      type: string
      file?: string
      chars?: string[]
      height?: number
      ascent?: number
    }[]
  }

  const out: FontData = { providers: {}, glyphs: {} }
  for (const provider of parsed.providers) {
    if (provider.type !== 'bitmap' || !provider.file || !provider.chars) continue
    const atlas = provider.file.replace('minecraft:font/', '').replace('.png', '')

    out.providers[atlas] = {
      rows: provider.chars.length,
      height: provider.height ?? 8,
      ascent: provider.ascent ?? 7
    }

    provider.chars.forEach((row, rowIndex) => {
      // Satirlar UTF-16 kod birimi degil, kod noktasi dizisidir.
      Array.from(row).forEach((ch, colIndex) => {
        if (ch.codePointAt(0) === 0) return
        if (out.glyphs[ch]) return // ilk saglayici kazanir
        out.glyphs[ch] = [atlas, rowIndex, colIndex]
      })
    })
  }
  return out
}

interface Model {
  parent?: string
  textures?: Record<string, string>
}

/** Blok modellerinde duz gorunum icin tercih sirasi. */
const TEXTURE_KEYS = ['layer0', 'all', 'top', 'side', 'texture', 'front', 'particle', 'end']

/**
 * Item id -> texture yolu ("item/lime_dye", "block/gray_stained_glass") esleme tablosu.
 *
 * Blok itemlarinin texture'i dogrudan id ile bulunamaz: `gray_stained_glass_pane`
 * icin `item/` ve `block/` altinda o adda bir PNG yoktur, texture model
 * zincirinde tanimlidir. Zinciri cikarma aninda bir kez cozup tabloya yaziyoruz;
 * renderer sadece tabloya bakiyor.
 */
function buildTextureMap(zip: AdmZip): Record<string, string> {
  const models = new Map<string, Model>()
  for (const e of zip.getEntries()) {
    const n = e.entryName
    if (!n.startsWith('assets/minecraft/models/') || !n.endsWith('.json')) continue
    const key = n.slice('assets/minecraft/models/'.length, -'.json'.length)
    try {
      models.set(key, JSON.parse(e.getData().toString('utf8')) as Model)
    } catch {
      // bozuk model dosyasi atlanir
    }
  }

  const strip = (ref: string): string => ref.replace('minecraft:', '')

  /** Model zincirini yukari yuruyup birikmis texture tablosunu dondurur. */
  function collect(key: string, depth = 0): Record<string, string> {
    if (depth > 8) return {}
    const model = models.get(key)
    if (!model) return {}
    const parent = model.parent ? collect(strip(model.parent), depth + 1) : {}
    return { ...parent, ...(model.textures ?? {}) }
  }

  const out: Record<string, string> = {}
  for (const key of models.keys()) {
    if (!key.startsWith('item/')) continue
    const id = key.slice('item/'.length)
    const textures = collect(key)

    for (const wanted of TEXTURE_KEYS) {
      let value = textures[wanted]
      if (!value) continue
      // "#all" gibi degisken referanslarini coz.
      let guard = 0
      while (value.startsWith('#') && guard++ < 8) {
        const next: string | undefined = textures[value.slice(1)]
        if (!next) break
        value = next
      }
      if (value.startsWith('#')) continue
      out[id] = strip(value)
      break
    }
  }
  return out
}

let status: AssetStatus = {
  ready: false,
  version: null,
  cacheDir: null,
  itemCount: 0,
  error: null
}

export function getAssetStatus(): AssetStatus {
  return status
}

/** Cache'i kurar. Zaten kuruluysa jar'i tekrar acmaz. */
export function prepareAssets(): AssetStatus {
  if (status.ready) return status

  const found = findClientJar()
  if (!found) {
    status = { ...status, error: 'Minecraft kurulumu bulunamadi (.minecraft/versions)' }
    return status
  }

  const cacheDir = join(app.getPath('userData'), 'mc-assets', found.version)
  const marker = join(cacheDir, 'ready.json')

  if (existsSync(marker)) {
    const meta = JSON.parse(readFileSync(marker, 'utf8')) as { itemCount: number }
    status = {
      ready: true,
      version: found.version,
      cacheDir,
      itemCount: meta.itemCount,
      error: null
    }
    return status
  }

  try {
    const zip = new AdmZip(found.jar)
    mkdirSync(join(cacheDir, 'item'), { recursive: true })
    mkdirSync(join(cacheDir, 'block'), { recursive: true })
    mkdirSync(join(cacheDir, 'gui'), { recursive: true })

    for (const entry of FIXED_ENTRIES) {
      const e = zip.getEntry(entry)
      if (!e) continue
      writeFileSync(join(cacheDir, 'gui', entry.split('/').pop()!), e.getData())
    }

    let itemCount = 0
    for (const e of zip.getEntries()) {
      const name = e.entryName
      if (!name.endsWith('.png')) continue
      if (name.startsWith('assets/minecraft/textures/item/')) {
        writeFileSync(join(cacheDir, 'item', name.split('/').pop()!), e.getData())
        itemCount += 1
      } else if (name.startsWith('assets/minecraft/textures/block/')) {
        writeFileSync(join(cacheDir, 'block', name.split('/').pop()!), e.getData())
      }
    }

    // gui/ altina yaziliyor cunku protokol host'u kategori olarak kullaniyor.
    writeFileSync(
      join(cacheDir, 'gui', 'glyphs.json'),
      JSON.stringify(buildFontData(zip)),
      'utf8'
    )
    writeFileSync(
      join(cacheDir, 'gui', 'textures.json'),
      JSON.stringify(buildTextureMap(zip)),
      'utf8'
    )
    writeFileSync(marker, JSON.stringify({ itemCount, version: found.version }), 'utf8')

    status = { ready: true, version: found.version, cacheDir, itemCount, error: null }
  } catch (e) {
    status = { ...status, error: e instanceof Error ? e.message : String(e) }
  }

  return status
}
