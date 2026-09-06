import { describe, it, expect } from 'vitest'
import { parseMcText, interpolateHex } from './mc-text'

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
})

describe('interpolateHex', () => {
  it('t=0 baslangic rengini verir', () => {
    expect(interpolateHex('#ff0000', '#0000ff', 0)).toBe('#ff0000')
  })

  it('t=1 bitis rengini verir', () => {
    expect(interpolateHex('#ff0000', '#0000ff', 1)).toBe('#0000ff')
  })

  it('t=0.5 ortayi verir', () => {
    expect(interpolateHex('#000000', '#ffffff', 0.5)).toBe('#808080')
  })

  it('bozuk from icin hata firlatir', () => {
    expect(() => interpolateHex('#xyz', '#0000ff', 0.5)).toThrow(/from/)
  })

  it('bozuk to icin hata firlatir', () => {
    expect(() => interpolateHex('#ff0000', 'blue', 0.5)).toThrow(/to/)
  })

  it('buyuk harf girdiyi kabul eder ve kucuk harf cikti verir', () => {
    expect(interpolateHex('#FF0000', '#0000FF', 0)).toBe('#ff0000')
  })
})

describe('parseMcText — MiniMessage', () => {
  it('adli renk tagini isler', () => {
    expect(parseMcText('<red>Kirmizi')).toEqual([
      { text: 'Kirmizi', style: { color: '#ff5555' } }
    ])
  })

  it('hex tagini isler', () => {
    expect(parseMcText('<#f58931>Turuncu')).toEqual([
      { text: 'Turuncu', style: { color: '#f58931' } }
    ])
  })

  it('bicim tagini isler', () => {
    expect(parseMcText('<bold>Kalin')).toEqual([
      { text: 'Kalin', style: { bold: true } }
    ])
  })

  it('kapanis tagi stili geri alir', () => {
    expect(parseMcText('<bold>AB</bold>CD')).toEqual([
      { text: 'AB', style: { bold: true } },
      { text: 'CD', style: {} }
    ])
  })

  it('ic ice taglari dogru yigar', () => {
    expect(parseMcText('<red><bold>AB</bold>CD')).toEqual([
      { text: 'AB', style: { color: '#ff5555', bold: true } },
      { text: 'CD', style: { color: '#ff5555' } }
    ])
  })

  it('<reset> her seyi temizler', () => {
    expect(parseMcText('<red><bold>AB<reset>CD')).toEqual([
      { text: 'AB', style: { color: '#ff5555', bold: true } },
      { text: 'CD', style: {} }
    ])
  })

  it('bilinmeyen tagi duz metin olarak birakir', () => {
    expect(parseMcText('<shift:-48>X')).toEqual([
      { text: '<shift:-48>X', style: {} }
    ])
  })

  it('gradient her karaktere ara renk verir', () => {
    const spans = parseMcText('<gradient:#000000:#ffffff>ABC</gradient>')
    expect(spans.length).toBe(3)
    expect(spans.map((s) => s.text)).toEqual(['A', 'B', 'C'])
    expect(spans[0]!.style.color).toBe('#000000')
    expect(spans[2]!.style.color).toBe('#ffffff')
    expect(spans[1]!.style.color).toBe('#808080')
  })

  it('gradient adli renklerle de calisir', () => {
    const spans = parseMcText('<gradient:red:blue>AB</gradient>')
    expect(spans[0]!.style.color).toBe('#ff5555')
    expect(spans[1]!.style.color).toBe('#5555ff')
  })

  it('gradient icindeki bicim korunur', () => {
    const spans = parseMcText('<bold><gradient:#000000:#ffffff>AB</gradient>')
    expect(spans.every((s) => s.style.bold === true)).toBe(true)
  })

  it('tek karakterli gradient baslangic rengini kullanir', () => {
    const spans = parseMcText('<gradient:#112233:#445566>A</gradient>')
    expect(spans).toEqual([{ text: 'A', style: { color: '#112233' } }])
  })

  it('legacy ve MiniMessage ayni metinde calisir', () => {
    const spans = parseMcText('&f<#f58931>Fiyat')
    expect(spans).toEqual([{ text: 'Fiyat', style: { color: '#f58931' } }])
  })
})
