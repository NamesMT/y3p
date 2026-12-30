import Page from '@local/app/page/Page.vue'
import { start } from '@local/app/start'
import { receivePictures } from '../../import/picture'
import Filling from '../../page/settings/Filling.vue'
import { platform } from '../../platform'

start(platform, Page, { filling: Filling, receivePictures })
