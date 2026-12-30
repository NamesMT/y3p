/** What the texts call this browser. All on an iPhone are Safari inside, but have names of their own. */
export function browserName(agent: string): string {
  const names: [RegExp, string][] = [
    [/\bEdg(?:A|iOS)?\//, 'Edge'],
    [/\bOPR\//, 'Opera'],
    [/\b(?:Firefox|FxiOS)\//, 'Firefox'],
    [/(?:Chrome|CriOS)\//, 'Chrome'],
  ]
  return names.find(([mark]) => mark.test(agent))?.[1] ?? 'Safari'
}
