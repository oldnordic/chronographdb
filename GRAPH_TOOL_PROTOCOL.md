# Graph Tool Protocol for AI Agents

**Purpose**: This protocol tells any AI agent how to use graph-based code intelligence tools correctly, without requiring prior training.

---

## Golden Rule

> **NEVER guess about code structure. ALWAYS query the graph database first.**

If the graph database doesn't exist for the current project, create it before doing any code analysis.

---

## Phase 1: Ensure Graph Database Exists

**Before any code work, check:**

```bash
# Check if database exists
magellan status --db .codemcp/codegraph.db
```

**If error (database doesn't exist):**

```bash
# Create the database directory
mkdir -p .codemcp

# Start indexing (runs in background)
magellan watch --root ./src --db .codemcp/codegraph.db --debounce-ms 500

# Wait a few seconds, then verify
sleep 5
magellan status --db .codemcp/codegraph.db
```

**Output means:**
- `files: 0` → Still indexing, wait longer
- `files: >0` → Ready to query

---

## Phase 2: Discover Symbols (Before Reading Code)

**When you need to find something, ALWAYS use the graph first:**

```bash
# Find by exact name
magellan find --db .codemcp/codegraph.db --name "SymbolName" --output human

# Find by pattern/fuzzy search
llmgrep --db .codemcp/codegraph.db search --query "symbol_pattern" --output human

# Find by kind (function, struct, etc.)
llmgrep --db .codemcp/codegraph.db search --query "pattern" --kind Function --output human
```

**Only AFTER finding the symbol, then read the file:**

```bash
# Now you can read the specific file
magellan query --db .codemcp/codegraph.db --file "src/path/to/file.rs"
```

---

## Phase 3: Understand Relationships (Before Changing Code)

**Before modifying anything, understand what depends on it:**

```bash
# What calls this function? (incoming references)
magellan refs --db .codemcp/codegraph.db --name "function_name" --path "src/file.rs" --direction in

# What does this function call? (outgoing references)
magellan refs --db .codemcp/codegraph.db --name "function_name" --path "src/file.rs" --direction out

# What's reachable from this symbol?
magellan reachable --db .codemcp/codegraph.db --symbol <SYMBOL_ID>
```

**For impact analysis (what breaks if I change this):**

```bash
# Use mirage for path-based impact analysis
mirage --db .codemcp/codegraph.db blast-zone --function "function_name" --block-id 0
```

---

## Phase 4: Analyze Behavior (For Complex Logic)

**When you need to understand execution paths:**

```bash
# Show all execution paths through a function
mirage --db .codemcp/codegraph.db paths --function "function_name"

# Show control flow graph
mirage --db .codemcp/codegraph.db cfg --function "function_name"

# Find loops in the function
mirage --db .codemcp/codegraph.db loops --function "function_name"

# Show dominance relationships
mirage --db .codemcp/codegraph.db dominators --function "function_name"
```

---

## Phase 5: Edit Code (With Span Safety)

**When making changes, use splice for precision:**

```bash
# First, get the exact symbol span
magellan find --db .codemcp/codegraph.db --name "function_name" --output json

# Or use splice to find and edit in one operation
splice patch --file src/file.rs --symbol function_name --with new_function.rs --preview

# Apply the change
splice patch --file src/file.rs --symbol function_name --with new_function.rs
```

**For multi-file replacements:**

```bash
splice apply-files --glob "src/**/*.rs" --find "old_name" --replace "new_name"
```

---

## Decision Tree: Which Tool When?

```
Need to find code?
├─ Know exact name → magellan find --name "X"
├─ Know pattern → llmgrep search --query "X"
└─ Browsing → magellan query --file "path"

Need to understand relationships?
├─ What calls X? → magellan refs --direction in
├─ What does X call? → magellan refs --direction out
└─ What depends on X? → magellan reachable --symbol X

Need to understand behavior?
├─ Execution paths → mirage paths
├─ Control flow → mirage cfg
├─ Loops → mirage loops
└─ Impact of change → mirage blast-zone

Need to edit code?
├─ Single function → splice patch
├─ Rename across files → splice apply-files
└─ Delete symbol → splice delete
```

---

## DB Path Flexibility

**The `--db` parameter accepts ANY path:**

```bash
# Current project
--db .codemcp/codegraph.db

# Custom location
--db /tmp/my_project.db

# Another project's database
--db ~/projects/other/.codemcp/codegraph.db

# Any name you want
--db geograph.db
--db analysis.db
```

**To index a different project:**

```bash
magellan watch --root /path/to/project/src --db /path/to/project.db --debounce-ms 500
```

---

## Common Workflows

### Workflow 1: "Find and understand a function"

```bash
# 1. Find the function
magellan find --db .codemcp/codegraph.db --name "function_name"

# 2. See what calls it
magellan refs --db .codemcp/codegraph.db --name "function_name" --direction in

# 3. See execution paths
mirage --db .codemcp/codegraph.db paths --function "function_name"
```

### Workflow 2: "Safely refactor a function"

```bash
# 1. Find the function and get its ID
magellan find --db .codemcp/codegraph.db --name "old_name" --output json

# 2. Check impact
mirage --db .codemcp/codegraph.db blast-zone --function "old_name"

# 3. Find all callers
magellan refs --db .codemcp/codegraph.db --name "old_name" --direction in

# 4. Apply rename
splice apply-files --glob "src/**/*.rs" --find "old_name" --replace "new_name"
```

### Workflow 3: "Debug a bug"

```bash
# 1. Find suspect function
llmgrep --db .codemcp/codegraph.db search --query "suspect_pattern"

# 2. Analyze its execution paths
mirage --db .codemcp/codegraph.db paths --function "suspect_function"

# 3. Find all callers
magellan refs --db .codemcp/codegraph.db --name "suspect_function" --direction in

# 4. Check for unreachable code (dead code that might be the bug)
mirage --db .codemcp/codegraph.db unreachable
```

---

## JSON Output for AI Parsing

**Use `--output json` when you need to parse results:**

```bash
# Get machine-readable output
magellan find --db .codemcp/codegraph.db --name "X" --output json
llmgrep --db .codemcp/codegraph.db search --query "X" --output json
mirage --db .codemcp/codegraph.db cfg --function "X" --output json
```

**JSON keys you'll see:**
- `symbol_id`: Unique ID for the symbol (use this for other queries)
- `file_path`: Full path to the file
- `start_line`, `end_line`: Span location
- `kind`: Type (Function, Struct, etc.)

---

## Troubleshooting

| Error | Meaning | Fix |
|-------|---------|-----|
| `timed out waiting for connection` | DB doesn't exist | Run `magellan watch` first |
| `No matches found` | Symbol doesn't exist | Check spelling, try `llmgrep search` |
| `Using SQLite backend: ":memory:"` | Wrong DB path | Check `--db` parameter |
| `files: 0` | Indexing not started/incomplete | Wait longer for `magellan watch` |

---

## Summary: The Protocol in One Line

> **Database first, graph query second, read code third, edit last.**
