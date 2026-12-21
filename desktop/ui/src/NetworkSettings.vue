<script setup lang="ts">
import {onMounted, ref} from 'vue'
import {ShieldCheck, LoaderCircle} from 'lucide-vue-next'
import {api} from './launcher'

defineProps<{mobile?:boolean}>()
type Config = { mode:string; custom:string; limit:number; proxy:boolean; resume:boolean; cache:boolean; fallback:boolean; worker:boolean; mirrors:string[] }
const cfg=ref<Config>(), status=ref(''), error=ref(''), pending=ref(false)
async function request(action:'load'|'save') {
  if (pending.value) return
  pending.value=true; error.value=''; status.value=''
  try {
    if(action==='load') cfg.value=await api<Config>('network_get')
    else {
      cfg.value=await api<Config>('network_set',{config:cfg.value})
      status.value='设置已保存，新请求使用新配置。'
    }
  } catch { status.value=''; error.value='无法读取或保存设置，请稍后重试。' }
  finally { pending.value=false }
}
onMounted(()=>request('load'))
</script>

<template>
  <section class="card pad net" aria-label="网络与下载">
    <div class="actions"><h3 class="grow">网络与下载</h3><span class="tag"><ShieldCheck/>SHA-256 强制校验</span></div>
    <p>下载权限由启动器检查，网络设置不会改变下载权限。线路测速已停用。</p>
    <fieldset v-if="cfg" :disabled="pending" @change="status=''">
      <div class="net-fields">
        <label>同时进行的任务<select v-model.number="cfg.limit" aria-label="并发上限"><option v-for="n in 4" :key="n" :value="n">{{n}} 项</option></select></label>
      </div>
      <div class="net-checks">
        <label><input type="checkbox" v-model="cfg.resume">中断后尝试续传一次</label>
        <label v-if="!mobile"><input type="checkbox" v-model="cfg.proxy">跟随 Windows 系统代理</label>
      </div>
      <small>下载可能使用第三方服务，服务方可见 IP 和公开附件地址。校验失败会停止安装。</small>
      <div class="actions"><button class="primary" @click="request('save')">保存网络设置</button></div>
    </fieldset>
    <div role="status" class="actions" v-if="pending||status"><LoaderCircle class="spin" v-if="pending"/>{{status||'正在读取设置…'}}</div>
    <p v-if="error" role="alert" class="warning">{{error}}</p>
    <button v-if="!cfg&&!pending" @click="request('load')">重新读取</button>
  </section>
</template>

<style scoped>
.net fieldset{border:0;padding:0;margin:0;min-width:0;display:grid;gap:12px}
.net-fields,.net-checks{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,210px),1fr));gap:10px 20px}
.net-fields label{display:grid;gap:6px;min-width:0}.net-fields select{width:100%}
.net-checks label{display:flex;align-items:center;gap:9px;min-height:36px;cursor:pointer}
.net-checks input[type=checkbox]{min-height:0;width:17px;height:17px;flex:none;accent-color:var(--accent)}
.net small{line-height:1.7;overflow-wrap:anywhere}.net [role=status]{display:flex;flex-wrap:wrap;align-items:center;gap:6px;overflow-wrap:anywhere;margin-top:12px}
</style>
