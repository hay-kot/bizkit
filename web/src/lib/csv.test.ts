import { describe, expect, it } from 'vitest'

import { toCsv } from './csv'

describe('toCsv', () => {
  it('writes a header and rows with CRLF line ends', () => {
    expect(toCsv(['a', 'b'], [['1', '2']])).toBe('a,b\r\n1,2\r\n')
  })

  it('quotes fields with commas, quotes and line breaks', () => {
    expect(toCsv(['v'], [['x,y'], ['say "hi"'], ['two\nlines'], ['plain']])).toBe(
      'v\r\n"x,y"\r\n"say ""hi"""\r\n"two\nlines"\r\nplain\r\n',
    )
  })

  it('keeps spreadsheets from running a field as a formula', () => {
    expect(toCsv(['v'], [['=1+1'], ['@SUM(A1)'], ['-2'], ['a=b']])).toBe(
      "v\r\n'=1+1\r\n'@SUM(A1)\r\n'-2\r\na=b\r\n",
    )
  })
})
