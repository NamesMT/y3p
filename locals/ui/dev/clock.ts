/**
 * The invented dates are in December 2026, and y3p leaves out only the year of today. So today is always the day after
 * them in these pages. Call it before anything is drawn.
 */
export function stayIn2026(): void {
  const { now } = Date
  const ahead = new Date(2026, 11, 28, 12).getTime() - now()
  Date.now = () => now() + ahead
}
