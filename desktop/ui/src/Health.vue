<script setup lang="ts">
import { ref } from 'vue'
import { report } from './health'
import { api } from './launcher'
const props = defineProps<{mobile?: boolean}>()
const output = ref(''), status = ref(''), pending = ref(false)
async function copy() {
  pending.value = true
  try {
    const native = props.mobile ? await api<string>('diagnostics').catch(() => '系统记录暂不可用') : 'Windows · WebView2'
    output.value = ['DoL Launcher 0.2.3-Xmas', native, report()].join('\n')
    try {
      await navigator.clipboard.writeText(output.value)
      status.value = '已复制诊断信息'
    } catch { status.value = '请长按或选中下方文字复制' }
  } finally { pending.value = false }
}
</script>
<template>
  <section class="card pad health">
    <h3>闪退与卡顿排查</h3>
    <details><summary>打开后点不动</summary>
      <p>先等待读取结束，超时后点右上角刷新。若仍无响应，请关闭启动器，更新{{mobile?'系统 WebView 和 Chrome':'Microsoft Edge WebView2 运行时'}}后重启设备。</p>
    </details>
    <details><summary>Lyra 启动闪退或点击选项后退出</summary>
      <p>先将重要存档导出到应用外。关闭其他大型应用，重新打开游戏。若仍复现，请在模组管理中记录启用顺序，逐个停用新加的外部模组，用新游戏测试，避免覆盖原存档。</p>
      <p>若只有某个整合包异常，请记录包版本、出错步骤和能否稳定复现。{{mobile?'不要清除应用数据或卸载启动器。':'请保留启动器旁的 data-alpha 目录。'}}</p>
    </details>
    <p>诊断仅保留最近的事件时间和类型{{mobile?'、系统与 WebView 版本':''}}，不包含存档、路径或游戏内容。仅在本机保存，不自动上传。</p>
    <button :disabled="pending" @click="copy">复制诊断信息</button>
    <p role="status" v-if="status">{{status}}</p>
    <textarea v-if="output" readonly aria-label="诊断信息" :value="output" @focus="($event.target as HTMLTextAreaElement).select()"></textarea>
  </section>
</template>
<style scoped>
.health details{margin:12px 0}
.health summary{cursor:pointer;line-height:1.7}
.health textarea{width:100%;box-sizing:border-box;height:8em;user-select:text;background:#161323;color:#ded8f1;border:1px solid #675485;border-radius:8px;padding:10px}
</style>
