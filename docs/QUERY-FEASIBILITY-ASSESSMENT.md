# PAP 查询运行时可行性初评

日期为 2026-12-30。本文记录前置概念验证，不代表 QR0 已启动或通过。源码基线为 [dff27ab14197ee19c873c4f5f4235605394b3dee](https://github.com/bruceblink/personal-agent-platform/commit/dff27ab14197ee19c873c4f5f4235605394b3dee)。先判断必要性与可行性，再决定是否建设。

## 1. 备选方案与可证伪假设

- A：仅现有 typed API 与固定参数 SQLite 查询，适合已知、固定任务，成本最低，是基线及回退路径。SQLite 索引可显著减少扫描。
- B. 可选的类型化目录与 Query IR 可以研究组合查询的表达收益。先比较 Agent、Task、Tool、Evidence 的实际需求与现有固定读取。
- C：文本 AQL。人类易读、AI 可能减少输入开销只是待验证假设。结构化 Schema 优先；以真实准确率、修复次数、Token、延迟和语义等价决定是否引入。
- D：完整 SQL/PromQL 兼容、DataFusion、Dolt、独立 TSDB。当前缺少必须采用这些引擎的需求和性能证据，额外运维、依赖、生命周期和权限模型成本高，暂缓。SQLite 固定参数查询作为内部适配器，DataFusion/Dolt/Prometheus 作为独立研究对照或未来有条件的提供器，不是生产必选依赖。

技术参考：[Prometheus querying basics](https://prometheus.io/docs/prometheus/latest/querying/basics/) 中时间序列及范围向量语义不同于 PAP 的任务快照；PAP 不声称兼容 PromQL 时间边界。[Kusto query operators](https://learn.microsoft.com/en-us/kusto/query/queries) 的管道顺序会影响语义和性能；不能把任意语法混用为同一语言。[SQLite query planner](https://www.sqlite.org/queryplanner.html) 说明索引和计划是有意义的对照。当前只需复用这些设计原则，不迁移存储。

研究假设：H1 足够小的 IR 能保持与直接 API 相同语义；H2 有界 TopK 能减少排序中间状态；H3 走既有索引通常比扫描更合适；H4 类型化查询的表达与结果来源有实际价值但不能牺牲权限验证、资源回收或延迟。H4 尚未验证。

## 2. 实际独立实验

Linux x86_64 / Python 3.12.16 / SQLite 3.55.0，合成 Task 数据，固定种子 20261230，1,000 与 10,000 行，查询 Sandbox 域 queued 的优先级前十项（相同 tie-break、字段和结果）。数据均预装入内存，SQLite 另建立覆盖索引，建表、插入、建索引不计入测量。每方案五轮，分别每轮 200 或 50 次；报告每轮**平均**耗时和五轮中位数，非请求 P95/P99。对照直接全排序、直接同一堆 TopK、结构化输入校验加堆、固定参数 SQLite 覆盖索引。不是 Rust、真实 PAP、真实 MCP 或原生 UI 基准。

### 1,000 行

- 直接全排序：58.758 µs；五轮 58.124, 66.098, 62.714, 57.915, 58.758 µs。
- 直接有界堆：59.984 µs；五轮 59.984, 58.901, 58.476, 78.949, 81.877 µs。
- 结构化校验加相同堆：70.508 µs；五轮 74.688, 64.122, 70.508, 70.339, 71.150 µs。
- 固定参数 SQLite：5.36 µs；五轮 6.666, 5.229, 5.199, 5.360, 5.390 µs。
- 结果 SHA-256：`4ed935c97aa562aa4b3c582c8a56131d695592d20285236c4ad7e0c6dc476481`。SQLite EXPLAIN 为覆盖索引 SEARCH。

### 10,000 行

- 直接全排序：763.97 µs；五轮 763.970, 822.717, 720.905, 850.571, 742.817 µs。
- 直接有界堆：538.14 µs；五轮 553.407, 542.436, 517.360, 535.504, 538.140 µs。
- 结构化校验加相同堆：586.859 µs；五轮 577.714, 561.500, 586.859, 688.248, 594.827 µs。
- 固定参数 SQLite：5.637 µs；五轮 6.233, 6.818, 5.063, 5.198, 5.637 µs。
- 结果 SHA-256：`26ee687dd83887f96b54d376464062c51dc2b55644be7012a7e380a991594705`。SQLite EXPLAIN 为覆盖索引 SEARCH。

实测两组所有四条路径结果一致，Personal/Sandbox 结果隔离；每组五个错误请求（资源、字段、附加域、错误类型/上限）拒绝，10,001 条扫描上限拒绝。进程退出状态 0，未连接用户数据或外部服务。

**结果边界**

两组数据的四条路径结果一致。实验按测试传入的域分组，并拒绝非法请求。域来自测试参数，不能证明 PAP Policy 生效。覆盖索引的 SEARCH 说明此查询使用了索引。实验没有测量索引维护、I/O、策略签发与撤销、异步回收、峰值内存、队列或外部提供器。未比较 DataFusion。本文不据此报告速度对比，也不证明 Rust 或生产性能。保留固定读取为基线。

## 3. 本机复现

主会话在 macOS ARM64 27.2.1、Python 3.13.18、SQLite 3.54.1 上复跑原脚本。脚本 SHA-256 为 `ba4bbb1c84d662412e2c989948b485f281233de004f9f36426a03b59891cbb34`，退出码为 0。1,000 和 10,000 行的结果摘要与原记录匹配。覆盖索引 SEARCH、10 个错误请求和 10,001 条扫描拒绝均符合预期。

该复现只检查合成分组和输入拒绝，未调用 PAP Policy。时延随机器变化，不作速度比较。此结果不代表 QR0 完整研究通过，也不授予产品权限。

## 4. 可复现脚本

原脚本 SHA-256：`ba4bbb1c84d662412e2c989948b485f281233de004f9f36426a03b59891cbb34`。原输出 SHA-256：`bbdd009e36598a149a37810324465866431915d9ee1432fae000bc40c900dbd1`（时延随机器变化）。以下 Python 只生成合成数据，无网络、无用户数据，无任意 SQL 输入。可复制到临时环境执行，结果摘要应稳定。

```python
import collections, hashlib, heapq, json, os, platform, random, sqlite3, statistics, time
from dataclasses import dataclass
@dataclass(frozen=True)
class Task:
    id: int
    domain: str
    state: str
    priority: int
    duration: int

def fixture(n):
    rng = random.Random(20261230)
    return tuple(Task(i, ("personal","sandbox")[i%2], ("queued","running","failed","done")[rng.randrange(4)], rng.randrange(100), rng.randrange(30000)) for i in range(n))

def direct(rows, domain="sandbox"):
    return tuple((r.id, r.priority) for r in sorted((r for r in rows if r.domain == domain and r.state == "queued"), key=lambda r:(-r.priority,r.id))[:10])

def validated(rows, request, domain="sandbox"):
    if set(request) != {"resource","state","limit","fields"} or request["resource"] != "task" or request["state"] not in ("queued","running","failed","done") or type(request["limit"]) is not int or not 1<=request["limit"]<=128 or request["fields"] != ["id","priority"]:
        raise ValueError("invalid query")
    if len(rows)>10000: raise ValueError("scan budget")
    r = (r for r in rows if r.domain==domain and r.state==request["state"])
    return tuple((x.id,x.priority) for x in heapq.nsmallest(request["limit"],r,key=lambda x:(-x.priority,x.id)))

def direct_heap(rows, domain="sandbox"):
    return tuple((r.id,r.priority) for r in heapq.nsmallest(10,(r for r in rows if r.domain==domain and r.state=="queued"),key=lambda r:(-r.priority,r.id)))

def measure(f, iterations):
    rounds=[]
    for _ in range(5):
        start=time.perf_counter_ns()
        for j in range(iterations): f()
        rounds.append(round((time.perf_counter_ns()-start)/iterations/1000,3))
    return {"round_mean_us":rounds,"median_of_round_means_us":statistics.median(rounds)}

q={"resource":"task","state":"queued","limit":10,"fields":["id","priority"]}
result={"platform":platform.platform(),"python":platform.python_version(),"sqlite":sqlite3.sqlite_version,"seed":20261230,"rounds":5,"results":[]}
for n in (1000,10000):
    data=fixture(n)
    conn=sqlite3.connect(":memory:")
    conn.execute("create table task(id integer primary key, domain text, state text, priority integer, duration integer)")
    conn.executemany("insert into task values(?,?,?,?,?)",[(r.id,r.domain,r.state,r.priority,r.duration) for r in data])
    conn.execute("create index task_lookup on task(domain,state,priority desc,id asc)")
    def sql():
        return tuple(conn.execute("select id, priority from task where domain=? and state=? order by priority desc,id asc limit ?",("sandbox","queued",10)))
    expected=direct(data)
    assert expected==validated(data,q)==direct_heap(data)==sql()
    assert validated(data,q,"personal")==direct(data,"personal")
    assert set(x[0] for x in expected).isdisjoint(x[0] for x in direct(data,"personal"))
    for bad in (dict(q,limit=129),dict(q,resource="unknown"),dict(q,fields=["duration"]),dict(q,domain="personal"),dict(q,limit=True)):
        try: validated(data,bad)
        except ValueError: pass
        else: raise AssertionError(bad)
    it=200 if n==1000 else 50
    result["results"].append({"n":n,"iterations_per_round":it,"full_sort":measure(lambda:direct(data),it),"same_heap_direct":measure(lambda:direct_heap(data),it),"validated_heap":measure(lambda:validated(data,q),it),"indexed_sqlite":measure(sql,it),"result_digest":hashlib.sha256(json.dumps(expected).encode()).hexdigest(),"plan":conn.execute("explain query plan select id,priority from task where domain=? and state=? order by priority desc,id asc limit ?",("sandbox","queued",10)).fetchall()})
    conn.close()
try: validated(fixture(10001),q)
except ValueError: pass
else: raise AssertionError("budget")
result["correctness"]="PASS; 2 fixture equivalence, domain isolation, 10 malformed requests, scan cap (10001) rejected"
print(json.dumps(result,ensure_ascii=False,indent=2))
```

## 5. 研究决策条件

保留现有固定读取为基线。QR0 须独立授权，目前尚未启动。若简单类型化接口已能解决实际问题且没有明显维护收益，则不立统一查询执行器。若存在多种组合查询需求，再在相同权限、结果、数据和冷热条件下比较固定读取与候选方案。登记正确性、开销、资源回收和拒绝边界。QR1 依赖有价值的 QR0 实测、Phase 1-S7 完整验收和明确立项决策。文本和 MCP 各自评审。
