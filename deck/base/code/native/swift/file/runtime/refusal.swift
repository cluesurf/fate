  // Refusal helpers included by aio.swift and blocking.swift: `[code, step, hostText]`.
  static func codeName(_ number: Int32) -> String {
    switch number {
    case EPERM: return "EPERM"
    case ENOENT: return "ENOENT"
    case EINTR: return "EINTR"
    case EIO: return "EIO"
    case EBADF: return "EBADF"
    case EACCES: return "EACCES"
    case EBUSY: return "EBUSY"
    case EEXIST: return "EEXIST"
    case ENOTDIR: return "ENOTDIR"
    case EISDIR: return "EISDIR"
    case EINVAL: return "EINVAL"
    case ENOSPC: return "ENOSPC"
    case EROFS: return "EROFS"
    case EMLINK: return "EMLINK"
    case EPIPE: return "EPIPE"
    case ENAMETOOLONG: return "ENAMETOOLONG"
    case ELOOP: return "ELOOP"
    case ENOTEMPTY: return "ENOTEMPTY"
    case ENOTSUP: return "ENOTSUP"
    case EOPNOTSUPP: return "EOPNOTSUPP"
    case ETIMEDOUT: return "ETIMEDOUT"
    default: return "?"
    }
  }

  static func refused(_ number: Int32, _ step: String) -> [String] {
    [codeName(number), step, String(cString: strerror(number))]
  }

  static func carried() -> [String] {
    ["", "", ""]
  }
