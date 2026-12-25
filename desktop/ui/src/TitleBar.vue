<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { Copy, Minus, MoonStar, Square, X } from 'lucide-vue-next'
import { api } from './launcher'

const maximized = ref(false)
const toggleLabel = computed(() => maximized.value ? '还原' : '最大化')
let timer = 0
let origin: PointerEvent | undefined

async function syncState() {
  try {
    maximized.value = await api<boolean>('window', { action: 'isMaximized' })
  } catch (error) { console.warn('无法获取窗口状态', error) }
}
function scheduleSync() {
  window.clearTimeout(timer)
  timer = window.setTimeout(syncState, 80)
}
onMounted(() => {
  void syncState()
  window.addEventListener('resize', scheduleSync)
})
onUnmounted(() => {
  window.removeEventListener('resize', scheduleSync)
  window.clearTimeout(timer)
})

async function control(action: 'minimize' | 'toggleMaximize' | 'close' | 'drag') {
  try {
    await api<null>('window', { action })
    if (action === 'toggleMaximize') scheduleSync()
  } catch (error) { console.warn('窗口操作失败', error) }
}

// Wait for movement so Windows' native drag loop cannot swallow the second click.
function beginDrag(e: PointerEvent) {
  if (!e.isPrimary || e.button !== 0) return
  const region = e.currentTarget as HTMLElement
  region.setPointerCapture(e.pointerId)
  origin = e
}
function moveDrag(e: PointerEvent) {
  if (!origin || origin.pointerId !== e.pointerId || !(e.buttons & 1)) return
  if (Math.hypot(e.clientX - origin.clientX, e.clientY - origin.clientY) < 3) return
  origin = undefined
  const region = e.currentTarget as HTMLElement
  region.releasePointerCapture(e.pointerId)
  void control('drag')
}
function endDrag(e: PointerEvent) {
  if (origin?.pointerId === e.pointerId) origin = undefined
}
</script>

<template>
  <div class="titlebar" role="group" aria-label="窗口控制">
    <div class="titlebar-drag" @pointerdown="beginDrag" @pointermove="moveDrag"
         @lostpointercapture="endDrag" @pointerup="endDrag" @pointercancel="endDrag"
         @dblclick.left="control('toggleMaximize')">
      <MoonStar aria-hidden="true"/>DoL Launcher <small>v0.2.3-Xmas</small>
    </div>
    <button type="button" class="titlebar-minimize" title="最小化" aria-label="最小化" @click="control('minimize')"><Minus/></button>
    <button type="button" class="titlebar-maximize" :title="toggleLabel" :aria-label="toggleLabel" @click="control('toggleMaximize')">
      <Copy v-if="maximized"/><Square v-else/>
    </button>
    <button type="button" class="titlebar-close" title="关闭" aria-label="关闭" @click="control('close')"><X/></button>
  </div>
</template>
