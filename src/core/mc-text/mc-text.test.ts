import { describe, it, expect } from 'vitest'
import { parseMcText } from './mc-text'

describe('parseMcText — legacy', () => {
  it('duz metni tek span olarak dondurur', () => {
    expect(parseMcText('Merhaba')).toEqual([{ text: 'Merhaba', style: {} }])
  })

  it('legacy renk kodunu uygular', () => {
    expect(parseMcText('&aYesil')).toEqual([
      { text: 'Yesil', style: { color: '#55ff55' } }
    ])
  })

  it('section isaretini de kabul eder', () => {
    expect(parseMcText('§cKirmizi')).toEqual([
      { text: 'Kirmizi', style: { color: '#ff5555' } }
    ])
  })

  it('renk kodu buyuk harfle de calisir', () => {
    expect(parseMcText('&AYesil')).toEqual([
      { text: 'Yesil', style: { color: '#55ff55' } }
    ])
  })

  it('bicim kodlarini biriktirir', () => {
    expect(parseMcText('&a&lKalin')).toEqual([
      { text: 'Kalin', style: { color: '#55ff55', bold: true } }
    ])
  })

  it('renk kodu bicimleri sifirlar', () => {
    const spans = parseMcText('&lKalin&aNormal')
    expect(spans).toEqual([
      { text: 'Kalin', style: { bold: true } },
      { text: 'Normal', style: { color: '#55ff55' } }
    ])
  })

  it('&r her seyi sifirlar', () => {
    const spans = parseMcText('&a&lAB&rCD')
    expect(spans).toEqual([
      { text: 'AB', style: { color: '#55ff55', bold: true } },
      { text: 'CD', style: {} }
    ])
  })

  it('bos span uretmez', () => {
    expect(parseMcText('&a&cKirmizi')).toEqual([
      { text: 'Kirmizi', style: { color: '#ff5555' } }
    ])
  })

  it('bos girdi icin bos dizi doner', () => {
    expect(parseMcText('')).toEqual([])
  })

  it('gecersiz kodu duz metin olarak birakir', () => {
    expect(parseMcText('&zTest')).toEqual([{ text: '&zTest', style: {} }])
  })
})

describe('parseMcText — hex', () => {
  it('&#rrggbb bicimini isler', () => {
    expect(parseMcText('&#d6d6d6Gri')).toEqual([
      { text: 'Gri', style: { color: '#d6d6d6' } }
    ])
  })

  it('{#rrggbb} bicimini isler', () => {
    expect(parseMcText('{#7EC8E3}Mavi')).toEqual([
      { text: 'Mavi', style: { color: '#7ec8e3' } }
    ])
  })

  it('hex rengi kucuk harfe normalize eder', () => {
    expect(parseMcText('&#ABCDEFTest')).toEqual([
      { text: 'Test', style: { color: '#abcdef' } }
    ])
  })

  it('hex ve legacy karisik kullanilabilir', () => {
    expect(parseMcText('&#f58931Turuncu&fBeyaz')).toEqual([
      { text: 'Turuncu', style: { color: '#f58931' } },
      { text: 'Beyaz', style: { color: '#ffffff' } }
    ])
  })

  it('gercek lore satirini dogru ayristirir', () => {
    const spans = parseMcText('&f<#f58931>⭐ <#c4c1b7>Fiyat')
    // MiniMessage tag'leri Task 4'te eklenecek; simdilik duz metin kalir
    expect(spans[0]!.style.color).toBe('#ffffff')
  })
})
