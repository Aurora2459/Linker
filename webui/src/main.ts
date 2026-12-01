/**
 * Application entry: mounts the single-page shell.
 *
 * Styles are imported here (not in index.html) so Vite bundles them into one
 * css asset; tokens must load before base so the variables exist.
 */

import { createApp } from 'vue'
import '@/styles/tokens.css'
import '@/styles/base.css'
import App from './App.vue'

const host = document.getElementById('app')

if (host) {
  createApp(App).mount(host)
}
