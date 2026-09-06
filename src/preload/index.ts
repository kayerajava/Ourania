import { contextBridge } from 'electron'

const api = {
  version: '0.1.0'
}

contextBridge.exposeInMainWorld('ourania', api)

export type OuraniaApi = typeof api
