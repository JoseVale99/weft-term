import { translate } from './messages'

export const language = $state<{ current: 'es' | 'en' }>({ current: 'es' })
export const t = (message: string) => translate(language.current, message)
