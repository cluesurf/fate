// Worker runtime for kotlin: a worker is a Thread of its own, started for an entry the program marked
// `worker` and found by name through the compiler's `__fateWorkerEntry` (compile/worker-dispatch.tree), whose closure
// is built and called on the worker thread and nowhere else. Its inbox and its outbox are two LinkedBlockingQueues of
// text, so the two sides share no value. The entry is synchronous and never touches `eventLoop`, which stays the
// starter's.
//
// A starter's `receive` and `join` block, so each is HANDED BACK (`eventLoop.handBack`,
// the design notes): the wait runs on the runtime's pool and the
// loop runs everything else meanwhile. Ending a worker puts a marker after every message sent before it. The worker's
// last message is its end marker, after every message it sent. A raise is read for its form (the exception carrier's
// `form`, by reflection, since a program that raises nothing has no carrier class), and anything else that ends the
// entry is a `defect`. `java.lang.Exception` is written out: a program's own `exception` form is a class `Exception`. A thread shares its process's heap, so
// a worker has no memory limit of its own. Reached only through the public worker API.
class WorkerHandle(val entry: String) {
    val inbox = java.util.concurrent.LinkedBlockingQueue<Any>()
    val outbox = java.util.concurrent.LinkedBlockingQueue<Any>()
    @Volatile var taken: String = ""
    @Volatile var ended: Boolean = false
    @Volatile var form: String = ""
    @Volatile var outcome: String? = null
    var thread: Thread? = null
}

// the worker thread's own side
class WorkerOwn(val worker: WorkerHandle) {
    var taken: String = ""
    var closed: Boolean = false
}

// a module binding each worker holds its own value of (ruling 1782, compile/worker-dispatch.tree
// kotlin-thread-local-let): `val x by FateThreadLocal { v }`. On a worker's thread the value is a ThreadLocal's, made
// from `initial` the first time that worker reads it. Anywhere else it is the program's one value, as a plain
// top-level property was, so a thread the runtime runs program code on (a server's handler) shares it as before
class FateThreadLocal<T>(private val initial: () -> T) {
    private val held: ThreadLocal<T> = ThreadLocal.withInitial(initial)
    private var made = false
    private var main: Any? = null

    @Suppress("UNCHECKED_CAST")
    operator fun getValue(owner: Any?, property: kotlin.reflect.KProperty<*>): T {
        if (termworker.inWorker()) return held.get()
        if (!made) {
            main = initial()
            made = true
        }
        return main as T
    }

    operator fun setValue(owner: Any?, property: kotlin.reflect.KProperty<*>, value: T) {
        if (termworker.inWorker()) {
            held.set(value)
            return
        }
        main = value
        made = true
    }
}

object WorkerClosed

object WorkerEnded

object termworker {
    private val own = ThreadLocal<WorkerOwn?>()

    // whether this thread is a worker's, which holds its own module state (FateThreadLocal)
    fun inWorker(): Boolean = own.get() != null

    private fun formOf(raised: Throwable): String {
        try {
            val form = raised.javaClass.getMethod("getForm").invoke(raised)
            if (form is String) return form
        } catch (_: java.lang.Exception) {
        }
        return "defect"
    }

    fun start(entry: String): WorkerHandle {
        val worker = WorkerHandle(entry)
        val thread = Thread(null, {
            own.set(WorkerOwn(worker))
            var form = ""
            try {
                val entered = __fateWorkerEntry(entry)
                if (entered == null) form = "absence" else entered()
            } catch (raised: Throwable) {
                form = formOf(raised)
            }
            own.set(null)
            worker.form = form
            worker.outbox.put(WorkerEnded)
        }, "worker $entry", 1L shl 30)
        worker.thread = thread
        thread.isDaemon = true
        thread.start()
        return worker
    }

    fun post(target: WorkerHandle, message: String) {
        target.inbox.put(message)
    }

    fun close(target: WorkerHandle) {
        target.inbox.put(WorkerClosed)
    }

    // true once the worker sent a message, false once it ended with none left
    suspend fun take(source: WorkerHandle): Boolean {
        if (source.ended) return false
        return eventLoop.handBack {
            val got = source.outbox.take()
            if (got === WorkerEnded) {
                source.ended = true
                false
            } else {
                source.taken = got as String
                true
            }
        }
    }

    fun taken(source: WorkerHandle): String = source.taken

    // the worker's outcome once its thread has ended: empty, or the form of what it raised
    suspend fun join(source: WorkerHandle): String {
        source.outcome?.let { return it }
        val running = source.thread
        if (running != null) eventLoop.handBack { running.join() }
        val form = source.form
        source.outcome = form
        return form
    }

    // inside a worker: wait for the next message, true when there is one, false once the inbox closed or outside one
    fun ownTake(): Boolean {
        val mine = own.get() ?: return false
        if (mine.closed) return false
        val got = mine.worker.inbox.take()
        if (got === WorkerClosed) {
            mine.closed = true
            return false
        }
        mine.taken = got as String
        return true
    }

    fun ownTaken(): String = own.get()?.taken ?: ""

    fun ownPost(message: String) {
        own.get()?.worker?.outbox?.put(message)
    }
}
