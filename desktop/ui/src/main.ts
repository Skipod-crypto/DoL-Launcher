import { createApp } from 'vue'
import App from './App.vue'
import './style.css'
import './theme.css'

import { record } from './health'
window.addEventListener('error', () => record('ui-error'))
window.addEventListener('unhandledrejection', () => record('ui-error'))
createApp(App).mount('#app')
record('ui-ready')
