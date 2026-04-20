# Syncore Architecture Report: Messaging Integration Analysis

**Author**: Claude Code
**Date**: 2025-11-16
**Purpose**: Foundation for syncore-message-bus design
**Source**: Deep analysis of `/home/feanor/Projects/SynCore/syncore/`

---

## 1. Summary of Syncore's Current Architecture

### 1.1 Core Components

```
syncore/
├── src/
│   ├── main.rs                 # HTTP MCP server entry point (tokio TCP)
│   ├── mcp_stdio_main.rs       # stdio MCP server entry point
│   ├── lib.rs                  # Module exports (31 modules)
│   ├── router.rs               # SynCoreState + legacy MessagePack routing
│   ├── protocol.rs             # SynCoreTool enum (legacy)
│   ├── mcp_server.rs           # rmcp-based MCP implementation (46KB, core)
│   ├── mcp_stdio.rs            # Simple JSON-line stdio loop
│   ├── mcp.rs                  # MCPRequest/MCPResponse structs (legacy HTTP)
│   ├── sequential.rs           # Agent cognitive loop (Think→Decide→Act→Reflect)
│   ├── ollama.rs               # LLM integration (phi3:mini)
│   ├── tasks.rs                # Task management (SQLite)
│   ├── memory.rs               # Key-value store (SQLite)
│   ├── vector.rs               # Vector embeddings (HNSW + fastembed)
│   └── intellitask*.rs         # AI task breakdown system
```

### 1.2 Central State Object

```rust
// src/router.rs
#[derive(Clone)]
pub struct SynCoreState {
    pub memory: Arc<Memory>,           // SQLite KV store
    pub tasks: Arc<Tasks>,             // SQLite task DB
    pub vector_store: Arc<Mutex<VectorStore>>, // HNSW embeddings
    pub logger: Arc<dyn CogLogger>,    // Markdown logger
}
```

All tools share this state via Arc. This is the **single source of truth**.

### 1.3 MCP Protocol Implementation

Uses the `rmcp` crate (Rust Model Context Protocol):

```rust
// src/mcp_server.rs
#[tool_router]
impl SynCoreMCPServer {
    #[tool(description = "Store a value in memory")]
    async fn memory_store(&self, params: MemoryStoreRequest) -> CallToolResult { ... }
}

#[tool_handler]
impl ServerHandler for SynCoreMCPServer {
    fn get_info(&self) -> ServerInfo { ... }
}
```

Key rmcp features:
- `#[tool]` macro generates JSON schema and routing
- `#[tool_router]` creates dispatcher
- `#[tool_handler]` implements MCP server lifecycle
- `stdio()` transport for stdio communication
- `Parameters<T>` for typed parameter extraction

### 1.4 Available Tools (30+ tools)

| Category | Tools |
|----------|-------|
| Memory | `memory_store`, `memory_query` |
| Tasks | `task_create`, `intellitask_*` (15 variations) |
| Vector | `vector_insert`, `vector_search` |
| Code | `code_index`, `code_search`, `code_index_directory` |
| Documents | `document_index`, `document_search` |
| Parser | `parser_analyze`, `parser_search` (ripgrep) |
| Cognition | `sequential_cycle`, `logs_tail` |

---

## 2. Where Messaging Can Hook into Stdio Pipeline

### 2.1 Current stdio Flow

```
Claude Code (client)
    ↓ JSON-RPC 2.0 over stdin
syncore_mcp_stdio binary
    ↓
run_mcp_stdio_server(state)
    ↓
SynCoreMCPServer::new(state)
    ↓
server.serve(stdio()).await
    ↓ rmcp handles protocol
ToolRouter dispatches to #[tool] methods
    ↓
CallToolResult returned
    ↓ JSON-RPC response over stdout
Claude Code (client)
```

### 2.2 Hook Points for Message Bus

**A. Pre-dispatch Interceptor** (Before rmcp routing)
```rust
// NEW: Intercept before tool execution
struct MessageAwareServer {
    inner: SynCoreMCPServer,
    message_bus: Arc<MessageBus>,
}

impl ServerHandler for MessageAwareServer {
    // Forward to inner but log/route messages
}
```

**B. Middleware Layer** (Around each tool call)
```rust
// NEW: Wrap the stdio transport
let transport = stdio();
let instrumented = MessageBusTransport::new(transport, message_bus);
server.serve(instrumented).await
```

**C. Event Emission** (After tool execution)
```rust
// Inside each tool method - ADD:
async fn memory_store(&self, params: MemoryStoreRequest) -> CallToolResult {
    let result = self.state.memory.store(&params.key, &params.value);

    // EMIT EVENT
    self.message_bus.emit(Event::MemoryStored {
        key: params.key.clone(),
        source: AgentId::Claude,
    });

    result
}
```

**RECOMMENDED**: Option C - Event emission inside tools. Non-invasive, transparent to rmcp.

---

## 3. Where Messaging Can Hook into HTTP MCP Pipeline

### 3.1 Current HTTP Flow

```
External Client (HTTP)
    ↓ TCP socket (localhost:8080)
main.rs: TcpListener::accept()
    ↓
Read JSON-RPC request
    ↓
handle_mcp_request(request, &state)
    ↓
Route to tool handlers (legacy mcp.rs)
    ↓
Return response over TCP
```

### 3.2 Hook Points for GLM-4.6 (HTTP-based)

**A. HTTP Endpoint for Messages**
```rust
// NEW route in main.rs
if path == "/api/v1/messages" {
    handle_inter_agent_message(request, &message_bus).await
}
```

**B. WebSocket Upgrade**
```rust
// NEW: Real-time bidirectional
if request.headers.contains("Upgrade: websocket") {
    websocket_agent_connection(socket, &message_bus).await
}
```

**C. MCP Tool for Messaging**
```rust
#[tool(description = "Send message to another agent")]
async fn agent_send_message(&self, params: AgentMessageRequest) -> CallToolResult {
    self.message_bus.send(params.to, params.content);
}
```

**RECOMMENDED**: Option C - MCP tool for messaging. Consistent with existing architecture.

---

## 4. Lifecycle of an Agent Task Today

### 4.1 Sequential Cognitive Cycle

```rust
// src/sequential.rs
impl SequentialCore {
    pub fn run_cycle(&self) -> Result<CycleResult> {
        // 1. Get next task from SQLite
        let task = self.tasks.next_task()?;

        // 2. Build context (memories, vectors, task history)
        let context = self.build_enhanced_context(&task)?;

        // 3. THINK - LLM generates thought
        let thought = self.model.think(&context)?;

        // 4. DECIDE - LLM decides on actions
        let decision = self.model.decide(&thought)?;

        // 5. ACT - Parse and execute actions
        let actions = self.action_parser.parse_actions(&decision)?;
        for action in actions {
            self.execute_action(&task, &action)?; // Filesystem, memory, tasks
        }

        // 6. REFLECT - LLM reflects on outcome
        let reflection = self.model.reflect(&reflection_context)?;

        // 7. Store results + complete task
        self.tasks.complete_task(task.id)?;

        Ok(CycleResult::Completed { ... })
    }
}
```

### 4.2 Action Types Supported

```rust
pub enum ActionType {
    CreateFile { path, content },
    ReadFile { path },
    UpdateFile { path, content },
    DeleteFile { path },
    CreateTask { goal, priority },
    CompleteTask { task_id },
    SearchCode { query, path },
    AnalyzeCode { file_path },
    StoreMemory { key, value },
    QueryMemory { key },
    SearchVector { query, limit },
    CustomAction { action, parameters },
}
```

### 4.3 Circuit Breaker Protection

```rust
// Prevents infinite loops
let circuit_config = CircuitBreakerConfig {
    max_identical_calls: 3,       // Same task 3x = stuck
    max_no_output_calls: 4,       // 4 empty thoughts = stuck
    max_calls_per_window: 10,     // 10 cycles/30s max
};
```

---

## 5. Proposed Hook Points for Message Routing

### 5.1 Architecture Diagram

```
┌─────────────────────────────────────────────────────────┐
│                    MESSAGE BUS (NEW)                    │
│  ┌─────────────┬─────────────┬─────────────────────┐   │
│  │   Topics    │   Queue     │   Registry          │   │
│  │ events      │ pending     │ agent_id → addr     │   │
│  └─────────────┴─────────────┴─────────────────────┘   │
│              ▲                         │                │
│              │                         ▼                │
│  ┌───────────┴───────────┐   ┌────────────────────┐   │
│  │   Event Emitters      │   │   Message Routers  │   │
│  │   (inside tools)      │   │   (to agents)      │   │
│  └───────────────────────┘   └────────────────────┘   │
└─────────────────────────────────────────────────────────┘
          ▲           ▲                    │
          │           │                    ▼
    ┌─────┴─────┐ ┌───┴────────┐   ┌──────────────┐
    │   CLAUDE  │ │   GLM-4.6  │   │   FUTURE     │
    │   (stdio) │ │   (HTTP)   │   │   AGENTS     │
    └───────────┘ └────────────┘   └──────────────┘
         ▼               ▼
    ┌─────────────────────────┐
    │    SYNCORE STATE        │
    │  Memory | Tasks | Vector│
    └─────────────────────────┘
```

### 5.2 Specific Hook Points

1. **Tool Execution Hooks** (`mcp_server.rs`):
   - Before each `#[tool]` method: `on_tool_call(agent, tool, params)`
   - After each `#[tool]` method: `on_tool_result(agent, tool, result)`

2. **State Change Hooks** (`router.rs`):
   - Memory store: `emit_event(MemoryChanged { key, value, agent })`
   - Task create: `emit_event(TaskCreated { id, goal, agent })`
   - Vector insert: `emit_event(VectorInserted { text, agent })`

3. **Agent Registration**:
   - Claude registers via stdio connection
   - GLM-4.6 registers via HTTP handshake
   - Future agents use same pattern

4. **Message Delivery**:
   - For stdio (Claude): Inject into stdin stream
   - For HTTP (GLM-4.6): POST to agent endpoint
   - For internal: Direct function call

---

## 6. Minimal New Components Required

### 6.1 Core Message Bus (MUST HAVE)

```rust
// src/message_bus/mod.rs (NEW)

pub struct MessageBus {
    agents: Arc<RwLock<HashMap<AgentId, AgentConnection>>>,
    queue: Arc<Mutex<VecDeque<Message>>>,
    subscriptions: Arc<RwLock<HashMap<Topic, Vec<AgentId>>>>,
}

pub struct Message {
    pub id: Uuid,
    pub from: AgentId,
    pub to: AgentTarget,  // Specific agent or Broadcast
    pub topic: Topic,
    pub payload: serde_json::Value,
    pub timestamp: DateTime<Utc>,
}

pub enum AgentConnection {
    Stdio { stdin: Sender<String>, stdout: Receiver<String> },
    Http { url: String, client: reqwest::Client },
    Internal { callback: Box<dyn Fn(Message) -> Result<()> + Send + Sync> },
}

impl MessageBus {
    pub fn register_agent(&self, id: AgentId, conn: AgentConnection) -> Result<()>
    pub fn send_message(&self, msg: Message) -> Result<()>
    pub fn subscribe(&self, agent: AgentId, topic: Topic) -> Result<()>
    pub fn emit_event(&self, event: Event) -> Result<()>
}
```

### 6.2 Agent Adapter Trait (MUST HAVE)

```rust
// src/message_bus/adapter.rs (NEW)

pub trait AgentAdapter: Send + Sync {
    fn agent_id(&self) -> AgentId;
    fn send(&self, msg: Message) -> Result<()>;
    fn receive(&self) -> Result<Option<Message>>;
}

pub struct StdioAdapter { ... }  // For Claude Code
pub struct HttpAdapter { ... }   // For GLM-4.6 via HTTP
pub struct DirectAdapter { ... } // For internal Syncore modules
```

### 6.3 MCP Tools for Messaging (SHOULD HAVE)

```rust
// Add to mcp_server.rs

#[tool(description = "Send message to another agent")]
async fn agent_send(&self, params: AgentSendRequest) -> CallToolResult

#[tool(description = "Receive pending messages")]
async fn agent_receive(&self) -> CallToolResult

#[tool(description = "Subscribe to event topics")]
async fn agent_subscribe(&self, params: AgentSubscribeRequest) -> CallToolResult
```

### 6.4 Modified Entry Points (MUST HAVE)

```rust
// In mcp_stdio_main.rs

pub async fn main() -> Result<()> {
    let message_bus = Arc::new(MessageBus::new());
    let state = SynCoreState::new_with_bus(memory, tasks, vector_store, message_bus.clone());

    // Register Claude as stdio agent
    message_bus.register_agent(AgentId::Claude, AgentConnection::Stdio { ... });

    run_mcp_stdio_server(state).await
}

// In main.rs (HTTP mode)

pub async fn main() -> Result<()> {
    let message_bus = Arc::new(MessageBus::new());

    // Register GLM-4.6 as HTTP agent
    message_bus.register_agent(
        AgentId::Custom("glm-4.6".into()),
        AgentConnection::Http { url: "http://localhost:3000/receive".into(), ... }
    );

    // ... rest of HTTP server setup
}
```

---

## 7. Next Step: Prepare the Message-Bus Crate Plan

### 7.1 Crate Structure

```
syncore/
├── src/
│   ├── message_bus/           # NEW MODULE
│   │   ├── mod.rs            # Core MessageBus struct
│   │   ├── message.rs        # Message, Topic, AgentTarget types
│   │   ├── adapter.rs        # AgentAdapter trait + impls
│   │   ├── registry.rs       # Agent registration
│   │   └── router.rs         # Message routing logic
│   ├── mcp_server.rs         # ADD: message bus integration
│   ├── router.rs             # ADD: event emission
│   └── lib.rs                # ADD: pub mod message_bus;
└── Cargo.toml                # ADD: uuid, tokio channels
```

### 7.2 Dependencies to Add

```toml
[dependencies]
# Existing
tokio = { version = "1", features = ["full"] }
serde_json = "1.0"

# NEW (minimal additions)
uuid = { version = "1.0", features = ["v4", "serde"] }
# tokio channels already included in tokio full
```

### 7.3 Implementation Phases

**Phase 1: Core Bus (Day 1)**
- `MessageBus` struct with queue and registry
- `Message` and `AgentId` types
- Basic send/receive API
- In-memory routing

**Phase 2: Agent Adapters (Day 2)**
- `StdioAdapter` for Claude
- `HttpAdapter` for GLM-4.6
- Registration API

**Phase 3: MCP Integration (Day 3)**
- Add `agent_send`, `agent_receive` tools
- Hook into `SynCoreState`
- Event emission in existing tools

**Phase 4: Testing (Day 4)**
- Unit tests for bus operations
- Integration test: Claude ↔ GLM-4.6 message exchange
- Stress test with high message volume

---

## 8. Key Constraints and Recommendations

### 8.1 Architecture Constraints

1. **Must reuse existing patterns**:
   - Arc-based state sharing
   - SQLite for persistence
   - rmcp for MCP protocol
   - tokio for async runtime

2. **Must not break existing tools**:
   - All 30+ tools continue working
   - Backward compatible with current Claude integration

3. **Must be debuggable**:
   - Trace all messages
   - Log routing decisions
   - Fail gracefully

### 8.2 Anti-Patterns to Avoid

- NO external message brokers (Redis, RabbitMQ)
- NO complex pub/sub frameworks
- NO overengineered abstractions
- NO blocking operations in async context
- NO global mutable state without proper locking

### 8.3 Design Recommendations

1. **Start simple**: In-memory queue with Arc<Mutex>
2. **Event-driven**: Tools emit events, bus routes
3. **Type-safe**: Use enums for message types
4. **Observability**: Log every message transition
5. **Fail-safe**: Circuit breaker for message storms

---

## 9. Summary

Syncore is well-architected for messaging extension:
- Centralized `SynCoreState` provides single truth
- `rmcp` handles MCP protocol correctly
- Modular tool system allows easy extension
- No existing messaging = clean slate

The message bus should:
1. Live as `src/message_bus/` module
2. Hook into existing tools via event emission
3. Provide `agent_send`/`agent_receive` MCP tools
4. Support stdio (Claude) and HTTP (GLM-4.6) adapters
5. Remain transparent and debuggable

**Ready for ChatGPT to design the implementation specification.**

---

*End of Architecture Report*
