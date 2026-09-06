import { contextBridge, ipcRenderer } from 'electron'

const api = {
  version: '0.1.0',
  /** Klasor secme dialogu acar; iptal edilirse null. */
  openFolder: (): Promise<string | null> => ipcRenderer.invoke('dialog:openFolder'),
  /** Kok altindaki tum .yml/.yaml dosyalarinin goreli yollari. */
  listYaml: (root: string): Promise<string[]> => ipcRenderer.invoke('fs:listYaml', root),
  readFile: (root: string, rel: string): Promise<string> =>
    ipcRenderer.invoke('fs:read', root, rel),
  writeFile: (root: string, rel: string, content: string): Promise<void> =>
    ipcRenderer.invoke('fs:write', root, rel, content)
}

contextBridge.exposeInMainWorld('ourania', api)

export type OuraniaApi = typeof api
