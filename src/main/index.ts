import { app, BrowserWindow, dialog, ipcMain } from 'electron'
import { join, resolve, relative, sep } from 'node:path'
import { readdir, readFile, writeFile } from 'node:fs/promises'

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

void app.whenReady().then(() => {
  registerIpc()
  createWindow()
  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow()
  })
})

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})
