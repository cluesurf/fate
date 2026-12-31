// POSIX stat shim returning self-contained StatRawMetadata.
import Foundation

struct StatRawMetadata: Sendable {
  let size: Int; let kind: String; let made: Int; let changed: Int; let opened: Int; let mode: Int; let link: Bool
}

enum stat {
  private static func moment(_ time: timespec) -> Int { time.tv_sec * 1000 + time.tv_nsec / 1_000_000 }
  static func metaRead(_ path: String, _ follow: Bool) async -> StatRawMetadata { await aio.handBack { metaOf(path, follow) } }
  static func metaSize(_ raw: StatRawMetadata) -> Int { raw.size }
  static func metaKind(_ raw: StatRawMetadata) -> String { raw.kind }
  static func metaMade(_ raw: StatRawMetadata) -> Int { raw.made }
  static func metaChanged(_ raw: StatRawMetadata) -> Int { raw.changed }
  static func metaOpened(_ raw: StatRawMetadata) -> Int { raw.opened }
  static func metaMode(_ raw: StatRawMetadata) -> Int { raw.mode }
  static func metaLink(_ raw: StatRawMetadata) -> Bool { raw.link }

  private static func metaOf(_ path: String, _ follow: Bool) -> StatRawMetadata {
    var info = Foundation.stat()
    let found = follow ? Foundation.fstatat(AT_FDCWD, path, &info, 0) : Foundation.fstatat(AT_FDCWD, path, &info, AT_SYMLINK_NOFOLLOW)
    guard found == 0 else {
      return StatRawMetadata(size: 0, kind: "other", made: 0, changed: 0, opened: 0, mode: 0, link: false)
    }
    let type = info.st_mode & S_IFMT
    let kind: String
    switch type {
    case S_IFDIR: kind = "directory"
    case S_IFLNK: kind = "link"
    case S_IFREG: kind = "file"
    default: kind = "other"
    }
    #if canImport(Darwin)
      let (made, changed, opened) = (info.st_ctimespec, info.st_mtimespec, info.st_atimespec)
    #else
      let (made, changed, opened) = (info.st_ctim, info.st_mtim, info.st_atim)
    #endif
    return StatRawMetadata(
      size: Int(info.st_size), kind: kind, made: moment(made), changed: moment(changed),
      opened: moment(opened), mode: Int(info.st_mode & 0o7777), link: type == S_IFLNK
    )
  }
}
