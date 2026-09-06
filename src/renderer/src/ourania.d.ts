import type { OuraniaApi } from '../../preload'

declare global {
  interface Window {
    ourania: OuraniaApi
  }
}

export {}
