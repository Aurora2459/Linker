/**
 * 后端连接状态。
 *
 * 服务是本地的：它消失的唯一常见原因是用户关掉了桌面控制窗（那等于退出
 * Linker），或进程崩了。无论哪种，WebUI 继续显示旧数据都会误导人——
 * 用户会以为自己还能保存，实际每次请求都会失败。所以这里把"连接断开"
 * 当成一个需要主动告知的状态，而不是让每个请求各自弹一个错误。
 *
 * 探活复用已有的 SSE 通道：`/api/events` 与服务同生共死，不需要额外的
 * 轮询端点，断线时 EventSource 会触发 onerror 并自行重连。
 */

import { readonly, ref } from 'vue'
import { openEventStream } from '@/api/client'

export type ConnState = 'connecting' | 'online' | 'offline'

const state = ref<ConnState>('connecting')
/** 连续失败次数，用于把"刚断"与"断了一会儿"区分开。 */
const failures = ref(0)
const lastOnlineAt = ref<number | null>(null)

let source: EventSource | null = null

function markOnline(): void {
  state.value = 'online'
  failures.value = 0
  lastOnlineAt.value = Date.now()
}

function markOffline(): void {
  failures.value += 1
  state.value = 'offline'
}

/**
 * 开始监测。重复调用是安全的（已经连上就直接返回）。
 *
 * EventSource 自己会重连，所以这里不实现退避；只把它的状态翻译成
 * 用户能理解的 on/off，并记录失败次数供 UI 区分严重程度。
 */
export function startConnectionWatch(): void {
  if (source) return
  markOnline() // 页面能加载出前端资源，说明服务刚才是活的
  source = openEventStream()
  source.onopen = () => markOnline()
  source.onerror = () => markOffline()
  // 服务端推送本身不改变连接状态；这里只负责消费掉消息，避免未处理事件。
  source.onmessage = () => {
    if (state.value !== 'online') markOnline()
  }
}

export function stopConnectionWatch(): void {
  source?.close()
  source = null
  state.value = 'connecting'
  failures.value = 0
}

/** 手动重试：立即重开一条流，用于用户点"重试"按钮。 */
export function retryConnection(): void {
  stopConnectionWatch()
  startConnectionWatch()
}

export function useConnection() {
  return { state: readonly(state), failures: readonly(failures), lastOnlineAt: readonly(lastOnlineAt) }
}
