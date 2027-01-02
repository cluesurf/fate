// Thin Kotlin exception downcast shim for `@fate/base/error`.
// Label formatting and cycle checks run in pure Term (`@fate/base/error/inspect`).
object error {
    fun readExceptionFlow(raised: RaisedError): MutableList<String> =
        raised.flow.toMutableList()

    fun exceptionBase(raised: RaisedError): Any = raised.base ?: Unit

    fun causePresent(value: Any?): Boolean = value != null && value !== Unit

    fun causeNext(value: Any?): Any = (value as? RaisedError)?.base ?: Unit

    fun causeSame(left: Any?, right: Any?): Boolean = left === right

    fun causeForm(value: Any?): String = (value as? RaisedError)?.form ?: ""

    fun causeNote(value: Any?): String =
        (value as? RaisedError)?.note ?: (value as? String) ?: ""
}
