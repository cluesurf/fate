// java.nio.file stat shim returning self-contained StatRawMetadata.
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.Paths
import java.nio.file.attribute.PosixFileAttributes

class StatRawMetadata(
  val size: Long, val kind: String, val made: Long, val changed: Long, val opened: Long, val mode: Long, val link: Boolean,
)

object stat {
  fun metaSize(raw: StatRawMetadata): Long = raw.size
  fun metaKind(raw: StatRawMetadata): String = raw.kind
  fun metaMade(raw: StatRawMetadata): Long = raw.made
  fun metaChanged(raw: StatRawMetadata): Long = raw.changed
  fun metaOpened(raw: StatRawMetadata): Long = raw.opened
  fun metaMode(raw: StatRawMetadata): Long = raw.mode
  fun metaLink(raw: StatRawMetadata): Boolean = raw.link

  suspend fun metaRead(path: String, follow: Boolean): StatRawMetadata =
    eventLoop.handBack {
      try {
        val options = if (follow) kotlin.emptyArray<LinkOption>() else kotlin.arrayOf(LinkOption.NOFOLLOW_LINKS)
        val info = Files.readAttributes(Paths.get(path), PosixFileAttributes::class.java, *options)
        val kind = when {
          info.isDirectory -> "directory"
          info.isSymbolicLink -> "link"
          info.isRegularFile -> "file"
          else -> "other"
        }
        var mode = 0L
        for (one in info.permissions()) {
          mode = mode or when (one) {
            java.nio.file.attribute.PosixFilePermission.OWNER_READ -> 0x100L
            java.nio.file.attribute.PosixFilePermission.OWNER_WRITE -> 0x80L
            java.nio.file.attribute.PosixFilePermission.OWNER_EXECUTE -> 0x40L
            java.nio.file.attribute.PosixFilePermission.GROUP_READ -> 0x20L
            java.nio.file.attribute.PosixFilePermission.GROUP_WRITE -> 0x10L
            java.nio.file.attribute.PosixFilePermission.GROUP_EXECUTE -> 0x8L
            java.nio.file.attribute.PosixFilePermission.OTHERS_READ -> 0x4L
            java.nio.file.attribute.PosixFilePermission.OTHERS_WRITE -> 0x2L
            java.nio.file.attribute.PosixFilePermission.OTHERS_EXECUTE -> 0x1L
          }
        }
        StatRawMetadata(info.size(), kind, info.creationTime().toMillis(), info.lastModifiedTime().toMillis(), info.lastAccessTime().toMillis(), mode, info.isSymbolicLink)
      } catch (error: kotlin.Exception) {
        StatRawMetadata(0L, "other", 0L, 0L, 0L, 0L, false)
      }
    }
}
