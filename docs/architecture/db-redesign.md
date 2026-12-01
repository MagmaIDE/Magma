# Database Subsystem Redesign — Architecture & Migration

Transform `crates/db` from a relational-SQL tool model into a capability-oriented,
provider-extensible data platform that can carry PostgreSQL, SQLite, MSSQL, MySQL,
MongoDB, Redis, Elasticsearch, and HTTP/JSON services without another redesign.
This document is the Phase 0 deliverable: the audit, the target model, and the
milestone plan. Each milestone is independently verifiable and must leave
`cargo test --features janet` green.

---

## 1. Current architecture

### 1.1 The db crate (`crates/db`, ~4,100 lines)

| File | Lines | Contents |
|------|-------|----------|
| `lib.rs` | 440 | `DriverKind` (closed 5-variant enum), `SslMode`, `DataSource`, `DbValue` (6 variants), `ColumnMeta`/`ForeignKeyMeta`/`IndexMeta`/`TableKind`/`TableMeta`, `QueryOutcome`/`ColumnOut`, `Dialect` (quoting/literals/null-safe equality), shared tokio `RUNTIME` + `block_on`, `connect()` dispatch |
| `engine.rs` | 186 | `FolderKind` (4 folders), `NodeRef` (5-variant path enum, string keys `/db/schema/tables/…`), `Child` (9 variants), `Connection` (`Mutex<Box<dyn DbEngine>>` + lock-free `interruptor` closure), `DbEngine` trait (5 methods + default `catalog()`) |
| `catalog.rs` | 99 | Whole-schema snapshot (`Catalog`/`CatalogTable`/`CatalogColumn`) for completion; tree-walk fallback |
| `edit.rs` | 379 | `PendingEdits`/`EditOp` (row/col-indexed against the fetched page, `original_row` snapshots), per-dialect UPDATE/DELETE/INSERT generation with optimistic-concurrency predicates |
| `query.rs` | 90 | `page_query`: `SELECT * … [WHERE raw-fragment] [ORDER BY …] LIMIT n OFFSET p*n` |
| `sqlscript.rs` | 259 | Lexical SQL statement splitter (quotes, comments, brackets, dollar-quotes) |
| `postgres.rs` | 834 | tokio-postgres engine: lazy tree introspection, typed reads for 13 OIDs with text-cast wrapper fallback, cancel-token interrupt, transactional edits; `postgres_catalog.rs` bulk one-shot catalog |
| `sqlite.rs` | 651 | rusqlite engine, interrupt handle, same contract |
| `mysql.rs` | 534 | mysql_async engine; `looks_binary` heuristic sniffing |
| `mssql.rs` | 556 | tiberius engine; narrowing-order `try_get` macro for cell typing |

### 1.2 Kernel integration (`crates/kernel`)

- `Editor.db: DbState` (`db/state.rs`) — sources, `HashMap<u64, Arc<Connection>>`,
  `IntrospectTree` cached by `NodeRef::key()` strings, per-source `Catalog`,
  `DataTab` (`Table { NodeRef, TableMeta }` | `Query`), pending edits,
  session passwords (never persisted), consoles (`*sql: <source>*` buffers).
- `DbEvent` (`db/events.rs`) — 7 variants: Connected, Introspected, TableDetail,
  QueryDone, EditsApplied, TestDone, Catalog. Background work via `bgpool`
  `spawn_blocking`; foreground drains and applies with stale-result guards
  (`job`/`token` counters, connection liveness).
- Commands — `db_sources` (CRUD/connect/test/cascade introspection that
  hardcodes Root→Database→Schema("public"/"main"/"dbo")→Tables), `db_tree`
  (expand/open-table/grid paging via `page_query(conn.dialect(), …)`),
  `db_grid` (edit gating: `!is_view() && pk_columns().is_some()`),
  `db_navigate` (structure view, `SELECT TOP` vs `LIMIT`, FK jumps building
  SQL predicates with `Dialect`), `db_console` (buffers, statement-at-cursor).
- `completion_db.rs` — SQL completion from the cached `Catalog` + lexical
  alias resolution + hardcoded keyword list.
- SQL assumptions in shared editor code: `split_statements`/`statement_at`
  used by console gutter (`input/mouse.rs`, `render/editor_view.rs`).
- Persistence: `settings.json` + workspace JSON store `PersistedDataSource`
  (`kind`, `ssl_mode`, host/port/user/database, `url`); passwords live only in
  `secrets.json` under `db-source-{id}` (0600, temp+fsync+rename).

### 1.3 UI integration (`crates/slint-shell`)

- Pure projection fns (`projection/db.rs`, `db_structure.rs`) → `sync/db.rs`
  → Slint models; callbacks → `actions/db.rs` → kernel commands. No state
  mutation in projections.
- Cell values cross as flat `DbCell { text, kind, edited, fk }`; styling keys
  off `kind` strings. No typed values cross the boundary.
- Relational assumptions: `FolderKind` → literal `"tables"/"views"/…`
  segments matching `NodeRef::key()`; 6-segment FK path hand-parsing;
  editability = PK check; structure view renders `PRIMARY KEY`/`AUTO
  INCREMENT`/`→ ref`; `qualified_ref` special-cases `"main"` (SQLite).
- Driver checks only in the connect dialog (`DB_KINDS` list of 5, default
  user/port per kind).

### 1.4 Janet surface

No direct db API. `builtins/database.janet` defines `sql-run` verbs that call
`db-execute-*` commands; the event bus emits `db-connection-changed`,
`db-query-done`, `db-edits-applied` which Janet can subscribe to generically.
The extension capability system (`crates/extension`, `Capability` enum,
per-extension grants) already exists and is the enforcement point for a
future declarative-provider layer.

---

## 2. Limitations inventory

1. **Value model is SQL-2025-small.** `DbValue` has 6 variants. Dates,
   decimals, UUIDs are flattened to `Text` by every driver (postgres casts
   exotic types through a `::text` wrapper query; mssql narrows through a
   `try_get` ladder; mysql loses `u64 > i64::MAX` via `as i64`). No
   arrays, objects, JSON, or provider-specific types; no place to keep
   precision, scale, or nullability with the value.
2. **The catalog is a fixed tree.** `NodeRef`/`FolderKind` assume
   Database → Schema → {Tables,Views,Sequences,Functions} → Table. The UI and
   kernel parse those path strings semantically; `introspect_cascade`
   hardcodes "public"/"main"/"dbo". Mongo collections, Redis keys, ES indices,
   Cassandra keyspaces have nowhere to live.
3. **`DbEngine` is a god-trait.** Five methods every provider must implement
   regardless of support: introspect, table_detail, execute_script,
   apply_edits, server_version. There is no notion of "this provider cannot
   edit" except falling into the PK-refusal path. Capability variation by
   *resource* (readable collection vs editable view) and by *operation*
   (query cancellation vs metadata fetch) is inexpressible.
4. **Query language = SQL dialect = execution.** `Dialect` drives edit-SQL
   generation, paging, and select-top; the kernel builds SQL text directly
   (`db_navigate.rs`). A provider whose native language is not SQL must fake
   it to participate.
5. **Editing is table-shaped.** `EditOp` addresses cells by row/col index
   into the fetched page and snapshots whole `original_row`s; safe targeting
   requires a relational PK. Mongo `_id`, Redis keys, ES `_id` do not fit;
   providers without stable identities cannot be represented either.
6. **Pagination is LIMIT/OFFSET only.** `page_query` always emits
   LIMIT/OFFSET; keyset/cursor systems (ES search_after, Mongo cursors,
   Redis SCAN) cannot page.
7. **The registry is a closed enum.** `DriverKind` is a 5-variant enum parsed
   by name; the connect form is a hardcoded UI branch per kind; a
   Janet-defined or ODBC provider cannot register.
8. **Grid round-trip is lossy.** Editing re-parses the *rendered* text
   (256-char truncation included): a text cell holding `"null"`, `"true"`, or
   `"3"` silently re-types on edit; a truncated cell commits its `…`.
9. **Completion catalog is relational-only** (`schemas` + `tables` with
   columns).

---

## 3. Target domain model

### 3.1 `DataValue` (Phase 1)

Recursive value with native type preserved. Variants: `Null`, `Bool`,
`Int(i64)`, `UInt(u64)`, `Float(f64)`, `Decimal`, `Text(Arc<str>)`,
`Blob(Arc<[u8]>)`, `Date`, `Time`, `NaiveDateTime` (display as stored, never
zone-shifted), `DateTime<Utc>` (instant), `Uuid`, `Array(Arc<[DataValue]>)`,
`Object(Arc<Obj>)` (ordered pairs — document semantics), `Json`
(literal-JSON semantics, distinct from `Object`), `Custom { provider, tag,
data }` (opaque provider-tagged bytes: BSON Decimal128, vendor geometries).

- Large payloads (text, blob, array, object, json) live behind `Arc` so a
  fetched page can serve grid, copy, viewer, and Janet without copying.
- Equality is value equality; `NaN != NaN` (derive semantics), documents note it.
- Rendering: display form (`render`, capped) vs lossless form (`full_text`);
  grid styling kinds extended (`date`, `datetime`, `uuid`, `array`, `object`,
  `json`, `custom`).
- JSON mapping for export/copy/Janet (`to_json`/`from_json`): Decimal stays
  exact as string; binary becomes hex under `"$binary"`; customs round-trip.
- Grid text input keeps a lenient `parse_guess` (today's behavior) until
  DataType-directed editing lands with the presentation milestone.

### 3.2 `DataType` (Phase 1)

`{ category, native, nullable, precision, scale, element, fields }` — logical
category plus the provider's own spelling ("int8", "numeric(10,2)",
"ObjectId"), nullability, precision/scale, element type for arrays, struct
fields for nested documents. Values with identical representations under
different providers are *not* assumed equivalent; `native` keeps them apart.

### 3.3 Records (Phase 1)

- `FieldDescriptor { name, data_type, identity, generated, default }` —
  replaces `ColumnMeta`. `identity` marks identity-bearing fields (`_id`, PK
  parts, Redis key); `generated` marks provider-generated values (auto
  increment, server defaults) so insert flows skip them without SQL
  vocabulary.
- `RecordIdentity` — ordered named parts (`Vec<(String, DataValue)>`):
  single-field `_id`, composite PKs, opaque keys; empty = no stable identity.
- `RecordRow { identity: Option<RecordIdentity>, values }` + `RecordSet {
  fields: Arc<[FieldDescriptor]>, rows, window, truncated, continuation }` —
  rectangular tabular results, document results, and partially structured
  records all fit. `ContinuationToken` is an opaque provider-encoded string;
  `PageWindow { start }` tells the grid which rows it is showing.
- `ReadRequest { resource, filter, sort, projection, limit, cursor }` —
  filter is either a raw provider-language fragment (the power-tool filter
  bar, preserved as designed) or structured predicates so non-SQL flows
  (FK jumps, identity lookups) never hand-build SQL strings.
- Mutations: `MutationOp` (Insert / Update{identity, field, value, compare} /
  Delete{identity, compare}) batched per resource. `compare` carries original
  values for optimistic concurrency where the provider has a mechanism;
  absent mechanism = absent compare, and the provider decides the semantics.
  No universal fake CRUD: providers implement mutation only if they have it.

### 3.4 Catalog (Phase 2)

- `NodeId(String)` — provider-defined stable key (the UI and kernel treat it
  as opaque; only the provider that minted it parses it).
- `NodeKind` — Database, Namespace, Schema, Table, View, MaterializedView,
  Collection, Index, Function, Sequence, Keyspace, KeyspaceItem, Key, Bucket,
  Stream, Graph, Group (generic folder), Custom(provider tag).
- `CatalogNode { id, parent, kind, label, detail_hint, capabilities:
  NodeCapabilities }` — `NodeCapabilities` bitflags (Readable, Editable,
  Expandable, Refreshable, …) refine provider-level capabilities per node: a
  view is Readable but not Editable inside an editable provider.
- `ResourceDescriptor` — detail payload for one node: fields, identity spec,
  plus well-known optional detail sections (Relations for FKs, Indexes,
  Attributes/Options, Ttl, Encoding). Providers fill what applies; the
  structure view renders sections generically. This replaces the
  relational-only `TableMeta` in the UI without leaking vendor SDK types.

### 3.5 Capability interfaces (Phase 3)

The central rule: **no new god-trait.** A session exposes the capabilities it
actually has, as typed objects:

```
ProviderFactory  — descriptor() + open(config, credentials) -> SessionHandle
Session          — provider id, server label/version, languages, CapabilitySet
Catalog          — children(node) / resource_detail(node)     [optional]
RecordReader     — read(ReadRequest) -> RecordSet             [optional]
RecordMutator    — apply(MutationBatch) -> MutationResult     [optional]
TransactionManager — begin/commit/rollback + atomic batch     [optional]
QueryExecutor    — execute(QueryRequest) -> Vec<StatementResult> [optional]
```

- `CapabilitySet` carries `Option<Arc<dyn …>>` for each capability — absent
  means unsupported. No boolean flags without a backing interface, no
  meaningless defaults.
- Per-resource and per-operation variation lives on `NodeCapabilities` and in
  specific capability contracts (e.g. transactions may reject DDL with a
  provider-authored error), not in the trait shape.
- `Connection` remains the shared handle the kernel holds
  (`Mutex<Box<dyn Session>>` + lock-free interruptor), preserving the current
  cancellation property: interrupt never waits behind the query it cancels.
- Dynamic dispatch only at the provider boundary; hot paths (row collection,
  value conversion) stay monomorphic inside each driver.

Deliberate omissions (challenge, per the brief):

- **`QueryExplainer`** — no EXPLAIN feature exists anywhere in the UI today.
  Adding an unimplemented trait is speculative abstraction; revisit when the
  query console grows an explain affordance.
- **`HealthChecker`** — the connect-form Test button opens a connection and
  reads the server label; that is a `ProviderFactory::open` probe. A trait
  would duplicate it.
- **`SchemaInspector`** as a separate trait — detail loading is `Catalog::
  resource_detail`. One capability, one name.

### 3.6 Query language separation (Phase 4)

`LanguageDescriptor { id, label, statement_splitter, completion_kind,
comment_syntax }`. SQL-family providers declare `sql` with the existing
lexical splitter (which stays, and remains independently tested);
Mongo declares a whole-buffer/shell language; Redis declares a command
language; Elasticsearch declares DSL-as-JSON. `Dialect` shrinks to an
internal concern of the SQL generation module (quoting, literals, paging
clauses) used only by SQL-family providers. The kernel and UI never match on
`Dialect` again — statement splitting, completion, and "run selection" all
consult the session's language descriptors.

### 3.7 Provider registry & connection config (Phase 5)

- `ProviderId(String)` replaces `DriverKind` everywhere (persisted as the
  string, never ordinals).
- `ProviderDescriptor { id, label, version, category, connection_schema:
  Vec<FormField>, capabilities, languages }`.
- `FormField { id, label, kind: Text|Path|Port|Secret|Bool|Choice,
  required, default, placeholder }` — the connect dialog renders forms from
  the schema; no per-provider UI branch. SQLite is just a provider whose
  schema has a Path field; its "embedded" nature stops being an enum method.
- `ConnectionConfig { source_id, provider: ProviderId, params: ordered map }`
  persisted as JSON; secrets stay out (resolved by the kernel from
  `secrets.json`/session map and handed to `open()` as resolved
  credentials). No backward-compat shim: existing settings migrate by
  mapping old `kind` → `ProviderId` at load, once.

### 3.8 Janet declarative providers + HTTP runtime (Phases 7–8)

Janet defines *descriptors*: connection form schema, catalog discovery
mappings (URL templates + JSON paths), request templates, response mappings,
pagination rules, error mappings, UI hints, and declared capabilities —
validated by Rust at registration (versioned format, capability verification:
a definition cannot claim a capability the HTTP runtime does not implement
for it). Rust owns sockets, TLS, auth, secrets, retries, cancellation, and
serialization; Janet never sees credentials, sockets, or a generic HTTP
escape hatch. Enforcement rides the existing extension capability system;
`db/provider-*` C functions join `docs/api/janet-api.md` when they land.

### 3.9 Presentation (Phase 11)

The grid consumes `RecordSet`; the explorer consumes `CatalogNode`s. Views:
tabular (current grid, extended kinds), document/tree, key-value, JSON,
binary/hex — chosen from the data shape + node capabilities, not driver
checks. Cell editing becomes DataType-directed (a `timestamp` cell parses as
a timestamp; a text cell containing `"null"` stays text), fixing the lossy
round-trip (§2.8) and adding the value viewer the render contract already
promises.

---

## 4. Migration strategy

Strangler, not big-bang: new model and traits land *alongside* the old ones;
consumers flip module by module; old types are deleted only when their last
consumer is gone. Every milestone ends green.

| # | Milestone | Completion criteria |
|---|-----------|---------------------|
| M1 | Universal data model (`model/` in `crates/db`) | Model tests pass; zero behavior change to existing paths |
| M2 | Catalog model (`CatalogNode`, kinds, capabilities, `ResourceDescriptor`) | Model tests pass; old `NodeRef` untouched |
| M3 | Capability traits + adapters: the four SQL engines implement the new traits behind thin wrappers | Contract tests (sqlite, offline) pass through the new traits; old `DbEngine` still serves the kernel |
| M4 | Language descriptors; splitter routed through them | Console behavior unchanged; descriptor tests pass |
| M5 | Registry + `ProviderId` + connection schema forms; settings migrate | db_tests green incl. persistence round trip; dialog form generated |
| M6 | Flip kernel + UI to new traits/models; delete `DbEngine`, `NodeRef`, `DbValue`, `TableMeta`, `QueryOutcome` | `src/tests/db_tests.rs` (updated to new types) + full workspace tests green |
| M7 | Remaining SQL providers (postgres, mysql, mssql) fully on new model: typed `DataValue` reads (no text-cast wrapper for supported types), DataType-directed pages | Contract tests vs real servers (env-gated) pass; type fidelity tests pass |
| M8 | Presentation: document/tree/KV/JSON/hex views, value viewer, typed cell editing | UI integration tests; lossy-round-trip tests pass |
| M9 | Janet declarative providers + HTTP/JSON runtime (Elasticsearch-class) | Security tests (secrets never reach Janet; capability verification) pass; doc updated |
| M10 | MongoDB + Redis native providers | Contract tests prove BSON/_id and Redis structures without SQL emulation |
| M11 | ODBC bridge (`odbc-api`) — investigate platform packaging first | Only after core is proven; native quality outranks provider count |

**Status (2026-12-01):** M1–M6 complete; M7's offline-verifiable scope is
landed (typed temporal/decimal reads for MySQL, MSSQL, and Postgres
timestamps; live-server contract harnesses). The kernel, commands, and UI
run entirely on the capability surface: `DbState` holds
`Arc<SessionHandle>`s (typed `CapabilitySet` — catalog, reader, mutator,
executor, completion, languages), the tree cache stores provider-minted
`CatalogNode`s keyed by opaque node ids, record tabs consume `RecordSet`
with cursor continuations, and grid edits stage as page-addressed cells
that Apply resolves into `MutationBatch` identity operations through the
`RecordMutator` in one transaction. Reference jumps build structured
predicates (never SQL strings); the connect dialog, source commands, and
persistence run through provider descriptors. The legacy driver layer is
crate-private plumbing behind the SQL adapter. Test totals: 64 db-crate,
151 kernel, 1035 root-lib — green, zero warnings.

**M7 complete:** Postgres natively decodes `NUMERIC`, `UUID`, `JSON`/`JSONB`,
`DATE`, `TIME`, `TIMESTAMP` (naive), `TIMESTAMPTZ` (UTC), and common 1-D arrays
via `postgres_values.rs` (`FromSql`), leaving the `::text` wrapper strictly for
unknown/custom OIDs. MySQL preserves `UInt(u64)`, MSSQL decodes `UUID` natively,
and SQLite reports column `decl_type()` via `column_decltype`. Wire-format
round-trip tests run offline and `contract_live_tests.rs` validates exotic OIDs
against live servers when `MAGMA_TEST_PG_URL` is set.

**M8 complete:** `DataValue::parse_for_type` provides DataType-directed cell
editing (text columns keep `"null"`, `"true"`, `"3"` verbatim; non-text columns
validate and parse typed values; `db-grid-set-null` stages explicit NULLs), and
`DbCell::full_text` prevents truncated cells from committing `…`. `ViewMode`
(`Table`, `Document`, `KeyValue`, `Json`, `Hex`) and the collapsible lossless
value viewer drawer are wired across `db::model::view`, `kernel` (`db-set-view-mode`,
`db-toggle-viewer`), and `slint-shell` (`DatabaseDataView`).

**M9 complete:** Declarative HTTP/JSON provider definitions (`http_def.rs`) and
Rust-owned HTTP runtime (`http_runtime.rs`) land with strict format versioning,
relative-path allow-listing, `FormKind::Secret` enforcement for auth fields, and
capability verification. `db/provider-register`, `db/provider-unregister`, and
`db/provider-list` are exposed to Janet behind `Capability::Network`, documented
in `docs/api/janet-api.md`, and verified in `db_provider_janet_tests.rs`.

**M10 complete:** Native MongoDB (`bson_wire.rs`, `mongo_provider.rs`) and Redis
(`redis_wire.rs`, `redis_provider.rs`) providers implement `CatalogCapability`,
`RecordReader` (with native cursor / `SCAN` `ContinuationToken`s), `RecordMutator`
(addressed by `_id` / `key`), and `QueryExecutor` (`mongodb` / `redis` languages)
directly over BSON/`OP_MSG` and RESP2 with zero SQL emulation and zero external
SDK leakage. Wire-protocol round-trip tests run offline and live-server harnesses
(`MAGMA_TEST_MONGO_URL`, `MAGMA_TEST_REDIS_URL`) live in `contract_live_tests.rs`.

**M11 complete:** Platform packaging investigation landed in
`docs/architecture/odbc-packaging.md` (macOS/Linux/Windows linking matrix and
runtime-`dlopen` recommendation), alongside the zero-link-dependency
`OdbcProviderFactory`, safe brace-quoted connection-string builder, and host
driver-manager probe in `crates/db/src/provider/odbc_provider.rs`.

Milestone numbering maps to the task brief's phases; the only reorder is
presentation (M8) after the SQL migration (M6–M7), because the grid flip is
the riskiest consumer change and must not block provider work.

### Test strategy

- **Model tests** (M1+, `crates/db/tests/model_tests.rs`): nesting, type
  preservation, binary, UInt boundaries, JSON round-trips, identity
  composites, continuation tokens.
- **Provider contract tests** (`crates/db/tests/contract/`): one suite
  parameterized over a `ProviderHarness` (open, list children, read page,
  filter, sort, mutate if advertised, cancel, type fidelity table). A
  provider passes only the capability sections it declares. Harnesses:
  sqlite always (file-based, offline); postgres/mysql/mssql/mongo/redis via
  `MAGMA_TEST_PG_URL`-style env vars, skipped when unset.
- **Kernel/UI integration**: `src/tests/db_tests.rs` evolves with the flip
  (M6); Slint-side projection tests updated in the same milestone.
- **Security** (M9): secrets never cross into Janet values; provider
  definitions cannot register unimplemented capabilities; credentials absent
  from logs and diagnostics (extend the existing no-secrets-in-settings
  tests).
- **Performance** (M8, benches under `benches/`): large RecordSet projection,
  nested document rendering, page fetch + display latency, provider dispatch
  overhead. No performance claims without numbers.

### Risks

| Risk | Mitigation |
|------|------------|
| Grid/UI flip breaks mature SQL editing | M6 lands only after sqlite contract tests pass through the new traits; db_tests.rs keeps exercising the command surface throughout |
| Type-fidelity regression in drivers | Explicit type-fidelity matrix in contract tests; text-cast fallback removed per-driver, not globally |
| God-trait re-appears by accretion | Capability additions require a new trait + registry entry, not a Session method |
| Vendor SDK leakage (kernel/UI depending on tokio-postgres, mongo, redis types) | SDK crates stay dev/impl-private to `crates/db`; boundary tests assert kernel/UI compile without them |
| Perf regression from Arc cloning / dispatch | Arc only on large payloads; dispatch one hop per operation; benches in M8 gate regressions |
| Janet HTTP runtime becomes arbitrary-fetch | Endpoint allow-list from validated provider definitions; capability gate on registration; security tests |

---

## 5. Decisions log

- `DataValue` is the **single** value type; `DbValue` is deleted in M6 with
  no adapter left behind (no-compat rule).
- `Custom(CustomValue)` uses provider-tagged bytes, not `dyn Any`: values
  must stay `Clone + Debug + PartialEq + Send + Sync` and cheap to hand to
  Janet.
- Timestamps split into naive vs aware variants: SQL `TIMESTAMP WITHOUT TIME
  ZONE` must render exactly as stored; shifting zones silently is a
  correctness bug, not a convenience.
- Decimal renders as string in JSON export (exactness over convenience).
- **Object display preserves document order; JSON export canonicalizes.**
  `DataValue::render`/`full_text` serialize objects through a hand-rolled
  order-preserving writer, while `to_json` (the structured export) accepts
  serde_json map ordering — flipping serde_json to `preserve_order`
  workspace-wide to change export order was rejected.
- Statement splitting stays lexical and SQL-specific; other languages
  declare `whole-buffer` or their own splitter kind — no universal script
  grammar is attempted.
- FK navigation, `SELECT TOP`, and optimistic-concurrency predicates move
  from kernel commands into the SQL provider's capability implementation;
  the kernel asks for "related records of this cell" via a capability, and
  the SQL provider answers with a read request. The `↗` affordance survives;
  the SQL text generation in `db_navigate.rs` does not.
- ODBC is last, not first: a compatibility bridge has value only once the
  native abstractions are proven (brief §15).
- **`TransactionManager` deferred** until a consumer needs interactive,
  multi-batch transactions. `RecordMutator::apply` is atomic-per-batch
  today (the SQL adapter runs each batch in one transaction), which covers
  every existing flow; adding begin/commit/rollback now would be an
  unimplemented API.
- **The SQL reader fetches limit+1 rows** to mint honest continuation
  tokens: a bare `LIMIT` page cannot know more rows exist, and the old
  grid's `truncated` flag was structurally always false under SQL paging.
  Cursor tokens the adapter mints are `offset:{n}` strings — opaque to
  everyone except the adapter that minted them.
- **SQLite output columns carry no type names** (the driver reports empty
  `type_name` today), so query results fall back to `TypeCategory::Custom`
  there. Detail/schema types come from declared column types and work.
  Closing this per-driver gap is part of M7's type-fidelity work.
