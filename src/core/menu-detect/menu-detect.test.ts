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

  it('birkac sinyale dokunan makul plugin config yanlis pozitif vermiyor', () => {
    const result = detectMenu(fixture('near_miss_config.yml'))
    // size (+2) + open_command (+1) + menu_type (+1) = 4, esigin (7) altinda.
    // Bu marji sabitle: bir agirlik degisikligi bu dosyayi menuye cevirirse yakalansin.
    expect(result.score).toBe(4)
    expect(result.score).toBeLessThan(MENU_THRESHOLD)
    expect(result.kind).toBe('plain')
  })
})
