# P2P 文件共享桌面应用

基于 Tauri (Rust + Vue 3) 构建的跨平台 P2P 文件共享桌面应用，支持局域网内节点发现和文件传输。

## 功能特性

- 🌐 **P2P 网络**：基于 libp2p 实现，支持局域网节点发现和文件传输
- 🎯 **拖拽发送**：将文件拖拽到目标节点即可发送
- 📋 **节点发现**：通过 mDNS 自动发现局域网内的其他节点
- 🔧 **系统托盘**：支持从系统托盘启动/停止服务和退出应用
- 💻 **CLI 工具**：提供独立的命令行工具，支持后台运行作为文件接收端
- 🖥️ **跨平台**：支持 Windows、macOS 和 Linux

## 项目结构

```
.
├── src/                          # 前端源代码 (Vue 3 + TypeScript)
│   ├── App.vue                  # 主界面组件
│   ├── main.ts                  # 应用入口
│   └── style.css                # 样式文件
├── src-tauri/                     # Tauri 后端源代码 (Rust)
│   ├── src/
│   │   ├── main.rs             # 主程序入口和系统托盘功能
│   │   └── p2p/                 # P2P 网络模块
│   │       ├── mod.rs            # 模块导出
│   │       ├── network.rs        # 网络管理
│   │       ├── behaviour.rs      # 网络行为定义
│   │       ├── protocol.rs      # 协议定义
│   │       └── types.rs         # 数据类型定义
│   ├── Cargo.toml               # Rust 依赖配置
│   └── tauri.conf.json          # Tauri 配置
├── p2p-share-cli/                 # 独立 CLI 工具
│   ├── src/main.rs              # CLI 主程序
│   └── Cargo.toml               # CLI 依赖配置
├── package.json                   # npm 依赖配置
├── vite.config.ts                # Vite 构建配置
└── tsconfig.json                 # TypeScript 配置
```

## 前置要求

- Node.js 18+ 和 npm
- Rust 1.70+
- 系统依赖（Tauri 运行所需）

## 安装依赖

```bash
# 安装前端依赖
npm install

# 安装 Rust 依赖（自动在构建时处理）
```

## 开发运行

```bash
# 运行开发模式
npm run tauri dev
```

## 构建生产版本

```bash
# 构建桌面应用
npm run tauri build
```

## CLI 工具使用

进入 `p2p-share-cli` 目录：

```bash
cd p2p-share-cli

# 构建 CLI 工具
cargo build --release

# 运行后台守护模式作为文件接收端
./target/release/p2p-share-cli --daemon

# 指定文件保存目录
./target/release/p2p-share-cli --daemon --output-dir /path/to/save
```

## 核心技术栈

### 后端 (Rust)
- **Tauri**：跨平台桌面应用框架
- **libp2p**：P2P 网络库
  - mDNS：局域网节点发现
  - request-response：请求-响应协议用于文件传输
  - gossipsub：消息广播
- **tokio**：异步运行时
- **tracing**：日志记录

### 前端 (Vue 3)
- **Vue 3**：渐进式 JavaScript 框架
- **TypeScript**：类型安全
- **Vite**：构建工具

## 使用说明

1. **启动应用**：运行应用后，点击"启动服务"按钮启动 P2P 网络
2. **添加文件**：在"我的文件"面板点击或拖拽添加要发送的文件
3. **发送文件**：将文件拖拽到"附近节点"面板中的目标节点上
4. **接收文件**：文件会自动保存到系统下载目录
5. **系统托盘**：右键点击系统托盘图标可以控制服务

## 开发说明

### 添加新的 Tauri 命令：

在 `src-tauri/src/main.rs` 中添加命令函数，并在 `invoke_handler` 中注册。

### 添加新的网络功能：

在 `src-tauri/src/p2p/` 目录下修改相应模块。

### 修改前端界面：

在 `src/` 目录下修改 Vue 组件。

## 许可证

MIT License
