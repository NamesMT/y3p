import path from 'node:path'
import { unoConfig } from '@local/ui/uno.config'

export default unoConfig(...['src', '../../locals/app/src'].map(folder => path.join(import.meta.dirname, folder)))
