  // Refusal helpers included by aio.kt and blocking.kt: `[code, step, hostText]`.
  fun codeName(error: Throwable): String {
    val reason = (if (error is java.nio.file.FileSystemException) error.reason else error.message) ?: ""
    return when {
      error is java.nio.file.NoSuchFileException -> "ENOENT"
      error is java.nio.file.NotDirectoryException -> "ENOTDIR"
      error is java.nio.file.AccessDeniedException -> "EACCES"
      error is java.nio.file.FileAlreadyExistsException -> "EEXIST"
      error is java.nio.file.DirectoryNotEmptyException -> "ENOTEMPTY"
      error is java.nio.file.FileSystemLoopException -> "ELOOP"
      error is java.nio.channels.ClosedChannelException -> "EBADF"
      error is UnsupportedOperationException -> "ENOTSUP"
      reason == "Operation not permitted" -> "EPERM"
      reason == "No such file or directory" -> "ENOENT"
      reason == "Interrupted system call" -> "EINTR"
      reason == "Input/output error" -> "EIO"
      reason == "Bad file descriptor" -> "EBADF"
      reason == "Permission denied" -> "EACCES"
      reason == "Device or resource busy" || reason == "Resource busy" -> "EBUSY"
      reason == "File exists" -> "EEXIST"
      reason == "Not a directory" -> "ENOTDIR"
      reason == "Is a directory" -> "EISDIR"
      reason == "Invalid argument" -> "EINVAL"
      reason == "No space left on device" -> "ENOSPC"
      reason == "Read-only file system" -> "EROFS"
      reason == "Too many links" -> "EMLINK"
      reason == "Broken pipe" -> "EPIPE"
      reason == "File name too long" -> "ENAMETOOLONG"
      reason.startsWith("Too many levels of symbolic links") -> "ELOOP"
      reason == "Directory not empty" -> "ENOTEMPTY"
      reason == "Operation not supported" -> "ENOTSUP"
      reason == "Operation not supported on socket" -> "EOPNOTSUPP"
      reason == "Connection timed out" || reason == "Operation timed out" -> "ETIMEDOUT"
      else -> "?"
    }
  }

  fun refused(error: Throwable, step: String): MutableList<String> =
    kotlin.collections.mutableListOf(codeName(error), step, error.message ?: error.toString())

  fun carried(): MutableList<String> = kotlin.collections.mutableListOf("", "", "")
