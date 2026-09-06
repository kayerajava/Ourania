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

  it('CRLF kaynak stilini korur', () => {
    const src = 'a: 1\r\nb: 2\r\n'
    expect(YamlDoc.parse(src).toString()).toBe(src)
  })

  it('LF kaynak stilini korur', () => {
    const src = 'a: 1\nb: 2\n'
    expect(YamlDoc.parse(src).toString()).toBe(src)
  })

  it('getIn koleksiyonu yaml dugumu verir, getJs duz dizi verir', () => {
    const doc = YamlDoc.parse(FIXTURE)
    expect(Array.isArray(doc.getIn(['items', 'example', 'lore']))).toBe(false)
    expect(Array.isArray(doc.getJs(['items', 'example', 'lore']))).toBe(true)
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

  it('deleteIn eksik ara segment icin false doner, hata firlatmaz', () => {
    const doc = YamlDoc.parse(FIXTURE)
    expect(doc.deleteIn(['items', 'example', 'gone', 'x'])).toBe(false)
  })

  it('deleteIn ara segment skalar oldugunda false doner, hata firlatmaz', () => {
    const doc = YamlDoc.parse(FIXTURE)
    expect(doc.deleteIn(['size', 'x'])).toBe(false)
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
