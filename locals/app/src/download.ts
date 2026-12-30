/** Hands a local file to the browser. There is no answer about what was written. */
export function download(file: Blob, name: string): void {
  const link = document.createElement('a')
  link.download = name
  link.href = URL.createObjectURL(file)
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000)
  link.click()
}
