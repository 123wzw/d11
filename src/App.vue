<script setup lang="ts">
import { ref, onMounted } from 'vue'

interface PeerInfo {
  peer_id: string
  addresses: string[]
  name: string
  discovered_at: string
}

interface FileItem {
  id: string
  name: string
  path: string
  size: number
  selected: boolean
}

interface TransferHistory {
  id: string
  file_name: string
  file_size: number
  peer_id: string
  transfer_type: 'Send' | 'Receive'
  transfer_time: string
  success: boolean
}

const peers = ref<PeerInfo[]>([])
const myFiles = ref<FileItem[]>([])
const transferHistory = ref<TransferHistory[]>([])
const serviceStarted = ref(false)
const localPeerId = ref<string | null>(null)
const draggedFile = ref<FileItem | null>(null)
const dragOverPeer = ref<string | null>(null)
const statusMessage = ref('')
const activeTab = ref<'files' | 'peers' | 'history'>('files')

const invoke = window.__TAURI__?.invoke || (() => Promise.resolve())

async function startService() {
  try {
    const peerId = await invoke('start_service')
    localPeerId.value = peerId
    serviceStarted.value = true
    statusMessage.value = '服务已启动'
    refreshPeers()
  } catch (error) {
    statusMessage.value = `启动失败: ${error}`
  }
}

async function stopService() {
  try {
    await invoke('stop_service')
    serviceStarted.value = false
    peers.value = []
    statusMessage.value = '服务已停止'
  } catch (error) {
    statusMessage.value = `停止失败: ${error}`
  }
}

async function refreshPeers() {
  if (!serviceStarted.value) return
  try {
    const result = await invoke('get_peers')
    peers.value = result
  } catch (error) {
    console.error('Failed to get peers:', error)
  }
}

async function refreshHistory() {
  try {
    const result = await invoke('get_transfer_history')
    transferHistory.value = result
  } catch (error) {
    console.error('Failed to get transfer history:', error)
  }
}

async function clearHistory() {
  try {
    await invoke('clear_transfer_history')
    transferHistory.value = []
    statusMessage.value = '历史记录已清空'
  } catch (error) {
    statusMessage.value = `清空失败: ${error}`
  }
}

function handleFileSelect(event: Event) {
  const target = event.target as HTMLInputElement
  if (target.files) {
    for (let i = 0; i < target.files.length; i++) {
      const file = target.files[i]
      myFiles.value.push({
        id: Math.random().toString(36).substring(2, 11),
        name: file.name,
        path: (file as any).path || file.name,
        size: file.size,
        selected: false
      })
    }
  }
}

function removeFile(id: string) {
  myFiles.value = myFiles.value.filter(f => f.id !== id)
}

function formatFileSize(bytes: number): string {
  if (bytes < 1024) return bytes + ' B'
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB'
  if (bytes < 1024 * 1024 * 1024) return (bytes / (1024 * 1024)).toFixed(1) + ' MB'
  return (bytes / (1024 * 1024 * 1024)).toFixed(1) + ' GB'
}

function formatDateTime(dateString: string): string {
  const date = new Date(dateString)
  return date.toLocaleString('zh-CN', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit'
  })
}

function onDragStart(file: FileItem) {
  draggedFile.value = file
}

function onDragEnd() {
  draggedFile.value = null
  dragOverPeer.value = null
}

function onDragOver(peerId: string, event: DragEvent) {
  event.preventDefault()
  dragOverPeer.value = peerId
}

function onDragLeave() {
  dragOverPeer.value = null
}

async function onDrop(peerId: string) {
  if (!draggedFile.value) return

  const file = draggedFile.value
  dragOverPeer.value = null
  draggedFile.value = null

  try {
    statusMessage.value = `正在发送文件 ${file.name}...`
    await invoke('send_file', {
      peer_id: peerId,
      file_path: file.path
    })
    statusMessage.value = `文件 ${file.name} 发送成功`
    refreshHistory()
  } catch (error) {
    statusMessage.value = `发送失败: ${error}`
  }
}

function releaseMediaResources() {
  const videoElements = document.querySelectorAll('video')
  const audioElements = document.querySelectorAll('audio')

  videoElements.forEach(video => {
    try {
      if ((video as any).srcObject) {
        const stream = (video as any).srcObject as MediaStream
        stream.getTracks().forEach(track => track.stop())
      }
      video.pause()
      video.removeAttribute('src')
      video.load()
    } catch (e) {}
  })

  audioElements.forEach(audio => {
    try {
      if ((audio as any).srcObject) {
        const stream = (audio as any).srcObject as MediaStream
        stream.getTracks().forEach(track => track.stop())
      }
      audio.pause()
      audio.removeAttribute('src')
      audio.load()
    } catch (e) {}
  })

  if ((navigator as any).mediaDevices) {
    (navigator as any).mediaDevices.getUserMedia({ audio: false, video: false })
      .then((stream: MediaStream) => {
        stream.getTracks().forEach(track => track.stop())
      })
      .catch(() => {})
  }
}

onMounted(() => {
  setInterval(() => {
    refreshPeers()
  }, 3000)

  refreshHistory()

  document.addEventListener('visibilitychange', () => {
    if (document.hidden) {
      releaseMediaResources()
    }
  })
})
</script>

<template>
  <div class="app">
    <header class="header">
      <h1>P2P 文件共享</h1>
      <div class="controls">
        <button v-if="!serviceStarted" @click="startService" class="btn btn-primary">
          启动服务
        </button>
        <button v-else @click="stopService" class="btn btn-danger">
          停止服务
        </button>
      </div>
    </header>

    <div v-if="statusMessage" class="status-bar">
      {{ statusMessage }}
    </div>

    <div v-if="serviceStarted && localPeerId" class="peer-id">
      我的节点 ID: {{ localPeerId.substring(0, 16) }}...
    </div>

    <div class="tabs">
      <button
        :class="['tab-btn', { active: activeTab === 'files' }]"
        @click="activeTab = 'files'"
      >
        我的文件
      </button>
      <button
        :class="['tab-btn', { active: activeTab === 'peers' }]"
        @click="activeTab = 'peers'"
      >
        附近节点
      </button>
      <button
        :class="['tab-btn', { active: activeTab === 'history' }]"
        @click="activeTab = 'history'; refreshHistory()"
      >
        传输历史
      </button>
    </div>

    <main class="main-content">
      <div v-if="activeTab === 'files'" class="panel my-files-panel">
        <h2>我的文件</h2>
        <div class="file-drop-area">
          <input
            type="file"
            id="file-input"
            multiple
            @change="handleFileSelect"
            style="display: none"
          />
          <label for="file-input" class="file-input-label">
            <span class="plus-icon">+</span>
            <span>点击或拖拽文件到此处</span>
          </label>
        </div>
        <div class="file-list">
          <div
            v-for="file in myFiles"
            :key="file.id"
            class="file-item"
            draggable="true"
            @dragstart="onDragStart(file)"
            @dragend="onDragEnd"
          >
            <span class="file-name">{{ file.name }}</span>
            <span class="file-size">{{ formatFileSize(file.size) }}</span>
            <button @click="removeFile(file.id)" class="remove-btn">×</button>
          </div>
          <div v-if="myFiles.length === 0" class="empty-state">
            暂无文件
          </div>
        </div>
      </div>

      <div v-if="activeTab === 'peers'" class="panel peers-panel">
        <h2>附近节点 ({{ peers.length }})</h2>
        <button @click="refreshPeers" class="refresh-btn" :disabled="!serviceStarted">
          刷新
        </button>
        <div class="peer-list">
          <div
            v-for="peer in peers"
            :key="peer.peer_id"
            class="peer-item"
            :class="{ 'drag-over': dragOverPeer === peer.peer_id }"
            @dragover.prevent="onDragOver(peer.peer_id, $event)"
            @dragleave="onDragLeave"
            @drop="onDrop(peer.peer_id)"
          >
            <div class="peer-icon">📱</div>
            <div class="peer-info">
              <div class="peer-name">{{ peer.name }}</div>
              <div class="peer-id">{{ peer.peer_id.substring(0, 16) }}...</div>
            </div>
            <div v-if="dragOverPeer === peer.peer_id && draggedFile" class="drop-hint">
              释放发送 {{ draggedFile.name }}
            </div>
          </div>
          <div v-if="peers.length === 0 && serviceStarted" class="empty-state">
            正在搜索附近节点...
          </div>
          <div v-if="!serviceStarted" class="empty-state">
            请先启动服务
          </div>
        </div>
      </div>

      <div v-if="activeTab === 'history'" class="panel history-panel">
        <div class="history-header">
          <h2>传输历史 ({{ transferHistory.length }})</h2>
          <button @click="refreshHistory" class="refresh-btn">刷新</button>
          <button @click="clearHistory" class="btn btn-small btn-danger">清空</button>
        </div>
        <div class="history-list">
          <div
            v-for="record in transferHistory"
            :key="record.id"
            class="history-item"
            :class="record.transfer_type === 'Send' ? 'send' : 'receive'"
          >
            <div class="history-icon">
              {{ record.transfer_type === 'Send' ? '⬆️' : '⬇️' }}
            </div>
            <div class="history-info">
              <div class="history-filename">{{ record.file_name }}</div>
              <div class="history-details">
                <span class="history-size">{{ formatFileSize(record.file_size) }}</span>
                <span class="history-peer">对端: {{ record.peer_id.substring(0, 12) }}...</span>
                <span class="history-time">{{ formatDateTime(record.transfer_time) }}</span>
              </div>
            </div>
            <div class="history-status" :class="{ success: record.success }">
              {{ record.success ? '成功' : '失败' }}
            </div>
          </div>
          <div v-if="transferHistory.length === 0" class="empty-state">
            暂无传输记录
          </div>
        </div>
      </div>
    </main>

    <footer class="footer">
      <p>将文件从"我的文件"拖拽到"附近节点"上即可发送</p>
    </footer>
  </div>
</template>

<style scoped>
.app {
  display: flex;
  flex-direction: column;
  height: 100vh;
  background: #f5f7fa;
}

.header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 16px 24px;
  background: #fff;
  box-shadow: 0 2px 4px rgba(0, 0, 0, 0.1);
}

.header h1 {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
  color: #333;
}

.btn {
  padding: 8px 16px;
  border: none;
  border-radius: 6px;
  font-size: 14px;
  font-weight: 500;
  cursor: pointer;
  transition: all 0.2s;
}

.btn-small {
  padding: 4px 12px;
  font-size: 12px;
}

.btn-primary {
  background: #4f46e5;
  color: #fff;
}

.btn-primary:hover {
  background: #4338ca;
}

.btn-danger {
  background: #ef4444;
  color: #fff;
}

.btn-danger:hover {
  background: #dc2626;
}

.status-bar {
  padding: 8px 24px;
  background: #e0f2fe;
  color: #0369a1;
  font-size: 13px;
}

.peer-id {
  padding: 8px 24px;
  background: #f0fdf4;
  color: #166534;
  font-size: 13px;
  font-family: monospace;
}

.tabs {
  display: flex;
  background: #fff;
  border-bottom: 1px solid #e5e7eb;
  padding: 0 16px;
}

.tab-btn {
  padding: 12px 20px;
  border: none;
  background: transparent;
  font-size: 14px;
  font-weight: 500;
  color: #6b7280;
  cursor: pointer;
  border-bottom: 2px solid transparent;
  transition: all 0.2s;
}

.tab-btn:hover {
  color: #374151;
  background: #f9fafb;
}

.tab-btn.active {
  color: #4f46e5;
  border-bottom-color: #4f46e5;
}

.main-content {
  flex: 1;
  padding: 16px;
  overflow: hidden;
}

.panel {
  background: #fff;
  border-radius: 12px;
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.08);
  padding: 16px;
  display: flex;
  flex-direction: column;
  height: 100%;
  overflow: hidden;
}

.panel h2 {
  margin: 0 0 16px 0;
  font-size: 16px;
  font-weight: 600;
  color: #333;
}

.file-drop-area {
  margin-bottom: 16px;
}

.file-input-label {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: 24px;
  border: 2px dashed #d1d5db;
  border-radius: 8px;
  cursor: pointer;
  transition: all 0.2s;
}

.file-input-label:hover {
  border-color: #4f46e5;
  background: #f5f3ff;
}

.plus-icon {
  font-size: 24px;
  color: #6b7280;
  margin-bottom: 8px;
}

.file-list {
  flex: 1;
  overflow-y: auto;
}

.file-item {
  display: flex;
  align-items: center;
  padding: 12px;
  background: #f9fafb;
  border-radius: 8px;
  margin-bottom: 8px;
  cursor: grab;
  transition: all 0.2s;
}

.file-item:active {
  cursor: grabbing;
}

.file-item:hover {
  background: #f3f4f6;
}

.file-name {
  flex: 1;
  font-size: 14px;
  color: #333;
}

.file-size {
  font-size: 12px;
  color: #6b7280;
  margin-right: 12px;
}

.remove-btn {
  width: 24px;
  height: 24px;
  border: none;
  background: #fee2e2;
  color: #ef4444;
  border-radius: 50%;
  cursor: pointer;
  font-size: 16px;
  display: flex;
  align-items: center;
  justify-content: center;
}

.remove-btn:hover {
  background: #fecaca;
}

.refresh-btn {
  padding: 4px 12px;
  font-size: 12px;
  background: #e5e7eb;
  border: none;
  border-radius: 4px;
  cursor: pointer;
}

.refresh-btn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.peer-list {
  flex: 1;
  overflow-y: auto;
}

.peer-item {
  display: flex;
  align-items: center;
  padding: 12px;
  background: #f9fafb;
  border-radius: 8px;
  margin-bottom: 8px;
  transition: all 0.2s;
  position: relative;
}

.peer-item.drag-over {
  background: #dbeafe;
  border: 2px solid #3b82f6;
}

.peer-icon {
  font-size: 28px;
  margin-right: 12px;
}

.peer-info {
  flex: 1;
}

.peer-name {
  font-size: 14px;
  font-weight: 500;
  color: #333;
  margin-bottom: 4px;
}

.peer-id {
  font-size: 12px;
  color: #6b7280;
  font-family: monospace;
}

.drop-hint {
  position: absolute;
  right: 12px;
  font-size: 12px;
  color: #3b82f6;
  background: #fff;
  padding: 4px 8px;
  border-radius: 4px;
}

.history-header {
  display: flex;
  align-items: center;
  gap: 12px;
  margin-bottom: 16px;
}

.history-header h2 {
  margin: 0;
}

.history-list {
  flex: 1;
  overflow-y: auto;
}

.history-item {
  display: flex;
  align-items: center;
  padding: 12px;
  border-radius: 8px;
  margin-bottom: 8px;
  transition: all 0.2s;
}

.history-item.send {
  background: #fef3c7;
  border-left: 4px solid #f59e0b;
}

.history-item.receive {
  background: #dcfce7;
  border-left: 4px solid #22c55e;
}

.history-icon {
  font-size: 20px;
  margin-right: 12px;
}

.history-info {
  flex: 1;
}

.history-filename {
  font-size: 14px;
  font-weight: 500;
  color: #333;
  margin-bottom: 4px;
}

.history-details {
  display: flex;
  gap: 16px;
  font-size: 12px;
  color: #6b7280;
}

.history-status {
  font-size: 12px;
  font-weight: 500;
  padding: 4px 8px;
  border-radius: 4px;
  background: #e5e7eb;
  color: #374151;
}

.history-status.success {
  background: #dcfce7;
  color: #166534;
}

.empty-state {
  text-align: center;
  padding: 40px 20px;
  color: #9ca3af;
  font-size: 14px;
}

.footer {
  padding: 12px 24px;
  background: #fff;
  border-top: 1px solid #e5e7eb;
  text-align: center;
}

.footer p {
  margin: 0;
  font-size: 13px;
  color: #6b7280;
}
</style>
