/**
 * One CSV field, quoted per RFC 4180 when it holds a comma, quote or line
 * break. Values can come from anyone who sends events, so a leading `=`,
 * `+`, `-`, `@`, tab or carriage return gets a `'` in front: spreadsheets
 * would otherwise run the field as a formula.
 */
function field(raw: string): string {
  const value = /^[=+\-@\t\r]/.test(raw) ? `'${raw}` : raw
  return /[",\r\n]/.test(value) ? `"${value.replaceAll('"', '""')}"` : value
}

/** A CSV document: the header row, then one line per row, CRLF line ends. */
export function toCsv(header: string[], rows: string[][]): string {
  return [header, ...rows].map((row) => row.map(field).join(',')).join('\r\n') + '\r\n'
}

/** Hands the browser a text file to save. */
export function downloadText(filename: string, text: string, type = 'text/csv') {
  const url = URL.createObjectURL(new Blob([text], { type: `${type};charset=utf-8` }))
  const link = document.createElement('a')
  link.href = url
  link.download = filename
  link.click()
  // Revoking in the same task can cancel the download before it starts.
  setTimeout(() => URL.revokeObjectURL(url), 0)
}
