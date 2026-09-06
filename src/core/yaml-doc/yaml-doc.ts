import {
  parseDocument,
  isCollection,
  isNode,
  isPair,
  isScalar,
  type Document,
} from 'yaml'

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
    private readonly crlf: boolean
  ) {}

  static parse(text: string): YamlDoc {
    return new YamlDoc(
      parseDocument(text, { keepSourceTokens: true }),
      // ponytail: yaml normalizes CRLF -> LF on stringify with no opt-out.
      // DeluxeMenus files on Windows are CRLF; re-apply the source style so
      // toString() is a true byte-identical round-trip and saving never
      // silently rewrites the user's line endings.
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
    // yaml'in setIn'i eksik ara dugumleri hata yerine YENIDEN YARATIR. Bayat bir
    // yol uzerinden korumasiz yazma, kullanicinin metin editorunde sildigi yapiyi
    // sessizce config'ine geri dogurur. Hedefin EBEVEYNI yoksa throw et; yeni bir
    // yaprak (mevcut bir map'e display_name eklemek gibi) ya da tek segmentli
    // ust-duzey anahtar yaratmak mesru, onlara dokunma. deleteIn'in durusuyla ayni.
    if (path.length > 1 && !this.doc.hasIn(path.slice(0, -1))) {
      throw new Error(
        `setIn: [${path.join(', ')}] yolunun ebeveyni belgede yok; ` +
          `yazma yetim yapi yaratirdi. Model eskimis, buildMenuModel ile yeniden kurulmali.`
      )
    }
    this.doc.setIn(path, value)
  }

  deleteIn(path: YamlPath): boolean {
    if (path.length === 0) return false
    // yaml'in deleteIn'i bir ara segment eksikse ya da skalarsa false DONMEZ,
    // "Expected YAML collection at <key>" diye hata FIRLATIR; false'u yalnizca
    // son segment yoksa ve ebeveyni koleksiyonsa doner. Bayat ic ice yollarda
    // (visual editor stale path'lerinde) throw yerine false gerekiyor, o yuzden
    // bu on-kontrol sart -- "gereksiz" gorunup silinmesin.
    if (!this.doc.hasIn(path)) return false
    return this.doc.deleteIn(path)
  }

  /** Bir yolun altindaki anahtar isimlerini dondurur (map ise). */
  keysAt(path: YamlPath): string[] {
    const node = path.length === 0 ? this.doc.contents : this.doc.getIn(path, true)
    if (!isCollection(node)) return []
    return node.items
      .map((item) =>
        isPair(item) && isScalar(item.key) ? String(item.key.value) : null
      )
      .filter((k): k is string => k !== null)
  }

  /**
   * Belgeyi metne cevirir.
   *
   * `lineWidth: 0` satir kirmayi tamamen kapatir. Varsayilan 80 karakterde
   * kirar ve uzun lore satirlarini yeniden bicimlendirerek round-trip'i bozar.
   *
   * Satir sonu algilamasi tek bir booleandir: CRLF ve LF karisik bir girdi
   * birebir round-trip edilmez, baskin algilanan stile (CRLF varsa CRLF)
   * normalize edilir. Bu editorlerin davranisiyla ayni.
   */
  toString(): string {
    const out = this.doc.toString({ lineWidth: 0 })
    return this.crlf ? out.replace(/\n/g, '\r\n') : out
  }
}
