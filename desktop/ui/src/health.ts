// Keep only fixed event codes. Never persist exception text, URLs, paths or game data.
const codes = ['ui-ready','ui-error','state-error','state-timeout','mods-timeout','backups-timeout',
  'launch-request','launch-open','launch-error','catalog-timeout','market-timeout','task-timeout'] as const
const key = 'dol-health-v1'
const recent: string[] = []
try {
  for (const line of (localStorage.getItem(key) || '').split('\n').slice(-20)) {
    const [stamp, event, ...extra] = line.split(' ')
    if (/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(stamp) &&
        !extra.length && codes.some(c => c === event)) recent.push(line)
  }
} catch { /* Private storage may be unavailable. */ }
export function record(code: typeof codes[number]) {
  if (recent.length >= 20) recent.shift()
  recent.push(new Date().toISOString() + ' ' + code)
  try { localStorage.setItem(key, recent.join('\n')) } catch { /* Session only. */ }
}
export function report() { return recent.join('\n') }
export function timeoutFor(op: string) {
  return op === 'state' ? 15000 : ['backups','task'].includes(op) ? 30000 :
    ['mods','catalog','market'].includes(op) ? 90000 : 0
}
export function timedOut(op: string) {
  const code = codes.find(c => c === op + '-timeout')
  if (code) record(code)
  return Error('读取超时，请稍后刷新。若反复出现，请在设置中复制诊断信息。')
}
