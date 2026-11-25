import info from '../app.json'
import changelog from '../changelog.json'
import { version } from '../package.json'
import { type AppInfo, setApp } from '../kit/ui'
setApp({ ...info, version, releases: changelog.releases, channel: (import.meta.env.VITE_CHANNEL as AppInfo['channel'] | undefined) || 'dev' })
