// Channel runtime: an unbounded buffer and a queue of waiting receivers with O(1) ArrayDeque queues
// and close semantics. `send` hands a value to the longest-waiting receiver, or buffers it; `receive`
// takes the oldest buffered value, returns closed once drained and closed, or SUSPENDS until a send
// or close arrives.
class ChannelDeliveryBox(val ok: Boolean, val item: Any?)

class ChannelBox {
    private class Waiter(val receiver: kotlin.coroutines.Continuation<ChannelDeliveryBox>, val thread: Thread)

    private val buffer = java.util.ArrayDeque<Any>()
    private val waiting = java.util.ArrayDeque<Waiter>()
    private var closed = false

    fun send(item: Any?): Boolean {
        val first = kotlin.synchronized(this) {
            if (closed) {
                return false
            }
            val next = waiting.pollFirst()
            if (next == null) {
                buffer.addLast(item ?: Unit)
            }
            next
        }

        if (first == null) {
            return true
        }
        val delivery = ChannelDeliveryBox(true, item ?: Unit)
        if (first.thread === Thread.currentThread()) {
            first.receiver.resumeWith(Result.success(delivery))
        } else {
            eventLoop.post { first.receiver.resumeWith(Result.success(delivery)) }
        }
        return true
    }

    suspend fun receive(): ChannelDeliveryBox =
        kotlin.coroutines.suspendCoroutine { receiver ->
            val immediate = kotlin.synchronized(this) {
                val first = buffer.pollFirst()
                if (first != null) {
                    ChannelDeliveryBox(true, first)
                } else if (closed) {
                    CLOSED_DELIVERY
                } else {
                    waiting.addLast(Waiter(receiver, Thread.currentThread()))
                    null
                }
            }

            if (immediate != null) {
                receiver.resumeWith(Result.success(immediate))
            }
        }

    fun tryReceive(): ChannelDeliveryBox {
        val first = kotlin.synchronized(this) {
            buffer.pollFirst()
        }
        return if (first != null) ChannelDeliveryBox(true, first) else CLOSED_DELIVERY
    }

    fun close() {
        val pending = kotlin.synchronized(this) {
            if (closed) {
                return
            }
            closed = true
            val list = java.util.ArrayList<Waiter>(waiting.size)
            while (true) {
                val next = waiting.pollFirst() ?: break
                list.add(next)
            }
            list
        }

        val current = Thread.currentThread()
        for (waiter in pending) {
            if (waiter.thread === current) {
                waiter.receiver.resumeWith(Result.success(CLOSED_DELIVERY))
            } else {
                eventLoop.post { waiter.receiver.resumeWith(Result.success(CLOSED_DELIVERY)) }
            }
        }
    }

    fun isClosed(): Boolean = kotlin.synchronized(this) { closed }

    companion object {
        private val CLOSED_DELIVERY = ChannelDeliveryBox(false, null)
    }
}

object channel {
    fun make(): ChannelBox = ChannelBox()

    suspend fun send(target: ChannelBox, item: Any?): Boolean = target.send(item)

    fun sendNow(target: ChannelBox, item: Any?): Boolean = target.send(item)

    suspend fun receive(source: ChannelBox): ChannelDeliveryBox = source.receive()

    fun tryReceive(source: ChannelBox): ChannelDeliveryBox = source.tryReceive()

    suspend fun close(target: ChannelBox) {
        target.close()
    }

    fun isClosed(target: ChannelBox): Boolean = target.isClosed()

    fun deliveryOk(delivery: ChannelDeliveryBox): Boolean = delivery.ok

    fun deliveryItem(delivery: ChannelDeliveryBox): Any = delivery.item!!
}
