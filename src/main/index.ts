import { app, BrowserWindow, dialog, ipcMain, protocol } from 'electron'
import { join, resolve, relative, sep } from 'node:path'
import { readdir, readFile, writeFile } from 'node:fs/promises'
import { getAssetStatus, prepareAssets } from './mc-assets'

const YAML_EXT = /\.ya?ml$/i
const SKIP_DIRS = new Set(['node_modules', '.git', 'target', 'build', 'dist', 'out'])

/**
 * Bir goreli yolu workspace kokune baglar ve kokun disina cikmadigini dogrular.
 *
 * Renderer'dan gelen her yol guvenilmezdir; `..` ile kokun disina cikilabilseydi
 * kullanicinin diskinin tamami okunur/yazilir hale gelirdi.
 */
function safeJoin(root: string, rel: string): string {
  const rooted = resolve(root)
  const full = resolve(rooted, rel)
  const diff = relative(rooted, full)
  if (diff.startsWith('..') || resolve(rooted, diff) !== full) {
    throw new Error(`Yol workspace disinda: ${rel}`)
  }
  return full
}

/** Klasoru gezip .yml/.yaml dosyalarinin goreli yollarini dondurur. */
async function listYaml(root: string, dir = root, out: string[] = []): Promise<string[]> {
  const entries = await readdir(dir, { withFileTypes: true })
  for (const entry of entries) {
    const full = join(dir, entry.name)
    if (entry.isDirectory()) {
      if (SKIP_DIRS.has(entry.name) || entry.name.startsWith('.')) continue
      await listYaml(root, full, out)
    } else if (YAML_EXT.test(entry.name)) {
      out.push(relative(root, full).split(sep).join('/'))
    }
  }
  return out.sort()
}

function registerIpc(): void {
  ipcMain.handle('dialog:openFolder', async () => {
    // Otomatik testlerde yerel klasor dialogu acilamaz; env ile sabitlenebilir.
    if (process.env.OURANIA_TEST_FOLDER) return process.env.OURANIA_TEST_FOLDER
    const res = await dialog.showOpenDialog({ properties: ['openDirectory'] })
    return res.canceled ? null : (res.filePaths[0] ?? null)
  })

  ipcMain.handle('fs:listYaml', (_e, root: string) => listYaml(root))

  ipcMain.handle('fs:read', (_e, root: string, rel: string) =>
    readFile(safeJoin(root, rel), 'utf8')
  )

  ipcMain.handle('fs:write', async (_e, root: string, rel: string, content: string) => {
    await writeFile(safeJoin(root, rel), content, 'utf8')
  })

  ipcMain.handle('mc:prepare', () => prepareAssets())
  ipcMain.handle('mc:status', () => getAssetStatus())
}

/**
 * `mc-asset://<kategori>/<dosya>` seklindeki istekleri asset cache'inden karsilar.
 *
 * Yuzlerce MB texture renderer bellegine girmesin diye dosyalar protokolle
 * servis ediliyor; renderer yalnizca URL kullaniyor.
 */
function registerAssetProtocol(): void {
  protocol.handle('mc-asset', async (request) => {
    const status = getAssetStatus()
    if (!status.cacheDir) return new Response('assets hazir degil', { status: 503 })

    const url = new URL(request.url)
    // host = kategori (item/block/gui), pathname = dosya adi
    const rel = `${url.hostname}${decodeURIComponent(url.pathname)}`
    let full: string
    try {
      full = safeJoin(status.cacheDir, rel)
    } catch {
      return new Response('gecersiz yol', { status: 400 })
    }

    try {
      const data = await readFile(full)
      const type = full.endsWith('.json') ? 'application/json' : 'image/png'
      // CORS sart: renderer file:// kokeninde calisiyor, header olmadan hem
      // fetch reddediliyor hem de atlaslar canvas'i "tainted" yapip
      // glyph genisligi olcumunu (getImageData) imkansiz kiliyor.
      return new Response(new Uint8Array(data), {
        headers: { 'content-type': type, 'access-control-allow-origin': '*' }
      })
    } catch {
      return new Response('bulunamadi', { status: 404 })
    }
  })
}

function createWindow(): void {
  const win = new BrowserWindow({
    width: 1400,
    height: 900,
    show: false,
    backgroundColor: '#171717',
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

// Protokolun ayricalikli kaydi app.ready'den ONCE yapilmali.
protocol.registerSchemesAsPrivileged([
  {
    scheme: 'mc-asset',
    // corsEnabled sart: onsuz CORS basliklari yok sayilir, fetch reddedilir ve
    // atlaslar canvas'i "tainted" yapip glyph olcumunu imkansiz kilar.
    privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true }
  }
])

void app.whenReady().then(() => {
  registerAssetProtocol()
  registerIpc()
  createWindow()
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow()
  })
})

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})
