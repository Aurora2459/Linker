<script setup lang="ts">
/**
 * 关系网络图（N-01）。
 *
 * 自实现力导向布局 + 原生 SVG，不引入图形库：图规模是个人项目的量级
 * （通常几十到几百个有关系的文件），依赖一个可视化框架不划算，而 SVG 的
 * 命中测试、缩放和 CSS 变量都能直接用。
 *
 * 三类视觉规则对应需求：
 *   1. 缩放小时只画点，放大后才加载缩略图——否则几百张图会同时解码。
 *   2. 节点大小随连接度变化，一眼看出"枢纽文件"。
 *   3. 右键节点可选版本，只影响该节点显示的缩略图来源，不改变图结构。
 */

import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { GraphEdge, GraphNode } from '@/api/types'
import { getGraph, thumbUrl } from '@/api/client'
import { reportError } from '@/stores/toast'
import zhCN from '@/locales/zh-CN'

interface Pt {
  id: string
  x: number
  y: number
  vx: number
  vy: number
  node: GraphNode
  /** 该节点当前显示的版本（null = 工作文件）。 */
  shownVersion: string | null
}

const nodes = ref<Pt[]>([])
const edges = ref<GraphEdge[]>([])
const loading = ref(true)
const error = ref<string | null>(null)
const scale = ref(1)
const offset = ref({ x: 0, y: 0 })

const WIDTH = 1600
const HEIGHT = 1000

/** 布局与缩放的基准：由实际节点包围盒决定，避免固定 viewBox 造成大片空白。 */
const viewBox = computed(() => {
  const list = nodes.value
  if (list.length === 0) return `0 0 ${WIDTH} ${HEIGHT}`
  let minX = Infinity
  let minY = Infinity
  let maxX = -Infinity
  let maxY = -Infinity
  for (const n of list) {
    const r = radiusOf(n) + 46 // 留出标签空间
    minX = Math.min(minX, n.x - r)
    minY = Math.min(minY, n.y - r)
    maxX = Math.max(maxX, n.x + r)
    maxY = Math.max(maxY, n.y + r)
  }
  const pad = 40
  const w = Math.max(200, maxX - minX + pad * 2)
  const h = Math.max(200, maxY - minY + pad * 2)
  return `${minX - pad} ${minY - pad} ${w} ${h}`
})

/** 只有放大到这个倍率以上才取缩略图，避免一次解码上百张图。 */
const THUMB_SCALE = 0.85

const showThumbs = computed(() => scale.value >= THUMB_SCALE)

const byId = computed(() => {
  const m = new Map<string, Pt>()
  for (const n of nodes.value) m.set(n.id, n)
  return m
})

/** 半径随连接度增长，但设上限，避免枢纽节点吃掉整个画布。 */
function radiusOf(n: Pt): number {
  return Math.min(26, 9 + Math.log2(1 + n.node.degree) * 4)
}

function thumbFor(n: Pt): string | null {
  if (n.node.kind !== 'image') return null
  return thumbUrl(n.node.id, 128)
}

/* ---------------- 布局 ---------------- */

let raf = 0
let iterations = 0

/** 简单力导向：斥力 + 边弹簧 + 向心力，迭代若干轮后停。 */
function layout(): void {
  const list = nodes.value
  if (list.length === 0) return
  const cx = WIDTH / 2
  const cy = HEIGHT / 2

  for (let step = 0; step < 240; step += 1) {
    // 斥力：避免节点重叠
    for (let i = 0; i < list.length; i += 1) {
      for (let j = i + 1; j < list.length; j += 1) {
        const a = list[i]
        const b = list[j]
        let dx = b.x - a.x
        let dy = b.y - a.y
        let d2 = dx * dx + dy * dy
        if (d2 < 1) {
          dx = (Math.random() - 0.5) * 2
          dy = (Math.random() - 0.5) * 2
          d2 = dx * dx + dy * dy
        }
        const d = Math.sqrt(d2)
        const force = 5200 / d2
        const fx = (dx / d) * force
        const fy = (dy / d) * force
        a.vx -= fx
        a.vy -= fy
        b.vx += fx
        b.vy += fy
      }
    }
    // 引力：有边相连的靠拢
    for (const e of edges.value) {
      const a = byId.value.get(e.sourceAssetId)
      const b = byId.value.get(e.targetAssetId)
      if (!a || !b) continue
      const dx = b.x - a.x
      const dy = b.y - a.y
      const d = Math.max(1, Math.hypot(dx, dy))
      const force = (d - 150) * 0.012
      const fx = (dx / d) * force
      const fy = (dy / d) * force
      a.vx += fx
      a.vy += fy
      b.vx -= fx
      b.vy -= fy
    }
    // 向心 + 阻尼 + 位移
    for (const n of list) {
      n.vx += (cx - n.x) * 0.0016
      n.vy += (cy - n.y) * 0.0016
      n.vx *= 0.82
      n.vy *= 0.82
      // 钳制在画布内，避免节点跑到 viewBox 之外看不见（曾有节点被斥力推到边界外）。
      n.x = Math.max(80, Math.min(WIDTH - 80, n.x + n.vx))
      n.y = Math.max(80, Math.min(HEIGHT - 80, n.y + n.vy))
    }
  }
  iterations += 1
}

/* ---------------- 交互 ---------------- */

const hovered = ref<Pt | null>(null)
const menu = ref<{ x: number; y: number; node: Pt } | null>(null)

function edgePath(e: GraphEdge): string | null {
  const a = byId.value.get(e.sourceAssetId)
  const b = byId.value.get(e.targetAssetId)
  if (!a || !b) return null
  return `M ${a.x} ${a.y} L ${b.x} ${b.y}`
}

function onNodeClick(n: Pt): void {
  // 单击打开该文件的工作文件视图，与列表中的行为一致。
  window.dispatchEvent(
    new CustomEvent('linker:open-asset', {
      detail: { assetId: n.node.id, relPath: n.node.relPath, name: n.node.name },
    }),
  )
}

function onNodeContext(n: Pt, ev: MouseEvent): void {
  ev.preventDefault()
  if (n.node.versions.length === 0) return

  menu.value = { x: ev.clientX, y: ev.clientY, node: n }
}

function pickVersion(n: Pt, versionId: string | null): void {
  n.shownVersion = versionId
  menu.value = null
}

/* ---------------- 加载 ---------------- */

let controller: AbortController | null = null

async function load(): Promise<void> {
  loading.value = true
  error.value = null
  controller?.abort()
  const local = new AbortController()
  controller = local
  try {
    const view = await getGraph(local.signal)
    edges.value = view.edges
    const cx = WIDTH / 2
    const cy = HEIGHT / 2
    nodes.value = view.nodes.map((n, i) => {
      const angle = (i / Math.max(1, view.nodes.length)) * Math.PI * 2
      return {
        id: n.id,
        x: cx + Math.cos(angle) * 220,
        y: cy + Math.sin(angle) * 220,
        vx: 0,
        vy: 0,
        node: n,
        shownVersion: null,
      }
    })
    layout()
  } catch (cause) {
    if (cause instanceof DOMException && cause.name === 'AbortError') return
    error.value = cause instanceof Error ? cause.message : zhCN.graph.loadFailed
    reportError(cause)
  } finally {
    loading.value = false
  }
}

/**
 * 缩放通过收缩 viewBox 实现（而不是变换 <g>）：剪影和图元都按原尺寸绘制，
 * 线条与文字不会因为放大而变粗，命中区域也保持与视觉一致。
 */
const fittedBox = computed(() => {
  const [x, y, w, h] = viewBox.value.split(' ').map(Number)
  // 留一圈余量：标签画在圆的下方，纯包围盒会把最外圈的标签切掉。
  const padded = 1.1
  const nw = (w * padded) / scale.value
  const nh = (h * padded) / scale.value
  return `${x + (w - nw) / 2} ${y + (h - nh) / 2} ${nw} ${nh}`
})

function onWheel(ev: WheelEvent): void {
  ev.preventDefault()
  const next = scale.value * (ev.deltaY < 0 ? 1.12 : 0.89)
  scale.value = Math.max(0.4, Math.min(6, next))
}

onMounted(() => {
  void load()
  window.addEventListener('click', () => (menu.value = null))
})

onBeforeUnmount(() => {
  controller?.abort()
  cancelAnimationFrame(raf)
})

watch(edges, () => (iterations = 0))
</script>

<template>
  <div class="graph">
    <header class="bar">
      <span class="title">{{ zhCN.graph.title }}</span>
      <span class="counts mono">
        {{ zhCN.graph.counts.replace('{n}', String(nodes.length)).replace('{m}', String(edges.length)) }}
      </span>
      <span class="grow" />
      <span class="hint">{{ zhCN.graph.zoomHint }}</span>
      <button class="btn is-sm" @click="load">{{ zhCN.graph.refresh }}</button>
    </header>

    <p v-if="loading" class="state">{{ zhCN.graph.loading }}</p>
    <p v-else-if="error" class="state error">{{ error }}</p>
    <div v-else-if="nodes.length === 0" class="state">
      <span>{{ zhCN.graph.empty }}</span>
      <span class="hint">{{ zhCN.graph.emptyHint }}</span>
    </div>

    <svg
      v-else
      class="canvas"
      :viewBox="fittedBox"
      preserveAspectRatio="xMidYMid meet""
      @wheel.prevent="onWheel"
    >
      <g :transform="`translate(${offset.x} ${offset.y})`">
        <line
          v-for="e in edges"
          :key="e.id"
          v-show="edgePath(e)"
          :x1="byId.get(e.sourceAssetId)?.x ?? 0"
          :y1="byId.get(e.sourceAssetId)?.y ?? 0"
          :x2="byId.get(e.targetAssetId)?.x ?? 0"
          :y2="byId.get(e.targetAssetId)?.y ?? 0"
          class="edge"
          :class="{ inline: e.origin === 'inline' }"
          :stroke-width="1.4 / scale"
        />

        <g
          v-for="n in nodes"
          :key="n.id"
          :transform="`translate(${n.x} ${n.y})`"
          class="node"
          @click.stop="onNodeClick(n)"
          @contextmenu="onNodeContext(n, $event)"
          @mouseenter="hovered = n"
          @mouseleave="hovered = null"
        >
          <circle
            :r="radiusOf(n)"
            class="dot"
            :class="[n.node.kind, { hub: n.node.degree > 3 }]"
          />
          <image
            v-if="showThumbs && thumbFor(n)"
            :href="thumbFor(n) as string"
            :x="-radiusOf(n) * 0.72"
            :y="-radiusOf(n) * 0.72"
            :width="radiusOf(n) * 1.44"
            :height="radiusOf(n) * 1.44"
            class="thumb"
            clip-path="circle(50%)"
          />
          <text class="label" :y="radiusOf(n) + 14 / scale" :font-size="12 / scale">
            {{ n.node.name }}
          </text>
        </g>
      </g>
    </svg>

    <!-- 悬停提示：显示路径与连接数 -->
    <div v-if="hovered" class="tip">
      <strong>{{ hovered.node.name }}</strong>
      <span class="mono">{{ hovered.node.relPath }}</span>
      <span>{{ zhCN.graph.degree.replace('{n}', String(hovered.node.degree)) }}</span>
      <span v-if="hovered?.shownVersion" class="badge tone-accent">
        {{ hovered.node.versions.find((v) => v.id === hovered?.shownVersion)?.displayName }}
      </span>
    </div>

    <!-- 右键版本选择 -->
    <div
      v-if="menu"
      class="menu"
      :style="{ left: menu.x + 'px', top: menu.y + 'px' }"
      @click.stop
    >
      <p class="menu-title">{{ zhCN.graph.pickVersion }}</p>
      <button class="menu-item" :class="{ active: menu.node.shownVersion === null }" @click="pickVersion(menu.node, null)">
        {{ zhCN.graph.workingFile }}
      </button>
      <button
        v-for="v in menu.node.node.versions"
        :key="v.id"
        class="menu-item"
        :class="{ active: menu.node.shownVersion === v.id }"
        @click="pickVersion(menu.node, v.id)"
      >
        {{ v.displayName }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.graph {
  position: relative;
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.bar {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  padding: var(--sp-2) var(--sp-4);
  border-bottom: 1px solid var(--border-subtle);
  flex: none;
}
.title {
  font-weight: 600;
  font-size: var(--fs-md);
}
.counts {
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}
.hint {
  font-size: var(--fs-sm);
  color: var(--fg-faint);
}
.grow {
  flex: 1;
}

.state {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-6);
  color: var(--fg-muted);
}
.state.error {
  color: var(--danger);
}

.canvas {
  flex: 1;
  min-height: 0;
  width: 100%;
  background: var(--bg-app);
  cursor: grab;
}

.edge {
  stroke: var(--border-subtle);
  opacity: 0.75;
}
/* 正文派生引用用虚线，与手动关联区分（BEHAVIOR §4）。 */
.edge.inline {
  stroke-dasharray: 4 4;
  opacity: 0.5;
}

.node {
  cursor: pointer;
}
.dot {
  fill: var(--bg-panel-2);
  stroke: var(--border-subtle);
  stroke-width: 1.4;
  transition: stroke 0.12s ease;
}
.dot.hub {
  stroke: var(--accent);
}
.dot:hover,
.node:hover .dot {
  stroke: var(--accent);
}
.thumb {
  pointer-events: none;
}
.label {
  text-anchor: middle;
  fill: var(--fg-muted);
  pointer-events: none;
  user-select: none;
}

.tip {
  position: absolute;
  left: var(--sp-4);
  bottom: var(--sp-4);
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-md);
  background: var(--bg-panel);
  border: 1px solid var(--border-subtle);
  font-size: var(--fs-sm);
  max-width: 340px;
  pointer-events: none;
}

.menu {
  position: fixed;
  z-index: 70;
  min-width: 160px;
  padding: var(--sp-1);
  border-radius: var(--r-md);
  background: var(--bg-panel);
  border: 1px solid var(--border-subtle);
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
}
.menu-title {
  margin: 0;
  padding: var(--sp-1) var(--sp-2);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}
.menu-item {
  display: block;
  width: 100%;
  padding: var(--sp-1) var(--sp-2);
  text-align: left;
  border: 0;
  border-radius: var(--r-sm);
  background: transparent;
  color: var(--fg);
  cursor: pointer;
}
.menu-item:hover,
.menu-item.active {
  background: var(--accent-soft);
}
</style>
