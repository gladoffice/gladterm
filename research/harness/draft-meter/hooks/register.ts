import type { On } from 'claude-code'

export function register(on: On) {
  on('classic.SessionStart', async ($, event, next) => {
    const { text, cursor } = await $.prompt.read()
    $.ui.log(`DraftMeter startup ${cursor}/${text.length}`, {to: 'debug'})
    return next(event)
  })
  on('prompt.change', ($, event, next) => {
    $.ui.status(`Draft · UTF-16 ${event.cursor}/${event.text.length}`)
    return next(event)
  })
  on('prompt.edit', async ($, event, next) => {
    const after = await next(event)
    $.ui.status(`Draft · UTF-16 ${after.cursor}/${after.text.length}`)
    return after
  })
}
