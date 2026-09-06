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

describe('menu-model item-level yazma yorumlari koruyor', () => {
  const origLines = FIXTURE.split('\n')
  const commentsOf = (text: string): string[] =>
    text.split('\n').filter((l) => l.trimStart().startsWith('#'))
  const origComments = commentsOf(FIXTURE)

  const assertOnlyOneLineChanged = (after: string): void => {
    const afterLines = after.split('\n')
    expect(afterLines.length).toBe(origLines.length)
    expect(commentsOf(after)).toEqual(origComments)
    const changed = origLines.filter((l, i) => l !== afterLines[i])
    expect(changed.length).toBe(1)
  }

  const exampleItem = (doc: YamlDoc) => {
    const model = buildMenuModel(doc)!
    // 'example': hem display_name hem lore listesi olan bir item.
    return model.items.find((i) => i.key === 'example')!
  }

  it('setItemMaterial yorumlari ve satir sayisini korur', () => {
    const doc = YamlDoc.parse(FIXTURE)
    setItemMaterial(doc, exampleItem(doc), 'DIAMOND_BLOCK')
    assertOnlyOneLineChanged(doc.toString())
  })

  it('setItemDisplayName (mevcut anahtar) yorumlari ve satir sayisini korur', () => {
    const doc = YamlDoc.parse(FIXTURE)
    setItemDisplayName(doc, exampleItem(doc), '&bYeni Isim')
    assertOnlyOneLineChanged(doc.toString())
  })

  it('setItemLoreLine yorumlari ve satir sayisini korur', () => {
    const doc = YamlDoc.parse(FIXTURE)
    setItemLoreLine(doc, exampleItem(doc), 1, '&7Cooldown : &f7 Days')
    assertOnlyOneLineChanged(doc.toString())
  })
})

describe('menu-model bayat yol korumasi', () => {
  it('silinen item icin setItemMaterial hata firlatir ve zombi anahtar yaratmaz', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    const tek = model.items.find((i) => i.key === 'tek')!
    doc.deleteIn(['items', 'tek'])
    expect(() => setItemMaterial(doc, tek, 'DIAMOND')).toThrow()
    expect(doc.has(['items', 'tek'])).toBe(false)
  })

  it('silinen item icin setItemDisplayName hata firlatir', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    const tek = model.items.find((i) => i.key === 'tek')!
    doc.deleteIn(['items', 'tek'])
    expect(() => setItemDisplayName(doc, tek, '&bElmas')).toThrow()
  })

  it('silinen item icin setItemLoreLine hata firlatir', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    const tek = model.items.find((i) => i.key === 'tek')!
    doc.deleteIn(['items', 'tek'])
    expect(() => setItemLoreLine(doc, tek, 0, '&7Degisti')).toThrow()
  })

  it('menu_title silinince setTitle hata firlatir', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    doc.deleteIn(['menu_title'])
    expect(() => setTitle(doc, model, '&cYeni')).toThrow()
  })

  it('display_name olmayan mevcut item icin setItemDisplayName anahtari olusturur', () => {
    const doc = YamlDoc.parse(SIMPLE)
    const model = buildMenuModel(doc)!
    const cok = model.items.find((i) => i.key === 'cok')!
    setItemDisplayName(doc, cok, '&bYeni')
    expect(doc.getIn(['items', 'cok', 'display_name'])).toBe('&bYeni')
  })
})
